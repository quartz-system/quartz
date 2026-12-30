//! Two loopback mirrors, each with a different broken part of the same release.
use super::packages;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    process::Command,
};

pub fn verify() {
    let dir = packages::Temp::new().unwrap();
    let root = dir.0.join("repo");
    packages::example(&root, false);
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = socket.local_addr().unwrap();
    let primary = format!("http://{addr}/a");
    let mirror = format!("http://{addr}/b");
    let server = std::thread::spawn(move || {
        let mut hits = 0;
        for socket in socket.incoming() {
            let mut socket = socket.unwrap();
            let mut request = String::new();
            if BufReader::new(&socket).read_line(&mut request).unwrap() == 0 {
                break;
            }
            let url = request.split_whitespace().nth(1).unwrap();
            let (site, path) = url.strip_prefix('/').unwrap().split_once('/').unwrap();
            assert!(path.split('/').all(|part| !matches!(part, "" | "." | "..")));
            let mut body = fs::read(root.join(path)).unwrap();
            if path.ends_with("/main") {
                hits += 1;
            }
            if (site == "a" && (path == "catalog" || path.ends_with("/main")))
                || (site == "b" && path.ends_with("manifest.sig"))
            {
                body[0] ^= 1;
            }
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        }
        hits
    });
    let apps = dir.0.join("apps");
    fs::create_dir(&apps).unwrap();
    let install = |name: &str, mode: &str| {
        Command::new(fs::canonicalize("runner").unwrap())
            .current_dir(&dir.0)
            .args([
                "gem",
                "install-from",
                "apps",
                name,
                &primary,
                "local/stable",
                "quartz/document",
                "--mirror",
                &mirror,
                mode,
                "cache",
                "--trust",
                "repo.trust",
            ])
            .output()
            .unwrap()
    };
    let result = install("A.gem", "--cache");
    assert!(result.status.success(), "{result:?}");
    let bytes = fs::read(apps.join("A.gem/2/main")).unwrap();
    assert_eq!(bytes, fs::read("document.gem").unwrap());
    assert!(install("B.gem", "--cache").status.success());
    let cached = dir.0.join("cache").join(packages::hash(&bytes));
    fs::write(&cached, "bad").unwrap();
    assert!(!install("C.gem", "--offline").status.success());
    assert!(!apps.join("C.gem").exists());
    assert!(install("C.gem", "--cache").status.success());
    drop(TcpStream::connect(addr).unwrap());
    assert_eq!(server.join().unwrap(), 4);
    assert!(!install("D.gem", "--cache").status.success());
    assert!(install("D.gem", "--offline").status.success());
    fs::write(dir.0.join("repo.trust/signers"), "").unwrap();
    assert!(!install("E.gem", "--offline").status.success());
    println!("PASS remote catalog, split mirrors, cache reuse and repair, offline trust checks");
}
