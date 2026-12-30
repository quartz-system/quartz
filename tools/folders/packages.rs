//! Drive the same scoped directory operations as the file commands.
use super::{folder_output, request, storage};
use std::{fs, io, path::Path};

#[path = "../../userspace/linker/image.rs"]
#[allow(dead_code)] // The build tool checks images without executing them.
mod image;
#[path = "../../userspace/gem/manage.rs"]
mod manage;
pub(crate) use manage::{admin, build};
pub(crate) use manage::{digest::digest as hash, manifest, trust::Scratch as Temp};
#[path = "../../userspace/gem/name.rs"]
mod name;
use image::{Image, MAX_GEM};
use manage::Files;
pub enum Error {
    Image,
    Contract,
}

struct Root<'a> {
    image: &'a Path,
    linux: bool,
    scope: &'a str,
}
impl Root<'_> {
    fn op(&self, action: u8, path: &str, input: &str) -> io::Result<Vec<u8>> {
        if path.split('\0').any(|p| p.len() > 255) {
            return Err(io::Error::other("path too long"));
        }
        request(action, path, self.scope, !matches!(action, 1 | 5));
        let result = folder_output(self.image, self.linux, input)?;
        let code = result.status.code().unwrap_or(-1);
        let status = if self.linux {
            code
        } else if code > 0 && code % 2 == 1 {
            code / 2
        } else {
            -1
        };
        if status == 0 {
            return Ok(result.stdout);
        }
        let why = match status {
            5 => "volume full",
            6 => "missing entry",
            7 => "already exists or conflicts",
            _ => "directory request failed",
        };
        Err(io::Error::other(format!("{path:?}: {why} ({status})")))
    }
}

impl manage::Files for Root<'_> {
    const LIMIT: usize = storage::layout::PAYLOAD - 512; // reserve one sector for current
    fn exists(&self, app: &str) -> io::Result<bool> {
        let listing = self.op(5, "", "folder.request")?;
        Ok(listing
            .split(|b| *b == b'\n')
            .any(|name| name.strip_suffix(b"/").unwrap_or(name) == app.as_bytes()))
    }
    fn mkdir(&self, path: &str) -> io::Result<()> {
        self.op(3, path, "folder.request").map(drop)
    }
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        self.op(1, path, "folder.request")
    }
    fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let tmp = format!("package-{}", std::process::id());
        storage::create(Path::new(&tmp), data);
        let result = self.op(2, path, &tmp);
        fs::remove_file(tmp)?;
        result.map(drop)
    }
    fn publish(&self, from: &str, to: &str) -> io::Result<()> {
        self.op(6, &format!("{from}\0{to}"), "folder.request")
            .map(drop)
    }
}

fn select(input: &[u8]) -> io::Result<u32> {
    fs::write("catalog.request", input)?;
    let out = super::vm("../../compositions/select.plan,select.gem,catalog.request").output()?;
    if out.status.code() != Some(1) {
        return Err(io::Error::other("guest refused catalog selection"));
    }
    let bytes: [u8; 4] = out
        .stdout
        .try_into()
        .map_err(|_| io::Error::other("invalid guest selection"))?;
    Ok(u32::from_be_bytes(bytes))
}

pub(super) fn change(
    image: &Path,
    linux: bool,
    scope: &str,
    op: &str,
    args: &[String],
    base: &Path,
) -> io::Result<()> {
    let (args, apps) = match args {
        [rest @ .., flag, dir] if !linux && op == "install-from" && flag == "--alongside" => {
            (rest, Some(base.join(dir)))
        }
        _ => (args, None),
    };
    let sessions = super::network::Transfers::new(apps.as_deref())?;
    let download = |url: &str, limit, hash: Option<&str>| sessions.fetch(url, limit, hash);
    manage::run(
        &Root {
            image,
            linux,
            scope,
        },
        op,
        args,
        base,
        if linux { &manage::host } else { &download },
        if linux { manage::select } else { select },
    )
}

