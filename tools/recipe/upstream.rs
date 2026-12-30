//! Convert a pinned release to a clean file tree. Never check out a remote repository.
use super::*;
use crate::folders::packages::{Temp, name::release};
use std::{
    io::Read,
    process::{Command, Stdio},
};

type Tree = BTreeMap<String, Vec<u8>>;

pub(super) fn pin(url: &str, digest: &str, len: usize) -> Result<()> {
    if !url.contains("://")
        || digest.len() != len
        || !digest
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return Err(Error::other("expected URL and full lowercase digest"));
    }
    transport::Repository::new(Path::new("."), url, &[], &transport::host)?;
    Ok(())
}

pub(super) fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("/usr/bin/timeout");
    cmd.env_clear()
        .current_dir(dir)
        .args(["-k", "2", "60", "/usr/bin/git"])
        .env("PATH", "/usr/bin")
        .env("LC_ALL", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .stdin(Stdio::null());
    cmd
}

pub(super) fn export(url: &str, rev: &str) -> Result<Vec<u8>> {
    pin(url, rev, 40)?;
    let temp = Temp::new()?;
    let root = &temp.0;
    let protocol = if url.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    for args in [
        &["init", "--bare", "--quiet"][..],
        &[
            "-c",
            "http.followRedirects=false",
            "-c",
            "fetch.fsckObjects=true",
            "fetch",
            "--no-tags",
            "--no-recurse-submodules",
            "--depth=1",
            "--",
            url,
            rev,
        ],
    ] {
        if !git(root)
            .env("GIT_ALLOW_PROTOCOL", protocol)
            .args(args)
            .status()?
            .success()
        {
            return Err(Error::other("Git fetch failed"));
        }
    }
    let commit = git(root)
        .args(["rev-parse", "--verify", "FETCH_HEAD^{commit}"])
        .output()?;
    if !commit.status.success() || commit.stdout != format!("{rev}\n").as_bytes() {
        return Err(Error::other("wrong Git commit"));
    }
    let mut child = git(root)
        .args(["archive", "--format=tar", "--prefix=upstream/", rev])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut data = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(BUNDLE_LIMIT as u64 + 1)
        .read_to_end(&mut data)?;
    if !child.wait()?.success() || data.len() > BUNDLE_LIMIT {
        return Err(Error::other("invalid or oversized Git archive"));
    }
    Ok(data)
}

fn valid(path: &str) -> bool {
    crate::storage::layout::valid(path)
        && !path
            .split('/')
            .any(|p| p.eq_ignore_ascii_case(".git") || p == ".gitmodules")
}

fn unpack(data: &[u8], mut revision: Option<&str>) -> Result<Tree> {
    let mut decoded = Vec::new();
    let input = if data.starts_with(&[31, 139]) {
        flate2::read::MultiGzDecoder::new(data)
            .take(2 * BUNDLE_LIMIT as u64 + 1)
            .read_to_end(&mut decoded)?;
        if decoded.len() > 2 * BUNDLE_LIMIT {
            return Err(Error::other("archive exceeds expansion limit"));
        }
        decoded.as_slice()
    } else {
        data
    };
    let mut tree = Tree::new();
    let mut remaining = BUNDLE_LIMIT;
    for (i, entry) in tar::Archive::new(input).entries()?.enumerate() {
        let mut file = entry?;
        let path = file.path_bytes();
        let name = std::str::from_utf8(&path)
            .map_err(Error::other)?
            .trim_start_matches("./")
            .trim_end_matches('/');
        let kind = file.header().entry_type();
        if i >= 4096 || file.size() > remaining as u64 {
            return Err(Error::other("archive exceeds entry or size limit"));
        }
        if kind.is_dir() && (name == "." || name.is_empty()) {
            continue;
        }
        if !valid(name) {
            return Err(Error::other("invalid or oversized archive entry"));
        }
        if kind.is_pax_global_extensions() {
            if let Some(rev) = revision.take() {
                let mut matched = false;
                for field in file.pax_extensions()?.into_iter().flatten() {
                    let field = field?;
                    if field.key_bytes() == b"comment" {
                        matched = field.value_bytes() == rev.as_bytes();
                    }
                }
                if !matched {
                    return Err(Error::other("Git archive revision mismatch"));
                }
            }
            continue;
        }
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() || tree.contains_key(name) {
            return Err(Error::other("expected unique regular files"));
        }
        let name = name.to_owned();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        remaining -= bytes.len();
        tree.insert(name, bytes);
    }
    if revision.is_some() {
        return Err(Error::other("missing Git revision metadata"));
    }
    if tree.is_empty() {
        return Err(Error::other("empty archive"));
    }
    if !tree.contains_key("Cargo.toml")
        && let Some((first, _)) = tree.keys().next().unwrap().split_once('/')
    {
        let prefix = format!("{first}/");
        if tree.keys().all(|k| k.starts_with(&prefix)) {
            tree = tree
                .into_iter()
                .map(|(k, v)| (k[prefix.len()..].into(), v))
                .collect();
        }
    }
    Ok(tree)
}

