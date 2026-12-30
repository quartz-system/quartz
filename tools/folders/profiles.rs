// A private profile and an application volume use the same indexed format.
use super::{disk, native, request, storage, volume};
use crate::fixture;
use std::{fs, path::Path, process::Command};

pub(super) fn verify(dir: &str) {
    let root = Path::new(dir);
    let image = root.join("large.img");
    storage::init_large(&image);
    let src = root.join("nested");
    fs::create_dir_all(src.join("assets")).unwrap();
    fs::copy("folder.gem", src.join("main")).unwrap();
    let mut tree = vec![2, 3];
    tree.extend(2_100_011u32.to_le_bytes());
    tree.extend(b"big");
    tree.resize(tree.len() + 2_100_011, 123);
    tree.extend(b"\x01\x03\0\0dir\x02\x08\x05\0\0\0dir/lasthello");
    for i in 0..96 {
        let key = format!("extra-{i:03}-{}", "x".repeat(96));
        tree.extend([1, key.len() as u8, 0, 0]);
        tree.extend(key.as_bytes());
        fixture(src.join(&key), []);
    }
    fixture(src.join("assets/files"), tree);
    let app = root.join("Files.gem");
    crate::run(
        Command::new("./runner")
            .args(["gem", "pack"])
            .arg(&src)
            .arg(&app),
    );
    request(2, "Files.gem", "/", true);
    native(&image, app.to_str().unwrap(), 0);
    request(1, "Files.gem", "/", false);
    assert_eq!(volume(&image, "folder.request", 0), fs::read(&app).unwrap());
    fixture(
        "mounted.session",
        "QSESSION 1\ndirectory disk\nmount Files.gem\nasset files\n@1 1 2",
    );
    fixture(
        "mounted.plan",
        "root mounted dir\nrequest 1\ndisplay console",
    );
    fixture("mounted.request", b"\x01last");
    let parts = ["mounted.session", "mounted.plan", "mounted.request"];
    for host in [false, true] {
        assert_eq!(disk(&image, host, &parts, 0), b"hello");
    }
    request(2, "Files.gem", "/", true);
    let plan = fs::read_to_string("folder.plan").unwrap();
    fixture("folder.plan", format!("{plan}\nfault 2"));
    native(&image, "mounted.request", 21);
    assert_eq!(disk(&image, true, &parts, 0), b"hello");
    println!(
        "PASS large native write, selective nested reads on both hosts and failed replacement"
    );

    request(8, "Files.gem", "/", false);
    assert!(native(&image, "folder.request", 0).len() > 8192);
    let profile = root.join("backup.profile");
    let restored = root.join("restored.img");
    let run = |op: &str, from: &Path, to: &Path| {
        Command::new("./runner")
            .args(["profile", op])
            .arg(from)
            .arg(to)
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(run("export", &image, &profile));
    assert!(run("import", &profile, &restored));
    assert!(!run("import", &profile, &restored));
    assert_eq!(disk(&restored, false, &parts, 0), b"hello");
    // The restored file occupies the first clusters. A replacement must live
    // elsewhere, leaving those bytes intact if the latest revision goes bad.
    request(2, "Files.gem", "/", true);
    volume(&restored, "mounted.request", 0);
    let mut input = fs::File::options().write(true).open(&restored).unwrap();
    use std::io::{Seek, SeekFrom, Write};
    let clusters = fs::metadata(&app)
        .unwrap()
        .len()
        .div_ceil(512 * storage::layout::CLUSTER as u64);
    let sector = storage::DATA_START as u64 + clusters * storage::layout::CLUSTER as u64;
    input.seek(SeekFrom::Start(sector * 512)).unwrap();
    input.write_all(&[0xff]).unwrap();
    input.sync_all().unwrap();
    drop(input);
    request(1, "Files.gem", "/", false);
    native(&restored, "folder.request", 27);
    volume(&restored, "folder.request", 27);
    let recovered = root.join("old.profile");
    assert!(!run("export", &restored, &recovered));
    assert!(run("recover", &restored, &recovered));
    assert_eq!(fs::read(&profile).unwrap(), fs::read(&recovered).unwrap());
    println!("PASS reject corrupt sector on demand and recover previous profile");
    let big = root.join("wide.img");
    crate::run(
        Command::new("./runner")
            .args(["profile", "init"])
            .arg(&big)
            .args((0..100).map(|i| format!("dir{i:03}{}", "d".repeat(95)))),
    );
    request(3, "after", "/", true);
    native(&big, "folder.request", 0);
    request(5, "", "/", false);
    let listing = volume(&big, "folder.request", 0);
    assert!(listing.len() > 8192 && listing.windows(5).any(|w| w == b"after"));
    println!("PASS native mutation and Linux listing beyond 8 KiB");
    let truncated = root.join("broken.profile");
    fixture(&truncated, b"QCHERT");
    let absent = root.join("absent.img");
    assert!(!run("import", &truncated, &absent) && !absent.exists());
    let lock = fs::File::open(&restored).unwrap();
    lock.try_lock().unwrap();
    assert!(!run("export", &restored, &absent) && !absent.exists());
    println!("PASS profile export, restore, existing destination and truncated input refusal");
}
