//! One scoped stream pair per TCP connection. Only Tide sees Ethernet.
use super::{ACK, FIN, Link, PORT, PSH, SYN, word};
use crate::transmit::Transmit;
use libquartz::WOULD_BLOCK;
#[path = "channels.rs"]
mod channels;
#[path = "dns.rs"]
mod dns;
#[path = "repository.rs"]
pub(super) mod repository;
use channels::wire::{BUSY, FAILED};

fn destination<'a>(
    base: &Link<'a>,
    dns: &mut dns::Resolver<'a>,
    index: usize,
    route: &[u8],
    now: u64,
) -> Result<[u8; 4], u8> {
    let ip: [u8; 4] = route[..4].try_into().unwrap();
    if ip != [0; 4] {
        return Ok(ip);
    }
    let name = route[6..].split(|b| *b == 0).next().unwrap();
    if name == b"localhost" {
        return Ok(crate::PEER);
    }
    dns.poll(base, index, name, 53, now)
        .map_err(|_| FAILED)?
        .ok_or(BUSY)
}
#[cfg(tls)]
#[path = "engine.rs"]
mod engine;

struct Connection<'a> {
    link: Link<'a>,
    input: u32,
    output: u32,
    tx: Transmit,
    syn: bool,
    #[cfg(tls)]
    handshake_until: u64,
    retry: u64,
    deadline: u64,
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        self.link.ports.release(self.link.local, self.retry != 0)
    }
}
impl<'a> Connection<'a> {
    fn new(mut link: Link<'a>, now: u64) -> Self {
        link.next = crate::random().unwrap_or(now) as u32;
        Self {
            #[cfg(tls)]
            handshake_until: if link.tls.is_null() { 0 } else { now + 15000 },
            link,
            input: 0,
            output: 0,
            tx: Transmit::new(),
            syn: true,
            retry: 0,
            deadline: now + 4000,
        }
    }
    fn open(
        base: &Link<'a>,
        lane: usize,
        _id: usize,
        route: &[u8],
        ip: [u8; 4],
        _time: u64,
        now: u64,
    ) -> Result<Self, u8> {
        let mut link = base.clone();

        link.remote = ip;
        link.port = word(&route[4..]);
        if route[6] != 0 {
            #[cfg(not(tls))]
            return Err(FAILED);
            #[cfg(tls)]
            engine::open(&mut link, _id, &route[6..], _time)?;
        } else {
            #[cfg(tls)]
            {
                link.tls = core::ptr::null_mut();
            }
        }
        link.local = link.ports.take(lane).ok_or(BUSY)?;
        Ok(Self::new(link, now))
    }
    fn drive(&mut self, frame: &[u8], now: u64) -> Result<(), u8> {
        self.advance(frame, now)?;
        #[cfg(tls)]
        engine::pump(self, now)?;
        Ok(())
    }
    fn advance(&mut self, frame: &[u8], now: u64) -> Result<(), u8> {
        if self.link.closed {
            return Ok(());
        }
        if (self.syn || self.tx.len != 0) && now >= self.deadline {
            return Err(36);
        }
        let before = self.tx.len;
        if self.link.accept(frame, self.syn, &mut self.tx)? {
            self.syn = false;
        }
        if self.link.closed {
            return Ok(());
        }
        if self.syn {
            if now >= self.retry {
                self.link.tcp(SYN, &[])?;
                self.retry = now + 500;
            }
            return Ok(());
        }
        if self.tx.len < before {
            self.deadline = now + 4000;
            self.retry = now + 500;
        }
        if self.tx.len != 0 && now >= self.retry {
            let (seq, data) = self.tx.retry(&mut self.link.next);
            self.link.send_tcp(&mut [0; 1514], seq, PSH | ACK, data)?;
            self.retry = now + 500;
        }
        self.transmit()
    }
    // Commit bytes already copied into spare space. Extra writes cannot
    // extend a stalled peer's deadline.
    fn enqueue(&mut self, n: usize, now: u64) -> Result<(), u8> {
        if self.tx.len == 0 {
            self.deadline = now + 4000;
            self.retry = now + 500;
        }
        self.tx.len += n;
        self.transmit()
    }
    fn transmit(&mut self) -> Result<(), u8> {
        while let Some((seq, data)) = self.tx.segment(&mut self.link.next) {
            self.link.send_tcp(&mut [0; 1514], seq, PSH | ACK, data)?;
        }
        Ok(())
    }
    fn step(&mut self, frame: &[u8], now: u64) -> Result<bool, u8> {
        self.advance(frame, now)?;
        let link = &mut self.link;
        if link.rx.len() > 0 {
            match link.env.write(self.output, link.rx.data()) {
                WOULD_BLOCK => {}
                n if n > 0 => {
                    link.consume(n as usize)?;
                }
                _ => return Err(36),
            }
        }
        if link.closed {
            return Ok(link.rx.len() != 0);
        }
        if !self.syn && !self.tx.spare().is_empty() {
            match link.env.read(self.input, self.tx.spare()) {
                WOULD_BLOCK => return Ok(true),
                0 if self.tx.len != 0 => return Ok(true),
                0 => {
                    link.tcp(FIN | ACK, &[])?;
                    return Ok(false);
                }
                n if n > 0 => self.enqueue(n as usize, now)?,
                _ => return Err(36),
            }
        }
        Ok(true)
    }
}

