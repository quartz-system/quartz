//! Drive the same directory guest on a native volume or a hosted snapshot.
mod profiles;
use super::{Input, storage, vm};
use crate::fixture;
pub(super) mod network;
pub(super) mod packages;
mod pipeline;
mod remote;
pub(super) mod shared;
pub(crate) use packages::{admin, build};
use std::{fs, io::Write, path::Path, process::Command};

fn request(action: u8, path: &str, root: &str, edit: bool) {
    assert!(path.len() <= if action == 6 { 511 } else { 255 });
    let role = if edit { "writer edit" } else { "root view" };
    assert!(!root.chars().any(char::is_whitespace));
    let input = if action == 2 { "input 2\n" } else { "" };
    fixture(
        "folder.plan",
        format!("{role} {root}\nrequest 1\n{input}display console"),
    );
    let mut data = vec![action];
    data.extend(path.as_bytes());
    fixture("folder.request", data);
}

fn native(image: &Path, input: &str, status: i32) -> Vec<u8> {
    let result = folder_output(image, false, input).unwrap();
    assert_eq!(result.status.code(), Some(status * 2 + 1), "{result:?}");
    result.stdout
}

fn folder_inputs(input: &str) -> [&str; 5] {
    [
        "folder.session",
        "folder.gem",
        "folder.plan",
        "folder.request",
        input,
    ]
}

fn folder_vm(input: &str) -> Command {
    vm(&folder_inputs(input).join(","))
}

fn folder_output(image: &Path, linux: bool, input: &str) -> std::io::Result<std::process::Output> {
    fs::write("folder.session", "QSESSION 1\ndirectory disk\n1 2 3 4")?;
    if !linux {
        return Ok(storage::disk_output(folder_vm(input), image, ""));
    }
    Command::new("timeout")
        .args(["8", "./runner", "--volume"])
        .arg(image)
        .args(folder_inputs(input))
        .output()
}

fn volume(image: &Path, input: &str, status: i32) -> Vec<u8> {
    let result = folder_output(image, true, input).unwrap();
    assert_eq!(result.status.code(), Some(status), "{result:?}");
    result.stdout
}

fn apps(image: &Path, linux: bool, scope: &str) -> Vec<u8> {
    assert!(!scope.chars().any(char::is_whitespace));
    fixture("list.plan", format!("root view {scope}\ndisplay console"));
    fixture("list.session", "QSESSION 1\ndirectory disk\n1 2");
    disk(image, linux, &["list.session", "list.gem", "list.plan"], 0)
}

fn launch(
    image: &Path,
    linux: bool,
    path: &str,
    plan: &str,
    docs: &[&str],
    status: i32,
) -> Vec<u8> {
    assert!(!path.chars().any(char::is_control));
    let mut session = format!("QSESSION 1\ndirectory disk\nlaunch {path}");
    let docs = if let [input] = docs
        && let Some(asset) = input.strip_prefix("--asset=")
    {
        session.push_str(&format!("\nasset {asset}"));
        &[][..]
    } else {
        docs
    };
    fixture("launch.session", session);
    let mut parts = vec!["launch.session", plan];
    parts.extend_from_slice(docs);
    disk(image, linux, &parts, status)
}

fn disk(image: &Path, linux: bool, parts: &[&str], status: i32) -> Vec<u8> {
    if !linux {
        return storage::disk_vm(vm(&parts.join(",")), image, status, "");
    }
    let out = Command::new("./runner")
        .arg("--volume")
        .arg(image)
        .args(parts)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(status), "{out:?}");
    out.stdout
}

