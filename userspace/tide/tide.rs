//! Tide owns the Ethernet link. Applications receive scoped streams.
#![no_std]
#![no_main]
use libquartz::Launch;
mod body;
mod gateway;
mod http;
mod ports;
mod receive;
mod records;
#[cfg(tls)]
mod secure;
#[path = "../gem/sha.rs"]
mod sha;
mod transmit;

const LOCAL: [u8; 4] = [10, 0, 2, 15];
const PEER: [u8; 4] = [10, 0, 2, 2];
const PORT: u16 = 32000;

const FIN: u8 = 1;
const SYN: u8 = 2;
const RST: u8 = 4;
const PSH: u8 = 8;
const ACK: u8 = 16;

fn word(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}
fn put(b: &mut [u8], n: u16) {
    b[..2].copy_from_slice(&n.to_be_bytes())
}
fn seq(b: &[u8]) -> u32 {
    u32::from_be_bytes(b[..4].try_into().unwrap())
}
fn checksum(bytes: &[u8], seed: u32) -> u16 {
    // A 32-bit word folds to the same two Internet checksum terms.
    let (words, tail) = bytes.as_chunks::<4>();
    let mut sum = u64::from(seed);
    for &word in words {
        sum += u64::from(u32::from_be_bytes(word));
    }
    let mut rest = [0; 4];
    rest[..tail.len()].copy_from_slice(tail);
    sum += u64::from(u32::from_be_bytes(rest));
    while sum > 65535 {
        sum = (sum & 65535) + (sum >> 16)
    }
    !(sum as u16)
}
fn pseudo(remote: [u8; 4], protocol: u32, len: usize) -> u32 {
    protocol
        + len as u32
        + [LOCAL, remote]
            .iter()
            .map(|ip| u32::from(word(ip)) + u32::from(word(&ip[2..])))
            .sum::<u32>()
}

#[derive(Clone)]
struct Link<'a> {
    env: &'a Launch,
    ports: &'a ports::Ports,
    #[cfg(tls)]
    tls: *mut core::ffi::c_void,
    nic: u32,
    clock: u32,
    mac: [u8; 6],
    peer: [u8; 6],
    port: u16,
    remote: [u8; 4],
    local: u16,
    rx: receive::Receive,
    closed: bool,
    next: u32,
    ack: u32,
    id: u16,
}
impl Link<'_> {
    fn now(&self) -> Result<u64, u8> {
        let mut bytes = [0; 8];
        if self.env.read(self.clock, &mut bytes) != 8 {
            return Err(48);
        }
        let now = u64::from_le_bytes(bytes);
        self.ports.tick(now);
        Ok(now)
    }

    // Unrelated frames never extend the caller's deadline.
    fn receive(&self, frame: &mut [u8; 1514], until: u64) -> Result<Option<usize>, u8> {
        while self.now()? < until {
            match self.env.read(self.nic, frame) {
                0 => continue,
                n if n > 0 => return Ok(Some(n as usize)),
                _ => return Err(32),
            }
        }
        Ok(None)
    }

    fn send(&self, frame: &[u8]) -> Result<(), u8> {
        let mut until = None;
        loop {
            match self.env.write(self.nic, frame) {
                n if n == frame.len() as i32 => return Ok(()),
                libquartz::WOULD_BLOCK => {
                    let now = self.now()?;
                    if now >= *until.get_or_insert(now + 500) {
                        return Err(32);
                    }
                }
                _ => return Err(32),
            }
        }
    }
    fn arp(&mut self) -> Result<(), u8> {
        let mut request = [0; 60];
        request[..6].fill(255);
        request[6..12].copy_from_slice(&self.mac);
        request[12..22].copy_from_slice(&[8, 6, 0, 1, 8, 0, 6, 4, 0, 1]);
        request[22..28].copy_from_slice(&self.mac);
        request[28..32].copy_from_slice(&LOCAL);
        request[38..42].copy_from_slice(&PEER);
        let mut frame = [0; 1514];
        for _ in 0..3 {
            self.send(&request)?;
            let until = self.now()? + 300;
            while let Some(n) = self.receive(&mut frame, until)? {
                if n >= 42
                    && frame[12..22] == [8, 6, 0, 1, 8, 0, 6, 4, 0, 2]
                    && frame[28..32] == PEER
                    && frame[38..42] == LOCAL
                    && frame[32..38] == self.mac
                {
                    self.peer.copy_from_slice(&frame[22..28]);
                    return Ok(());
                }
            }
        }
        Err(33)
    }
    fn ip(&mut self, packet: &mut [u8], ip_to: [u8; 4], protocol: u8, size: usize) {
        packet[..6].copy_from_slice(&self.peer);
        packet[6..12].copy_from_slice(&self.mac);
        packet[12] = 8;
        let ip = &mut packet[14..];
        ip[0] = 0x45;
        put(&mut ip[2..], (20 + size) as u16);
        self.id = self.id.wrapping_add(1);
        put(&mut ip[4..], self.id);
        ip[6] = 64;
        ip[8] = 64;
        ip[9] = protocol;
        ip[12..16].copy_from_slice(&LOCAL);
        ip[16..20].copy_from_slice(&ip_to);
        let check = checksum(&ip[..20], 0);
        put(&mut ip[10..], check);
    }
    fn consume(&mut self, n: usize) -> Result<(), u8> {
        if self.rx.consume(n) && !self.closed {
            self.tcp(ACK, &[])?;
        }
        Ok(())
    }
    fn tcp(&mut self, flags: u8, data: &[u8]) -> Result<(), u8> {
        if data.is_empty() {
            self.send_tcp(&mut [0; 60], self.next, flags, data)
        } else {
            self.send_tcp(&mut [0; 1514], self.next, flags, data)
        }
    }
    fn send_tcp(
        &mut self,
        packet: &mut [u8],
        sequence: u32,
        flags: u8,
        data: &[u8],
    ) -> Result<(), u8> {
        self.ip(packet, self.remote, 6, 20 + data.len());
        let t = &mut packet[34..54 + data.len()];
        put(t, self.local);
        put(&mut t[2..], self.port);
        t[4..8].copy_from_slice(&sequence.to_be_bytes());
        t[8..12].copy_from_slice(&self.ack.to_be_bytes());
        t[12] = 80;
        t[13] = flags;
        put(&mut t[14..], self.rx.window());
        t[20..].copy_from_slice(data);
        let check = checksum(t, pseudo(self.remote, 6, t.len()));
        put(&mut t[16..], check);
        self.send(&packet[..(54 + data.len()).max(60)])
    }
    fn segment<'a>(&self, frame: &'a [u8]) -> Option<&'a [u8]> {
        // Fixed IPv4 header below. Reject other sockets before checking addresses.
        if frame.len() < 54
            || word(&frame[36..]) != self.local
            || frame[..6] != self.mac
            || frame[6..12] != self.peer
            || word(&frame[12..]) != 0x800
        {
            return None;
        }
        let ip = &frame[14..];
        if ip[0] != 0x45
            || ip[9] != 6
            || ip[12..16] != self.remote
            || ip[16..20] != LOCAL
            || word(&ip[6..]) & 0x3fff != 0
        {
            return None;
        }
        let t = ip.get(20..word(&ip[2..]) as usize)?;
        if t.len() < 20
            || word(t) != self.port
            || checksum(&ip[..20], 0) != 0
            || checksum(t, pseudo(self.remote, 6, t.len())) != 0
        {
            return None;
        }
        Some(t)
    }
    // Process one segment without waiting for this particular connection.
    fn accept(&mut self, frame: &[u8], syn: bool, tx: &mut transmit::Transmit) -> Result<bool, u8> {
        let want = self.next.wrapping_add(u32::from(syn));
        let Some(t) = self.segment(frame) else {
            return Ok(false);
        };
        let at = usize::from(t[12] >> 4) * 4;
        if at < 20 || at > t.len() {
            return Ok(false);
        }
        if t[13] & RST != 0 {
            if (syn && t[13] & ACK != 0 && seq(&t[8..]) == want)
                || (!syn && seq(&t[4..]) == self.ack)
            {
                return Err(36);
            }
            return Ok(false);
        }
        if t[13] & (SYN | ACK) != if syn { SYN | ACK } else { ACK } {
            return Ok(false);
        }
        let received = seq(&t[4..]);
        if !syn && self.ack.wrapping_sub(received) as usize > t.len() - at {
            self.tcp(ACK, &[])?;
            return Ok(false);
        }
        if !tx.acknowledge(want, seq(&t[8..]), word(&t[14..])) {
            return Ok(false);
        }
        if syn {
            self.next = want;
            self.ack = received.wrapping_add(1);
            self.tcp(ACK, &[])?;
            return Ok(true);
        }
        let data = &t[at..];
        let fin = t[13] & FIN != 0;
        if !data.is_empty() || fin {
            let before = self.ack;
            self.closed = self.rx.push(&mut self.ack, received, data, fin);
            if self.ack == before {
                self.tcp(ACK, &[])?;
                return Ok(false);
            }
            self.tcp(if self.closed { FIN | ACK } else { ACK }, &[])?;
            return Ok(true);
        }
        Ok(true)
    }
}