pub(super) fn verify(image: &Path, linux: bool) {
    use super::{apps, atomic_edit, launch, native};
    let change_app = |host, op, tail: &[&str]| {
        let mut args = vec!["Example.gem".to_string()];
        args.extend(tail.iter().map(|s| s.to_string()));
        change(image, host, "Applications", op, &args, Path::new("."))
    };
    let path = "Applications/Example.gem";
    let doc = "../../compositions/document.plan";
    let join = "../../compositions/join.plan";
    let show = || launch(image, false, path, doc, &["sample.txt"], 0);
    let combine = || launch(image, false, path, join, &["sample.txt", "sample.txt"], 0);
    assert!(change_app(false, "install", &["one", "sample.txt"]).is_err());
    assert!(apps(image, false, "Applications").is_empty());
    change_app(false, "install", &["one", "document.gem"]).unwrap();
    assert_eq!(apps(image, false, "Applications"), b"Example.gem\n");
    let first = show();
    assert!(first.ends_with(b"scoped document\n"));
    assert!(change_app(linux, "rollback", &[]).is_err());
    assert!(change_app(linux, "install", &["two", "join.gem"]).is_err());
    assert!(change_app(linux, "update", &["../escape", "join.gem"]).is_err());
    assert!(change_app(linux, "update", &["two", "sample.txt"]).is_err());
    assert_eq!(first, show());
    println!("PASS hidden installation, collision and invalid update");
    change_app(linux, "update", &["two", "join.gem"]).unwrap();
    assert_eq!(combine(), b"scoped documentscoped document");
    change_app(false, "rollback", &[]).unwrap();
    assert_eq!(first, show());
    if linux {
        assert_eq!(first, launch(image, true, path, doc, &["sample.txt"], 0));
    }
    fs::write("sample.txt", "two\none\n").unwrap();
    atomic_edit(image, 2, "Applications/Example.gem/current", linux);
    fs::write("sample.txt", "scoped document").unwrap();
    assert_eq!(combine(), b"scoped documentscoped document");
    println!("PASS interrupted selection, update and rollback across boots");
    request(2, "Example.gem/one/main", "Applications", true);
    native(image, "sample.txt", 0);
    assert!(change_app(false, "rollback", &[]).is_err());
    assert_eq!(combine(), b"scoped documentscoped document");
    request(6, "Applications/Example.gem\0Portable.gem", "/", true);
    native(image, "sample.txt", 0);
    assert_eq!(
        launch(
            image,
            false,
            "Portable.gem",
            join,
            &["sample.txt", "sample.txt"],
            0
        ),
        b"scoped documentscoped document"
    );
    assert!(apps(image, false, "Applications").is_empty());
    println!("PASS damaged rollback refusal and portable managed bundle");
    verify_repo(image, linux);
    verify_source(linux);
    verify_maintenance();
    if linux {
        super::remote::verify();
        super::pipeline::verify();
    }
}

use manage::trust::{CATALOG, RELEASE, Scratch, TOOL};

