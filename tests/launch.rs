// Guest sources live in gems/ so Cargo never links them into the host test.
#[test]
fn scoped_launch() {
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_proof"))
        .status()
        .expect("run quartz launch checks");
    assert!(status.success());
}
