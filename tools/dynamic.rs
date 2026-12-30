//! Pack the PIC sections and dynamic tables. Symbol binding belongs to the loader.
use super::{
    checks::{both, scenario},
    run,
};
use crate::fixture;
use std::{collections::BTreeSet, fs, path::Path, process::Command};

fn module(object: &str) -> Vec<u8> {
    let mut ld = Command::new("ld");
    ld.args([
        "-shared",
        "-Bsymbolic",
        "-T",
        "../../userspace/linker/module.ld",
        "-o",
        "module.elf",
        object,
    ]);
    if object == "args.o" {
        ld.args([
            "-u",
            "start",
            "--gc-sections",
            "--version-script=exports.ld",
            "crt/release/libquartz_crt.a",
        ]);
    }
    run(&mut ld);
    let section = |name: &str| {
        run(Command::new("objcopy").args([
            "-O",
            "binary",
            "-j",
            name,
            "module.elf",
            "section.bin",
        ]));
        fs::read("section.bin").unwrap()
    };
    let code = section(".image");
    let state = section(".state");
    let layout = section(".layout");
    assert_eq!(layout.len(), 8);
    assert_eq!(
        layout[..4],
        (code.len().next_multiple_of(4096) as u32).to_le_bytes()
    );
    let mut bytes = b"QMOD".to_vec();
    let parts = [
        code,
        state,
        section(".rela.dyn"),
        section(".dynsym"),
        section(".dynstr"),
    ];
    for (i, data) in parts.iter().enumerate() {
        if i == 2 {
            bytes.extend(&layout[4..])
        }
        bytes.extend((data.len() as u32).to_le_bytes());
    }
    for data in parts {
        bytes.extend(data)
    }
    bytes
}

pub(super) fn cc(root: &Path) -> Command {
    let mut cc = Command::new("cc");
    cc.args([
        "-std=c11",
        "-Os",
        "-ffreestanding",
        "-nostdlib",
        "-fPIC",
        "-ffunction-sections",
        "-fdata-sections",
        "-fno-plt",
        "-fno-stack-protector",
    ]);
    cc.arg("-I")
        .arg(root.join("userspace/c"))
        .arg("-I")
        .arg(root.join("userspace/posix"));
    cc
}

fn compile(path: &Path, second: bool) -> Vec<u8> {
    // Accept PIC relocatable objects produced by external build systems.
    if path.extension().is_some_and(|ext| ext == "o") {
        fs::copy(path, "client.o").unwrap();
        return module("client.o");
    }
    let mut cc = cc(Path::new("../.."));
    if second {
        cc.arg("-DSECOND");
    }
    run(cc.arg("-c").arg(path).args(["-o", "client.o"]));
    module("client.o")
}

// Both C builders use the host hard-float x86-64 ABI without host libc.
pub(super) fn runtime_build(root: &Path, target: &str) -> Command {
    let mut cargo = Command::new("cargo");
    cargo
        .args([
            "build",
            "--locked",
            "--offline",
            "--release",
            "--manifest-path",
        ])
        .arg(root.join("userspace/c/Cargo.toml"))
        .args(["--target-dir", target]);
    cargo
}