pub fn run(base: &Path, args: &[String]) -> std::io::Result<()> {
    match args {
        [cmd, host] if cmd == "resolve" => {
            println!("{}", network::Session::default().resolve(host)?);
            return Ok(());
        }
        [cmd, url, destination] if cmd == "fetch" => {
            let bytes = network::Session::default().fetch(url, 16 << 20, None)?;
            return fs::File::create_new(base.join(destination))?.write_all(&bytes);
        }
        [op, dir] if matches!(op.as_str(), "example" | "source-example") => {
            packages::example(&base.join(dir), op == "source-example");
            return Ok(());
        }
        [op, dir, meta @ ..] if op == "manifest" => {
            let mut args = vec![base.join(dir).to_str().unwrap().to_owned()];
            args.extend_from_slice(meta);
            return packages::manifest(&args);
        }
        _ => {}
    }
    let (linux, args) = match args {
        [flag, rest @ ..] if flag == "--linux" => (true, rest),
        _ => (false, args),
    };
    if let [op, source, dest] = args
        && op == "upgrade"
    {
        storage::upgrade(&base.join(source), &base.join(dest));
        return Ok(());
    }
    let (scope, args) = match args {
        [flag, root, rest @ ..] if flag == "--scope" => (Some(root.as_str()), rest),
        _ => (None, args),
    };
    let [op, image, tail @ ..] = args else {
        panic!("fs init IMAGE")
    };
    let image = base.join(image);
    let mut stdout = std::io::stdout();
    if op == "run-verified" {
        return stdout.write_all(&packages::verified(&image, linux, base, tail)?);
    }
    if matches!(
        op.as_str(),
        "install"
            | "install-from"
            | "update"
            | "rollback"
            | "attach"
            | "detach"
            | "sync"
            | "status"
            | "verify"
            | "pin"
            | "unpin"
            | "export"
    ) {
        let root = scope.unwrap_or("Applications");
        return packages::change(&image, linux, root, op, tail, base)
            .map_err(|e| std::io::Error::new(e.kind(), format!("{op}: {e}")));
    }
    let scope = scope.unwrap_or("/");
    if op == "init-large" && tail.is_empty() && scope == "/" {
        storage::init_large(&image);
        return Ok(());
    }
    if op == "init" && tail.is_empty() && scope == "/" {
        storage::init_tree(&image);
        return Ok(());
    }
    if let ("session", [session, parts @ ..]) = (op.as_str(), tail) {
        assert_eq!(scope, "/", "the session contains its own grants");
        assert!(!parts.is_empty() && parts.len() < 32);
        let policy = Input::open(&base.join(session), 2048);
        assert!(
            fs::read(&policy.0)
                .unwrap()
                .starts_with(b"QSESSION 1\ndirectory disk\n")
        );
        let inputs: Vec<_> = parts
            .iter()
            .map(|file| Input::open(&base.join(file), 1024 * 1024))
            .collect();
        let mut names = vec![policy.0.as_str()];
        names.extend(inputs.iter().map(|i| i.0.as_str()));
        return stdout.write_all(&disk(&image, linux, &names, 0));
    }
    if let ("run", [path, plan, docs @ ..]) = (op.as_str(), tail) {
        assert_eq!(scope, "/", "supply the full gem path for run");
        let policy = Input::open(&base.join(plan), 1024);
        if let [arg] = docs
            && arg.starts_with("--asset=")
        {
            return stdout.write_all(&launch(&image, linux, path, &policy.0, &[arg], 0));
        }
        let inputs: Vec<_> = docs
            .iter()
            .map(|doc| Input::open(&base.join(doc), 1024 * 1024))
            .collect();
        let names: Vec<_> = inputs.iter().map(|i| i.0.as_str()).collect();
        return stdout.write_all(&launch(&image, linux, path, &policy.0, &names, 0));
    }
    if op == "apps" && tail.is_empty() {
        return stdout.write_all(&apps(&image, linux, scope));
    }
    let pair;
    let (action, path) = match (op.as_str(), tail) {
        ("contents", [path]) => (8, path.as_str()),
        ("ls", []) => (5, ""),
        ("ls", [path]) => (5, path.as_str()),
        ("mkdir", [path]) => (3, path.as_str()),
        ("rm", [path]) => (4, path.as_str()),
        ("rm-tree", [path]) => (7, path.as_str()),
        ("mv", [from, to]) => {
            pair = format!("{from}\0{to}");
            (6, pair.as_str())
        }
        ("read", [path, _]) => (1, path.as_str()),
        ("write", [path, _]) => (2, path.as_str()),
        _ => panic!(
            "fs init IMAGE | init-large IMAGE | ls IMAGE [DIR] | contents IMAGE PATH | mkdir/rm/rm-tree IMAGE PATH | mv IMAGE FROM TO | read/write IMAGE PATH FILE"
        ),
    };
    request(action, path, scope, matches!(action, 2..=4 | 6..=7));
    let limit = if fs::metadata(&image).unwrap().len() >= storage::LARGE_BYTES {
        64 * 1024 * 1024
    } else {
        storage::layout::PAYLOAD
    };
    let input = (action == 2).then(|| Input::open(&base.join(&tail[1]), limit));
    let launch = if linux { volume } else { native };
    let bytes = launch(&image, input.as_ref().map_or("folder.request", |i| &i.0), 0);
    if action == 1 {
        storage::create(&base.join(&tail[1]), &bytes);
    }
    if matches!(action, 5 | 8) {
        stdout.write_all(&bytes)?;
    }
    Ok(())
}

