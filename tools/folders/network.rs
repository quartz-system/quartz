//! Two repository workers share a single native Tide guest.
use std::{
    io::{self, Read, Write},
    process::{Child, Command, Stdio},
    time::Duration,
};

#[cfg(test)]
#[path = "../../userspace/tide/body.rs"]
mod body;
#[cfg(test)]
#[path = "../../userspace/tide/records.rs"]
mod records;

#[cfg(test)]
#[path = "../../userspace/tide/pool.rs"]
mod pool;
#[cfg(test)]
#[path = "../../userspace/tide/ports.rs"]
mod ports;
#[cfg(test)]
#[path = "../../userspace/tide/receive.rs"]
mod receive;
#[cfg(test)]
#[path = "../../userspace/tide/transmit.rs"]
mod transmit;
enum Reply {
    Body(Vec<u8>),
    Redirect(String),
}

fn redirect(from: &str, target: &str, artifact: Option<&str>) -> io::Result<String> {
    let invalid = || io::Error::other("unapproved HTTPS redirect");
    let origin = from
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .ok_or_else(invalid)?
        .0;
    if target.contains(['#', '\\', '@'])
        || target.starts_with("//")
        || !target.bytes().all(|b| b.is_ascii_graphic())
    {
        return Err(invalid());
    }
    if target.starts_with('/') {
        return Ok(format!("https://{origin}{target}"));
    }
    let next = target
        .strip_prefix("https://")
        .and_then(|s| s.split_once('/'))
        .ok_or_else(invalid)?
        .0;
    if origin != next && artifact != Some(next) {
        return Err(invalid());
    }
    Ok(target.to_owned())
}

// A guest owns one NIC and one ordered stream. Keep at most two alive.
use std::sync::{
    Arc, Mutex,
    mpsc::{Receiver, sync_channel},
};
type Pause = (std::sync::mpsc::SyncSender<()>, Receiver<()>);
type Pipe = Arc<Mutex<Option<Guest>>>;
pub struct Transfers([Mutex<Session>; 2]);
impl Transfers {
    pub fn new(apps: Option<&std::path::Path>) -> io::Result<Self> {
        Self::with_plans(apps, "../../compositions", None)
    }
    fn with_plans(
        apps: Option<&std::path::Path>,
        plans: &str,
        pause: Option<Pause>,
    ) -> io::Result<Self> {
        let pipe = Pipe::default();
        if let Some(dir) = apps {
            let path = dir.canonicalize()?;
            let p = path
                .to_str()
                .filter(|p| !p.contains(','))
                .ok_or_else(|| io::Error::other("invalid mixed session directory"))?;
            let guest = Guest::launch(
                &format!(
                    "../../compositions/mixed.session,tide-mixed.gem,../../compositions/mixed.plan,{p}/routes,{p}/left.gem,{plans}/mixed-left.plan,{p}/left.message,{p}/right.gem,{plans}/mixed-right.plan,{p}/right.message"
                ),
                pause,
            )?;
            *pipe.lock().unwrap() = Some(guest);
        }
        Ok(Self(std::array::from_fn(|i| {
            Mutex::new(Session(pipe.clone(), i, apps.is_some()))
        })))
    }
    pub fn fetch(&self, url: &str, limit: usize, hash: Option<&str>) -> io::Result<Vec<u8>> {
        self.0[0]
            .try_lock()
            .unwrap_or_else(|_| self.0[1].lock().unwrap())
            .fetch(url, limit, hash)
    }
}

