//! End-to-end launch scenarios shared by both hosts.
use super::{BANNER, count_parts, vm};
use std::{fs, process::Command};
pub(super) fn verify(linux: bool) {
    fs::write("document.txt", "hello quartz").unwrap();
    fs::write("other.txt", "second document\nαβγ").unwrap();
    fs::write("sibling.txt", "private").unwrap();
    let normal = fs::read_to_string("../../compositions/document.plan").unwrap();
    let join = fs::read_to_string("../../compositions/join.plan").unwrap();
    test(linux, "clock", "time monotonic", Some(""));
    test(linux, "clock", "time 1", None);
    let before = fs::read("document.gem").unwrap();
    for (plan, result) in [
        (normal.as_str(), "hello quartz"),
        ("input 2\ndisplay console", "second document\nαβγ"),
        ("display console", "no document"),
        ("display console\ninput 1 once", "h\nprovider gone"),
    ] {
        let transcript = format!("{BANNER}{result}\n");
        test(linux, "document", plan, Some(&transcript));
    }
    assert_eq!(fs::read("document.gem").unwrap(), before);
    test(
        linux,
        "tide",
        "request serial\nresponse console\nnic ethernet",
        None,
    );
    test(
        linux,
        "tide",
        "request serial\nresponse console\nclock monotonic",
        None,
    );
    test(
        linux,
        "tide",
        "request serial\nresponse console\nclock monotonic\nnic 2",
        None,
    );
    test(
        linux,
        "join",
        &join,
        Some("hello quartzsecond document\nαβγ"),
    );
    test(
        linux,
        "join",
        "right 1\nout console\nleft 2",
        Some("second document\nαβγhello quartz"),
    );
    test(
        linux,
        "join",
        "out console\nright 1\nleft 1",
        Some("hello quartzhello quartz"),
    );
    for plan in [
        "out console\nleft 1",
        "left 1\nright 2",
        "out console\nleft 1\nleft 2\nright 2",
        "out console\nleft 1\nright 3",
        "out console\nleft 1\nright console",
        "out console\nleft 1\nright 2\nextra 1",
        "out console\nleft sibling.txt\nright 2",
    ] {
        test(linux, "join", plan, None);
    }
    for (text, expected) in [
        (String::new(), "0 0 0\n"),
        ("one two\nαβγ\n".to_string(), "2 3 15\n"),
        ("x".repeat(8193) + "\tmore\r\nend", "1 3 8203\n"),
        (" \n\t".to_string(), "1 0 3\n"),
    ] {
        fs::write("words.txt", text).unwrap();
        both(linux, &count_parts("words.txt"), 0, expected);
        println!("PASS cat | wc {}", expected.trim());
    }
    let long = "abcdefghij".repeat(8193);
    fs::write("long.txt", &long).unwrap();
    fs::write("long.plan", &normal).unwrap();
    let body = format!("{BANNER}{long}\n");
    both(linux, &["long.plan", "document.gem", "long.txt"], 0, &body);
    println!("PASS {} bytes in one grant", long.len());
    for (label, old, new) in [
        ("interface revision", "document 1", "document 9"),
        ("grant escalation", "1 read", "1 edit"),
        ("bad header", "QGEM", "FAIL"),
    ] {
        let mut bad = before.clone();
        let pos = bad
            .windows(old.len())
            .position(|bytes| bytes == old.as_bytes())
            .unwrap();
        bad[pos..pos + old.len()].copy_from_slice(new.as_bytes());
        fs::write("broken.gem", bad).unwrap();
        test(linux, "broken", &normal, None);
        println!("Rejected {label}");
    }
    let mut invalid = before.clone();
    let count = u32::from_le_bytes(invalid[16..20].try_into().unwrap());
    invalid[16..20].copy_from_slice(&(count + 24).to_le_bytes());
    invalid.extend(u64::MAX.to_le_bytes());
    invalid.extend(8u64.to_le_bytes());
    invalid.extend(0u64.to_le_bytes());
    fs::write("broken.gem", invalid).unwrap();
    test(linux, "broken", &normal, None);
    let mut broken = before;
    broken.pop();
    fs::write("broken.gem", broken).unwrap();
    test(linux, "broken", &normal, None);
    fs::write("forward.plan", "in link 1\nout link 2").unwrap();
    fs::write("sink.plan", "in link 2\ndisplay console").unwrap();
    fs::write("send.plan", "out link 1").unwrap();
    fs::write("ping.plan", "seed 1\nin link 1\nout link 2").unwrap();
    fs::write("pong.plan", "seed 1\nin link 2\nout link 1").unwrap();
    fs::write("reverse.plan", "in link 2\nout link 1").unwrap();
    fs::write("recv.plan", "in link 1").unwrap();
    fs::write("pair.plan", &join).unwrap();
    fs::write("private.plan", "display console").unwrap();
    fs::write("granted.plan", &normal).unwrap();
    fs::write("empty.plan", "\n").unwrap();

    let output =
        format!("{BANNER}hello quartz\n{BANNER}no document\n{BANNER}second document\nαβγ\n");
    batch(linux, "1 2 3\n1 4\n1 2 5", 0, &output);
    batch(linux, "1 2 3\n6 7\n1 4\n1 2 5", 21, &output);
    batch(linux, "8 7\n1 4", 22, &format!("{BANNER}no document\n"));
    batch(
        linux,
        "9 10 3 5 |\n1 2 previous",
        0,
        &format!("{BANNER}hello quartzsecond document\nαβγ\n"),
    );
    batch(
        linux,
        "6 7 |\n1 2 previous\n1 4",
        21,
        &format!("{BANNER}no document\n"),
    );
    batch(
        linux,
        "1 2 11 |\n1 2 previous\n1 4",
        23,
        &format!("{BANNER}no document\n"),
    );
    batch(
        linux,
        "9 10 3 3 |\n9 10 previous 3 |\n1 2 previous",
        0,
        &format!("{BANNER}hello quartzhello quartzhello quartz\n"),
    );
    batch(linux, "1 2 previous", 20, "");
    batch(linux, "1 2 3\n1 2 99", 20, "");
    batch(linux, "20 21 3 & 20 22 5", 0, "");
    batch(linux, "12 13 11 & 12 14", 0, &long);
    batch(linux, "12 16 & 12 15 & 12 13 11", 0, &long);
    batch(linux, "6 7 & 12 13 11 & 12 14 & 6 7", 21, &long);
    batch(
        linux,
        "6 17 & 12 14\n1 4",
        21,
        &format!("{BANNER}no document\n"),
    );
    batch(linux, "6 18 & 12 13 11", 21, "");
    batch(linux, "12 13 11 & 6 18", 5, "");
    batch(linux, "12 13 3 & 12 13 5 & 12 14", 20, "");
    batch(linux, "12 14", 20, "");
    batch(linux, "6 7 & 6 7 & 6 7 & 6 7 & 6 7", 20, "");
    batch(
        linux,
        "12 15 & 12 19\n1 4",
        24,
        &format!("{BANNER}no document\n"),
    );
    batch(linux, "12 15 & 12 19 & 6 7", 24, "");
    batch(
        linux,
        "8 17 & 12 14 & 1 4",
        22,
        &format!("{BANNER}no document\n"),
    );
    page_checks();
    saves(linux);
    for (ram, status, body) in [("8M", 51, ""), ("9M", 1, long.as_str())] {
        let mut small = vm(
            "../../compositions/live.session,relay.gem,../../compositions/producer.plan,long.txt,../../compositions/consumer.plan",
        );
        small.args(["-m", ram]);
        check(small, status, body);
        println!("PASS native RAM budget {ram}");
    }
    assert_eq!(fs::read("sibling.txt").unwrap(), b"private");
    println!(
        "Tested {}",
        if linux {
            "QEMU + Linux"
        } else {
            "QEMU only (Linux host missing)"
        }
    );
}

