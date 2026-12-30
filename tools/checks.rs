//! End-to-end launch scenarios shared by both hosts.
use super::{BANNER, count_parts, vm};
use crate::fixture;
use std::{fs, process::Command};
pub(super) fn verify(linux: bool) {
    fixture("document.txt", "hello quartz");
    fixture("other.txt", "second document\nαβγ");
    fixture("sibling.txt", "private");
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
    for plan in [
        "request serial\nresponse console\nnic ethernet",
        "request serial\nresponse console\nclock monotonic",
        "request serial\nresponse console\nclock monotonic\nnic 2",
    ] {
        test(linux, "tide", plan, None);
    }
    for (plan, expected) in [
        (join.as_str(), "hello quartzsecond document\nαβγ"),
        (
            "right 1\nout console\nleft 2",
            "second document\nαβγhello quartz",
        ),
        ("out console\nright 1\nleft 1", "hello quartzhello quartz"),
    ] {
        test(linux, "join", plan, Some(expected));
    }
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
        fixture("words.txt", text);
        both(linux, &count_parts("words.txt"), 0, expected);
        println!("PASS cat | wc {}", expected.trim());
    }
    let long = "abcdefghij".repeat(8193);
    fixture("long.txt", &long);
    fixture("long.plan", &normal);
    let body = format!("{BANNER}{long}\n");
    scenario(linux, "long.plan,document.gem,long.txt", 0, &body);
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
        fixture("broken.gem", bad);
        test(linux, "broken", &normal, None);
        println!("Rejected {label}");
    }
    let mut invalid = before.clone();
    let count = u32::from_le_bytes(invalid[16..20].try_into().unwrap());
    invalid[16..20].copy_from_slice(&(count + 24).to_le_bytes());
    invalid.extend(u64::MAX.to_le_bytes());
    invalid.extend(8u64.to_le_bytes());
    invalid.extend(0u64.to_le_bytes());
    fixture("broken.gem", invalid);
    test(linux, "broken", &normal, None);
    let mut broken = before;
    broken.pop();
    fixture("broken.gem", broken);
    test(linux, "broken", &normal, None);
    fixture("forward.plan", "in link 1\nout link 2");
    fixture("sink.plan", "in link 2\ndisplay console");
    fixture("send.plan", "out link 1");
    fixture("ping.plan", "seed 1\nin link 1\nout link 2");
    fixture("pong.plan", "seed 1\nin link 2\nout link 1");
    fixture("reverse.plan", "in link 2\nout link 1");
    fixture("recv.plan", "in link 1");
    fixture("pair.plan", &join);
    fixture("private.plan", "display console");
    fixture("granted.plan", &normal);
    fixture("empty.plan", "\n");

    let output =
        format!("{BANNER}hello quartz\n{BANNER}no document\n{BANNER}second document\nαβγ\n");
    let missing = format!("{BANNER}no document\n");
    let batch = |rows: &str, status, output: &str| session(linux, rows, status, output, check);
    batch("1 2 3\n1 4\n1 2 5", 0, &output);
    batch("1 2 3\n6 7\n1 4\n1 2 5", 21, &output);
    batch("8 7\n1 4", 22, &missing);
    batch(
        "9 10 3 5 |\n1 2 previous",
        0,
        &format!("{BANNER}hello quartzsecond document\nαβγ\n"),
    );
    batch("6 7 |\n1 2 previous\n1 4", 21, &missing);
    batch("1 2 11 |\n1 2 previous\n1 4", 23, &missing);
    batch(
        "9 10 3 3 |\n9 10 previous 3 |\n1 2 previous",
        0,
        &format!("{BANNER}hello quartzhello quartzhello quartz\n"),
    );
    batch("1 2 previous", 20, "");
    batch("1 2 3\n1 2 99", 20, "");
    batch("20 21 3 & 20 22 5", 0, "");
    batch("12 13 11 & 12 14", 0, &long);
    batch("12 16 & 12 15 & 12 13 11", 0, &long);
    batch("6 7 & 12 13 11 & 12 14 & 6 7", 21, &long);
    batch("6 17 & 12 14\n1 4", 21, &missing);
    batch("6 18 & 12 13 11", 21, "");
    batch("12 13 11 & 6 18", 5, "");
    batch("12 13 3 & 12 13 5 & 12 14", 20, "");
    batch("12 14", 20, "");
    batch("6 7 & 6 7 & 6 7 & 6 7 & 6 7", 20, "");
    batch("12 15 & 12 19\n1 4", 24, &missing);
    batch("12 15 & 12 19 & 6 7", 24, "");
    session(linux, "8 17 & 12 14 & 1 4", 22, &missing, check_preemption);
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
    fixture("original", "old");
    fixture("edit.plan", "source 1\ntarget replace\nmode 2");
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
        fixture("replacement", input);
        fixture("action", mode);
        fixture(
            "edit.session",
            "QSESSION 1\ndocument 3\n1 2 6 7 & 4 5 current\n4 5 current\n4 5 3",
        );
        both(linux, &args, status, &format!("old{visible}old"));
        println!("PASS save {mode}");
        if linux {
            fixture("published", "old");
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
        fixture("action", "save");
        fixture(
            "edit.session",
            "QSESSION 1\ndocument 3\n1 2 6 7\n4 5 current",
        );
        let failed = Command::new("./runner")
            .args(["--publish", "."])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(failed.status.code(), Some(27));
        assert_eq!(failed.stdout, b"old");
        println!("PASS Linux publication failure");
    }
    fixture("action", "fault");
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
        fixture("edit.session", format!("QSESSION 1\ndocument 3\n{rows}"));
        both(linux, &args, status, visible);
        println!("PASS save {name}");
    }
    for rows in [
        "1 8 6",
        "4 5 current",
        "document 0\n4 5 current",
        "document 9\n1 8 6",
    ] {
        fixture("edit.session", format!("QSESSION 1\n{rows}"));
        both(linux, &args, 20, "");
        println!("PASS denied save plan {rows:?}");
    }
    for plan in [
        "source 1\ntarget replace",
        "source 1\ntarget 1",
        "source replace\ntarget replace",
    ] {
        fixture("bad-save.plan", plan);
        scenario(linux, "bad-save.plan,save.gem,original", 20, "");
        println!("PASS denied standalone save {plan:?}");
    }
    assert_eq!(fs::read("original").unwrap(), b"old");
}