const SNAPSHOT: [&str; 6] = [
    "host.session",
    "folder.gem",
    "folder.plan",
    "folder.request",
    "content",
    "snapshot",
];
fn hosted() -> std::process::Output {
    Command::new("timeout")
        .args(["8", "./runner", "--publish", "snapshot"])
        .args(SNAPSHOT)
        .output()
        .unwrap()
}

// Exercise both the guest failure boundary and the final root write. Derive
// the publication sector from the successful edit instead of counting commits.
fn atomic_edit(image: &Path, action: u8, path: &str, linux: bool) {
    let before = fs::read(image).unwrap();
    request(action, path, "/", true);
    let plan = fs::read_to_string("folder.plan").unwrap();
    fixture("folder.plan", format!("{plan}\nfault 2"));
    native(image, "sample.txt", 21);
    if linux {
        volume(image, "sample.txt", 21);
    }
    storage::check_unpublished(&before, &fs::read(image).unwrap());

    fixture("folder.plan", plan);
    native(image, "sample.txt", 0);
    let after = fs::read(image).unwrap();
    let payload = storage::DATA_START * 512;
    if action != 2 {
        assert!(before[payload..] == after[payload..]);
    }
    let header = before
        .chunks(512)
        .zip(after.chunks(512))
        .position(|(a, b)| a != b)
        .unwrap();
    fixture(image, &before);
    storage::disk_vm(folder_vm("sample.txt"), image, 27, storage::fail_at(header));
    storage::check_visible(&before, &fs::read(image).unwrap());
    if linux {
        volume(image, "sample.txt", 0);
        assert!(fs::read(image).unwrap() == after);
    } else {
        native(image, "sample.txt", 0);
    }
}

