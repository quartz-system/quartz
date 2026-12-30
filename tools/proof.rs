// Build the x86-64 preview and exercise the same gem bytes on each host.
mod budget;
use std::fs;
use std::path::Path;
use std::process::Command;

fn run(cmd: &mut Command) {
    assert!(cmd.status().unwrap().success(), "{cmd:?}");
}

fn compiler(native: bool) -> Command {
    let mut cmd = Command::new("rustc");
    cmd.args(["--edition=2024", "-Cpanic=abort", "-Copt-level=s"]);
    if native {
        cmd.args(["--target=x86_64-unknown-none"]);
    }
    cmd
}

fn library(native: bool, name: &str, path: &str, extra: &[&str]) {
    let dir = if native { "native" } else { "host" };
    run(compiler(native)
        .args([
            "--crate-type=rlib",
            "--crate-name",
            name,
            path,
            "--out-dir",
            dir,
        ])
        .args(extra));
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    budget::check(root);
    std::env::set_current_dir(root).unwrap();
    fs::create_dir_all("target/proof/native").unwrap();
    fs::create_dir_all("target/proof/host").unwrap();
    std::env::set_current_dir("target/proof").unwrap();

    let linux = Path::new("../../../quartz-framework/main.rs").exists();
    for native in [true, false] {
        if !native && !linux {
            continue;
        }
        let dir = if native { "native" } else { "host" };
        let abi = format!("libquartz={dir}/liblibquartz.rlib");
        library(native, "libquartz", "../../contracts/libquartz/lib.rs", &[]);
        library(
            native,
            "composition",
            "../../userspace/composition/lib.rs",
            &["--extern", &abi],
        );
        let mut cmd = compiler(native);
        cmd.args([
            "-L",
            dir,
            "--extern",
            &abi,
            "--extern",
            &format!("composition={dir}/libcomposition.rlib"),
        ]);
        if native {
            library(true, "depth", "../../../depth/x86_64.rs", &[]);
            run(cmd.args([
                "../../native/lattice/main.rs",
                "--extern",
                "depth=native/libdepth.rlib",
                "-Crelocation-model=static",
                "-Clink-arg=-T../../native/prism/kernel.ld",
                "-o",
                "kernel.elf",
            ]));
            run(Command::new("objcopy").args(["-O", "elf32-i386", "kernel.elf", "kernel.boot"]));
        } else {
            run(cmd.args(["../../../quartz-framework/main.rs", "-o", "runner"]));
        }
    }
    let mode = std::env::args().nth(1);
    for name in ["document", "join"] {
        build_gem(name);
    }
    if mode.as_deref() == Some("demo") {
        return demo(linux);
    }
    if mode.is_some() {
        panic!("usage: cargo run --offline [-- demo]");
    }
    build_gem("fault");
    build_gem("spin");
    verify(linux)
}

fn demo(linux: bool) {
    fs::write("first.txt", "Hello from ").unwrap();
    fs::write("second.txt", "two quartz gems.").unwrap();
    fs::write("sibling.txt", "private").unwrap();
    let parts = [
        "../../compositions/demo.session",
        "join.gem",
        "../../compositions/join.plan",
        "first.txt",
        "second.txt",
        "document.gem",
        "../../compositions/document.plan",
    ];
    let mut host = Command::new("timeout");
    host.args(["8", "./runner"]).args(parts);
    for (name, mut command, code) in [
        ("native quartz", vm(&parts.join(",")), 1),
        ("Linux", host, 0),
    ] {
        if !linux && code == 0 {
            println!("Linux host unavailable");
            break;
        }
        let result = command.output().unwrap();
        assert_eq!(result.status.code(), Some(code), "{result:?}");
        let text = String::from_utf8(result.stdout).unwrap();
        println!("\n{name}\n{text}");
        assert_eq!(text, format!("{BANNER}Hello from two quartz gems.\n"));
    }
}

const BANNER: &str = "write and sibling denied\ndirect open denied\n";