fn sign(key: &Path, path: &Path, scope: &str) {
    let output = std::process::Command::new(TOOL)
        .args(["-q", "-Y", "sign", "-n", scope, "-f"])
        .arg(key)
        .stdin(fs::File::open(path).unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    fs::write(path.with_extension("sig"), output.stdout).unwrap();
}

// The demo creates only disposable keys. Never add one to a real trust policy.
pub(super) fn example(root: &Path, source: bool) {
    signed_example(root, source);
}
pub(super) fn signed_example(root: &Path, source: bool) -> Scratch {
    fs::create_dir(root).unwrap();
    let policy = root.with_file_name(format!(
        "{}.trust",
        root.file_name().unwrap().to_str().unwrap()
    ));
    fs::create_dir(&policy).unwrap();
    let keys = Scratch::new().unwrap();
    let mut signers = String::new();
    for (role, id) in [
        ("publisher:quartz", "publisher"),
        ("repository:local,repository:mirror", "repository"),
    ] {
        let key = keys.0.join(id);
        let status = std::process::Command::new(TOOL)
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "demo", "-f"])
            .arg(&key)
            .status()
            .unwrap();
        assert!(status.success());
        let public = fs::read_to_string(key.with_extension("pub")).unwrap();
        signers.push_str(&format!("{role} {public}"));
    }
    fs::write(policy.join("signers"), signers).unwrap();
    let now = manage::history::now().unwrap();
    let kind = if source { "source" } else { "repo" };
    let mut catalog = format!("{kind} 2 local 2 {now} {}\n", now + 604800);
    fs::write(
        root.join("channels"),
        "stable quartz document 1\nstable quartz document 2\n",
    )
    .unwrap();
    for version in ["1", "2"] {
        let dir = root.join("quartz/document").join(version);
        for section in ["source", "docs", "assets"] {
            fs::create_dir_all(dir.join(section)).unwrap();
        }
        for file in ["document.rs", "document.imports", "gem.ld"] {
            fs::copy(
                format!("../../tests/gems/{file}"),
                dir.join("source").join(file),
            )
            .unwrap();
        }
        fs::copy(
            "../../contracts/libquartz/lib.rs",
            dir.join("source/libquartz.rs"),
        )
        .unwrap();
        fs::write(
            dir.join("source/build"),
            build::profile("document").unwrap(),
        )
        .unwrap();
        fs::copy("document.gem", dir.join("main")).unwrap();
        fs::write(dir.join("LICENSE"), "SPDX-License-Identifier: MIT\n").unwrap();
        fs::write(
            dir.join("assets/sample.txt"),
            format!("Welcome to release {version}.\n"),
        )
        .unwrap();
        fs::write(dir.join("docs/index.md"),format!("# Document {version}\n\nGive this gem one document named input and a terminal named display. It prints the input and checks that it cannot open a sibling. Try assets/sample.txt.\n")).unwrap();
        manifest(&[
            dir.to_str().unwrap().into(),
            "quartz".into(),
            "document".into(),
            version.into(),
            version.into(),
        ])
        .unwrap();
        sign(&keys.0.join("publisher"), &dir.join("manifest"), RELEASE);
        if source {
            fs::remove_file(dir.join("main")).unwrap();
        }
        let hash = manage::digest::digest(&fs::read(dir.join("manifest")).unwrap());
        catalog.push_str(&format!("stable quartz document {version} {hash}\n"));
    }
    fs::write(root.join("catalog"), catalog).unwrap();
    sign(&keys.0.join("repository"), &root.join("catalog"), CATALOG);
    keys
}

fn verify_maintenance() {
    let temp = Scratch::new().unwrap();
    let root = temp.0.join("repo");
    let keys = signed_example(&root, false);
    let policy = temp.0.join("repo.trust");
    let dir = root.to_str().unwrap();
    let trust = policy.to_str().unwrap();
    let key = keys.0.join("repository");
    let catalog = root.join("catalog");
    let audit = || admin::run("audit", &[dir, "--trust", trust].map(str::to_owned));
    let publish = |n: &str| {
        admin::run(
            "publish",
            &[
                dir,
                "repo",
                "local",
                n,
                key.to_str().unwrap(),
                "--trust",
                trust,
            ]
            .map(str::to_owned),
        )
    };
    audit().unwrap();
    audit().unwrap();
    let initial = fs::read_to_string(&catalog).unwrap();
    let rows = initial.split_once('\n').unwrap().1;
    let now = manage::history::now().unwrap();
    for (generation, start, end, reason) in [
        (3, now - 90, now - 30, "expired"),
        (3, now + 600, now + 700, "future"),
        (1, now, now + 120, "replay"),
        (2, now, now + 120, "conflicting"),
    ] {
        fs::write(
            &catalog,
            format!("repo 2 local {generation} {start} {end}\n{rows}"),
        )
        .unwrap();
        sign(&key, &catalog, CATALOG);
        assert!(audit().unwrap_err().to_string().contains(reason));
    }
    publish("4").unwrap();
    audit().unwrap();
    let before = fs::read(&catalog).unwrap();
    assert!(publish("3").is_err());
    assert_eq!(fs::read(&catalog).unwrap(), before);
    println!("PASS catalog expiry, future issue, replay, conflict and renewal");

    let replacement = keys.0.join("next");
    assert!(
        std::process::Command::new(TOOL)
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&replacement)
            .status()
            .unwrap()
            .success()
    );
    let public = replacement.with_extension("pub");
    let rotate = || {
        admin::run(
            "rotate",
            &[trust, "quartz/document", "2", public.to_str().unwrap()].map(str::to_owned),
        )
    };
    rotate().unwrap();
    assert!(rotate().is_err());
    assert!(audit().is_err());
    assert!(publish("5").is_err());
    assert_eq!(fs::read(&catalog).unwrap(), before);
    sign(
        &replacement,
        &root.join("quartz/document/2/manifest"),
        RELEASE,
    );
    publish("5").unwrap();
    audit().unwrap();
    fs::copy(public, policy.join("revoked")).unwrap();
    assert!(audit().is_err());
    println!(
        "PASS publisher rotation preserves old releases, retires the old key and honors revocation"
    );
}

