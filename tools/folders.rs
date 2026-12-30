//! Drive the same directory guest on a native volume or a hosted snapshot.
use super::{Input, storage, vm};
pub(super) mod network;
pub(super) mod shared;
pub(super) mod packages;
mod pipeline;
mod remote;
pub(crate) use packages::{admin, build};
use std::{fs, io::Write, path::Path, process::Command};

fn request(action: u8, path: &str, root: &str, edit: bool) {
    assert!(path.len() <= if action == 6 { 511 } else { 255 });
    let role = if edit { "writer edit" } else { "root view" };
    assert!(!root.chars().any(char::is_whitespace));
    let input = if action == 2 { "input 2\n" } else { "" };
    fs::write(
        "folder.plan",
        format!("{role} {root}\nrequest 1\n{input}display console"),
    )
    .unwrap();
    let mut data = vec![action];
    data.extend(path.as_bytes());
    fs::write("folder.request", data).unwrap();
}

fn native(image: &Path, input: &str, status: i32) -> Vec<u8> {
    let result = folder_output(image, false, input).unwrap();
    assert_eq!(result.status.code(), Some(status * 2 + 1), "{result:?}");
    result.stdout
}

fn folder_vm(input: &str) -> Command {
    vm(&format!(
        "folder.session,folder.gem,folder.plan,folder.request,{input}"
    ))
}

fn folder_output(image: &Path, linux: bool, input: &str) -> std::io::Result<std::process::Output> {
    fs::write("folder.session", "QSESSION 1\ndirectory disk\n1 2 3 4")?;
    if !linux {
        return Ok(storage::disk_output(folder_vm(input), image, ""));
    }
    Command::new("timeout")
        .args(["8", "./runner", "--volume"])
        .arg(image)
        .args([
            "folder.session",
            "folder.gem",
            "folder.plan",
            "folder.request",
            input,
        ])
        .output()
}

fn volume(image: &Path, input: &str, status: i32) -> Vec<u8> {
    let result = folder_output(image, true, input).unwrap();
    assert_eq!(result.status.code(), Some(status), "{result:?}");
    result.stdout
}

fn apps(image: &Path, linux: bool, scope: &str) -> Vec<u8> {
    assert!(!scope.chars().any(char::is_whitespace));
    fs::write("list.plan", format!("root view {scope}\ndisplay console")).unwrap();
    fs::write("list.session", "QSESSION 1\ndirectory disk\n1 2").unwrap();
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
    fs::write("launch.session", session).unwrap();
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

pub fn run(base: &Path, args: &[String]) {
    if let [cmd, host] = args
        && cmd == "resolve"
    {
        match network::Session::default().resolve(host) {
            Ok(address) => println!("{address}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1)
            }
        }
        return;
    }
    if let [cmd, url, destination] = args
        && cmd == "fetch"
    {
        if let Err(error) = network::Session::default()
            .fetch(url, 16 << 20, None)
            .and_then(|bytes| fs::File::create_new(base.join(destination))?.write_all(&bytes))
        {
            eprintln!("{error}");
            std::process::exit(1)
        }
        return;
    }
    if let [op, dir] = args
        && matches!(op.as_str(), "example" | "source-example")
    {
        return packages::example(&base.join(dir), op == "source-example");
    }
    if let [op, dir, meta @ ..] = args
        && op == "manifest"
    {
        let mut args = vec![base.join(dir).to_str().unwrap().to_owned()];
        args.extend_from_slice(meta);
        if let Err(error) = packages::manifest(&args) {
            eprintln!("{error}");
            std::process::exit(1)
        }
        return;
    }
    let (linux, args) = match args {
        [flag, rest @ ..] if flag == "--linux" => (true, rest),
        _ => (false, args),
    };
    if let [op, source, dest] = args
        && op == "upgrade"
    {
        return storage::upgrade(&base.join(source), &base.join(dest));
    }
    let (scope, args) = match args {
        [flag, root, rest @ ..] if flag == "--scope" => (Some(root.as_str()), rest),
        _ => (None, args),
    };
    let [op, image, tail @ ..] = args else {
        panic!("fs init IMAGE")
    };
    let image = base.join(image);
    if op == "run-verified" {
        match packages::verified(&image, linux, base, tail) {
            Ok(bytes) => std::io::stdout().write_all(&bytes).unwrap(),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1)
            }
        }
        return;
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
        if let Err(error) = packages::change(&image, linux, root, op, tail, base) {
            eprintln!("{op}: {error}");
            std::process::exit(1);
        }
        return;
    }
    let scope = scope.unwrap_or("/");
    if op == "init" && tail.is_empty() && scope == "/" {
        return storage::init_tree(&image);
    }
    if let ("run", [path, plan, docs @ ..]) = (op.as_str(), tail) {
        assert_eq!(scope, "/", "supply the full gem path for run");
        let policy = Input::open(&base.join(plan), 1024);
        if let [arg] = docs
            && arg.starts_with("--asset=")
        {
            std::io::stdout()
                .write_all(&launch(&image, linux, path, &policy.0, &[arg], 0))
                .unwrap();
            return;
        }
        let inputs: Vec<_> = docs
            .iter()
            .map(|doc| Input::open(&base.join(doc), 1024 * 1024))
            .collect();
        let names: Vec<_> = inputs.iter().map(|i| i.0.as_str()).collect();
        std::io::stdout()
            .write_all(&launch(&image, linux, path, &policy.0, &names, 0))
            .unwrap();
        return;
    }
    if op == "apps" && tail.is_empty() {
        std::io::stdout()
            .write_all(&apps(&image, linux, scope))
            .unwrap();
        return;
    }
    let pair;
    let (action, path) = match (op.as_str(), tail) {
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
            "fs init IMAGE | ls IMAGE [DIR] | mkdir/rm/rm-tree IMAGE PATH | mv IMAGE FROM TO | read/write IMAGE PATH FILE"
        ),
    };
    request(action, path, scope, matches!(action, 2..=4 | 6..=7));
    let input = (action == 2).then(|| Input::open(&base.join(&tail[1]), storage::layout::PAYLOAD));
    let launch = if linux { volume } else { native };
    let bytes = launch(&image, input.as_ref().map_or("folder.request", |i| &i.0), 0);
    if action == 1 {
        storage::create(&base.join(&tail[1]), &bytes);
    }
    if action == 5 {
        std::io::stdout().write_all(&bytes).unwrap();
    }
}