fn verify(linux: bool) {
    fs::write("document.txt", "hello quartz").unwrap();
    fs::write("other.txt", "second document\nαβγ").unwrap();
    fs::write("sibling.txt", "private").unwrap();
    let normal = fs::read_to_string("../../compositions/document.plan").unwrap();
    let join = fs::read_to_string("../../compositions/join.plan").unwrap();
    let before = fs::read("document.gem").unwrap();
    for (plan, result) in [
        (normal.as_str(), "hello quartz"),
        ("input 2\ndisplay console", "second document\nαβγ"),
        ("display console", "no document"),
        ("display console\ninput 1 once", "h\nprovider gone"),
    ] {
        let transcript = format!("{BANNER}{result}\n");
        test(linux, "document", plan, Some(&transcript));
    }
    assert_eq!(fs::read("document.gem").unwrap(), before);
    test(
        linux,
        "join",
        &join,
        Some("hello quartzsecond document\nαβγ"),
    );
    test(
        linux,
        "join",
        "right 1\nout console\nleft 2",
        Some("second document\nαβγhello quartz"),
    );
    test(
        linux,
        "join",
        "out console\nright 1\nleft 1",
        Some("hello quartzhello quartz"),
    );
    for plan in [
        "out console\nleft 1",
        "left 1\nright 2",
        "out console\nleft 1\nleft 2\nright 2",
        "out console\nleft 1\nright 3",
        "out console\nleft 1\nright console",
        "out console\nleft 1\nright 2\nextra 1",
        "out console\nleft sibling.txt\nright 2",
    ] {
        test(linux, "join", plan, None);
    }
    let long = "abcdefghij".repeat(8193);
    fs::write("long.txt", &long).unwrap();
    fs::write("long.plan", &normal).unwrap();
    let body = format!("{BANNER}{long}\n");
    both(linux, &["long.plan", "document.gem", "long.txt"], 0, &body);
    println!("PASS {} bytes in one grant", long.len());
    for (label, old, new) in [
        ("interface revision", "document 1", "document 9"),
        ("grant escalation", "1 read", "1 edit"),
        ("bad header", "QGEM", "FAIL"),
    ] {
        let mut bad = before.clone();
        let pos = bad
            .windows(old.len())
            .position(|bytes| bytes == old.as_bytes())
            .unwrap();
        bad[pos..pos + old.len()].copy_from_slice(new.as_bytes());
        fs::write("broken.gem", bad).unwrap();
        test(linux, "broken", &normal, None);
        println!("Rejected {label}");
    }
    let mut invalid = before.clone();
    let count = u32::from_le_bytes(invalid[16..20].try_into().unwrap());
    invalid[16..20].copy_from_slice(&(count + 24).to_le_bytes());
    invalid.extend(u64::MAX.to_le_bytes());
    invalid.extend(8u64.to_le_bytes());
    invalid.extend(0u64.to_le_bytes());
    fs::write("broken.gem", invalid).unwrap();
    test(linux, "broken", &normal, None);
    let mut broken = before;
    broken.pop();
    fs::write("broken.gem", broken).unwrap();
    test(linux, "broken", &normal, None);
    fs::write("pair.plan", &join).unwrap();
    fs::write("private.plan", "display console").unwrap();
    fs::write("granted.plan", &normal).unwrap();
    fs::write("empty.plan", "\n").unwrap();

    let output =
        format!("{BANNER}hello quartz\n{BANNER}no document\n{BANNER}second document\nαβγ\n");
    batch(linux, "1 2 3\n1 4\n1 2 5", 0, &output);
    batch(linux, "1 2 3\n6 7\n1 4\n1 2 5", 21, &output);
    batch(linux, "8 7\n1 4", 22, &format!("{BANNER}no document\n"));
    batch(
        linux,
        "9 10 3 5 |\n1 2 previous",
        0,
        &format!("{BANNER}hello quartzsecond document\nαβγ\n"),
    );
    batch(
        linux,
        "6 7 |\n1 2 previous\n1 4",
        21,
        &format!("{BANNER}no document\n"),
    );
    batch(
        linux,
        "1 2 11 |\n1 2 previous\n1 4",
        23,
        &format!("{BANNER}no document\n"),
    );
    batch(
        linux,
        "9 10 3 3 |\n9 10 previous 3 |\n1 2 previous",
        0,
        &format!("{BANNER}hello quartzhello quartzhello quartz\n"),
    );
    batch(linux, "1 2 previous", 20, "");
    batch(linux, "1 2 3\n1 2 99", 20, "");
    assert_eq!(fs::read("sibling.txt").unwrap(), b"private");
    println!(
        "Tested {}",
        if linux {
            "QEMU + Linux"
        } else {
            "QEMU only (Linux host missing)"
        }
    );
}