pub fn verify(linux: bool) {
    let hosts = || [false, true].into_iter().filter(|h| !*h || linux);
    shared::verify();
    network::verify();
    let dir = format!("tree-{}.img", std::process::id());
    let image = Path::new(&dir);
    storage::init_tree(image);
    for path in ["game", "game/maps"] {
        request(3, path, "/", true);
        native(image, "folder.request", 0);
    }
    request(2, "game/maps/config", "/", true);
    native(image, "config.data", 0);
    fixture("assets.disk", "QSESSION 1\ndirectory disk\n1 2");
    for host in hosts() {
        assert_eq!(
            disk(
                image,
                host,
                &["assets.disk", "assets.gem", "assets.plan"],
                0
            ),
            b"maps 00FF 42%\n"
        );
    }
    println!("PASS C sector-crossing seeks on mounted chert");
    fs::remove_file(image).unwrap();
    storage::init_tree(image);
    fixture("snapshot", []);
    fixture("host.session", "QSESSION 1\ndirectory 5\n1 2 3 4");
    for path in [
        "Applications",
        "Applications/Example.gem",
        "Applications/other",
        "Applications/.stage.gem",
        "Other.gem",
    ] {
        request(3, path, "/", true);
        native(image, "folder.request", 0);
    }
    request(2, "Applications/Example.gem/main", "/", true);
    native(image, "document.gem", 0);
    assert_eq!(apps(image, false, "Applications"), b"Example.gem\n");
    if linux {
        assert_eq!(apps(image, true, "Applications"), b"Example.gem\n");
    }
    let app = "Applications/Example.gem";
    let policy = "../../compositions/document.plan";
    fixture("sample.txt", "scoped document");
    fixture("empty.plan", "display console");
    for host in hosts() {
        let output = launch(image, host, app, policy, &["sample.txt"], 0);
        assert_eq!(
            output,
            format!("{}scoped document\n", super::BANNER).as_bytes()
        );
        let output = launch(image, host, app, "empty.plan", &[], 0);
        assert_eq!(output, format!("{}no document\n", super::BANNER).as_bytes());
        assert!(launch(image, host, "../Example.gem", policy, &[], 20).is_empty());
    }
    println!("PASS launch from chert with and without a scoped document");
    for path in [
        "ExampleC.gem",
        "ExampleC.gem/assets",
        "ExampleC.gem/assets/lib",
    ] {
        request(3, path, "/", true);
        native(image, "sample.txt", 0);
    }
    let lib = "ExampleC.gem/assets/lib/module-1";
    for path in [
        "ExampleC.gem/main",
        "ExampleC.gem/assets/lib/start",
        "ExampleC.gem/assets/lib/module-0",
        lib,
    ] {
        request(2, path, "/", true);
        native(image, path, 0);
    }
    for (file, expected, status) in [
        (lib, "Hello from C\n", 0),
        ("greeting-v2.qmod", "Replacement library\n", 0),
        // A duplicate app module leaves greeting unresolved without nesting another gem.
        ("ExampleC.gem/assets/lib/module-0", "", 20),
    ] {
        if file != lib {
            request(2, lib, "/", true);
            native(image, file, 0);
        }
        for host in hosts() {
            assert_eq!(
                launch(image, host, "ExampleC.gem", "c.plan", &[], status),
                expected.as_bytes()
            );
        }
    }
    request(7, "ExampleC.gem", "/", true);
    native(image, "sample.txt", 0);
    println!("PASS private library replacement from chert without changing the C app");
    request(2, "tool", "/", true);
    native(image, "arena.gem", 0);
    request(2, "broken", "/", true);
    native(image, "sample.txt", 0);
    for host in hosts() {
        assert!(
            launch(
                image,
                host,
                "Applications/Example.gem/main",
                policy,
                &["sample.txt"],
                0
            )
            .ends_with(b"scoped document\n")
        );
        for (path, status) in [
            ("tool", 0),
            ("../tool", 20),
            ("missing", 20),
            ("broken", 20),
        ] {
            fixture(
                "chert.session",
                format!(
                    "QSESSION 1\ndirectory disk\nexec Applications/Example.gem\nexec {path}\n@1 1 2\n@2 3 @2 2\n"
                ),
            );
            let result = disk(
                image,
                host,
                &["chert.session", policy, "sample.txt", "arena.plan"],
                status,
            );
            if status == 0 {
                assert_eq!(
                    result,
                    format!("{}scoped document\ns", super::BANNER).as_bytes()
                )
            } else {
                assert!(result.is_empty())
            }
        }
    }
    for path in ["tool", "broken"] {
        request(4, path, "/", true);
        native(image, "sample.txt", 0);
    }
    println!("PASS chert raw executable, bundle, spawned child and invalid session preflight");
    request(3, "Applications/Example.gem/assets", "/", true);
    native(image, "sample.txt", 0);
    request(2, "Applications/Example.gem/assets/λ.txt", "/", true);
    native(image, "sample.txt", 0);
    let before = fs::read(image).unwrap();
    for (edit, action, path, status) in [
        (false, 6, "Example.gem\0new", 2),
        (true, 6, "Example.gem\0../new", 1),
        (true, 6, "Example.gem\0other", 7),
        (true, 6, "Example.gem\0Example.gem/loop", 7),
        (true, 6, "Example.gem\0missing/new", 6),
        (true, 6, "missing\0new", 6),
        (true, 7, "Example.gem/main", 7),
        (false, 7, "Example.gem", 2),
        (true, 7, "..", 1),
        (true, 6, &format!("Example.gem\0{}", "x".repeat(240)), 5),
    ] {
        request(action, path, "Applications", edit);
        native(image, "sample.txt", status);
        if linux {
            volume(image, "sample.txt", status);
        }
        assert!(fs::read(image).unwrap() == before);
    }
    println!("PASS move and recursive removal scope, collisions, cycles and descendant length");
    let portable = "Other.gem/Portable.gem";
    atomic_edit(image, 6, &format!("{app}\0{portable}"), linux);
    assert!(apps(image, false, "Applications").is_empty());
    assert!(launch(image, false, app, policy, &["sample.txt"], 20).is_empty());
    assert!(
        launch(image, false, portable, policy, &["sample.txt"], 0).ends_with(b"scoped document\n")
    );
    request(1, "assets/λ.txt", portable, false);
    assert_eq!(native(image, "sample.txt", 0), b"scoped document");
    println!("PASS atomic move, interrupted commit and cold portable launch");
    request(6, &format!("{portable}\0{app}"), "/", true);
    native(image, "sample.txt", 0);
    assert_eq!(apps(image, false, "Applications"), b"Example.gem\n");
    atomic_edit(image, 7, app, linux);
    assert!(apps(image, false, "Applications").is_empty());
    assert!(launch(image, false, app, policy, &["sample.txt"], 20).is_empty());
    println!("PASS atomic removal, interrupted commit and cold lookup");
    println!("PASS scoped gem discovery and removal");
    packages::verify(image, linux);
    fs::remove_file(image).unwrap();
    storage::init_tree(image);
    let large: Vec<_> = (0..100_003).map(|i| (i % 251) as u8).collect();
    let full = vec![1; storage::layout::PAYLOAD];
    for (root, edit, action, path, data, status, expected) in [
        ("/", true, 3, "Projects", &b""[..], 0, &b""[..]),
        ("/", true, 3, "Projects-old", b"", 0, b""),
        ("/", true, 2, "Projects-old/private", b"secret", 0, b""),
        ("Projects", true, 3, "notes", b"", 0, b""),
        ("Projects", true, 2, "notes/α β", &large, 0, b""),
        ("/", false, 5, "", b"", 0, b"Projects/\nProjects-old/\n"),
        ("Projects", false, 5, "", b"", 0, b"notes/\n"),
        ("Projects", false, 5, "notes", b"", 0, "α β\n".as_bytes()),
        ("Projects", false, 1, "notes/α β", b"", 0, &large),
        ("Projects", false, 1, "Projects-old/private", b"", 6, b""),
        ("Projects", false, 2, "notes/α β", b"bad", 2, b""),
        ("Projects", true, 4, "notes", b"", 7, b""),
        ("Projects", true, 2, "notes", b"", 7, b""),
        ("Projects", true, 3, "notes", b"", 7, b""),
        ("Projects", true, 2, "missing/file", b"", 6, b""),
        (
            "Projects",
            true,
            2,
            "../Projects-old/private",
            b"bad",
            1,
            b"",
        ),
        ("Projects", true, 4, "/Projects-old/private", b"", 1, b""),
        ("Projects", false, 1, "notes//test", b"", 1, b""),
        ("Projects", false, 1, "notes/./test", b"", 1, b""),
        ("Projects", true, 2, "notes/α β", &full, 5, b""),
        ("Projects", false, 1, "notes/α β", b"", 0, &large),
        ("Projects", true, 2, "notes/α β", b"new", 0, b""),
        ("Projects", false, 1, "notes/α β", b"", 0, b"new"),
        ("Projects", true, 6, "notes/α β\0notes/renamed", b"", 0, b""),
        ("Projects", false, 1, "notes/renamed", b"", 0, b"new"),
        ("Projects", true, 6, "notes\0notes-new", b"", 0, b""),
        ("Projects", true, 3, "notes", b"", 0, b""),
        ("Projects", true, 7, "notes-new", b"", 0, b""),
        ("Projects", true, 4, "notes", b"", 0, b""),
        ("Projects", false, 5, "", b"", 0, b""),
        ("Projects-old", false, 1, "private", b"", 0, b"secret"),
        ("missing", false, 5, "", b"", 20, b""),
    ] {
        request(action, path, root, edit);
        fixture("content", data);
        let before = fs::read(image).unwrap();
        let got = native(image, "content", status);
        assert!(got == expected, "native {path} length {}", got.len());
        if status == 5 && edit {
            storage::check_unpublished(&before, &fs::read(image).unwrap());
        } else if status != 0 || !edit {
            assert!(fs::read(image).unwrap() == before);
        }
        if linux {
            let result = hosted();
            assert_eq!(result.status.code(), Some(status), "{path} {result:?}");
            assert!(result.stdout == expected, "host {path}");
        }
        println!("PASS directory {root} operation {action} {path:?} status {status}");
    }
    // Fault after staging an edit. Neither host should publish the new tree.
    request(3, "aborted", "Projects", true);
    let mut plan = fs::read_to_string("folder.plan").unwrap();
    plan.push_str("\nfault 2\n");
    fixture("folder.plan", plan);
    let before = fs::read(image).unwrap();
    native(image, "content", 21);
    assert!(fs::read(image).unwrap() == before);
    if linux {
        let snapshot = fs::read("snapshot").unwrap();
        assert_eq!(hosted().status.code(), Some(21));
        assert_eq!(fs::read("snapshot").unwrap(), snapshot);
    }
    println!("PASS directory fault after staging mkdir");
    request(5, "", "Projects", false);
    assert!(native(image, "content", 0).is_empty());
    if linux {
        request(1, "private", "Projects-old", false);
        assert_eq!(volume(image, "content", 0), b"secret");
        request(2, "big", "Projects", true);
        fixture("content", &large);
        volume(image, "content", 0);
        request(1, "big", "Projects", false);
        assert!(native(image, "content", 0) == large);
        println!("PASS same chert image from QEMU to Linux and back");
    }
    fs::remove_file(image).unwrap();
    storage::init_tree(image);
    let mut data = vec![0x61; storage::layout::PAYLOAD];
    request(2, "full", "/", true);
    fixture("content", &data);
    native(image, "content", 0);
    request(1, "full", "/", false);
    assert!(native(image, "content", 0) == data);
    println!("PASS native full indexed volume document");
    request(2, "full", "/", true);
    fixture("content", b"this draft must not be published");
    let mut plan = fs::read_to_string("folder.plan").unwrap();
    plan.push_str("\nfault 2\n");
    fixture("folder.plan", plan);
    let published = fs::read(image).unwrap();
    native(image, "content", 21);
    let failed = fs::read(image).unwrap();
    assert!(published != failed);
    storage::check_unpublished(&published, &failed);
    request(1, "full", "/", false);
    assert!(native(image, "content", 0) == data);
    println!("PASS crash after streaming seal retained full document");
    let first = fs::read(image).unwrap();
    data[70_000] ^= 1;
    request(2, "full", "/", true);
    fixture("content", &data);
    native(image, "content", 0);
    let second = fs::read(image).unwrap();
    let changed: Vec<_> = first
        .chunks(512)
        .zip(second.chunks(512))
        .enumerate()
        .skip(storage::DATA_START)
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert_eq!(changed.len(), 1);
    println!("PASS native single byte edit changed one payload sector");
    request(1, "full", "/", false);
    assert!(native(image, "content", 0) == data);
    let mut corrupt = second;
    corrupt[changed[0] * 512] ^= 1;
    fixture(image, corrupt);
    data[70_000] ^= 1;
    assert!(native(image, "content", 0) == data);
    println!("PASS native fallback after corrupt allocated block");
    fixture(image, &first);
    request(2, "full", "/", true);
    fixture("content", vec![0x88; data.len()]);
    let free = storage::DATA_START + storage::layout::LIVE;
    storage::disk_vm(folder_vm("content"), image, 27, storage::fail_at(free + 7));
    let interrupted = fs::read(image).unwrap();
    assert!(interrupted[..free * 512] == first[..free * 512]);
    assert!(interrupted[free * 512..] != first[free * 512..]);
    request(1, "full", "/", false);
    assert!(native(image, "content", 0) == data);
    println!("PASS cold boot after interrupted allocation in the block pool");
    storage::check_allocator(&first);
    fs::remove_file(image).unwrap();

    request(5, "", "/", false);
    for bad in [
        &b"\x01"[..],
        b"\x01\x01\0\0a\x01\x01\0\0a",
        b"\0\x03\0\0a/b",
        b"\0\x02\0\0..",
        b"\0\x01\x05\0x",
    ] {
        fixture("snapshot", bad);
        super::checks::both(linux, &SNAPSHOT, 20, "");
        println!("PASS rejected malformed directory snapshot");
    }
    fixture("snapshot", []);
    fixture("host.session", "QSESSION 1\ndirectory 5\n1 2 3 5");
    super::checks::both(linux, &SNAPSHOT, 20, "");
    println!("PASS denied raw directory snapshot");
}