pub fn build(dir: &Path, sources: &[std::path::PathBuf]) -> Vec<u8> {
    assert!((1..=7).contains(&sources.len()));
    run(&mut runtime_build(Path::new("../.."), "crt"));
    run(cc(Path::new("../..")).args(["-c", "../../userspace/c/varargs.c", "-o", "args.o"]));
    let imports = match fs::read(sources[0].with_extension("imports")) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            b"out terminal 1 write required\n".to_vec()
        }
        Err(e) => panic!("{e}"),
    };
    let mut bytes = b"QGEM\x04x64".to_vec();
    bytes.extend((imports.len() as u32).to_le_bytes());
    bytes.extend((1 + sources.len() as u32).to_le_bytes());
    bytes.extend(imports);
    // Keep runtime exports referenced by any module, including private libraries.
    let mut exports = BTreeSet::new();
    let mut modules = Vec::new();
    for src in sources {
        modules.push(compile(src, false));
        let names = Command::new("nm")
            .args(["-D", "-u", "-j", "module.elf"])
            .output()
            .unwrap();
        assert!(names.status.success());
        for name in std::str::from_utf8(&names.stdout).unwrap().lines() {
            if !name.starts_with('_')
                && !matches!(name, "q_next" | "q_scan" | "q_print")
                && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                exports.insert(name.to_owned());
            }
        }
    }
    let mut script = String::from("{ global: start;");
    for symbol in exports {
        script.push_str(&symbol);
        script.push(';');
    }
    script.push_str("local: *; };");
    fixture("exports.ld", script);
    bytes.extend(module("args.o"));
    println!("{} runtime: {} bytes", dir.display(), bytes.len());
    let lib = dir.join("assets/lib");
    fs::create_dir_all(&lib).unwrap();
    fs::copy(
        "../../userspace/c/libm-LICENSE.txt",
        dir.join("assets/libm-LICENSE.txt"),
    )
    .unwrap();
    fixture(lib.join("start"), &bytes);
    let mut list = String::from("QLINK 1\nlib/start\n");
    for (i, data) in modules.into_iter().enumerate() {
        let name = format!("module-{i}");
        fixture(lib.join(&name), &data);
        list.push_str(&format!("lib/{name}\n"));
        bytes.extend(data);
    }
    assert!(
        super::folders::packages::image::Image::parse(&bytes).is_ok(),
        "unresolved symbols or unsupported module"
    );
    fixture(dir.join("main"), list);
    bytes
}

fn sample(name: &str, bundle: &str) {
    let source = format!("../../tests/c/{name}.c");
    let bytes = build(Path::new(bundle), &[source.into()]);
    fixture(format!("{name}.gem"), bytes);
}

pub fn verify(linux: bool) {
    fixture("threads.plan", "out console");
    let large = build(
        Path::new("large-bundle.gem"),
        &["../../tests/c/large.c".into()],
    );
    fixture("large.gem", &large);
    // The first module alone claims the whole image budget as writable data.
    let mut oversized = large;
    let header = u32::from_le_bytes(oversized[8..12].try_into().unwrap()) as usize;
    let memory = 16 + header + 12;
    oversized[memory..memory + 4].copy_from_slice(&(64u32 << 20).to_le_bytes());
    fixture("oversized.gem", oversized);
    scenario(linux, "threads.plan,oversized.gem", 20, "");
    for (ram, code, output) in [
        ("32M", 51, ""),
        ("64M", 1, "recovered\n"),
        ("256M", 1, "large OK\n"),
    ] {
        let mut guest = super::vm("threads.plan,large.gem");
        guest.args(["-m", ram]);
        super::checks::check(guest, code, output);
    }
    if linux {
        let mut host = Command::new("timeout");
        host.args(["8", "./runner", "threads.plan", "large.gem"]);
        super::checks::check(host, 0, "large OK\n");
    }
    println!("PASS 32 MiB BSS, 176 MiB heap, image rejection and recovery after failed growth");
    for (name, status, output) in [
        ("threads", 0, "threads OK\n"),
        ("socket", 0, "socket OK\n"),
        ("standard", 0, "standard OK\n"),
        ("deadlock", 24, ""),
        ("pthread", 0, "pthread OK\n"),
    ] {
        let gem = format!("{name}.gem");
        sample(name, &format!("{name}-bundle.gem"));
        both(linux, &["threads.plan", &gem], status, output);
    }
    fixture("socket.plan", "out console\ntime monotonic");
    scenario(linux, "socket.plan,socket.gem", 0, "socket OK\n");
    println!("PASS private IPv4/IPv6 datagrams, readiness, queue pressure and scoped timeout");
    fixture(
        "standard.plan",
        "out console\nwall epoch 951782400\ncpu process-time",
    );
    scenario(
        linux,
        "standard.plan,standard.gem",
        0,
        "clocks OK\nstandard OK\n",
    );
    println!("PASS C standard functions, jumps and scoped clocks");
    fixture("pair.session", "QSESSION 1\n1 2 & 1 2");
    media(linux);
    scenario(
        linux,
        "pair.session,pthread.gem,threads.plan",
        0,
        "pthread OK\npthread OK\n",
    );
    println!("PASS nested pthread creation and independent concurrent applications");
    println!("PASS C threads, joins, mutexes, conditions, once, heap reuse and deadlock");
    sample("math", "Math.gem");
    fixture("math.plan", "out console");
    scenario(linux, "math.plan,math.gem", 0, "yaw 30: 0.866 0.500\n");
    println!("PASS C math, mixed variadic registers, rounding and special values");
    runtime(linux);
    assets(linux);
    let dir = Path::new("ExampleC.gem");
    let src = Path::new("../../tests/c/greeting.c");
    let mut bytes = build(dir, &["../../tests/c/main.c".into(), src.into()]);
    fixture("c.plan", "out console");
    let lib = dir.join("assets/lib/module-1");
    assert!(dir.join("assets/lib/start").metadata().unwrap().len() < 4096);
    let first = fs::read(&lib).unwrap();
    let second = compile(src, true);
    let prefix = bytes.len() - first.len();
    for (module, expected) in [
        (&first, "Hello from C\n"),
        (&second, "Replacement library\n"),
    ] {
        bytes.truncate(prefix);
        bytes.extend(module);
        fixture("packed.gem", &bytes);
        scenario(linux, "c.plan,packed.gem", 0, expected);
        fixture(&lib, module);
        if linux {
            run(Command::new("./runner").args(["gem", "pack", "ExampleC.gem", "Private.gem"]));
            both(true, &["c.plan", "Private.gem"], 0, expected);
            let out = Command::new("./runner")
                .args(["gem", "run", "c.plan", "Private.gem"])
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            assert_eq!(out.stdout, expected.as_bytes());
        }
    }
    fixture("greeting-v2.qmod", second);
    fixture(&lib, first);
    let mut missing = bytes.clone();
    let pos = missing
        .windows(9)
        .rposition(|s| s == b"greeting\0")
        .unwrap();
    missing[pos] = b'X';
    fixture("broken-c.gem", missing);
    scenario(linux, "c.plan,broken-c.gem", 20, "");
    bytes.truncate(prefix);
    fixture("broken-c.gem", &bytes);
    scenario(linux, "c.plan,broken-c.gem", 20, "");
    bytes.extend(fs::read(dir.join("assets/lib/module-0")).unwrap());
    fixture("broken-c.gem", &bytes);
    scenario(linux, "c.plan,broken-c.gem", 20, "");
    println!("PASS C main, private code and data symbols, library swap and missing definitions");
}