pub(super) fn serve(base: Link, routes: u32) -> Result<(), u8> {
    let env = base.env;
    let mut bytes = [0; 12];
    let mut slots = [None, None];
    let mut count = 0;
    for (index, (rx, tx)) in [
        (b"left".as_slice(), b"left-out".as_slice()),
        (b"right", b"right-out"),
    ]
    .into_iter()
    .enumerate()
    {
        match (env.lookup(rx), env.lookup(tx)) {
            (None, None) => continue,
            (Some(input), Some(output)) => {
                slots[index] = Some((input.handle, output.handle));
                count += 1;
            }
            _ => return Err(30),
        }
    }
    let size = env.read(routes, &mut bytes);
    if (size == 12 && &bytes[..4] == b"QNET")
        || (size >= 12 && matches!(&bytes[..4], b"QNG1" | b"QNG2"))
    {
        return channels::serve(base, slots, &bytes, routes);
    }
    if size != count * 6 || env.read(routes, &mut [0]) != 0 {
        return Err(30);
    }
    streams(base, slots, &bytes[..size as usize])
}

// Keep the fixed-route sockets off the multiplexed service's stack.
#[inline(never)]
fn streams(base: Link, pairs: [Option<(u32, u32)>; 2], routes: &[u8]) -> Result<(), u8> {
    let env = base.env;
    let mut slots = [None, None];
    let mut routes = routes.chunks_exact(6);
    for (i, pair) in pairs.into_iter().enumerate() {
        let Some((input, output)) = pair else {
            continue;
        };
        let route = routes.next().ok_or(30u8)?;
        let mut link = base.clone();
        link.local = PORT + i as u16 + 1;
        #[cfg(tls)]
        {
            link.tls = core::ptr::null_mut();
        }
        link.remote.copy_from_slice(&route[..4]);
        link.port = word(&route[4..]);
        if link.port == 0 {
            return Err(30);
        }
        let mut c = Connection::new(link, base.now()?);
        c.input = input;
        c.output = output;
        slots[i] = Some(c);
    }
    let mut frame = [0; 1514];
    let mut n = 0;
    loop {
        let now = base.now()?;
        for slot in &mut slots {
            let Some(c) = slot else { continue };
            if c.step(&frame[..n], now) != Ok(true) {
                env.seal(c.input);
                env.seal(c.output);
                *slot = None;
            }
        }
        if slots.iter().all(Option::is_none) {
            return Ok(());
        }
        n = env
            .read(base.nic, &mut frame)
            .try_into()
            .map_err(|_| 32u8)?;
    }
}
