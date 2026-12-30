// Guest sources live in gems/ so Cargo never links them into the host test.
#[test]
fn scoped_launch() {
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_proof"))
        .status()
        .expect("run quartz launch checks");
    assert!(status.success());
}

/// Run separately from offline checks. Both use the same proof workspace.
#[test]
#[ignore = "requires QUARTZ_BEARSSL, QUARTZ_CA_BUNDLE and external networking"]
fn native_https() {
    let target = format!("target/live-{}.html", std::process::id());
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_proof"))
        .args(["fs", "fetch", "https://example.org/", &target])
        .status()
        .unwrap();
    assert!(status.success());
    let html = std::fs::read_to_string(&target).unwrap();
    std::fs::remove_file(target).unwrap();
    assert!(html.contains("Example Domain"));
}