// DNS transaction IDs and TLS seeds use fresh hardware randomness.
fn random() -> Result<u64, u8> {
    use core::arch::x86_64::{__cpuid, _rdrand64_step};
    let mut n = 0;
    unsafe {
        if __cpuid(1).ecx & (1 << 30) != 0 && (0..10).any(|_| _rdrand64_step(&mut n) == 1) {
            return Ok(n);
        }
    }
    Err(44)
}
fn run(env: &Launch, _tls: *mut core::ffi::c_void) -> Result<(), u8> {
    let handle = |role: &[u8]| env.lookup(role).map(|b| b.handle).ok_or(30u8);
    let nic = handle(b"nic")?;
    let ports = ports::Ports::new();
    let mut link = Link {
        ports: &ports,
        env,
        nic,
        #[cfg(tls)]
        tls: _tls,
        clock: handle(b"clock")?,
        port: 0,
        local: 0,
        remote: PEER,
        rx: receive::Receive::new(),
        closed: false,
        mac: [0; 6],
        peer: [0; 6],
        next: 0,
        ack: 0,
        id: 0,
    };
    if env.read(nic, &mut link.mac) != 6 {
        return Err(31);
    }
    link.arp()?;
    if let Some(routes) = env.lookup(b"routes") {
        return gateway::serve(link, routes.handle);
    }
    let input = handle(b"request")?;
    let output = handle(b"response")?;
    gateway::repository::serve(link, input, output)
}
#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    #[cfg(tls)]
    let status = unsafe { secure::with_tls((env as *const Launch).cast(), 2) as u8 };
    #[cfg(not(tls))]
    let status = run(env, core::ptr::null_mut()).err().unwrap_or(0);
    (env.exit)(status)
}

#[cfg(tls)]
#[unsafe(no_mangle)]
extern "C" fn tide_session(env: &Launch, tls: *mut core::ffi::c_void) -> i32 {
    i32::from(run(env, tls).err().unwrap_or(0))
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