fn runtime(linux: bool) {
    sample("runtime", "Runtime.gem");
    fixture(
        "runtime.session",
        "QSESSION 1\ndocument 3\n1 2 6\n4 5 current",
    );
    fixture("runtime.old", "old");
    fixture("runtime.data", "z".repeat(5000));
    let args = [
        "runtime.session",
        "runtime.gem",
        "runtime.plan",
        "runtime.old",
        "relay.gem",
        "../../compositions/show.plan",
        "runtime.data",
    ];
    let plan = "input 1\nsave replace";
    fixture("runtime.plan", plan);
    both(linux, &args, 9, "old");
    fixture("runtime.plan", format!("{plan}\ntime monotonic"));
    both(linux, &args, 0, &format!("map..{}", "z".repeat(4995)));
    fixture("runtime.data", format!("!{}", "z".repeat(4999)));
    both(linux, &args, 7, "old");
    fs::write("runtime.data", format!("?{}", "z".repeat(4999))).unwrap();
    both(linux, &args, 26, "old");
    println!("PASS C oversized write discarded with session status 26");
    println!("PASS C rollback after a sealed write and failed exit");
    println!("PASS C heap, strings, scoped file publication and monotonic time");
}

fn assets(linux: bool) {
    sample("assets", "Assets.gem");
    let data = format!("{}arena -123\n!", "a".repeat(510));
    fixture("config.data", &data);
    let mut tree = b"\x01\x04\0\0game\x01\x09\0\0game/maps\0\x10\x0a\x02game/maps/config".to_vec();
    tree.extend(data.bytes());
    tree.extend(b"\0\x07\x01\0private!");
    fixture("assets.tree", tree);
    fixture("assets.plan", "assets view game\nout console");
    fixture("assets.session", "QSESSION 1\ndirectory 3\n1 2");
    scenario(
        linux,
        "assets.session,assets.gem,assets.plan,assets.tree",
        0,
        "maps 00FF 42%\n",
    );
    fixture(
        "score.plan",
        "assets view game\nout console\nsaves edit game/maps",
    );
    fixture("score.session", "QSESSION 1\ndirectory 3\n1 2\n1 4");
    scenario(
        linux,
        "score.session,assets.gem,score.plan,assets.tree,assets.plan",
        0,
        "score 42\n",
    );
    sample("edit", "Edit.gem");
    fixture(
        "edit.session",
        "QSESSION 1\ndirectory 3\n1 2\n1 2\n1 2\n1 2",
    );
    scenario(
        linux,
        "edit.session,edit.gem,score.plan,assets.tree",
        0,
        "moved\nremoved\ngone\ncreated\n",
    );
    println!("PASS C scoped rename, removal and mkdir across four launches");
    println!("PASS C scoped directory handles, seeking, formatted I/O");
}

