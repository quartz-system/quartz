//! Check live discovery without giving a bundle control over its launch plan.
use crate::fixture;
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::symlink,
    process::{Command, Stdio},
};

pub(super) const DOCUMENT: &str = "../../compositions/document.plan";

pub(super) fn gem_at(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(fs::canonicalize("./runner").unwrap())
        .current_dir(dir)
        .arg("gem")
        .args(args)
        .output()
        .unwrap()
}

pub(super) fn gem(args: &[&str]) -> std::process::Output {
    gem_at(std::path::Path::new("."), args)
}

fn launch(path: &str) -> std::process::Output {
    gem(&["run", DOCUMENT, path, "document.txt"])
}

pub fn verify() {
    let dir = format!("apps-{}", std::process::id());
    fs::create_dir(&dir).unwrap();
    let root = format!("{dir}/Applications");
    fs::create_dir(&root).unwrap();
    let installed = format!("{root}/Example.gem");
    let portable = format!("{dir}/Example.gem");
    fs::create_dir(&portable).unwrap();
    fs::copy("document.gem", format!("{portable}/main")).unwrap();
    symlink("../Example.gem", format!("{root}/Link.gem")).unwrap();
    fixture(format!("{root}/File.gem"), []);
    let mut watcher = Command::new("timeout")
        .args(["10", "./runner", "gem", "watch", &root])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(watcher.stdout.take().unwrap()).lines();
    let mut next = || lines.next().unwrap().unwrap();
    assert_eq!(next(), "");
    fs::rename(&portable, &installed).unwrap();
    assert_eq!(next(), "Example.gem");
    assert_eq!(next(), "");
    let before = launch(&installed);
    assert!(before.status.success(), "{before:?}");
    fs::rename(&installed, &portable).unwrap();
    assert_eq!(next(), "");
    drop(lines);
    assert!(!launch(&installed).status.success());
    let after = launch(&portable);
    assert!(after.status.success());
    assert_eq!(before.stdout, after.stdout);
    assert!(!launch(&format!("{root}/Link.gem")).status.success());
    let file = format!("{root}/Packed.gem");
    let copy = format!("{dir}/copy");
    assert!(gem(&["pack", &portable, &file]).status.success());
    assert_eq!(gem(&["list", &root]).stdout, b"Packed.gem\n");
    assert_eq!(launch(&file).stdout, before.stdout);
    let original = fs::read(&file).unwrap();
    assert!(gem(&["unpack", &file, &copy]).status.success());
    assert!(!gem(&["unpack", &file, &copy]).status.success());
    assert!(gem(&["pack", &copy, &file]).status.success());
    assert_eq!(fs::read(&file).unwrap(), original);
    fixture(&file, &original[..original.len() - 1]);
    assert!(!gem(&["contents", &file]).status.success());
    assert!(!launch(&file).status.success());
    fs::remove_file(&file).unwrap();
    let input = format!("{dir}/input.gem");
    fixture(&input, &original);
    let change = |op, arg| gem(&[op, &root, "Packed.gem", arg]).status.success();
    assert!(change("install", &input));
    assert!(!change("install", &input));
    fixture(format!("{copy}/map"), "new map");
    assert!(gem(&["pack", &copy, &input]).status.success());
    assert!(change("update", &input));
    let updated = fs::read(&input).unwrap();
    assert_eq!(fs::read(&file).unwrap(), updated);
    fixture(format!("{copy}/map"), "local edits");
    assert!(gem(&["pack", &copy, &file]).status.success());
    assert!(!change("rollback", "--file"));
    fixture(&file, updated);
    assert!(change("rollback", "--file"));
    assert_eq!(fs::read(&file).unwrap(), original);
    fs::remove_file(&file).unwrap();
    fs::remove_file(format!("{portable}/main")).unwrap();
    symlink("../../document.gem", format!("{portable}/main")).unwrap();
    assert!(!launch(&portable).status.success());
    assert!(!gem(&["pack", &portable, &file]).status.success());
    fs::rename(&portable, &installed).unwrap();
    assert!(watcher.wait().unwrap().success());
    releases(&root);
    fs::remove_dir_all(dir).unwrap();
    println!("PASS live Linux install, move, portable relaunch and symlink rejection");
}
fn releases(root: &str) {
    let app = format!("{root}/Managed.gem");
    let change = |op: &str, rest: &[&str]| {
        let args = [&[op, root, "Managed.gem"][..], rest].concat();
        gem(&args).status.success()
    };
    let run = || launch(&app);
    assert!(change("install", &["1", "document.gem"]));
    let original = run();
    assert!(original.status.success());
    assert!(!change("install", &["1", "document.gem"]));
    assert!(!change("update", &["bad", "document.txt"]));
    assert!(change("update", &["2", "join.gem"]));
    assert_eq!(fs::read(format!("{app}/current")).unwrap(), b"2\n1\n");
    assert!(change("rollback", &[]));
    assert_eq!(run().stdout, original.stdout);
    assert!(!change("update", &["2", "document.gem"]));
    fixture(format!("{app}/2/main"), b"invalid");
    assert!(!change("rollback", &[]));
    assert_eq!(run().stdout, original.stdout);
    symlink("1", format!("{app}/fake")).unwrap();
    fixture(format!("{app}/current"), "fake\n");
    assert!(!run().status.success());
    fixture(format!("{app}/current"), "../1\n");
    assert!(!run().status.success());
    println!("PASS Linux directory install, update, rollback and unsafe selector refusal");
}