// Bound gaps in replies, never the lifetime of a healthy guest.
const SILENCE: Duration = Duration::from_secs(20);
struct Guest {
    child: Child,
    replies: [Arc<Mutex<Receiver<Vec<u8>>>>; 2],
}
impl Drop for Guest {
    fn drop(&mut self) {
        if let Some(mut input) = self.child.stdin.take() {
            let _ = input.write_all(&[0; 3]);
        }
        for _ in 0..100 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Guest {
    fn spawn() -> io::Result<Self> {
        Self::launch("../../compositions/tide.plan,tide.gem", None)
    }
    fn launch(modules: &str, pause: Option<Pause>) -> io::Result<Self> {
        let mut child =
            super::super::configure_vm(Command::new("qemu-system-x86_64"), modules, "null")
                .args([
                    "-serial",
                    "stdio",
                    "-chardev",
                    "file,id=reply,path=/dev/stdout",
                    "-device",
                    "virtio-serial-pci,disable-legacy=on",
                    "-device",
                    "virtserialport,nr=1,chardev=reply",
                ])
                .args(WIRE)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;

        let mut stream = std::io::BufReader::new(child.stdout.take().unwrap());
        let (ready, started) = sync_channel(1);
        let [(a, x), (b, y)] = std::array::from_fn(|_| sync_channel(8));
        std::thread::spawn(move || {
            let mut hello = [0; 2];
            if stream.read_exact(&mut hello).is_err() || &hello != b"T4" || ready.send(()).is_err()
            {
                return;
            }
            let send = [a, b];
            let mut header = [0; 3];
            let mut frames = 0usize;
            while stream.read_exact(&mut header).is_ok() {
                if let Some((paused, resume)) = &pause {
                    frames += 1;
                    if frames == 4 {
                        paused.send(()).unwrap();
                        resume
                            .recv_timeout(Duration::from_millis(1500))
                            .expect("apps stalled behind host output");
                    }
                    if frames.is_multiple_of(1024) {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
                let Some(tx) = send.get(header[0] as usize) else {
                    break;
                };
                let size = u16::from_be_bytes([header[1], header[2]]) as usize;
                let n = if size == 0 { 5 } else { size & 0x7fff };
                if n > 1460 {
                    break;
                }
                let mut bytes = vec![0; n + 2];
                bytes[..2].copy_from_slice(&header[1..]);
                if stream.read_exact(&mut bytes[2..]).is_err() || tx.send(bytes).is_err() {
                    break;
                }
            }
        });
        if started.recv_timeout(SILENCE).is_err() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("tide startup failed"));
        }
        Ok(Self {
            child,
            replies: [x, y].map(|r| Arc::new(Mutex::new(r))),
        })
    }
}
#[derive(Default)]
pub struct Session(Pipe, usize, bool);
impl Session {
    pub fn resolve(&mut self, host: &str) -> io::Result<std::net::Ipv4Addr> {
        self.lookup(host, 53)
    }
    fn lookup(&mut self, host: &str, port: u16) -> io::Result<std::net::Ipv4Addr> {
        if host.len() > 253 {
            return Err(io::Error::other("invalid hostname"));
        }
        let mut request = port.to_be_bytes().to_vec();
        request.extend([0, 0, 0, 4, 0, 0, 4]);
        request.push(host.len() as u8);
        request.extend(host.as_bytes());
        let Reply::Body(bytes) = self.exchange(&request, 4)? else {
            return Err(io::Error::other("unexpected DNS redirect"));
        };
        let ip: [u8; 4] = bytes
            .try_into()
            .map_err(|_| io::Error::other("invalid DNS response"))?;
        Ok(ip.into())
    }
    pub fn fetch(&mut self, url: &str, limit: usize, hash: Option<&str>) -> io::Result<Vec<u8>> {
        let mut current = url.to_owned();
        let allowed = hash.and_then(|_| std::env::var("QUARTZ_ARTIFACT_HOST").ok());
        for _ in 0..5 {
            match self.get(&current, limit, hash)? {
                Reply::Body(bytes) => return Ok(bytes),
                Reply::Redirect(target) => {
                    current = redirect(&current, &target, allowed.as_deref())?
                }
            }
        }
        Err(io::Error::other("redirect limit exceeded"))
    }
    fn get(&mut self, url: &str, limit: usize, hash: Option<&str>) -> io::Result<Reply> {
        let tls = url.starts_with("https://");
        let (server, path) = url
            .strip_prefix("https://")
            .or_else(|| url.strip_prefix("http://"))
            .and_then(|u| u.split_once('/'))
            .ok_or(io::Error::other("expected repository URL"))?;
        let (host, port) = server.split_once(':').unwrap_or((server, "443"));
        if (!tls && (host != "127.0.0.1" || !server.contains(':')))
            || host.is_empty()
            || host.len() > 253
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            || (tls && !host.bytes().any(|c| c.is_ascii_alphabetic()))
        {
            return Err(io::Error::other(
                "expected DNS hostname for HTTPS or explicit loopback HTTP",
            ));
        }
        if tls && std::env::var_os("QUARTZ_BEARSSL").is_none() {
            return Err(io::Error::other("native TLS provider not configured"));
        }
        let port = port.parse::<u16>().map_err(io::Error::other)?;
        if path.len() > 1300 || port == 0 {
            return Err(io::Error::other("invalid request"));
        }

        let mut request = port.to_be_bytes().to_vec();
        request.extend((limit as u32).to_be_bytes());
        request.extend(((path.len() + 1) as u16).to_be_bytes());
        request.push(hash.is_some() as u8 | (tls as u8) << 1);
        if let Some(hash) = hash {
            if hash.len() != 64 || !hash.is_ascii() {
                return Err(io::Error::other("invalid digest"));
            }
            for i in (0..64).step_by(2) {
                request.push(u8::from_str_radix(&hash[i..i + 2], 16).map_err(io::Error::other)?)
            }
        }
        if tls {
            request.extend(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(io::Error::other)?
                    .as_secs()
                    .to_be_bytes(),
            );
            request.push(host.len() as u8);
            request.extend(host.as_bytes());
        }
        request.push(b'/');
        request.extend(path.as_bytes());
        self.exchange(&request, limit)
    }

    fn exchange(&mut self, request: &[u8], limit: usize) -> io::Result<Reply> {
        let replies = {
            let mut pipe = self.0.lock().unwrap();
            if let Some(g) = pipe.as_mut()
                && g.child.try_wait()?.is_some()
            {
                *pipe = None
            }
            if pipe.is_none() {
                if self.2 {
                    return Err(io::Error::other("mixed session ended"));
                }
                *pipe = Some(Guest::spawn()?)
            }
            let guest = pipe.as_mut().unwrap();
            let input = guest.child.stdin.as_mut().unwrap();
            let [hi, lo] = (request.len() as u16).to_be_bytes();
            input.write_all(&[self.1 as u8, hi, lo])?;
            input.write_all(request)?;
            guest.replies[self.1].clone()
        };
        let receiver = replies.lock().unwrap();
        let mut bytes = Vec::new();
        let code = loop {
            let frame = receiver.recv_timeout(SILENCE).map_err(|err| {
                // Retire the exact guest whose lane stalled. A late reply must
                // never become the first frame of a subsequent request.
                let mut pipe = self.0.lock().unwrap();
                if pipe
                    .as_ref()
                    .is_some_and(|g| Arc::ptr_eq(&g.replies[self.1], &replies))
                {
                    *pipe = None;
                }
                io::Error::other(format!("Tide stopped before completion: {err}"))
            })?;
            let n = u16::from_be_bytes([frame[0], frame[1]]) as usize;
            if n == 0 {
                let sent = u32::from_be_bytes(frame[3..7].try_into().unwrap()) as usize;
                if frame[2] == 0 && sent != bytes.len() {
                    return Err(io::Error::other("incomplete Tide reply"));
                }
                break frame[2];
            }
            if n & 0x8000 != 0 {
                if !bytes.is_empty() || n > 0x8000 + 1300 {
                    return Err(io::Error::other("invalid redirect frame"));
                }
                return Ok(Reply::Redirect(
                    String::from_utf8(frame[2..].to_vec()).map_err(io::Error::other)?,
                ));
            }
            if n > limit - bytes.len() {
                return Err(io::Error::other("invalid tide frame"));
            }
            bytes.extend_from_slice(&frame[2..]);
        };
        let reason = match code {
            0 => return Ok(Reply::Body(bytes)),
            30 => "invalid launch request",
            31 | 32 => "Ethernet unavailable",
            33 => "ARP timeout",
            34 => "TCP connect timeout",
            35 => "TCP receive timeout",
            36 => "TCP reset",
            37 => "invalid HTTP headers",
            38 => "expected HTTP 200",
            39 => "duplicate or exceeded length",
            40 => "output failed",
            41 => "truncated body",

            42 => "repository content mismatch",
            43 => "invalid hostname",
            44 => "DNS lookup failed",
            45 => "missing TLS provider or invalid root",
            46 => "TLS authentication or transfer failed",
            48 => "monotonic clock unavailable",
            _ => "guest failed",
        };
        Err(io::Error::other(format!("tide {reason}")))
    }
}

// Exercise multiple ring wraps, payload limits and premature EOF with the real guest.
pub fn verify() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };
    let seconds = std::env::var("QUARTZ_DOWNLOAD_SECONDS")
        .map(|s| s.parse::<u8>().expect("download seconds 0..255"))
        .unwrap_or(0);
    let repeats = if seconds >= 65 { 1025 } else { 1 };
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    let udp = std::net::UdpSocket::bind(socket.local_addr().unwrap()).unwrap();
    let url = format!("http://{}/bytes", socket.local_addr().unwrap());
    let data = || (0..262144).map(|i| (i % 251) as u8).collect::<Vec<_>>();
    let server = std::thread::spawn(move || {
        // A truncated UDP reply must retry the same question over TCP.
        let mut q = [0; 512];
        let (n, peer) = udp.recv_from(&mut q).unwrap();
        let mut reply = q[..n].to_vec();
        reply[2] = 0x83;
        udp.send_to(&reply, peer).unwrap();
        let (mut dns, _) = socket.accept().unwrap();
        let mut request = vec![0; n + 2];
        dns.read_exact(&mut request).unwrap();
        assert_eq!(&request[..2], &(n as u16).to_be_bytes());
        assert_eq!(&request[2..], &q[..n]);
        reply[2] = 0x81;
        reply[7] = 1;
        reply.extend([192, 12, 0, 1, 0, 1, 0, 0, 0, 1, 0, 4, 192, 0, 2, 1]);
        dns.write_all(&(reply.len() as u16).to_be_bytes()).unwrap();
        dns.write_all(&reply).unwrap();
        drop(dns);
        // Once the one-second TTL expires a new question must reach the wire.
        udp.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let (n, peer) = udp.recv_from(&mut q).unwrap();
        let mut next = q[..n].to_vec();
        next[2] = 0x81;
        next[7] = 1;
        next.extend([192, 12, 0, 1, 0, 1, 0, 0, 0, 1, 0, 4, 192, 0, 2, 2]);
        udp.send_to(&next, peer).unwrap();
        // Repeated GETs over one connection. Each gap is below the idle limit,
        // but the transfer outlives both the normal guest and a single deadline.
        let (mut persistent, _) = socket.accept().unwrap();
        let request = |stream: &std::net::TcpStream| {
            let mut lines = BufReader::new(stream).lines();
            assert_eq!(lines.next().unwrap().unwrap(), "GET /bytes HTTP/1.1");
            while !lines.next().unwrap().unwrap().is_empty() {}
        };
        request(&persistent);
        persistent
            .write_all(b"HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nContent-Length: 3\r\n\r\na")
            .unwrap();
        for byte in b"bc" {
            std::thread::sleep(std::time::Duration::from_millis(2200));
            persistent.write_all(&[*byte]).unwrap();
        }
        for _ in 0..repeats {
            request(&persistent);
            persistent.write_all(b"HTTP/1.1 200 OK\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nok\r\n0\r\n\r\n").unwrap();
        }
        drop(persistent);

        // The stale socket must be replaced. Stall a partial response until
        // the guest times out and closes it, then serve the next request.
        let (mut stalled, _) = socket.accept().unwrap();
        request(&stalled);
        stalled
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nx")
            .unwrap();
        stalled
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        assert_eq!(stalled.read(&mut [0]).unwrap(), 0);
        drop(stalled);
        let data = data();
        for (header, bytes) in [
            (format!("Content-Length: {}", data.len()), data.as_slice()),
            (
                "Transfer-Encoding: chunked".into(),
                b"3\r\nabc\r\n0\r\n\r\n".as_slice(),
            ),
            ("Content-Length: 3".into(), b"bad".as_slice()),
            ("Content-Length: 33".into(), b"short".as_slice()),
            ("Content-Length: 5".into(), b"large".as_slice()),
            (
                "Content-Length: 0\r\nContent-Length: 0".into(),
                b"".as_slice(),
            ),
            (
                "Transfer-Encoding: chunked\r\nContent-Length: 0".into(),
                b"".as_slice(),
            ),
            ("Content-Length: 2".into(), b"ok".as_slice()),
        ] {
            let (mut stream, _) = socket.accept().unwrap();
            let mut request = BufReader::new(&stream).lines();
            assert_eq!(request.next().unwrap().unwrap(), "GET /bytes HTTP/1.1");
            while !request.next().unwrap().unwrap().is_empty() {}
            write!(
                stream,
                "HTTP/1.1 200 OK\r\n{header}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(bytes).unwrap();
        }
    });
    let data = data();
    let mut session = Session::default();
    assert!(session.resolve("invalid..test").is_err());
    assert_eq!(
        session.lookup("example.test", port).unwrap().octets(),
        [192, 0, 2, 1]
    );
    assert_eq!(
        Session(session.0.clone(), 1, false)
            .lookup("example.test", port)
            .unwrap()
            .octets(),
        [192, 0, 2, 1]
    );
    println!("PASS tide retried truncated UDP DNS over TCP and shared cached reply");
    std::thread::sleep(std::time::Duration::from_millis(1300));
    assert_eq!(
        session.lookup("example.test", port).unwrap().octets(),
        [192, 0, 2, 2]
    );
    println!("PASS expired DNS entry replaced by a fresh answer");
    let guest = session.0.lock().unwrap().as_ref().unwrap().child.id();
    assert_eq!(session.fetch(&url, 3, None).unwrap(), b"abc");
    for _ in 0..repeats {
        assert_eq!(session.fetch(&url, 2, None).unwrap(), b"ok");
    }
    println!("PASS sustained HTTP keep-alive with fixed and {repeats} chunked replies");
    let start = std::time::Instant::now();
    let stalled = session.fetch(&url, 2, None).unwrap_err();
    assert!(
        stalled.to_string().contains("TCP receive timeout"),
        "{stalled}"
    );
    assert!(start.elapsed().as_secs_f32() >= 3.5);
    assert_eq!(
        session.0.lock().unwrap().as_ref().unwrap().child.id(),
        guest
    );
    println!("PASS stale connection replaced and partial response timed out");
    let received = session
        .fetch(&url, data.len(), Some(&super::packages::hash(&data)))
        .unwrap();
    assert_eq!(received.len(), data.len());
    assert!(received == data);
    assert_eq!(
        session
            .fetch(&url, 3, Some(&super::packages::hash(b"abc")))
            .unwrap(),
        b"abc"
    );
    let error = session.fetch(&url, 3, Some(&"0".repeat(64))).unwrap_err();
    assert!(error.to_string().contains("content mismatch"), "{error}");
    for (limit, reason) in [
        (33, "truncated body"),
        (4, "exceeded length"),
        (4, "duplicate"),
        (4, "invalid HTTP headers"),
    ] {
        let error = session.fetch(&url, limit, None).unwrap_err();
        assert!(error.to_string().contains(reason), "{error}");
    }
    let mut guard = session.0.lock().unwrap();
    let child = &mut guard.as_mut().unwrap().child;
    child.stdin.as_mut().unwrap().write_all(&[0; 3]).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
    drop(guard);
    assert_eq!(session.fetch(&url, 2, None).unwrap(), b"ok");
    println!("PASS tide restarted after guest exit with a clean response");
    server.join().unwrap();
    drop(session);
    check_overlap(seconds, 1024, true);
    println!("PASS persistent tide session refused invalid name and wrong digest");
    println!("PASS tide native 256 KiB transfer, short body and limit refusal");
}

// A serial client cannot pass. The origin waits for both requests before
// replying, then sends the bodies in reverse order on separate connections.
pub fn benchmark(mib: usize) {
    assert!((1..=64).contains(&mib));
    check_overlap(63, mib * 16384, false);
}

fn check_overlap(rounds: u8, chunk: usize, paced: bool) {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };
    let (port, tls) = match if paced { None } else { bench_tls() } {
        Some((origin, port)) => (origin, Some(port)),
        None => (0, None),
    };
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
    let origin = match tls {
        Some(port) => format!("https://localhost:{port}"),
        None => format!("http://{}", listener.local_addr().unwrap()),
    };
    // Distinguish both lanes and every chunk even if the socket order changes.
    let body = |tag: u8| {
        (0..=rounds)
            .flat_map(|round| std::iter::repeat_n(tag.wrapping_add(round), chunk))
            .collect::<Vec<_>>()
    };
    let bodies = [body(b'a'), body(b'b')];
    let hashes = bodies.each_ref().map(|bytes| super::packages::hash(bytes));
    let apps = [0, 1].map(|_| TcpListener::bind("127.0.0.1:0").unwrap());
    let mut routes = b"QNG2\0\0\0\0\0\0\0\0".to_vec();
    for app in &apps {
        routes.extend(300u32.to_be_bytes());
        for _ in 0..300 {
            routes.extend([10, 0, 2, 2]);
            routes.extend(app.local_addr().unwrap().port().to_be_bytes());
            routes.extend([0; 254]);
        }
    }
    let dir = std::path::Path::new("mixed");
    std::fs::create_dir_all(dir).unwrap();
    crate::fixture(dir.join("routes"), routes);
    for name in ["left", "right"] {
        std::fs::copy("channels.gem", dir.join(format!("{name}.gem"))).unwrap();
        crate::fixture(dir.join(format!("{name}.message")), [b'M', rounds]);
    }
    let stall = !paced && std::env::var_os("QUARTZ_BENCH_STALL").is_some();
    let (paused, wait) = sync_channel(1);
    let (resume, go) = sync_channel(1);
    let transfers =
        Transfers::with_plans(Some(dir), "../../tests/gems", stall.then_some((paused, go)))
            .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(12);
    let accept = |server: &TcpListener| {
        server.set_nonblocking(true).unwrap();
        loop {
            match server.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    let timeout = Some(Duration::from_secs(5));
                    stream.set_read_timeout(timeout).unwrap();
                    stream.set_write_timeout(timeout).unwrap();
                    break stream;
                }
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(5))
                }
                Err(e) => panic!("mixed guest connection failed {e}"),
            }
        }
    };

    std::thread::scope(|scope| {
        let fetch = |i: usize| {
            let path = ["a", "b"][i];
            transfers
                .fetch(
                    &format!("{origin}/{path}"),
                    bodies[i].len(),
                    Some(&hashes[i]),
                )
                .unwrap()
        };
        let a = scope.spawn(move || fetch(0));
        let b = scope.spawn(move || fetch(1));
        let mut pending = Vec::new();
        for _ in 0..2 {
            let stream = accept(&listener);
            let mut lines = BufReader::new(&stream).lines();
            let first = lines.next().unwrap().unwrap();
            while !lines.next().unwrap().unwrap().is_empty() {}
            let i = match first.as_str() {
                "GET /a HTTP/1.1" => 0,
                "GET /b HTTP/1.1" => 1,
                _ => panic!("unexpected request {first}"),
            };
            pending.push((stream, &bodies[i]));
        }
        // Both downloads must be in flight while both applications exchange data.
        let mut sockets = Vec::new();
        for app in &apps {
            for _ in 0..6 {
                let mut socket = accept(app);
                let mut byte = [0];
                socket.read_exact(&mut byte).unwrap();
                sockets.push((socket, byte));
            }
        }
        for (socket, byte) in &mut sockets {
            socket.write_all(byte).unwrap()
        }
        for (socket, _) in &mut sockets {
            let mut ack = [0];
            socket.read_exact(&mut ack).unwrap();
            assert_eq!(ack, *b"!");
        }
        let start = std::time::Instant::now();
        for (stream, bytes) in pending.iter_mut().rev() {
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            stream.write_all(&bytes[..chunk]).unwrap();
        }
        for round in 1..=rounds {
            if paced {
                std::thread::sleep(Duration::from_secs(1));
            }
            if stall && round == 1 {
                wait.recv_timeout(Duration::from_secs(4)).unwrap();
                // Let the two origin bursts fill the host pipe.
                std::thread::sleep(Duration::from_millis(150));
            }
            // Require both applications to respond before advancing either body.
            for group in sockets.chunks_mut(6) {
                let socket = &mut group[0].0;
                socket.write_all(&[round]).unwrap();
                let mut reply = [0];
                socket.read_exact(&mut reply).unwrap();
                assert_eq!(reply, [round]);
            }
            if stall && round == 1 {
                resume.send(()).unwrap();
                println!("PASS both apps echoed while the repository reader was paused");
            }
            let at = usize::from(round) * chunk;
            for (stream, bytes) in pending.iter_mut().rev() {
                stream.write_all(&bytes[at..at + chunk]).unwrap();
            }
        }
        let received = [a.join().unwrap(), b.join().unwrap()];
        let elapsed = start.elapsed();
        for (i, (actual, expected)) in received.iter().zip(&bodies).enumerate() {
            if actual != expected {
                let at = actual
                    .iter()
                    .zip(expected)
                    .position(|(a, b)| a != b)
                    .unwrap_or(actual.len().min(expected.len()));
                panic!(
                    "lane {i} mismatch at {at}, received {} of {} bytes",
                    actual.len(),
                    expected.len()
                );
            }
        }
        if !paced {
            let size = bodies[0].len();
            let seconds = elapsed.as_secs_f64();
            let rate = (2 * size) as f64 / 1048576.0 / seconds;
            println!(
                "PASS {origin} two {size} byte bodies, {rounds} echoes per app in {seconds:.3}s, {rate:.3} MiB/s combined"
            );
        } else if rounds > 0 {
            let seconds = rounds;
            assert!(elapsed >= Duration::from_secs(seconds.into()));
            println!(
                "PASS two verified downloads of {} bytes each over {:.1}s with {seconds} round trips per app",
                bodies[0].len(),
                start.elapsed().as_secs_f32()
            );
        }
    });
    assert!(Arc::ptr_eq(
        &transfers.0[0].lock().unwrap().0,
        &transfers.0[1].lock().unwrap().0
    ));
    println!(
        "PASS two simultaneous native transfers with independent responses on one NIC alongside two apps with six sockets and 300 grants each"
    );
}

#[test]
fn redirect_scope() {
    let from = "https://repo.test/catalog";
    assert_eq!(
        redirect(from, "/current", None).unwrap(),
        "https://repo.test/current"
    );
    for bad in [
        "http://repo.test/current",
        "//other.test/path",
        "https://repo.test@other.test/path",
        "https://repo.test.evil/path",
        "/\\other.test/path",
    ] {
        assert!(redirect(from, bad, None).is_err());
    }
    let file = "https://files.test/data";
    assert!(redirect(from, file, None).is_err());
    assert_eq!(redirect(from, file, Some("files.test")).unwrap(), file);
}

pub(super) fn bench_tls() -> Option<(u16, u16)> {
    let pair = std::env::var("QUARTZ_BENCH_TLS").ok()?;
    let (origin, port) = pair.split_once(',').expect("origin,tls");
    Some((origin.parse().unwrap(), port.parse().unwrap()))
}

pub(super) const WIRE: [&str; 4] = [
    "-netdev",
    "user,id=wire,ipv6=off",
    "-device",
    "virtio-net-pci,netdev=wire,disable-legacy=on",
];