fn saves(linux: bool) {
    fs::write("original", "old").unwrap();
    fs::write("edit.plan", "source 1\ntarget replace\nmode 2").unwrap();
    let args = [
        "edit.session",
        "save.gem",
        "edit.plan",
        "original",
        "relay.gem",
        "../../compositions/show.plan",
        "replacement",
        "action",
        "../../compositions/save.plan",
    ];
    let exact = "z".repeat(8192);
    let too_big = "z".repeat(8193);
    for (mode, input, status, visible) in [
        ("save", "new", 0, "new"),
        ("save empty", "", 0, ""),
        ("save full", &exact, 0, &exact[..]),
        ("overflow", &too_big, 26, "old"),
        ("abandon", "new", 0, "old"),
        ("partial fault", &exact, 21, "old"),
        ("fault after seal", "new", 21, "old"),
        ("timeout after seal", "new", 22, "old"),
        ("error after seal", "new", 7, "old"),
    ] {
        fs::write("replacement", input).unwrap();
        fs::write("action", mode).unwrap();
        fs::write(
            "edit.session",
            "QSESSION 1\ndocument 3\n1 2 6 7 & 4 5 current\n4 5 current\n4 5 3",
        )
        .unwrap();
        both(linux, &args, status, &format!("old{visible}old"));
        println!("PASS save {mode}");
        if linux {
            fs::write("published", "old").unwrap();
            let old = fs::File::open("published").unwrap();
            let mut host = Command::new("timeout");
            host.args(["8", "./runner", "--publish", "published"])
                .args(args);
            check(host, status, &format!("old{visible}old"));
            assert_eq!(std::io::read_to_string(old).unwrap(), "old");
            let mut reopen = Command::new("./runner");
            reopen.args(["../../compositions/show.plan", "relay.gem", "published"]);
            check(reopen, 0, visible);
            println!("PASS Linux reopen {mode}");
        }
    }
    if linux {
        fs::write("action", "save").unwrap();
        fs::write(
            "edit.session",
            "QSESSION 1\ndocument 3\n1 2 6 7\n4 5 current",
        )
        .unwrap();
        let failed = Command::new("./runner")
            .args(["--publish", "."])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(failed.status.code(), Some(27));
        assert_eq!(failed.stdout, b"old");
        println!("PASS Linux publication failure");
    }
    fs::write("action", "fault").unwrap();
    for (name, rows, status, visible) in [
        (
            "last good revision",
            "1 8 6\n1 2 3 7\n4 5 current",
            21,
            "new",
        ),
        (
            "reuse after failure",
            "1 2 3 7\n1 8 6\n4 5 current",
            21,
            "new",
        ),
        ("replace twice", "1 8 6\n1 8 3\n4 5 current", 0, "old"),
        ("duplicate writers", "4 5 current\n1 8 6 & 1 8 6", 20, ""),
    ] {
        fs::write("edit.session", format!("QSESSION 1\ndocument 3\n{rows}")).unwrap();
        both(linux, &args, status, visible);
        println!("PASS save {name}");
    }
    for rows in [
        "1 8 6",
        "4 5 current",
        "document 0\n4 5 current",
        "document 9\n1 8 6",
    ] {
        fs::write("edit.session", format!("QSESSION 1\n{rows}")).unwrap();
        both(linux, &args, 20, "");
        println!("PASS denied save plan {rows:?}");
    }
    for plan in [
        "source 1\ntarget replace",
        "source 1\ntarget 1",
        "source replace\ntarget replace",
    ] {
        fs::write("bad-save.plan", plan).unwrap();
        both(linux, &["bad-save.plan", "save.gem", "original"], 20, "");
        println!("PASS denied standalone save {plan:?}");
    }
    assert_eq!(fs::read("original").unwrap(), b"old");
}

