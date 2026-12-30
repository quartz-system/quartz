//! One fixed build profile. A release supplies files, never a command line.
use super::{Bundle, MAX_GEM, bounded, digest::digest, invalid, require, trust::Scratch};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    process::Command,
};

// Only the project build runs directly. Imported code and object files always
// go through a fresh namespace with the same private working directory.
fn run(cmd: &mut Command, isolated: bool) -> io::Result<()> {
    let status = if isolated {
        let sys = Command::new("rustc")
            .args(["--print", "sysroot"])
            .output()?;
        require(sys.status.success(), "cannot locate Rust toolchain")?;
        let sys = std::str::from_utf8(&sys.stdout)
            .map_err(|_| invalid("invalid sysroot"))?
            .trim_end();
        let tool = if cmd.get_program() == "rustc" {
            "/rust/bin/rustc"
        } else {
            "/usr/bin/objcopy"
        };
        let mut sandbox = Command::new("/usr/bin/timeout");
        sandbox.env_clear().args([
            "-k",
            "2",
            "30",
            "/usr/bin/bwrap",
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--cap-drop",
            "ALL",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--ro-bind",
            sys,
            "/rust",
            "--ro-bind",
            "/usr/bin/objcopy",
            "/usr/bin/objcopy",
        ]);
        for path in ["/lib", "/lib64", "/usr/lib", "/usr/lib64"] {
            if Path::new(path).is_dir() {
                sandbox.args(["--ro-bind", path, path]);
            }
        }
        sandbox
            .arg("--bind")
            .arg(cmd.get_current_dir().unwrap())
            .args([
                "/work",
                "--chdir",
                "/work",
                "--setenv",
                "PATH",
                "/rust/bin:/usr/bin",
                "--",
                tool,
            ])
            .args(cmd.get_args())
            .stdin(std::process::Stdio::null())
            .status()?
    } else {
        cmd.status()?
    };
    require(status.success(), "gem compilation or extraction failed")
}

pub fn compiler(native: bool) -> Command {
    let mut cmd = Command::new("rustc");
    cmd.args(["--edition=2024", "-Cpanic=abort", "-Copt-level=s"]);
    if native {
        cmd.arg("--target=x86_64-unknown-none");
    }
    cmd
}

pub fn image(
    dir: &Path,
    rust: &mut Command,
    script: &str,
    imports: &[u8],
    isolated: bool,
) -> io::Result<Vec<u8>> {
    run(
        rust.current_dir(dir).args([
            "-Clto=fat",
            "-Crelocation-model=pic",
            &format!("-Clink-arg=-T{script}"),
            "-o",
            "app.elf",
        ]),
        isolated,
    )?;
    let section = |name: &str, file: &str| {
        run(
            Command::new("objcopy")
                .current_dir(dir)
                .args(["-O", "binary", "-j", name, "app.elf", file]),
            isolated,
        )?;
        require(
            dir.join(file).symlink_metadata()?.is_file(),
            "invalid build output",
        )?;
        bounded(fs::File::open(dir.join(file))?, MAX_GEM)
    };
    let code = section(".image", "app.bin")?;
    let relocations = section(".rela.dyn", "app.rela")?;
    let layout = section(".layout", "app.layout")?;
    let state = section(".state", "app.state")?;
    let memory = match layout.as_slice() {
        [] => 0, // Original stateless linker script.
        [base @ .., a, b, c, d]
            if base == (code.len().next_multiple_of(4096) as u32).to_le_bytes() =>
        {
            u32::from_le_bytes([*a, *b, *c, *d])
        }
        _ => return Err(invalid("invalid writable image layout")),
    };
    require(
        state.len() <= memory as usize
            && code.len().next_multiple_of(4096) + memory as usize <= 1024 * 1024,
        "image exceeds address space",
    )?;
    let mut gem = if memory == 0 {
        b"QGEM\x02x64".to_vec()
    } else {
        b"QGEM\x03x64".to_vec()
    };
    for len in [imports.len(), code.len(), relocations.len()] {
        gem.extend((len as u32).to_le_bytes());
    }
    if memory != 0 {
        gem.extend((state.len() as u32).to_le_bytes());
        gem.extend(memory.to_le_bytes());
    }
    gem.extend(imports);
    gem.extend(code);
    gem.extend(state);
    gem.extend(relocations);
    Ok(gem)
}

pub fn profile(entry: &str) -> io::Result<String> {
    let mut profile = format!("rust-x64-v1 {entry}\n");
    for (tool, flag) in [("rustc", "-vV"), ("objcopy", "--version")] {
        let out = Command::new(tool).env("LC_ALL", "C").arg(flag).output()?;
        require(out.status.success(), "cannot identify build tools")?;
        let version = std::str::from_utf8(&out.stdout).map_err(|_| invalid("invalid version"))?;
        if tool == "rustc" {
            profile.push_str(version);
        } else {
            profile.push_str(version.lines().next().ok_or(invalid("missing version"))?);
            profile.push('\n');
        }
    }
    Ok(profile)
}

pub fn rebuild(args: &[String]) -> io::Result<()> {
    let (args, output) = match args {
        [rest @ .., flag, path] if flag == "--output" => (rest, Some(path)),
        _ => (args, None),
    };
    let [dir, expected, flag, policy] = args else {
        return Err(invalid(
            "rebuild DIR PUBLISHER/APP --trust POLICY [--output FILE]",
        ));
    };
    require(flag == "--trust", "expected --trust POLICY")?;
    let b = Bundle::open(Path::new(dir), Path::new(policy))?;
    require(
        format!("{}/{}", b.publisher, b.app) == *expected,
        "unexpected publisher or application",
    )?;
    let bytes = compile(&b.files)?;
    let signed = &b.files["main"];
    if bytes != *signed {
        return Err(invalid(&format!(
            "build mismatch: signed {}, rebuilt {}",
            digest(signed),
            digest(&bytes)
        )));
    }
    if let Some(path) = output {
        let mut file = fs::File::create_new(path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    println!(
        "reproduced {expected} {} main {} bytes sha256 {}",
        b.version,
        bytes.len(),
        digest(&bytes)
    );
    Ok(())
}

pub(super) fn compile(files: &std::collections::BTreeMap<String, Vec<u8>>) -> io::Result<Vec<u8>> {
    let source = |name: &str| {
        files
            .get(&format!("source/{name}"))
            .ok_or_else(|| invalid(&format!("missing source/{name}")))
    };
    let record = source("build")?;
    let entry = std::str::from_utf8(record)
        .ok()
        .and_then(|s| s.lines().next())
        .and_then(|line| line.strip_prefix("rust-x64-v1 "))
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        })
        .ok_or(invalid("unsupported build profile"))?;
    require(
        profile(entry)?.as_bytes() == record,
        "toolchain differs from source/build",
    )?;

    let scratch = Scratch::new()?;
    let root = &scratch.0;
    let main = format!("{entry}.rs");
    let imports = source(&format!("{entry}.imports"))?;
    for path in ["libquartz.rs", "gem.ld", &main] {
        fs::write(root.join(path), source(path)?)?;
    }
    run(
        compiler(true).current_dir(root).args([
            "--crate-type=rlib",
            "--crate-name",
            "libquartz",
            "libquartz.rs",
        ]),
        true,
    )?;
    let rust = &mut compiler(true);
    rust.args([&main, "--extern", "libquartz=liblibquartz.rlib"]);
    image(root, rust, "gem.ld", imports, true)
}