fn hosted() -> std::process::Output {
    Command::new("timeout")
        .args([
            "8",
            "./runner",
            "--publish",
            "snapshot",
            "host.session",
            "folder.gem",
            "folder.plan",
            "folder.request",
            "content",
            "snapshot",
        ])
        .output()
        .unwrap()
}

// Exercise both the guest failure boundary and the final root write. Derive
// the publication sector from the successful edit instead of counting commits.
fn atomic_edit(image: &Path, action: u8, path: &str, linux: bool) {
    let before = fs::read(image).unwrap();
    request(action, path, "/", true);
    let plan = fs::read_to_string("folder.plan").unwrap();
    fs::write("folder.plan", format!("{plan}\nfault 2")).unwrap();
    native(image, "sample.txt", 21);
    if linux {
        volume(image, "sample.txt", 21);
    }
    storage::check_unpublished(&before, &fs::read(image).unwrap());

    fs::write("folder.plan", plan).unwrap();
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
    fs::write(image, &before).unwrap();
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
    shared::verify();
    network::verify();
    let dir = format!("tree-{}.img", std::process::id());
    let image = Path::new(&dir);
    storage::init_tree(image);
    fs::write("snapshot", []).unwrap();
    fs::write("host.session", "QSESSION 1\ndirectory 5\n1 2 3 4").unwrap();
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
    fs::write("sample.txt", "scoped document").unwrap();
    fs::write("empty.plan", "display console").unwrap();
    for host in [false, true].into_iter().filter(|h| !*h || linux) {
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
        fs::write("content", data).unwrap();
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
    fs::write("folder.plan", plan).unwrap();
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
        fs::write("content", &large).unwrap();
        volume(image, "content", 0);
        request(1, "big", "Projects", false);
        assert!(native(image, "content", 0) == large);
        println!("PASS same chert image from QEMU to Linux and back");
    }
    fs::remove_file(image).unwrap();
    storage::init_tree(image);
    let mut data = vec![0x61; storage::layout::PAYLOAD];
    request(2, "full", "/", true);
    fs::write("content", &data).unwrap();
    native(image, "content", 0);
    request(1, "full", "/", false);
    assert!(native(image, "content", 0) == data);
    println!("PASS native full 128 KiB document");
    request(2, "full", "/", true);
    fs::write("content", b"this draft must not be published").unwrap();
    let mut plan = fs::read_to_string("folder.plan").unwrap();
    plan.push_str("\nfault 2\n");
    fs::write("folder.plan", plan).unwrap();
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
    fs::write("content", &data).unwrap();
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
    fs::write(image, corrupt).unwrap();
    data[70_000] ^= 1;
    assert!(native(image, "content", 0) == data);
    println!("PASS native fallback after corrupt allocated block");
    fs::write(image, &first).unwrap();
    request(2, "full", "/", true);
    fs::write("content", vec![0x88; data.len()]).unwrap();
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
    let args = [
        "host.session",
        "folder.gem",
        "folder.plan",
        "folder.request",
        "content",
        "snapshot",
    ];
    for bad in [
        &b"\x01"[..],
        b"\x01\x01\0\0a\x01\x01\0\0a",
        b"\0\x03\0\0a/b",
        b"\0\x02\0\0..",
        b"\0\x01\x05\0x",
    ] {
        fs::write("snapshot", bad).unwrap();
        super::checks::both(linux, &args, 20, "");
        println!("PASS rejected malformed directory snapshot");
    }
    fs::write("snapshot", []).unwrap();
    fs::write("host.session", "QSESSION 1\ndirectory 5\n1 2 3 5").unwrap();
    super::checks::both(linux, &args, 20, "");
    println!("PASS denied raw directory snapshot");
}