fn collect(base: &Path, dir: &Path, tree: &mut Tree, left: &mut usize) -> Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        let key = path
            .strip_prefix(base)
            .unwrap()
            .to_str()
            .ok_or(Error::other("non-UTF8 patch path"))?;
        if !valid(key) || tree.len() >= 4096 {
            return Err(Error::other("invalid patch output"));
        }
        if item.file_type()?.is_dir() {
            collect(base, &path, tree, left)?;
        } else {
            let bytes = local(base, key, *left)?;
            *left -= bytes.len();
            tree.insert(key.into(), bytes);
        }
    }
    Ok(())
}

fn apply(tree: &mut Tree, patch: &[u8]) -> Result<()> {
    if std::str::from_utf8(patch)
        .map_err(Error::other)?
        .lines()
        .any(|line| line == "GIT binary patch" || line.contains('\0'))
    {
        return Err(Error::other("expected a text patch"));
    }
    let temp = Temp::new()?;
    let dir = temp.0.join("work");
    fs::create_dir(&dir)?;
    for (name, data) in tree.iter() {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::File::create_new(path)?.write_all(data)?;
    }
    fs::write(temp.0.join("change"), patch)?;
    let result = git(&dir)
        .args([
            "apply",
            "--verbose",
            "--whitespace=nowarn",
            "-p1",
            "../change",
        ])
        .output()?;
    let report = String::from_utf8_lossy(&result.stderr);
    if !result.status.success()
        || report.is_empty()
        || !report
            .lines()
            .all(|line| line.starts_with("Checking patch ") || line.starts_with("Applied patch "))
    {
        return Err(Error::other(format!("patch failed or drifted: {report}")));
    }
    let mut next = Tree::new();
    let mut left = BUNDLE_LIMIT;
    collect(&dir, &dir, &mut next, &mut left)?;
    if next == *tree {
        return Err(Error::other("empty patch"));
    }
    *tree = next;
    Ok(())
}

pub(super) fn project(
    data: &[u8],
    revision: Option<&str>,
    port: Option<&str>,
    root: &Path,
    files: &mut Tree,
) -> Result<Vec<u8>> {
    let mut tree = unpack(data, revision)?;
    if let Some(port) = port {
        let base = format!("ports/{port}");
        let series = local(root, &format!("{port}/series"), 8192)?;
        let mut lines = std::str::from_utf8(&series).map_err(Error::other)?.lines();
        if lines.next() != Some(hash(data).as_str()) || lines.clone().next().is_none() {
            return Err(Error::other("empty series or wrong upstream digest"));
        }
        let mut left = 1024 * 1024;
        for (i, name) in lines.enumerate() {
            let key = format!("{base}/{name}");
            if i >= 32
                || !release(name)
                || !name.ends_with(".patch")
                || files.contains_key(&format!("source/{key}"))
            {
                return Err(Error::other("invalid or repeated patch"));
            }
            let patch = local(root, &format!("{port}/{name}"), left)?;
            left -= patch.len();
            apply(&mut tree, &patch).map_err(|e| Error::other(format!("{key}: {e}")))?;
            files.insert(format!("source/{key}"), patch);
        }
        files.insert(format!("source/{base}/series"), series);
    }
    portable::pack_files(&tree, BUNDLE_LIMIT)
}
