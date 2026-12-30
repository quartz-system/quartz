use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};

pub fn verify() {
    fs::write("double.session", "QSESSION 1\n1 2 & 1 2\n").unwrap();
    let out = super::super::vm("double.session,tide.gem,../../compositions/tide.plan")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(41));
    println!("PASS conflicting Ethernet grants rejected before launch");
    fs::write("a.message", "A").unwrap();
    exercise(b'B');
    exercise(b'X');
    for file in ["a.message", "b.message"] {
        fs::write(file, "E").unwrap();
    }
    fs::write("routes", [10, 0, 2, 2, 0, 80]).unwrap();
    assert_eq!(boot().status.code(), Some(61));
    println!("PASS missing second route refused");
    grant_changes();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let alternate = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = alternate.local_addr().unwrap().port();
    let worker = std::thread::spawn(move || {
        let mut jobs = Vec::new();
        for server in [&alternate, &server, &server, &server, &alternate, &server] {
            let (mut stream, _) = server.accept().unwrap();
            jobs.push(std::thread::spawn(move || {
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut msg = [0; 3];
                while stream.read_exact(&mut msg).is_ok() {
                    stream.write_all(&msg).unwrap()
                }
            }));
        }
        for job in jobs {
            job.join().unwrap()
        }
    });
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    channels(port, ["", ""], now, *b"AB", Some(other));
    worker.join().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let bulk = server.local_addr().unwrap().port();
    let sender = std::thread::spawn(move || {
        for _ in 0..2 {
            let (mut socket, _) = server.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut tag = [0];
            socket.read_exact(&mut tag).unwrap();
            let data: Vec<_> = (0..65536).map(|i| tag[0] ^ (i % 251) as u8).collect();
            socket.write_all(&data).unwrap();
        }
    });
    channels(bulk, ["", ""], now, *b"SU", None);
    sender.join().unwrap();
    println!("PASS two 64 KiB streams drained through FIN with one delayed reader");
    uploads(now, 0, None);
    if let Ok(pair) = std::env::var("QUARTZ_BENCH_TLS") {
        let (origin, listener) = pair.split_once(',').unwrap();
        uploads(
            now,
            origin.parse().unwrap(),
            Some(listener.parse().unwrap()),
        );
    }
    if std::env::var_os("QUARTZ_BEARSSL").is_none() {
        channels(port, ["localhost", "localhost"], now, *b"FF", None);
        println!("PASS missing TLS provider refused");
    } else if let Ok(value) = std::env::var("QUARTZ_TEST_TLS_PORT") {
        let port = value.parse().unwrap();
        channels(port, ["localhost", "localhost"], now, *b"AB", None);
        channels(port, ["localhost", "localhost"], now, *b"TT", None);

        channels(port, ["localhost", "wrong.invalid"], now, *b"AF", None);
        channels(port, ["localhost", "localhost"], 1, *b"FF", None);
        println!("PASS TLS certificates outside validity interval refused");
    }
}
fn exercise(second: u8) {
    fs::write("b.message", [second]).unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let [hi, lo] = server.local_addr().unwrap().port().to_be_bytes();
    fs::write("routes", [10, 0, 2, 2, hi, lo].repeat(2)).unwrap();
    let worker = std::thread::spawn(move || {
        let mut clients = Vec::new();
        for _ in 0..2 {
            let (mut socket, _) = server.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            let mut tag = [0];
            socket.read_exact(&mut tag).unwrap();
            clients.push((tag, socket));
        }
        // Withhold A's first response until B finishes and closes.
        clients.sort_by_key(|c| c.0);
        for (tag, mut socket) in clients.into_iter().rev() {
            if tag == *b"X" {
                continue;
            }
            socket.write_all(&tag).unwrap();
            let mut byte = [0];
            for _ in 1..8 {
                socket.read_exact(&mut byte).unwrap();
                assert_eq!(byte, tag);
                socket.write_all(&byte).unwrap();
            }
            let mut bulk = [0; 4096];
            socket.read_exact(&mut bulk).unwrap();
            assert!(bulk.iter().all(|b| *b == tag[0]));
            socket.write_all(&bulk).unwrap();
            assert_eq!(socket.read(&mut byte).unwrap(), 0);
        }
    });
    let out = boot();
    assert!(
        out.status.code() == Some(1) && out.stdout == [second, b'A'],
        "{out:?}"
    );
    worker.join().unwrap();
    println!(
        "PASS shared Tide NIC, peer {}",
        if second == b'X' {
            "disconnect"
        } else {
            "stall"
        }
    );
}

fn boot() -> std::process::Output {
    launch("net-client", 8)
}
fn launch(gem: &str, seconds: u16) -> std::process::Output {
    let mut parts = concat!(
        "../../compositions/network.session,tide-stream.gem,../../compositions/bridge.plan,",
        "routes,net-client.gem,../../compositions/left.plan,a.message,",
        "../../compositions/right.plan,b.message"
    )
    .replace("net-client", gem);
    if gem == "channels" {
        parts = parts
            .replace("../../compositions/left.plan", "timed.plan")
            .replace("../../compositions/right.plan", "timed-right.plan");
    }
    super::super::vm_console(&parts, "stdio", &seconds.to_string())
        .args([
            "-netdev",
            "user,id=wire,ipv6=off",
            "-device",
            "virtio-net-pci,netdev=wire,disable-legacy=on",
        ])
        .output()
        .unwrap()
}