fn page_checks() {
    fs::write("page.plan", "test 1").unwrap();
    for mode in ["guard", "write", "execute", "clear"] {
        fs::write("mode", mode).unwrap();
        let expected = if mode == "clear" { 1 } else { 43 };
        fs::write("pages.session", "QSESSION 1\n1 2 3\n1 2 3\n4 5").unwrap();
        check(
            vm("pages.session,pages.gem,page.plan,mode,document.gem,private.plan"),
            expected,
            &format!("{BANNER}no document\n"),
        );
        println!("PASS native page check {mode}");
    }
}

fn test(linux: bool, name: &str, plan: &str, expected: Option<&str>) {
    fs::write("test.plan", plan).unwrap();
    let gem = format!("{name}.gem");
    let code = if expected.is_some() { 0 } else { 20 };
    both(
        linux,
        &["test.plan", &gem, "document.txt", "other.txt"],
        code,
        expected.unwrap_or(""),
    );
    println!(
        "PASS {name} {} {plan:?}",
        if code == 0 { "bound" } else { "refused" }
    );
}

fn batch(linux: bool, rows: &str, status: i32, output: &str) {
    fs::write("batch", format!("QSESSION 1\n{rows}\n")).unwrap();
    let args = [
        "batch",
        "document.gem",
        "granted.plan",
        "document.txt",
        "private.plan",
        "other.txt",
        "fault.gem",
        "empty.plan",
        "spin.gem",
        "join.gem",
        "pair.plan",
        "long.txt",
        "relay.gem",
        "../../compositions/producer.plan",
        "../../compositions/consumer.plan",
        "forward.plan",
        "sink.plan",
        "send.plan",
        "recv.plan",
        "reverse.plan",
        "isolation.gem",
        "ping.plan",
        "pong.plan",
    ];
    if rows.starts_with("8 17 &") {
        check_preemption(vm(&args.join(",")), 45, output);
        if linux {
            let mut host = Command::new("timeout");
            host.args(["8", "./runner"]).args(args);
            check_preemption(host, 22, output);
        }
    } else {
        both(linux, &args, status, output);
    }
    let reason = match status {
        0 => "completed",
        5 => "noticed a closed reader",
        20 => "rejected before launch",
        21 => "recovered from a fault",
        22 => "stopped a runaway guest",
        23 => "discarded oversized output",
        24 => "detected a blocked group",
        _ => unreachable!(),
    };
    println!("PASS session {reason} {rows:?}");
}

