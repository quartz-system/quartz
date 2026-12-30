//! Fixed build profiles. A release supplies files, never a command line.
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
        let tool = match cmd.get_program().to_str() {
            Some("rustc") => "/rust/bin/rustc",
            Some("cargo") => "/rust/bin/cargo",
            Some("objcopy") => "/usr/bin/objcopy",
            Some("cmake") => "/usr/bin/cmake",
            Some("make") => "/usr/bin/make",
            Some("sh") => "/usr/bin/sh",
            Some("python3") => "/usr/bin/python3",
            Some("ninja") => "/usr/bin/ninja",
            _ => return Err(invalid("unknown build tool")),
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
        if matches!(
            tool,
            "/usr/bin/sh"
                | "/usr/bin/make"
                | "/usr/bin/cmake"
                | "/usr/bin/python3"
                | "/usr/bin/ninja"
        ) {
            sandbox.args(["--symlink", "usr/bin", "/bin"]);
            let mut programs = vec![
                "make", "sh", "cc", "gcc", "as", "ld", "ld.bfd", "ar", "ranlib", "rm", "mkdir",
                "cp", "cat", "touch",
            ];
            if matches!(tool, "/usr/bin/python3" | "/usr/bin/ninja") {
                programs.extend(["python3", "ninja"]);
                if let Some(dir) = std::env::var_os("QUARTZ_MESON") {
                    let module = Path::new(&dir).join("mesonbuild").canonicalize()?;
                    sandbox.arg("--ro-bind").arg(module).args([
                        "/meson/mesonbuild",
                        "--setenv",
                        "PYTHONPATH",
                        "/meson",
                    ]);
                }
            }
            if tool == "/usr/bin/sh" {
                programs.extend("awk sleep diff rmdir basename chmod cmp cut date dirname echo egrep expr false fgrep file grep head hostname install ln ls mv nm objdump pwd sed sort tail tr true uname uniq wc xargs".split_whitespace());
            }
            for name in programs {
                let path = format!("/usr/bin/{name}");
                if Path::new(&path).is_file() {
                    sandbox.args(["--ro-bind", &path, &path]);
                }
            }
            if Path::new("/usr/libexec/gcc").exists() {
                sandbox.args(["--ro-bind", "/usr/libexec/gcc", "/usr/libexec/gcc"]);
            }
            if tool == "/usr/bin/cmake" {
                let exe = cmake().canonicalize()?;
                let share = exe
                    .parent()
                    .and_then(Path::parent)
                    .ok_or(invalid("invalid CMake prefix"))?
                    .join("share");
                sandbox.arg("--ro-bind").arg(&exe).arg(tool);
                for item in fs::read_dir(share)? {
                    let item = item?;
                    if item.file_name().as_encoded_bytes().starts_with(b"cmake-") {
                        sandbox
                            .arg("--ro-bind")
                            .arg(item.path())
                            .arg(Path::new("/usr/share").join(item.file_name()));
                    }
                }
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
                "--setenv",
                "HOME",
                "/tmp",
                "--setenv",
                "CARGO_HOME",
                "/tmp/cargo",
                "--",
                tool,
            ])
            .args(cmd.get_args())
            .stdout(std::process::Stdio::null())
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
    extract(dir, imports, isolated)
}

fn extract(dir: &Path, imports: &[u8], isolated: bool) -> io::Result<Vec<u8>> {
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
    super::validate(&gem)?;
    Ok(gem)
}

fn cmake() -> std::path::PathBuf {
    std::env::var_os("QUARTZ_CMAKE")
        .map(Into::into)
        .unwrap_or_else(|| "/usr/bin/cmake".into())
}

