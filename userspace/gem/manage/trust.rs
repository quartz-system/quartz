//! Host trust adapter. No path or key from a release defines local policy.
use super::{invalid, name, require};
// A local operator selects the first serial a replacement key may sign.
// Older releases keep their original key unless explicitly revoked.
fn rotations(policy: &Path, id: &str) -> io::Result<Vec<(u64, String)>> {
    let path = policy.join("keys").join(id);
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut keys = Vec::new();
    for line in text.lines() {
        let (start, key) = line.split_once(' ').ok_or(invalid("invalid key history"))?;
        let start = start
            .parse::<u64>()
            .map_err(|_| invalid("invalid key serial"))?;
        require(
            keys.last().is_none_or(|(s, _)| *s < start) && key.starts_with("ssh-ed25519 "),
            "invalid key history",
        )?;
        keys.push((start, key.to_owned()));
    }
    require(!keys.is_empty(), "empty key history")?;
    Ok(keys)
}

pub fn rotate(args: &[String]) -> io::Result<()> {
    let [policy, id, first, file] = args else {
        return Err(invalid(
            "rotate POLICY PUBLISHER/APP FIRST_SERIAL PUBLIC_KEY",
        ));
    };
    let policy = Path::new(policy);
    require(
        id.split_once('/')
            .is_some_and(|(p, a)| name::release(p) && name::release(a)),
        "invalid identity",
    )?;
    let first = first
        .parse::<u64>()
        .map_err(|_| invalid("invalid serial"))?;
    let public = fs::read_to_string(file)?;
    let mut fields = public.split_whitespace();
    require(
        fields.next() == Some("ssh-ed25519"),
        "expected Ed25519 public key",
    )?;
    let key = format!(
        "ssh-ed25519 {}",
        fields.next().ok_or(invalid("missing key"))?
    );
    let tmp = Scratch::new()?;
    let check = tmp.0.join("public");
    fs::write(&check, format!("{key}\n"))?;
    let out = Command::new(TOOL).arg("-lf").arg(check).output()?;
    require(out.status.success(), "invalid public key")?;
    let lock = fs::File::open(policy)?;
    lock.lock()?;
    let mut keys = rotations(policy, id)?;
    require(
        keys.last().is_none_or(|(s, _)| first > *s) && !keys.iter().any(|(_, k)| k == &key),
        "rotation must advance and use a new key",
    )?;
    keys.push((first, key));
    let path = policy.join("keys").join(id);
    fs::create_dir_all(path.parent().unwrap())?;
    let text: String = keys.iter().map(|(s, k)| format!("{s} {k}\n")).collect();
    super::history::replace(&path, text.as_bytes())?;
    println!(
        "{} from serial {first}: {}",
        id,
        String::from_utf8_lossy(&out.stdout).trim()
    );
    Ok(())
}
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

pub const RELEASE: &str = "release@quartz-os.org";
pub const CATALOG: &str = "catalog@quartz-os.org";
pub const TOOL: &str = "/usr/bin/ssh-keygen";

// ssh-keygen accepts signature files and reads the exact message on stdin.
pub struct Scratch(pub PathBuf);
impl Scratch {
    pub fn new() -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "quartz-verify-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn verify(
    policy: &Path,
    namespace: &str,
    principal: &str,
    bytes: &[u8],
    signature: &[u8],
) -> io::Result<()> {
    require(
        !signature.is_empty() && signature.len() <= 8192,
        "invalid signature size",
    )?;
    let scratch = Scratch::new()?;
    let sig = scratch.0.join("signature");
    fs::write(&sig, signature)?;
    let mut signers = policy.join("signers");
    if namespace == RELEASE {
        let header = std::str::from_utf8(bytes)
            .map_err(|_| invalid("invalid manifest"))?
            .lines()
            .next()
            .unwrap_or("");
        let parts: Vec<_> = header.split(' ').collect();
        let ["gem", "1", owner, app, _, serial] = parts.as_slice() else {
            return Err(invalid("invalid manifest header"));
        };
        require(
            name::release(owner) && name::release(app),
            "invalid identity",
        )?;
        let serial = serial
            .parse::<u64>()
            .map_err(|_| invalid("invalid serial"))?;
        if let Some((_, key)) = rotations(policy, &format!("{owner}/{app}"))?
            .iter()
            .rev()
            .find(|(start, _)| *start <= serial)
        {
            signers = scratch.0.join("signers");
            fs::write(&signers, format!("{principal} {key}\n"))?;
        }
    }
    let mut cmd = Command::new(TOOL);
    cmd.args(["-q", "-Y", "verify", "-n", namespace, "-I", principal, "-f"])
        .arg(signers)
        .arg("-s")
        .arg(sig);
    let revoked = policy.join("revoked");
    match revoked.symlink_metadata() {
        Ok(meta) => {
            require(meta.is_file(), "invalid revocation file")?;
            cmd.arg("-r").arg(revoked);
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let written = child.stdin.take().unwrap().write_all(bytes);
    let status = child.wait()?;
    require(
        status.success() && written.is_ok(),
        &format!("untrusted signature for {principal}"),
    )
}