fn media(linux: bool) {
    use std::{io::Write, process::Stdio, thread::sleep, time::Duration};
    sample("media", "Media.gem");
    let plan = include_str!("../tests/c/media.plan");
    fixture("media.plan", plan);
    let interactive = include_str!("../tests/c/interactive.plan");
    fixture("interactive.plan", interactive);
    fixture("stalled.plan", "screen video 640x480 interactive");
    scenario(linux, "stalled.plan,spin.gem", 22, "");
    for refused in [
        interactive.replace("640x480", "801x600"),
        interactive.replace("640x480", "320x0"),
        interactive.replace("640x480", "333x240"),
        interactive.replace("events capture", "events"),
        plan.replace("sound playback", ""),
        plan.replace("controls events", "controls video"),
    ] {
        fixture("incomplete.plan", refused);
        scenario(linux, "incomplete.plan,media.gem", 20, "");
    }

    scenario(linux, "pair.session,media.gem,media.plan", 20, "");
    for (live, adapter) in [(false, "VGA"), (true, "virtio-gpu-pci")] {
        for file in ["media.out", "screen.ppm", "media.wav"] {
            fixture(file, []);
        }
        let mut vm = super::vm_console(
            if live {
                "interactive.plan,media.gem"
            } else {
                "media.plan,media.gem"
            },
            "file:media.out",
            "10",
        )
        .args([
            "-device",
            adapter,
            "-audiodev",
            "wav,id=snd,path=media.wav,out.frequency=48000",
            "-device",
            "virtio-sound-pci,streams=1,audiodev=snd",
            "-monitor",
            "stdio",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
        for _ in 0..400 {
            if fs::read("media.out").unwrap().starts_with(b"ready") {
                break;
            }
            if vm.try_wait().unwrap().is_some() {
                break;
            }
            sleep(Duration::from_millis(10));
        }
        let monitor = vm.stdin.as_mut().unwrap();
        if live {
            writeln!(monitor, "sendkey c").unwrap();
            sleep(Duration::from_millis(250));
        }
        writeln!(monitor, "sendkey right\nmouse_move 12 7").unwrap();
        sleep(Duration::from_millis(350));
        writeln!(monitor, "screendump screen.ppm").unwrap();
        if live {
            sleep(Duration::from_millis(2400));
            writeln!(monitor, "sendkey c").unwrap();
            sleep(Duration::from_millis(250));
            writeln!(monitor, "sendkey esc").unwrap();
        }
        assert_eq!(vm.wait().unwrap().code(), Some(1));
        let report = fs::read_to_string("media.out").unwrap();
        assert!(report.contains("keys 1 mouse 1"), "{report}");
        let image = fs::read("screen.ppm").unwrap();
        let (width, height, color) = if live {
            assert!(report.contains("captured\nreleased"), "{report}");
            (640, 480, [97, 255, 172])
        } else {
            (320, 200, [255, 206, 104])
        };
        let header = format!("P6\n{width} {height}\n255\n");
        let pixels = image.strip_prefix(header.as_bytes()).unwrap();
        let center = 3 * ((height / 2 + 7) * width + width / 2 + 20);
        assert_eq!(&pixels[center..center + 3], &color);
        assert_eq!(&pixels[..3], &[24, 32, 73]);
        // isa-debug-exit can leave RIFF length fields unset. Inspect the payload.
        let wave = fs::read("media.wav").unwrap();
        assert!(
            wave.len() > 48000
                && wave[44..]
                    .windows(8)
                    .any(|p| p == [200, 251, 56, 4, 218, 251, 38, 4])
        );
        println!(
            "PASS media grants, {adapter}, PS/2 and stereo playback: {}",
            report.trim()
        );
    }
}