pub(crate) fn record(builder: &str, entry: &str) -> io::Result<String> {
    let mut profile = format!("{builder}-x64-v1 {entry}\n");
    let mut tools = vec!["rustc", "objcopy"];
    if native_manifest(builder).is_some() {
        tools.extend(["gcc", "ld"]);
        if builder == "meson" {
            tools.extend(["python3", "meson", "ninja"]);
        } else {
            tools.push("make");
        }
    }
    if matches!(builder, "cargo" | "cmake") {
        tools.push(builder);
    }
    for tool in tools {
        let mut cmd = match tool {
            "cmake" => Command::new(cmake()),
            "meson" => {
                let mut cmd = Command::new("/usr/bin/python3");
                cmd.env_remove("PYTHONPATH")
                    .args(["-P", "-s", "-m", "mesonbuild.mesonmain"]);
                if let Some(dir) = std::env::var_os("QUARTZ_MESON") {
                    cmd.env("PYTHONPATH", dir);
                }
                cmd
            }
            "cargo" | "rustc" => Command::new(tool),
            _ => Command::new(format!("/usr/bin/{tool}")),
        };
        let flag = if tool == "rustc" { "-vV" } else { "--version" };
        let out = cmd.env("LC_ALL", "C").arg(flag).output()?;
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

type Inputs = std::collections::BTreeMap<String, Vec<u8>>;

fn prepare_project(root: &Path, files: &Inputs, cargo: bool) -> io::Result<()> {
    let input = |name: &str| {
        files
            .get(&format!("source/{name}"))
            .ok_or(invalid("missing project input"))
    };
    if cargo {
        fs::create_dir(root.join("sdk"))?;
        fs::write(root.join("sdk/lib.rs"), input("libquartz.rs")?)?;
        fs::write(root.join("sdk/Cargo.toml"), input("sdk.toml")?)?;
    } else {
        unpack(root, "sdk", input("sdk.chert")?)?;
    }
    fs::write(root.join("gem.ld"), input("gem.ld")?)?;
    unpack(root, "project", input("project.chert")?)?;
    if cargo && root.join("project/vendor").is_dir() {
        fs::create_dir(root.join(".cargo"))?;
        fs::write(
            root.join(".cargo/config.toml"),
            r#"[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "/work/project/vendor"
"#,
        )?;
    }
    for (path, data) in files {
        if let Some(dep) = path.strip_prefix("source/deps/") {
            let name = dep
                .strip_suffix(".chert")
                .filter(|n| super::name::release(n))
                .ok_or(invalid("invalid dependency name"))?;
            unpack(root, &format!("deps/{name}"), data)?;
        }
    }
    Ok(())
}

#[allow(dead_code)] // Only the recipe tool creates locks.
pub(crate) fn check_cargo(files: &Inputs) -> io::Result<()> {
    let scratch = Scratch::new()?;
    prepare_project(&scratch.0, files, true)?;
    run(
        Command::new("cargo").current_dir(&scratch.0).args([
            "metadata",
            "--frozen",
            "--format-version",
            "1",
            "--manifest-path",
            "project/Cargo.toml",
        ]),
        true,
    )
}

pub(crate) fn compile(files: &Inputs) -> io::Result<Vec<u8>> {
    let source = |name: &str| {
        files
            .get(&format!("source/{name}"))
            .ok_or_else(|| invalid(&format!("missing source/{name}")))
    };
    let record = source("build")?;
    let (builder, entry) = std::str::from_utf8(record)
        .ok()
        .and_then(|s| s.lines().next())
        .and_then(|line| line.split_once("-x64-v1 "))
        .filter(|(builder, s)| {
            (matches!(*builder, "rust" | "cargo") || native_manifest(builder).is_some())
                && !s.is_empty()
                && s.len() <= 64
                && s.bytes().all(|c| {
                    c.is_ascii_alphanumeric() || c == b'_' || *builder != "rust" && c == b'-'
                })
        })
        .ok_or(invalid("unsupported build profile"))?;
    require(
        self::record(builder, entry)?.as_bytes() == record,
        "toolchain differs from source/build",
    )?;

    let scratch = Scratch::new()?;
    let root = &scratch.0;
    if builder != "rust" {
        prepare_project(root, files, builder == "cargo")?;
        let imports = super::bundle::local(root, "project/app.imports", MAX_GEM)?;
        let output = if builder == "cargo" {
            run(
                Command::new("cargo").current_dir(root).args([
                    "rustc",
                    "--frozen",
                    "--release",
                    "--manifest-path",
                    "project/Cargo.toml",
                    "--target-dir",
                    "/work/target",
                    "--target",
                    "x86_64-unknown-none",
                    "--bin",
                    entry,
                    "--",
                    "-Crelocation-model=pic",
                    "-Clink-arg=-T/work/gem.ld",
                ]),
                true,
            )?;
            format!("target/x86_64-unknown-none/release/{entry}")
        } else {
            native_project(root, builder, entry)?
        };
        // Build scripts could leave links in the workspace. Extract in a fresh one.
        let elf = super::bundle::local(root, &output, super::BUNDLE_LIMIT)?;
        let clean = Scratch::new()?;
        fs::write(clean.0.join("app.elf"), elf)?;
        return extract(&clean.0, &imports, true);
    }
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

fn unpack(root: &Path, dir: &str, data: &[u8]) -> io::Result<()> {
    use super::super::{archive, layout};
    let mut tree = archive::open(data).ok_or(invalid("invalid source snapshot"))?;
    let base = root.join(dir);
    fs::create_dir_all(&base)?;
    while let Some(item) = layout::take(&mut tree) {
        require(layout::valid(item.path), "invalid source path")?;
        let path = base.join(item.path);
        if item.folder {
            fs::create_dir(path)?;
        } else {
            fs::File::create_new(path)?.write_all(item.data)?;
        }
    }
    Ok(())
}

pub fn native_manifest(builder: &str) -> Option<&'static str> {
    match builder {
        "make" => Some("Makefile"),
        "cmake" => Some("CMakeLists.txt"),
        "meson" => Some("meson.build"),
        "autotools" => Some("configure"),
        _ => None,
    }
}

// The project selects its source files. Quartz supplies the compiler and ABI.
fn native_project(root: &Path, builder: &str, entry: &str) -> io::Result<String> {
    let flags = "-Os -ffreestanding -fPIC -ffunction-sections -fdata-sections -fno-plt -fno-stack-protector -I/work/sdk/include";
    let link =
        "-nostdlib -static-pie -Wl,--gc-sections,--build-id=none,-T,/work/gem.ld /work/sdk/crt.o";
    let execute =
        |tool: &str, args: &[&str]| run(Command::new(tool).current_dir(root).args(args), true);
    if builder == "meson" {
        let list = |flags: &str| {
            flags
                .split_whitespace()
                .map(|s| format!("'{s}'"))
                .collect::<Vec<_>>()
                .join(",")
        };
        fs::File::create_new(root.join("cross.ini"))?.write_all(
            format!(
                "[binaries]
c = '/usr/bin/gcc'
ar = '/usr/bin/ar'
[host_machine]
system = 'quartz'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
[properties]
needs_exe_wrapper = true
[built-in options]
c_args = [{}]
c_link_args = [{}]
",
                list(flags),
                list(link)
            )
            .as_bytes(),
        )?;
        execute(
            "python3",
            &[
                "-P",
                "-s",
                "-m",
                "mesonbuild.mesonmain",
                "setup",
                "out",
                "project",
                "--cross-file=cross.ini",
                "--wrap-mode=nodownload",
                "--default-library=static",
            ],
        )?;
        execute("ninja", &["-C", "out", entry])?;
        return Ok(format!("out/{entry}"));
    }
    if builder == "autotools" {
        // Chert has no mtimes. Use the release Makefile without regenerating it.
        // Pass flags and the target as arguments, never as shell source.
        execute(
            "sh",
            &[
                "-ec",
                r#"cd project
/bin/sh ./configure --build=x86_64-pc-linux-gnu --host=x86_64-unknown-elf \
    --disable-shared --disable-dependency-tracking CC=/usr/bin/gcc \
    CPPFLAGS=-I/work/sdk/include CFLAGS="$1" LDFLAGS="$2"
exec make -o Makefile -- "$3""#,
                "configure",
                flags,
                link,
                entry,
            ],
        )?;
        return Ok(format!("project/{entry}"));
    }
    if builder == "make" {
        execute(
            "make",
            &[
                "-C",
                "project",
                "-f",
                "Makefile",
                "-j4",
                "CC=/usr/bin/gcc",
                &format!("CFLAGS={flags}"),
                &format!("LDFLAGS={link}"),
                "--",
                entry,
            ],
        )?;
        return Ok(format!("project/{entry}"));
    }
    execute(
        "cmake",
        &[
            "-S",
            "project",
            "-B",
            "out",
            "-G",
            "Unix Makefiles",
            "-DCMAKE_SYSTEM_NAME=Generic",
            "-DCMAKE_TRY_COMPILE_TARGET_TYPE=STATIC_LIBRARY",
            "-DCMAKE_C_COMPILER=/usr/bin/gcc",
            "-DCMAKE_MAKE_PROGRAM=/usr/bin/make",
            &format!("-DCMAKE_C_FLAGS={flags}"),
            &format!("-DCMAKE_EXE_LINKER_FLAGS={link}"),
        ],
    )?;
    execute("cmake", &["--build", "out", "--target", entry])?;
    Ok(format!("out/{entry}"))
}
