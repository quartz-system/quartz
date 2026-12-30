// Build the x86-64 preview and exercise the same gem bytes on each host.
mod budget;
mod bundles;
mod checks;
mod dynamic;
mod folders;
mod recipe;
mod storage;
mod tls;
use std::fs;
use std::path::Path;
use std::process::Command;

#[track_caller]
fn fixture(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) {
    let path = path.as_ref();
    fs::write(path, bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

fn run(cmd: &mut Command) {
    assert!(cmd.status().unwrap().success(), "{cmd:?}");
}

use folders::build::compiler;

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
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [cmd, rest @ ..] = args.as_slice()
        && cmd == "recipe"
    {
        if let Err(error) = recipe::run(rest) {
            eprintln!("recipe: {error}");
            std::process::exit(1);
        }
        return;
    }
    if let [cmd, op, rest @ ..] = args.as_slice()
        && cmd == "fs"
        && matches!(
            op.as_str(),
            "rebuild" | "publish" | "promote" | "audit" | "rotate"
        )
    {
        let result = if op == "rebuild" {
            folders::build::rebuild(rest)
        } else {
            folders::admin::run(op, rest)
        };
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if args == ["budget"] {
        return budget::report(root);
    }
    let caller = std::env::current_dir().unwrap();
    let file = match args.as_slice() {
        [name, path] if name == "count" => Some(std::fs::canonicalize(path).expect("open input")),
        [name, ..] if name == "storage" || name == "fs" || name == "c" => None,
        [name]
            if name == "demo" || name == "network" || name == "archive" || name == "repository" =>
        {
            None
        }
        [] => None,
        _ => panic!(
            "usage: cargo run --offline [-- budget | recipe | archive | repository | demo | network | count FILE | storage | fs]"
        ),
    };
    budget::report(root);
    std::env::set_current_dir(root).unwrap();
    fs::create_dir_all("target/proof/native").unwrap();
    fs::create_dir_all("target/proof/host").unwrap();
    std::env::set_current_dir("target/proof").unwrap();
    let workspace = fs::File::open(".").unwrap();
    workspace
        .try_lock()
        .expect("another preview build is running");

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
    library(
        true,
        "agate",
        "../../userspace/agate/lib.rs",
        &["--extern", "libquartz=native/liblibquartz.rlib"],
    );
    if let [cmd, dir, source @ ..] = args.as_slice()
        && cmd == "c"
    {
        let dir = caller.join(dir);
        assert!(dir.extension().is_some_and(|ext| ext == "gem") && !source.is_empty());
        fs::create_dir(&dir).expect("choose a new gem directory");
        let sources: Vec<_> = source.iter().map(|p| caller.join(p)).collect();
        dynamic::build(&dir, &sources);
        return;
    }
    build_gem("cat");
    build_gem("wc");
    if let Some(path) = file {
        return count(linux, &path);
    }
    for name in ["document", "join", "relay", "save"] {
        build_gem(name);
    }
    if args.is_empty() || args.first().is_some_and(|a| a == "demo") {
        build_gem("memory");
        build_gem("pages");
        build_gem("parent");
        build_gem("tree");
        build_gem("arena");
        build_gem("growing");
        build_gem("spin");
        checks::memory(linux);
        dynamic::verify(linux);
    }
    build_gem("folder");
    build_gem("list");
    build_gem("select");
    if args == ["archive"] {
        assert!(linux, "archive proof needs quartz-framework");
        fixture("document.txt", "hello quartz");
        folders::packed_demo();
        return bundles::verify();
    }
    build_gem("tide");
    if args == ["repository"] {
        assert!(linux, "repository proof needs quartz-framework");
        return folders::verify_repositories();
    }
    if args.is_empty() || args.iter().any(|a| a == "--alongside" || a == "network") {
        build_gem("tide-mixed");
    }
    if args.first().is_some_and(|name| name == "fs") {
        assert!(
            linux || !args.get(1).is_some_and(|flag| flag == "--linux"),
            "quartz-framework checkout required"
        );
        if let Err(error) = folders::run(&caller, &args[1..]) {
            eprintln!("{error}");
            std::process::exit(1)
        }
        return;
    }
    if args.first().is_some_and(|name| name == "storage") {
        return storage::run(&caller, &args[1..]);
    }
    if args.first().is_some_and(|name| name == "demo") {
        demo(linux);
        if linux {
            folders::packed_demo();
        }
        return;
    }
    build_gem("tide-stream");
    build_gem("net-client");
    build_gem("channels");
    if !args.is_empty() {
        if let Ok(size) = std::env::var("QUARTZ_BENCH_MIB") {
            return folders::network::benchmark(size.parse().unwrap());
        }
        folders::shared::verify();
        return folders::network::verify();
    }
    build_gem("fault");
    build_gem("clock");
    build_gem("isolation");
    checks::verify(linux);
    if linux {
        bundles::verify();
    }
    storage::run(&caller, &[]);
    folders::verify(linux)
}

// Multiboot treats commas and spaces as delimiters. Avoid copying a
// potentially private document into the build directory.
struct Input(String);

impl Input {
    fn open(path: &Path, limit: usize) -> Self {
        let meta = path.metadata().unwrap();
        assert!(
            meta.is_file() && meta.len() <= limit as u64,
            "expected a regular file of at most {limit} bytes"
        );
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let link = format!(
            "input-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        std::os::unix::fs::symlink(path, &link).unwrap();
        Self(link)
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn count(linux: bool, path: &Path) {
    let link = Input::open(path, 1024 * 1024);
    let parts = count_parts(&link.0);
    let native = vm(&parts.join(",")).output();
    let hosted = linux.then(|| {
        Command::new("timeout")
            .args(["8", "./runner"])
            .args(parts)
            .output()
    });

    let native = native.unwrap();
    let hosted = hosted.transpose().unwrap();
    assert_eq!(native.status.code(), Some(1), "{native:?}");
    assert!(native.stderr.is_empty(), "{native:?}");
    if let Some(host) = hosted {
        assert!(host.status.success(), "{host:?}");
        assert_eq!(host.stdout, native.stdout);
    }
    println!(
        "lines words bytes ({})",
        if linux { "QEMU + Linux" } else { "QEMU" }
    );
    print!("{}", String::from_utf8(native.stdout).unwrap());
}

fn count_parts(file: &str) -> [&str; 6] {
    [
        "../../compositions/count.session",
        "cat.gem",
        "../../compositions/producer.plan",
        file,
        "wc.gem",
        "../../compositions/consumer.plan",
    ]
}

fn demo(linux: bool) {
    fixture("first.txt", "Hello from ");
    fixture("second.txt", "two quartz gems.");
    fixture("sibling.txt", "private");
    let parts = [
        "../../compositions/demo.session",
        "join.gem",
        "../../compositions/join.plan",
        "first.txt",
        "second.txt",
        "document.gem",
        "../../compositions/document.plan",
    ];
    show(
        linux,
        &parts,
        &format!("{BANNER}Hello from two quartz gems.\n"),
    );
    let live = [
        "../../compositions/live.session",
        "relay.gem",
        "../../compositions/producer.plan",
        "live.txt",
        "../../compositions/consumer.plan",
    ];
    let message = "Two live guests sharing a bounded stream.\n";
    fixture("live.txt", message);
    show(linux, &live, message);
    fixture("old.txt", "Before save\n");
    fixture("new.txt", "After save\n");
    show(
        linux,
        &[
            "../../compositions/save.session",
            "save.gem",
            "../../compositions/save.plan",
            "old.txt",
            "relay.gem",
            "../../compositions/show.plan",
            "new.txt",
        ],
        "Before save\nAfter save\n",
    );
}

fn show(linux: bool, parts: &[&str], expected: &str) {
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
        assert_eq!(text, expected);
    }
}

const BANNER: &str = "write and sibling denied\ndirect open denied\n";

fn build_gem(name: &str) {
    let mut rust = compiler(true);
    let source = if matches!(name, "tide-stream" | "tide-mixed") {
        "tide"
    } else if matches!(name, "cat" | "wc") {
        rust.args([
            "--cfg",
            name,
            "--extern",
            "agate=native/libagate.rlib",
            "-L",
            "native",
        ]);
        "command"
    } else {
        name
    };
    let dir = if source == "tide" {
        tls::configure(&mut rust);
        "../../userspace/tide"
    } else if matches!(name, "list" | "select") {
        "../../userspace/gem"
    } else {
        "../../tests/gems"
    };
    rust.args([
        &format!("{dir}/{source}.rs"),
        "--extern",
        "libquartz=native/liblibquartz.rlib",
    ]);
    let imports = fs::read(format!("{dir}/{name}.imports")).unwrap();
    let gem = folders::build::image(
        Path::new("."),
        &mut rust,
        "../../tests/gems/gem.ld",
        &imports,
        false,
    )
    .unwrap();
    println!("{name}.gem ({} bytes)", gem.len());
    fixture(format!("{name}.gem"), gem);
}

fn vm(modules: &str) -> Command {
    vm_console(modules, "stdio", "8")
}
fn vm_console(modules: &str, console: &str, seconds: &str) -> Command {
    let mut vm = Command::new("timeout");
    vm.args([seconds, "qemu-system-x86_64"]);
    configure_vm(vm, modules, console)
}
fn configure_vm(mut vm: Command, modules: &str, console: &str) -> Command {
    vm.args([
        "-machine",
        "q35",
        "-cpu",
        "max",
        "-display",
        "none",
        "-no-reboot",
        "-nodefaults",
        "-debugcon",
        console,
        "-device",
        "isa-debug-exit,iobase=0xf4,iosize=1",
        "-kernel",
        "kernel.boot",
        "-initrd",
        modules,
    ]);
    vm
}