pub(super) fn both(linux: bool, args: &[&str], code: i32, expected: &str) {
    check(vm(&args.join(",")), 2 * code + 1, expected);
    if linux {
        let mut host = Command::new("timeout");
        host.args(["8", "./runner"]).args(args);
        check(host, code, expected);
    }
}

// Output must be visible while the spinner is still running. Waiting until
// the whole group has exited would also pass with a serial implementation.
fn check_preemption(mut cmd: Command, code: i32, expected: &str) {
    use std::io::Read;
    let mut child = cmd.stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut bytes = vec![0; expected.len()];
    child
        .stdout
        .as_mut()
        .unwrap()
        .read_exact(&mut bytes)
        .unwrap();
    let start = std::time::Instant::now();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(code));
    assert_eq!(bytes, expected.as_bytes());
    assert!(result.stdout.is_empty());
    let lead = start.elapsed().as_millis();
    assert!(lead > 500, "output only arrived {lead} ms before timeout");
    println!("Peer finished {lead} ms before group exit");
}

fn check(mut cmd: Command, code: i32, expected: &str) {
    let result = cmd.output().unwrap();
    let output = &result.stdout;
    assert!(
        result.status.code() == Some(code)
            && result.stderr.is_empty()
            && output == expected.as_bytes(),
        "{cmd:?} {} stdout length {} expected {} stderr={}",
        result.status,
        output.len(),
        expected.len(),
        String::from_utf8_lossy(&result.stderr)
    );
}

pub(super) fn memory(linux: bool) {
    fs::write("memory.plan", "mode 1\nout console").unwrap();
    for (mode, status, output) in [("M", 0, "M"), ("f", 7, ""), ("x", 21, ""), ("w", 21, "")] {
        fs::write("mode", mode).unwrap();
        both(
            linux,
            &["memory.plan", "memory.gem", "mode"],
            status,
            output,
        );
    }
    fs::write("mode", "M").unwrap();
    fs::write("fail", "f").unwrap();
    fs::write(
        "memory.session",
        "QSESSION 1\n1 2 3 & 1 2 3\n1 2 4\n1 2 3\n",
    )
    .unwrap();
    both(
        linux,
        &[
            "memory.session",
            "memory.gem",
            "memory.plan",
            "mode",
            "fail",
        ],
        7,
        "MMM",
    );
    fs::write(
        "parent.plan",
        "run program 1\nout console\ninput 2\nsecret 3\nonce 2 once\nbad 4\ncrash 5",
    )
    .unwrap();
    fs::write("secret", "S").unwrap();
    fs::write("crash", "x").unwrap();
    both(
        linux,
        &[
            "parent.plan",
            "parent.gem",
            "memory.gem",
            "mode",
            "secret",
            "fail",
            "crash",
        ],
        0,
        "MS",
    );
    fs::write(
        "parent.session",
        "QSESSION 1\n1 2 3 4 4 5 6 & 1 2 3 4 4 5 6\n",
    )
    .unwrap();
    both(
        linux,
        &[
            "parent.session",
            "parent.gem",
            "parent.plan",
            "memory.gem",
            "mode",
            "fail",
            "crash",
        ],
        0,
        "MMMM",
    );
    fs::write("parent-fault", "P").unwrap();
    both(
        linux,
        &[
            "parent.plan",
            "parent.gem",
            "memory.gem",
            "parent-fault",
            "secret",
            "fail",
            "crash",
        ],
        21,
        "PS",
    );
    both(
        linux,
        &[
            "parent.plan",
            "parent.gem",
            "secret",
            "mode",
            "secret",
            "fail",
            "crash",
        ],
        20,
        "",
    );
    println!("PASS independent parents, scoped spawn, faults, stale waits and implicit join");
    let image = fs::read("memory.gem").unwrap();
    assert_eq!(&image[..8], b"QGEM\x03x64");
    for (pos, value) in [(20, u32::MAX), (24, 0), (24, u32::MAX)] {
        let mut bad = image.clone();
        bad[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
        fs::write("bad-state.gem", bad).unwrap();
        both(linux, &["memory.plan", "bad-state.gem", "mode"], 20, "");
    }
    let mut bad = image;
    let last = bad.len() - 24;
    let end = u32::from_le_bytes(bad[12..16].try_into().unwrap());
    bad[last..last + 8].copy_from_slice(&u64::from(end - 4).to_le_bytes());
    fs::write("bad-state.gem", bad).unwrap();
    both(linux, &["memory.plan", "bad-state.gem", "mode"], 20, "");
    println!("PASS writable globals, private heap, reuse, exhaustion, NX and relaunch");
}