fn page_checks() {
    fixture("page.plan", "test 1");
    for mode in ["direct", "guard", "write", "execute", "clear"] {
        fixture("mode", mode);
        let expected = if mode == "clear" { 1 } else { 43 };
        fixture("pages.session", "QSESSION 1\n1 2 3\n1 2 3\n4 5");
        check(
            vm("pages.session,pages.gem,page.plan,mode,document.gem,private.plan"),
            expected,
            &format!("{BANNER}no document\n"),
        );
        println!("PASS native page check {mode}");
    }
}

fn test(linux: bool, name: &str, plan: &str, expected: Option<&str>) {
    fixture("test.plan", plan);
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

fn session(linux: bool, rows: &str, status: i32, output: &str, verify: fn(Command, i32, &str)) {
    fixture("batch", format!("QSESSION 1\n{rows}\n"));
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
    hosts(linux, &args, status, output, verify);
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
    hosts(linux, args, code, expected, check)
}

fn hosts(linux: bool, args: &[&str], code: i32, expected: &str, verify: fn(Command, i32, &str)) {
    verify(vm(&args.join(",")), 2 * code + 1, expected);
    if linux {
        let mut host = Command::new("timeout");
        host.args(["8", "./runner"]).args(args);
        verify(host, code, expected);
    }
}

// Fixed boot lists use QEMU's module syntax. Dynamic arguments stay separate.
pub(super) fn scenario(linux: bool, modules: &str, code: i32, expected: &str) {
    both(
        linux,
        &modules.split(',').collect::<Vec<_>>(),
        code,
        expected,
    );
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

pub(super) fn check(mut cmd: Command, code: i32, expected: &str) {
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
    fixture("private.plan", "display console");
    page_checks();
    fixture("memory.plan", "mode 1\nout console");
    for (mode, status, output) in [("M", 0, "M"), ("f", 7, ""), ("x", 21, ""), ("w", 21, "")] {
        fixture("mode", mode);
        scenario(linux, "memory.plan,memory.gem,mode", status, output);
    }
    fixture("mode", "M");
    fixture("fail", "f");
    fixture(
        "memory.session",
        "QSESSION 1\n1 2 3 & 1 2 3\n1 2 4\n1 2 3\n",
    );
    scenario(
        linux,
        "memory.session,memory.gem,memory.plan,mode,fail",
        7,
        "MMM",
    );
    fixture(
        "parent.plan",
        "run program 1\nout console\ninput 2\nsecret 3\nonce 2 once\nbad 4\ncrash 5",
    );
    fixture("secret", "S");
    fixture("crash", "x");
    let parent = |program: &str, mode: &str, status, expected: &str| {
        let args = [
            "parent.plan",
            "parent.gem",
            program,
            mode,
            "secret",
            "fail",
            "crash",
        ];
        both(linux, &args, status, expected);
    };
    parent("memory.gem", "mode", 0, "MS");
    fixture(
        "parent.session",
        "QSESSION 1\n1 2 3 4 4 5 6 & 1 2 3 4 4 5 6\n",
    );
    scenario(
        linux,
        "parent.session,parent.gem,parent.plan,memory.gem,mode,fail,crash",
        0,
        "MMMM",
    );
    fixture("parent-fault", "P");
    parent("memory.gem", "parent-fault", 21, "PS");
    parent("secret", "mode", 20, "");
    println!("PASS independent parents, scoped spawn, faults, stale waits and implicit join");
    fixture("tree.session", "QSESSION 1\n1 2 1 3 4\n");
    fixture(
        "tree.plan",
        "branch program 1\nspin program 2\nrelay program 3\nsend link 1\ninput link 1\noutput link 2\nreceive link 2",
    );
    scenario(
        linux,
        "tree.session,tree.gem,tree.plan,spin.gem,relay.gem",
        0,
        "",
    );
    println!(
        "PASS nested spawn, four descendants, delegated 12 KiB relay, subtree termination and EOF"
    );
    fixture(
        "arena.plan",
        "worker program 1\nspace shared\nout console\nearly 2",
    );
    fixture("arena.session", "QSESSION 1\n1 2 1 3\n1 2 1 3\n");
    scenario(linux, "arena.session,arena.gem,arena.plan,mode", 0, "MM");
    // Enough RAM for the parent and one child only. Each exit must recycle frames.
    let mut small = vm("arena.session,arena.gem,arena.plan,mode");
    small.args(["-m", "13M"]);
    check(small, 1, "MM");
    println!("PASS growth across 2 MiB, shared atomics, read-only delegation and fresh rows");
    fixture("growing.plan", "out console");
    scenario(linux, "growing.plan,growing.gem", 0, "B");
    println!("PASS 1536 KiB Vec, allocation failure, live Box and page reuse");
    let image = fs::read("memory.gem").unwrap();
    assert_eq!(&image[..8], b"QGEM\x03x64");
    for (pos, value) in [(20, u32::MAX), (24, 0), (24, u32::MAX)] {
        let mut bad = image.clone();
        bad[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
        fixture("bad-state.gem", bad);
        scenario(linux, "memory.plan,bad-state.gem,mode", 20, "");
    }
    let mut bad = image;
    let last = bad.len() - 24;
    let end = u32::from_le_bytes(bad[12..16].try_into().unwrap());
    bad[last..last + 8].copy_from_slice(&u64::from(end - 4).to_le_bytes());
    fixture("bad-state.gem", bad);
    scenario(linux, "memory.plan,bad-state.gem,mode", 20, "");
    println!("PASS writable globals, private heap, reuse, exhaustion, NX and relaunch");
}