fn verify_source(linux: bool) {
    let temp = Scratch::new().unwrap();
    let repo = temp.0.join("src");
    let keys = signed_example(&repo, true);
    let catalog = repo.join("catalog");
    let full = fs::read_to_string(&catalog).unwrap();
    let publish = |text: &str| {
        fs::write(&catalog, text).unwrap();
        sign(&keys.0.join("repository"), &catalog, CATALOG);
    };
    publish(
        &full
            .split("stable quartz document 2")
            .next()
            .unwrap()
            .replace("local 2 ", "local 1 "),
    );
    let image = temp.0.join("test.img");
    storage::init_tree(&image);
    request(3, "Applications", "/", true);
    super::native(&image, "sample.txt", 0);
    let call = |op, tail: &[&str]| {
        let mut args = vec!["Book.gem".into()];
        args.extend(tail.iter().map(|s| s.to_string()));
        args.extend(["--trust".into(), "src.trust".into()]);
        change(&image, false, "Applications", op, &args, &temp.0)
    };
    let install = ["src", "local/stable", "quartz/document"];
    assert!(call("install-from", &["src", "mirror/stable", "quartz/document"]).is_err());
    call("install-from", &install).unwrap();
    let read = || {
        request(1, "Book.gem/current", "Applications", false);
        super::native(&image, "sample.txt", 0)
    };
    assert_eq!(read(), b"1\n@bundle\n@source local stable\n");
    publish(&full.replace("source 2 local", "repo 2 local"));
    let main = repo.join("quartz/document/2/main");
    fs::copy("document.gem", &main).unwrap();
    assert!(
        call("sync", &["src"])
            .unwrap_err()
            .to_string()
            .contains("repository type changed")
    );
    fs::remove_file(main).unwrap();
    publish(&full);
    let code = repo.join("quartz/document/2/source/document.rs");
    let original = fs::read(&code).unwrap();
    fs::write(&code, "bad").unwrap();
    assert!(call("sync", &["src"]).is_err());
    assert_eq!(read(), b"1\n@bundle\n@source local stable\n");
    fs::write(code, original).unwrap();
    if Path::new("../../../depot/main.rs").exists() {
        let store = temp.0.join("store");
        let policy = temp.0.join("src.trust");
        admin::run(
            "promote",
            &[
                repo.to_str().unwrap(),
                store.to_str().unwrap(),
                "--trust",
                policy.to_str().unwrap(),
            ]
            .map(str::to_owned),
        )
        .unwrap();
        let server = super::pipeline::start(&store).unwrap();
        call("sync", &[&server.1]).unwrap();
        println!("PASS isolated source update from depot to chert");
    } else {
        call("sync", &["src"]).unwrap();
    }
    call("verify", &[]).unwrap();
    assert_eq!(read(), b"2\n1\n@bundle\n@source local stable\n");
    assert!(
        super::launch(
            &image,
            false,
            "Applications/Book.gem",
            "../../compositions/document.plan",
            &["--asset=sample.txt"],
            0
        )
        .ends_with(b"Welcome to release 2.\n\n")
    );
    println!("PASS source-only install, failed sync recovery and native launch");
    if linux {
        let apps = temp.0.join("Applications");
        fs::create_dir(&apps).unwrap();
        assert!(
            std::process::Command::new(fs::canonicalize("./runner").unwrap())
                .current_dir(&temp.0)
                .args(["gem", "install-from", "Applications", "Book.gem"])
                .args(install)
                .args(["--trust", "src.trust"])
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(
            fs::read(apps.join("Book.gem/2/main")).unwrap(),
            fs::read("document.gem").unwrap()
        );
        println!("PASS Linux source install without a repository executable");
    }
}

fn verify_repo(image: &Path, linux: bool) {
    let local = format!("repo-{}", std::process::id());
    let root = Path::new(&local);
    let keys = signed_example(root, false);
    let policy = format!("{local}.trust");
    let source = format!("{local}/quartz/document/1");
    let asset = |host, key: &str, code| {
        super::launch(
            image,
            host,
            "Applications/Book.gem",
            "../../compositions/document.plan",
            &[key],
            code,
        )
    };
    let call = |host, op, tail: &[&str]| {
        let mut args = vec!["Book.gem".to_owned()];
        args.extend(tail.iter().map(|s| s.to_string()));
        args.extend(["--trust".into(), policy.clone()]);
        change(image, host, "Applications", op, &args, Path::new("."))
    };
    let state = || {
        request(1, "Book.gem/current", "Applications", false);
        super::native(image, "sample.txt", 0)
    };
    let manifest = Path::new(&source).join("manifest");
    let signature = manifest.with_extension("sig");
    let original = fs::read(&signature).unwrap();
    sign(&keys.0.join("repository"), &manifest, RELEASE);
    assert!(call(false, "install", &["1", &source]).is_err());
    sign(&keys.0.join("publisher"), &manifest, CATALOG);
    assert!(call(false, "install", &["1", &source]).is_err());
    fs::write(&signature, original).unwrap();
    call(false, "install", &["1", &source]).unwrap();
    call(false, "verify", &[]).unwrap();
    let args = [
        "Applications/Book.gem",
        "../../compositions/document.plan",
        "quartz/document",
        &policy,
        "--asset=sample.txt",
    ]
    .map(str::to_owned);
    assert!(
        verified(image, false, Path::new("."), &args)
            .unwrap()
            .ends_with(b"Welcome to release 1.\n\n")
    );
    println!("PASS native launch from verified snapshot");
    println!("PASS publisher pin and cross-role signature refusal");
    assert!(asset(false, "--asset=sample.txt", 0).ends_with(b"Welcome to release 1.\n\n"));
    assert!(asset(false, "--asset=../main", 20).is_empty());
    assert_eq!(state(), b"1\n@bundle\n");
    let catalog = root.join("catalog");
    sign(&keys.0.join("publisher"), &catalog, CATALOG);
    assert!(call(linux, "attach", &[&local, "stable"]).is_err());
    assert_eq!(state(), b"1\n@bundle\n");
    sign(&keys.0.join("repository"), &catalog, CATALOG);
    call(linux, "attach", &[&local, "stable"]).unwrap();
    assert_eq!(state(), b"1\n@bundle\n@repo local stable\n");
    let asset = root.join("quartz/document/2/assets/sample.txt");
    let next = root.join("quartz/document/2/manifest");
    sign(&keys.0.join("repository"), &next, RELEASE);
    assert!(call(linux, "sync", &[&local]).is_err());
    assert_eq!(state(), b"1\n@bundle\n@repo local stable\n");
    sign(&keys.0.join("publisher"), &next, RELEASE);
    let original = fs::read(&asset).unwrap();
    fs::write(&asset, "bad").unwrap();
    assert!(call(linux, "sync", &[&local]).is_err());
    fs::write(&asset, &original).unwrap();
    call(linux, "sync", &[&local]).unwrap();
    assert_eq!(state(), b"2\n1\n@bundle\n@repo local stable\n");
    assert!(
        super::launch(
            image,
            linux,
            "Applications/Book.gem",
            "../../compositions/document.plan",
            &["--asset=sample.txt"],
            0
        )
        .ends_with(b"Welcome to release 2.\n\n")
    );
    println!("PASS selected asset access and traversal denial");
    let export = format!("{local}/portable.gem");
    call(linux, "export", &[&export]).unwrap();
    for key in [
        "manifest",
        "manifest.sig",
        "assets/sample.txt",
        "main",
        "docs/index.md",
        "source/document.rs",
        "source/build",
        "LICENSE",
    ] {
        assert_eq!(
            fs::read(Path::new(&export).join(key)).unwrap(),
            fs::read(root.join("quartz/document/2").join(key)).unwrap()
        );
    }
    println!("PASS standalone release, verified catalog, tamper refusal, sync and offline export");
    call(linux, "rollback", &[]).unwrap();
    assert!(state().ends_with(b"@pin\n"));
    assert!(call(linux, "sync", &[&local]).is_err());
    call(linux, "unpin", &[]).unwrap();
    call(linux, "sync", &[&local]).unwrap();
    fs::rename(root.join("catalog"), root.join("offline")).unwrap();
    assert!(call(linux, "sync", &[&local]).is_err());
    call(false, "detach", &[]).unwrap();
    assert_eq!(state(), b"2\n1\n@bundle\n");
    assert!(call(linux, "sync", &[&local]).is_err());
    let output = super::launch(
        image,
        false,
        "Applications/Book.gem",
        "../../compositions/document.plan",
        &["sample.txt"],
        0,
    );
    assert!(output.ends_with(b"scoped document\n"));
    println!("PASS pinned rollback, reactivation, offline detach and native launch");
    if linux {
        verify_host(root, &export, &keys.0, &policy);
    }
    verify_rebuild(&export, &policy, &keys.0, linux);
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir_all(policy).unwrap();
}

fn verify_rebuild(export: &str, policy: &str, keys: &Path, linux: bool) {
    use manage::digest::digest;
    let args = [export, "quartz/document", "--trust", policy].map(str::to_owned);
    let output = format!("{export}.rebuilt");
    let mut save = args.to_vec();
    save.extend(["--output".into(), output.clone()]);
    build::rebuild(&save).unwrap();
    assert_eq!(
        fs::read(&output).unwrap(),
        fs::read(Path::new(export).join("main")).unwrap()
    );
    assert_eq!(
        build::rebuild(&save).unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    fs::remove_file(&output).unwrap();
    if linux {
        assert!(
            std::process::Command::new("./runner")
                .args(["gem", "rebuild"])
                .args(&args)
                .status()
                .unwrap()
                .success()
        );
    }
    println!("PASS exported source reproduces the signed executable");

    // A publisher can sign a perfectly valid inventory containing the wrong source.
    let dir = Path::new(export);
    let app = dir.join("source/document.rs");
    let code = fs::read_to_string(&app).unwrap();
    let changed = code.replace("no document", "missing input");
    assert_ne!(changed, code);
    fs::write(app, &changed).unwrap();
    assert!(build::rebuild(&args).is_err());
    let path = dir.join("manifest");
    let inventory = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        inventory.replace(&digest(code.as_bytes()), &digest(changed.as_bytes())),
    )
    .unwrap();
    sign(&keys.join("publisher"), &path, RELEASE);
    let error = build::rebuild(&save).unwrap_err();
    assert!(!Path::new(&output).exists());
    assert!(error.to_string().starts_with("build mismatch"), "{error}");
    println!("PASS signed but non-reproducing source refused");

    // Even an unused include must be resolved by rustc. The exported license
    // exists on the host but is outside the compiler's input directory.
    let marker = dir.join("LICENSE").canonicalize().unwrap();
    let probe = format!("{code}\nconst _: &[u8] = include_bytes!({marker:?});\n");
    fs::write(dir.join("source/document.rs"), &probe).unwrap();
    fs::write(
        &path,
        inventory.replace(&digest(code.as_bytes()), &digest(probe.as_bytes())),
    )
    .unwrap();
    sign(&keys.join("publisher"), &path, RELEASE);
    assert_eq!(
        build::rebuild(&args).unwrap_err().to_string(),
        "gem compilation or extraction failed"
    );
    println!("PASS compiler cannot include host files outside its namespace");
}

fn verify_host(root: &Path, export: &str, keys: &Path, policy: &str) {
    let apps = root.join("Applications");
    fs::create_dir(&apps).unwrap();
    let repo = root.to_str().unwrap();
    let call = |op: &str, tail: &[&str]| {
        std::process::Command::new("./runner")
            .args(["gem", op])
            .arg(&apps)
            .arg("Copy.gem")
            .args(tail)
            .args(["--trust", policy])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(call("install", &["2", export]));
    let launch = |id: &str| {
        std::process::Command::new("./runner")
            .args([
                "gem",
                "run-verified",
                "../../compositions/document.plan",
                export,
                id,
                policy,
                "--asset=sample.txt",
            ])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(launch("quartz/document"));
    assert!(!launch("quartz/other"));
    assert!(call("verify", &[]));
    let revoked = Path::new(policy).join("revoked");
    fs::copy(keys.join("publisher.pub"), &revoked).unwrap();
    assert!(!call("verify", &[]));
    assert!(!launch("quartz/document"));
    fs::remove_file(revoked).unwrap();
    assert!(call("verify", &[]));
    println!("PASS signed export, independent verification and local revocation");
    let output = std::process::Command::new("./runner")
        .args([
            "gem",
            "run",
            "../../compositions/document.plan",
            export,
            "--asset=sample.txt",
        ])
        .output()
        .unwrap();
    assert!(output.status.success() && output.stdout.ends_with(b"Welcome to release 2.\n\n"));
    let state = apps.join("Copy.gem/current");
    assert_eq!(fs::read(&state).unwrap(), b"2\n@bundle\n");
    let catalog = fs::read_to_string(root.join("offline")).unwrap();
    fs::write(
        root.join("catalog"),
        catalog.replace("quartz document", "other document"),
    )
    .unwrap();
    assert!(!call("attach", &[repo, "stable"]));
    fs::write(
        root.join("catalog"),
        catalog.replace("repo 2 local", "repo 2 mirror"),
    )
    .unwrap();
    sign(&keys.join("repository"), &root.join("catalog"), CATALOG);
    assert!(call("attach", &[repo, "stable"]));
    assert!(
        fs::read(&state)
            .unwrap()
            .ends_with(b"@repo mirror stable\n")
    );
    fs::write(root.join("catalog"), catalog).unwrap();
    sign(&keys.join("repository"), &root.join("catalog"), CATALOG);
    assert!(!call("sync", &[repo]));
    assert!(call("detach", &[]));
    assert!(call("attach", &[repo, "stable"]));
    fs::write(apps.join("Copy.gem/2/docs/index.md"), "local").unwrap();
    assert!(!call("sync", &[repo]));
    assert!(call("detach", &[]));
    println!(
        "PASS independent Linux clone, publisher continuity, reattachment and local edit preservation"
    );
}

pub(super) fn verified(
    image: &Path,
    linux: bool,
    base: &Path,
    args: &[String],
) -> io::Result<Vec<u8>> {
    let [path, plan, id, policy, docs @ ..] = args else {
        return Err(io::Error::other(
            "run-verified IMAGE PATH PLAN PUBLISHER/APP TRUST [DOCUMENT ...]",
        ));
    };
    let root = Root {
        image,
        linux,
        scope: "/",
    };
    if !storage::layout::valid(path) || !name::candidate(storage::layout::split(path).1) {
        return Err(io::Error::other("invalid managed gem path"));
    }
    let state = root.read(&format!("{path}/current"))?;
    let active = name::selection(&state)
        .filter(|s| s.bundle)
        .ok_or(io::Error::other("expected managed bundle"))?
        .active;
    let parts = manage::snapshot(
        &root,
        &format!("{path}/{active}"),
        id,
        &base.join(policy),
        &base.join(plan),
        docs,
        base,
    )?;
    // Pass private snapshots through the existing boot module interface.
    let scratch = Scratch::new()?;
    let mut inputs = Vec::new();
    for (index, bytes) in parts.iter().enumerate() {
        let file = scratch.0.join(index.to_string());
        fs::write(&file, bytes)?;
        inputs.push(super::Input::open(&file.canonicalize()?, bytes.len()));
    }
    let names: Vec<_> = inputs.iter().map(|part| part.0.as_str()).collect();
    let result = if linux {
        std::process::Command::new("./runner")
            .args(names)
            .output()?
    } else {
        super::vm(&names.join(",")).output()?
    };
    if result.status.code() != Some(if linux { 0 } else { 1 }) {
        return Err(io::Error::other(format!(
            "guest exited with {}",
            result.status
        )));
    }
    Ok(result.stdout)
}
