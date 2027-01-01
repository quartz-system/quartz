//! Exercise the independent depot executable when checked out beside quartz.
use super::packages;
use crate::fixture;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
};

pub struct Server(Child, pub String);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn start(root: &Path) -> Option<Server> {
    let source = Path::new("../../../depot/main.rs");
    if !source.is_file() {
        return None;
    }
    if !Path::new("depot").exists()
        || fs::metadata(source).unwrap().modified().unwrap()
            > fs::metadata("depot").unwrap().modified().unwrap()
    {
        crate::run(
            Command::new("rustc")
                .args(["--edition=2024", "-o", "depot"])
                .arg(source),
        );
    }
    let mut child = Command::new("./depot")
        .arg(root)
        .args(["--port", "0"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut address = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut address)
        .unwrap();
    let server = Server(child, address.trim().into());
    assert!(server.1.starts_with("http://127.0.0.1:"));
    Some(server)
}

pub fn verify() {
    if !Path::new("../../../depot/main.rs").is_file() {
        return;
    }
    let temp = packages::Temp::new().unwrap();
    let root = temp.0.join("repo");
    let keys = packages::signed_example(&root, false);
    let key = keys.0.join("repository");
    let invoke = |args: &[&str]| {
        let args = [args, &["--trust", "repo.trust"]].concat();
        crate::bundles::gem_at(&temp.0, &args)
    };
    let call = |args: &[&str]| {
        let result = invoke(args);
        assert!(result.status.success(), "{args:?}: {result:?}");
    };
    let publish = |n: &str| call(&["publish", "repo", "repo", "local", n, key.to_str().unwrap()]);
    let channels = root.join("channels");
    let full = fs::read(&channels).unwrap();
    fixture(&channels, "stable quartz document 1\n");
    publish("3");
    let promote = ["promote", "repo", "store"];
    call(&promote);
    let store = temp.0.join("store");
    let server = start(&store).unwrap();
    let url = server.1.clone();
    let catalog_url = format!("{url}/catalog");
    let mut tide = super::network::Session::default();
    let old = fs::read(root.join("catalog")).unwrap();
    assert_eq!(tide.fetch(&catalog_url, old.len(), None).unwrap(), old);
    fs::create_dir(temp.0.join("apps")).unwrap();
    let install = |app: &str, mode: &str| {
        let args = [
            "install-from",
            "apps",
            app,
            &url,
            "local/stable",
            "quartz/document",
            mode,
            "cache",
        ];
        call(&args);
    };
    install("Book.gem", "--cache");
    let state = temp.0.join("apps/.track-Book.gem");
    assert!(fs::read(&state).unwrap()[super::packages::manage::RECEIPT..].starts_with(b"1\n"));
    fixture(channels, full);
    publish("4");
    let before = fs::read(store.join("current")).unwrap();
    let asset = root.join("quartz/document/2/assets/sample.txt");
    let original = fs::read(&asset).unwrap();
    fixture(&asset, "bad");
    assert!(!invoke(&promote).status.success());
    assert_eq!(before, fs::read(store.join("current")).unwrap());
    fixture(asset, original);
    call(&promote);
    // Keep the guest across promotion and cross depot's 32-request socket cap twice.
    let current = fs::read(root.join("catalog")).unwrap();
    assert_ne!(current, old);
    for _ in 0..64 {
        assert_eq!(
            tide.fetch(&catalog_url, current.len(), None).unwrap(),
            current
        );
    }
    drop(tide);
    println!("PASS tide read 65 catalogs across promotion and depot connection limits");
    call(&["sync", "apps", "Book.gem", &url, "--cache", "cache"]);
    assert!(fs::read(state).unwrap()[super::packages::manage::RECEIPT..].starts_with(b"2\n"));
    drop(server);
    install("Copy.gem", "--offline");
    call(&["verify", "apps", "Copy.gem"]);
    println!("PASS depot publish, failed promotion, live update and offline install");
}