fn build_gem(name: &str) {
    run(compiler(true).args([
        &format!("../../tests/gems/{name}.rs"),
        "--extern",
        "libquartz=native/liblibquartz.rlib",
        "-Clto=fat",
        "-Crelocation-model=pic",
        "-Clink-arg=-T../../tests/gems/gem.ld",
        "-o",
        "app.elf",
    ]));
    run(Command::new("objcopy").args(["-O", "binary", "-j", ".image", "app.elf", "app.bin"]));
    run(Command::new("objcopy").args(["-O", "binary", "-j", ".rela.dyn", "app.elf", "app.rela"]));
    let relocations = fs::read("app.rela").unwrap();
    let imports = fs::read(format!("../../tests/gems/{name}.imports")).unwrap();
    let code = fs::read("app.bin").unwrap();
    let mut gem = b"QGEM\x02x64".to_vec();
    gem.extend((imports.len() as u32).to_le_bytes());
    gem.extend((code.len() as u32).to_le_bytes());
    gem.extend((relocations.len() as u32).to_le_bytes());
    gem.extend(imports);
    gem.extend(code);
    gem.extend(relocations);
    println!("{name}.gem ({} bytes)", gem.len());
    fs::write(format!("{name}.gem"), gem).unwrap();
}

fn test(linux: bool, name: &str, plan: &str, expected: Option<&str>) {
    fs::write("test.plan", plan).unwrap();
    let gem = format!("{name}.gem");
    let code = if expected.is_some() { 0 } else { 20 };
    both(
        linux,
        &["test.plan", &gem, "document.txt", "other.txt"],
        code,
        expected.unwrap_or(""),
    );
    println!(
        "PASS {name} {} {plan:?}",
        if code == 0 { "bound" } else { "refused" }
    );
}

fn batch(linux: bool, rows: &str, status: i32, output: &str) {
    fs::write("batch", format!("QSESSION 1\n{rows}\n")).unwrap();
    let args = [
        "batch",
        "document.gem",
        "granted.plan",
        "document.txt",
        "private.plan",
        "other.txt",
        "fault.gem",
        "empty.plan",
        "spin.gem",
        "join.gem",
        "pair.plan",
        "long.txt",
    ];
    both(linux, &args, status, output);
    let reason = match status {
        0 => "completed",
        20 => "rejected before launch",
        21 => "recovered from a fault",
        22 => "stopped a runaway guest",
        23 => "discarded oversized output",
        _ => unreachable!(),
    };
    println!("PASS session {reason} {rows:?}");
}

fn both(linux: bool, args: &[&str], code: i32, expected: &str) {
    check(vm(&args.join(",")), 2 * code + 1, expected);
    if linux {
        let mut host = Command::new("timeout");
        host.args(["8", "./runner"]).args(args);
        check(host, code, expected);
    }
}

fn vm(modules: &str) -> Command {
    let mut vm = Command::new("timeout");
    vm.args([
        "8",
        "qemu-system-x86_64",
        "-machine",
        "q35",
        "-cpu",
        "max",
        "-display",
        "none",
        "-no-reboot",
        "-nodefaults",
        "-debugcon",
        "stdio",
        "-device",
        "isa-debug-exit,iobase=0xf4,iosize=1",
        "-kernel",
        "kernel.boot",
        "-initrd",
        modules,
    ]);
    vm
}

fn check(mut cmd: Command, code: i32, expected: &str) {
    let result = cmd.output().unwrap();
    let output = &result.stdout;
    assert!(
        result.status.code() == Some(code) && output == expected.as_bytes(),
        "{cmd:?} {} stdout length {} expected {} stderr={}",
        result.status,
        output.len(),
        expected.len(),
        String::from_utf8_lossy(&result.stderr)
    );
}