fn channels(port: u16, names: [&str; 2], now: u64, expected: [u8; 2], alternate: Option<u16>) {
    let mut routes = if alternate.is_some() {
        b"QNG1"
    } else {
        b"QNET"
    }
    .to_vec();
    routes.extend(now.to_be_bytes());
    for (i, name) in names.into_iter().enumerate() {
        if alternate.is_some() {
            routes.push(if i == 0 { 2 } else { 1 });
        }
        routes.extend([10, 0, 2, 2]);
        routes.extend(port.to_be_bytes());
        routes.extend(name.as_bytes());
        routes.resize(routes.len() + 254 - name.len(), 0);
        if i == 0
            && let Some(port) = alternate
        {
            routes.extend([10, 0, 2, 2]);
            routes.extend(port.to_be_bytes());
            routes.extend([0; 254]);
        }
    }
    fs::write("routes", routes).unwrap();
    let idle = if expected == *b"TT" {
        std::env::var("QUARTZ_TLS_IDLE_SECONDS")
            .map(|v| v.parse::<u8>().expect("idle seconds 18..255"))
            .unwrap_or(18)
            .max(18)
    } else {
        0
    };
    fs::write(
        "a.message",
        [expected[0], idle.max(alternate.is_some() as u8)],
    )
    .unwrap();
    fs::write("b.message", [expected[1], idle]).unwrap();
    let mut out = launch("channels", u16::from(idle) + 24);
    out.stdout.sort();
    assert!(
        out.status.code() == Some(1) && out.stdout == expected,
        "{names:?} {out:?}"
    );
    if idle != 0 {
        println!("PASS twelve TLS sockets exchanged full payloads after {idle} seconds idle");
    } else {
        println!("PASS dynamic connections, reopen and isolation {names:?}");
    }
}

fn grant_changes() {
    use std::process::Stdio;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut change = [0; 265];
    change[1..5].fill(255);
    change[5..9].copy_from_slice(&[10, 0, 2, 2]);
    change[9..11].copy_from_slice(&server.local_addr().unwrap().port().to_be_bytes());
    let worker = std::thread::spawn(move || {
        let (mut stream, _) = server.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        stream.write_all(&byte).unwrap();
        for i in 0..32 {
            let (mut short, _) = server.accept().unwrap();
            short
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            short.read_exact(&mut byte).unwrap();
            assert_eq!(byte, [i]);
            short.write_all(&byte).unwrap();
            assert_eq!(short.read(&mut byte).unwrap(), 0);
        }
        stream
            .set_read_timeout(Some(Duration::from_secs(35)))
            .unwrap();
        stream.read_exact(&mut byte).unwrap();
        assert_eq!(byte, *b"B");
        stream.write_all(&byte).unwrap();
        assert_eq!(stream.read(&mut byte).unwrap(), 0);
    });
    fs::write(
        "control.plan",
        "clock monotonic\nnic ethernet\nroutes 1\nleft link 1\nleft-out link 2\ngrants serial\n",
    )
    .unwrap();
    fs::write("control.session", "QSESSION 1\n1 2 3 & 4 5 6\n").unwrap();
    fs::write(
        "timed.plan",
        "send link 1\nreceive link 2\nmessage 1\ndisplay console\ntime monotonic\n",
    )
    .unwrap();
    fs::write(
        "timed-right.plan",
        "send link 3\nreceive link 4\nmessage 1\ndisplay console\ntime monotonic\n",
    )
    .unwrap();
    fs::write("a.message", "G").unwrap();
    fs::write("routes", b"QNG2\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
    let parts = concat!(
        "control.session,tide-stream.gem,control.plan,routes,",
        "channels.gem,timed.plan,a.message"
    );
    let mut guest = super::super::vm_console(parts, "file:/dev/stdout", "42")
        .args([
            "-serial",
            "stdio",
            "-netdev",
            "user,id=wire,ipv6=off",
            "-device",
            "virtio-net-pci,netdev=wire,disable-legacy=on",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut event = [0];
    for marker in b"GAR" {
        guest
            .stdout
            .as_mut()
            .unwrap()
            .read_exact(&mut event)
            .unwrap();
        assert_eq!(event[0], *marker);
        if *marker != b'R' {
            guest.stdin.as_mut().unwrap().write_all(&change).unwrap();
            change[5..].fill(0);
        }
    }
    assert_eq!(guest.wait().unwrap().code(), Some(1));
    worker.join().unwrap();
    println!("PASS 18s idle TCP across 32 reconnects, wide grant revocation closed the peer");
}

fn uploads(now: u64, origin: u16, tls: Option<u16>) {
    let server = TcpListener::bind(("127.0.0.1", origin)).unwrap();
    let port_up = server.local_addr().unwrap().port();
    let upload = std::thread::spawn(move || {
        let mut tags = [0; 2];
        let start = std::time::Instant::now();
        std::thread::scope(|scope| {
            for tag in &mut tags {
                let (mut socket, _) = server.accept().unwrap();
                scope.spawn(move || {
                    socket
                        .set_read_timeout(Some(Duration::from_secs(6)))
                        .unwrap();
                    let mut bytes = [0; 4096];
                    for block in 0..64 {
                        socket.read_exact(&mut bytes).unwrap();
                        if block == 0 {
                            *tag = bytes[0];
                            if *tag == b'V' {
                                std::thread::sleep(Duration::from_millis(150));
                            }
                        }
                        for (j, &b) in bytes.iter().enumerate() {
                            assert_eq!(b, *tag ^ ((block * 4096 + j) % 251) as u8);
                        }
                    }
                    assert_eq!(socket.read(&mut bytes).unwrap(), 0);
                });
            }
        });
        tags.sort();
        assert_eq!(tags, *b"VW");
        start.elapsed()
    });
    let host = if tls.is_some() { "localhost" } else { "" };
    channels(tls.unwrap_or(port_up), [host; 2], now, *b"VW", None);
    println!(
        "PASS two 256 KiB uploads on port {port_up} drained before FIN in {:?}",
        upload.join().unwrap()
    );
}
