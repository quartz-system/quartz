//! Optional external TLS provider. Build only the pinned source archive.
use super::run;
use crate::fixture;
use std::{fs, path::Path, process::Command};

pub fn configure(rust: &mut Command) {
    let Some(source) = std::env::var_os("QUARTZ_BEARSSL") else {
        return;
    };
    let root = std::env::var_os("QUARTZ_CA_BUNDLE")
        .or_else(|| std::env::var_os("QUARTZ_CA_DER"))
        .expect("set QUARTZ_CA_BUNDLE to an absolute path to a trusted PEM bundle or DER root");
    let root = Path::new(&root);
    assert!(
        root.is_absolute()
            && root.is_file()
            && (1..=1024 * 1024).contains(&root.metadata().unwrap().len()),
        "expected absolute path to a CA bundle of at most 1 MiB"
    );
    let archive = fs::read(source).expect("read absolute BearSSL archive path");
    let hash = super::folders::packages::hash(&archive);
    assert_eq!(
        hash,
        "6705bba1714961b41a728dfc5debbe348d2966c117649392f8c8139efc83ff14"
    );
    let dir = Path::new("tls");
    fs::create_dir_all(dir).unwrap();
    let mut gcc = Command::new("gcc");
    gcc.current_dir(dir).args([
        "-Os",
        "-ffreestanding",
        "-fPIC",
        "-fvisibility=hidden",
        "-fno-stack-protector",
        "-fno-asynchronous-unwind-tables",
        "-mno-red-zone",
        // Lattice saves XMM state. BearSSL selects AES-NI and PCLMUL via CPUID.
        "-ffunction-sections",
        "-fdata-sections",
        "-DBR_USE_URANDOM=0",
        "-DBR_USE_UNIX_TIME=0",
        "-DBR_RDRAND=0",
        "-DBR_SSE2=0",
        "-DBR_POWER8=0",
        "-Iinc",
        "-Isrc",
        "-c",
    ]);
    if !dir.join("libbear-x64.a").exists() {
        fixture(dir.join("source.tgz"), archive);
        run(Command::new("tar").current_dir(dir).args([
            "-xf",
            "source.tgz",
            "--strip-components=1",
        ]));
        let mut objects = Vec::new();
        for sub in fs::read_dir(dir.join("src")).unwrap().flatten() {
            if !sub.path().is_dir() {
                continue;
            }
            for entry in fs::read_dir(sub.path()).unwrap().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|x| x == "c") {
                    gcc.arg(path.strip_prefix(dir).unwrap());
                    objects.push(path.with_extension("o").file_name().unwrap().to_owned());
                }
            }
        }
        objects.sort();
        run(&mut gcc);
        run(Command::new("ar")
            .current_dir(dir)
            .arg("rcs")
            .arg("new.a")
            .args(objects));
        fs::rename(dir.join("new.a"), dir.join("libbear-x64.a")).unwrap();
    }
    // Compile the trust snapshot on the build machine. No PEM parser in the guest.
    if !dir.join("anchors").is_file() {
        let mut tools = Vec::new();
        for entry in fs::read_dir(dir.join("tools")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "c") {
                tools.push(path.strip_prefix(dir).unwrap().to_owned())
            }
        }
        tools.sort();
        run(Command::new("gcc")
            .current_dir(dir)
            .args(["-Os", "-Iinc", "-Isrc"])
            .args(tools)
            .args(["src/settings.c", "libbear-x64.a", "-o", "new-anchors"]));
        fs::rename(dir.join("new-anchors"), dir.join("anchors")).unwrap();
    }
    run(Command::new(dir.join("anchors"))
        .arg("ta")
        .arg(root)
        .stdout(fs::File::create(dir.join("roots.h")).unwrap()));
    run(Command::new("gcc").current_dir(dir).args([
        "-I.",
        "-Os",
        "-ffreestanding",
        "-fPIC",
        "-mno-red-zone",
        "-mgeneral-regs-only",
        "-Iinc",
        "-c",
        "../../../userspace/tide/provider.c",
        "-o",
        "provider.o",
    ]));
    fs::copy(dir.join("LICENSE.txt"), "tide.BearSSL-LICENSE.txt").unwrap();
    rust.args([
        "--cfg",
        "tls",
        "-Clink-arg=tls/provider.o",
        "-Clink-arg=tls/libbear-x64.a",
    ]);
}