pub(super) fn packed_demo() {
    let dir = format!("archive-{}", std::process::id());
    let source = format!("{dir}/source");
    fs::create_dir(&dir).unwrap();
    fs::create_dir(&source).unwrap();
    fs::create_dir(format!("{source}/assets")).unwrap();
    fs::copy("document.gem", format!("{source}/main")).unwrap();
    fixture(format!("{source}/assets/message"), "from archive");
    // Loading main must skip unrelated asset data.
    fixture(format!("{source}/assets/large"), vec![7; 1536 * 1024]);
    let app = format!("{dir}/Example.gem");
    super::run(Command::new("./runner").args(["gem", "pack", &source, &app]));
    // An invalid asset selector must never become a host document path.
    fixture(format!("{dir}/--asset="), "host document");
    let args = [
        "run",
        "../../../compositions/document.plan",
        "Example.gem",
        "--asset=",
    ];
    let rejected = crate::bundles::gem_at(Path::new(&dir), &args);
    assert!(!rejected.status.success());
    assert!(String::from_utf8_lossy(&rejected.stderr).contains("invalid asset path"));
    let disk = Path::new(&dir).join("disk.img");
    storage::init_tree(&disk);
    request(2, "Example.gem", "/", true);
    native(&disk, &app, 0);
    request(8, "Example.gem", "/", false);
    assert_eq!(
        native(&disk, "folder.request", 0),
        b"assets/\nassets/large\nassets/message\nmain\n"
    );
    let check_asset = |host, path: &str| {
        let out = launch(
            &disk,
            host,
            path,
            crate::bundles::DOCUMENT,
            &["--asset=message"],
            0,
        );
        assert_eq!(out, format!("{}from archive\n", super::BANNER).as_bytes());
    };
    fixture(
        "packed.session",
        "QSESSION 1\ndirectory disk\nexec Example.gem\nexec Example.gem\n@1 1 2\n@2 1 2",
    );
    let parts = ["packed.session", crate::bundles::DOCUMENT, "document.txt"];
    let expected = format!("{}hello quartz\n", super::BANNER).repeat(2);
    for host in [false, true] {
        assert_eq!(self::disk(&disk, host, &parts, 0), expected.as_bytes());
        assert_eq!(apps(&disk, host, "/"), b"Example.gem\n");
        check_asset(host, "Example.gem");
    }
    // Skip a sparse GiB before the actual application on a raw VirtIO disk.
    use std::io::{Seek, SeekFrom};
    let bytes = fs::read(&app).unwrap();
    let mut raw = fs::File::create(&disk).unwrap();
    let gap = 1u32 << 30;
    raw.write_all(&bytes[..8]).unwrap();
    raw.write_all(&(bytes.len() as u64 - 16 + 7 + gap as u64).to_le_bytes())
        .unwrap();
    raw.write_all(&[2, 1]).unwrap();
    raw.write_all(&gap.to_le_bytes()).unwrap();
    raw.write_all(b"A").unwrap();
    raw.seek(SeekFrom::Current(gap as i64)).unwrap();
    raw.write_all(&bytes[16..]).unwrap();
    let len = raw.stream_position().unwrap();
    raw.set_len(len.next_multiple_of(512)).unwrap();
    drop(raw);
    check_asset(false, "/");
    println!("PASS native launch past a 1 GiB asset on a read-only chert volume");
    profiles::verify(&dir);
    fs::remove_dir_all(dir).unwrap();
    println!("PASS single-file gem discovery and embedded asset from chert on both hosts");
}

pub(super) fn verify_repositories() {
    fixture("sample.txt", "scoped document");
    packages::verify_packed();
    remote::verify();
    packages::verify_source(true);
    pipeline::verify();
}
