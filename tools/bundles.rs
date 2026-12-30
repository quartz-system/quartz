//! Check live discovery without giving a bundle control over its launch plan.
use std::{
    fs,
    io::{BufRead, BufReader},
    os::unix::fs::symlink,
    process::{Command, Stdio},
};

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
    fs::write(format!("{root}/File.gem"), []).unwrap();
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
    let launch = |path: &str| {
        Command::new("./runner")
            .args([
                "gem",
                "run",
                "../../compositions/document.plan",
                path,
                "document.txt",
            ])
            .output()
            .unwrap()
    };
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
    fs::remove_file(format!("{portable}/main")).unwrap();
    symlink("../../document.gem", format!("{portable}/main")).unwrap();
    assert!(!launch(&portable).status.success());
    fs::rename(&portable, &installed).unwrap();
    assert!(watcher.wait().unwrap().success());
    releases(&root);
    fs::remove_dir_all(dir).unwrap();
    println!("PASS live Linux install, move, portable relaunch and symlink rejection");
}
fn releases(root: &str) {
    let app = format!("{root}/Managed.gem");
    let change = |op: &str, rest: &[&str]| {
        Command::new("./runner")
            .args(["gem", op, root, "Managed.gem"])
            .args(rest)
            .output()
            .unwrap()
            .status
            .success()
    };
    let run = || {
        Command::new("./runner")
            .args([
                "gem",
                "run",
                "../../compositions/document.plan",
                &app,
                "document.txt",
            ])
            .output()
            .unwrap()
    };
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
    fs::write(format!("{app}/2/main"), b"invalid").unwrap();
    assert!(!change("rollback", &[]));
    assert_eq!(run().stdout, original.stdout);
    symlink("1", format!("{app}/fake")).unwrap();
    fs::write(format!("{app}/current"), "fake\n").unwrap();
    assert!(!run().status.success());
    fs::write(format!("{app}/current"), "../1\n").unwrap();
    assert!(!run().status.success());
    println!("PASS Linux directory install, update, rollback and unsafe selector refusal");
}
