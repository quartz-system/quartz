//! One pending lookup per client, with a shared positive cache and TCP fallback.
use super::{Connection, Link, word};
use crate::{
    LOCAL, PEER, checksum, pseudo, put,
    records::{answer, query, truncated},
};
const DNS: [u8; 4] = [10, 0, 2, 3];

#[derive(Clone, Copy)]
struct Cache {
    name: [u8; 254],
    port: u16,
    ip: [u8; 4],
    expires: u64,
}
pub(super) struct Resolver<'a> {
    active: [Option<Query<'a>>; 4],
    cache: [Cache; 4],
    result: [Option<([u8; 254], u16, u64, Result<[u8; 4], u8>)>; 4],
}
impl<'a> Resolver<'a> {
    pub fn new() -> Self {
        Self {
            active: [const { None }; 4],
            cache: [Cache {
                name: [0; 254],
                port: 0,
                ip: [0; 4],
                expires: 0,
            }; 4],
            result: [const { None }; 4],
        }
    }
    pub fn poll(
        &mut self,
        base: &Link<'a>,
        i: usize,
        name: &[u8],
        port: u16,
        now: u64,
    ) -> Result<Option<[u8; 4]>, u8> {
        if name.len() > 253 || name.contains(&0) {
            return Err(43);
        }
        let mut key = [0; 254];
        key[..name.len()].copy_from_slice(name);
        if let Some((host, p, ready, r)) = self.result[i].take() {
            if key == host && port == p && now <= ready + 100 {
                return r.map(Some);
            }
        }
        if let Some(hit) = self
            .cache
            .iter()
            .find(|x| x.expires > now && x.name == key && x.port == port)
        {
            return Ok(Some(hit.ip));
        }
        if self.active[i].is_some()
            || self
                .active
                .iter()
                .flatten()
                .any(|x| x.name == key && x.tcp.link.port == port)
        {
            return Ok(None);
        }
        let mut q = [0; 512];
        let random = crate::random()?;
        let size = query(&mut q, name, random as u16)?;
        let mut link = base.clone();
        link.port = port;
        link.remote = if port == 53 { DNS } else { PEER };

        #[cfg(tls)]
        {
            link.tls = core::ptr::null_mut();
        }
        self.active[i] = Some(Query {
            name: key,
            tcp: Connection::new(link, now),
            source: 49152 + ((random >> 16) as u16 % 16384),
            q,
            size,
            tries: 0,
            retry: 0,
            buf: [0; 4098],
            used: 0,
            sent: false,
        });
        Ok(None)
    }
    pub fn advance(&mut self, frame: &[u8], now: u64) {
        for i in 0..self.active.len() {
            let Some(q) = self.active[i].as_mut() else {
                continue;
            };
            let result = match q.step(frame, now) {
                Ok(None) => continue,
                Ok(Some((ip, ttl))) => {
                    self.cache[i] = Cache {
                        name: q.name,
                        port: q.tcp.link.port,
                        ip,
                        expires: now + u64::from(ttl.min(60)) * 1000,
                    };
                    Ok(ip)
                }
                Err(_) => Err(44),
            };
            if q.tries == 4 {
                q.tcp.finish()
            }
            self.result[i] = Some((q.name, q.tcp.link.port, now, result));
            self.active[i] = None;
        }
    }
}

struct Query<'a> {
    name: [u8; 254],
    tcp: Connection<'a>,
    source: u16,
    q: [u8; 512],
    size: usize,
    tries: usize,
    retry: u64,
    buf: [u8; 4098],
    used: usize,
    sent: bool,
}
impl Query<'_> {
    fn send(&mut self) -> Result<(), u8> {
        let (server, port, size, q) =
            (self.tcp.link.remote, self.tcp.link.port, self.size, &self.q);
        let mut packet = [0; 554];
        let source = self.source;
        self.tcp.link.ip(&mut packet, server, 17, 8 + size);
        let udp = &mut packet[34..42 + size];
        put(udp, source);
        put(&mut udp[2..], port);
        put(&mut udp[4..], (size + 8) as u16);
        udp[8..].copy_from_slice(&q[..size]);
        let sum = checksum(udp, pseudo(server, 17, udp.len()));
        put(&mut udp[6..], if sum == 0 { 65535 } else { sum });

        self.tcp.link.send(&packet[..42 + size])
    }
    fn packet<'b>(&self, frame: &'b [u8]) -> Option<&'b [u8]> {
        let (n, server, port, source) = (
            frame.len(),
            self.tcp.link.remote,
            self.tcp.link.port,
            self.source,
        );
        if n < 42 || frame[..6] != self.tcp.link.mac || word(&frame[12..]) != 0x800 {
            return None;
        }
        let ip = &frame[14..n];
        if ip[0] != 69
            || ip[9] != 17
            || ip[12..16] != server
            || ip[16..20] != LOCAL
            || word(&ip[6..]) & 0x3fff != 0
            || checksum(&ip[..20], 0) != 0
        {
            return None;
        }
        let Some(udp) = ip.get(20..word(&ip[2..]) as usize) else {
            return None;
        };
        if udp.len() < 8
            || word(udp) != port
            || word(&udp[2..]) != source
            || word(&udp[4..]) as usize != udp.len()
            || (word(&udp[6..]) != 0 && checksum(udp, pseudo(server, 17, udp.len())) != 0)
        {
            return None;
        }

        Some(&udp[8..])
    }
    fn step(&mut self, frame: &[u8], now: u64) -> Result<Option<([u8; 4], u32)>, u8> {
        if self.tries < 4 {
            if let Some(reply) = self.packet(frame) {
                if truncated(reply, &self.q[..self.size]) {
                    self.tries = 3;
                    self.retry = 0
                } else if let Some(pair) = answer(reply, &self.q[..self.size]) {
                    return Ok(Some(pair));
                }
            }
            if now < self.retry {
                return Ok(None);
            }
            if self.tries < 3 {
                self.send()?;
                self.retry = now + (300 << self.tries);
                self.tries += 1;
                return Ok(None);
            }
            self.tcp.link.local = self.tcp.link.ports.take(3).ok_or(44u8)?;
            self.tries = 4;
            self.tcp.deadline = now + 4000;
        }
        if now >= self.tcp.deadline {
            return Err(44);
        }
        let c = &mut self.tcp;
        c.advance(frame, now)?;
        if !c.syn && !self.sent {
            put(&mut c.tx.bytes, self.size as u16);
            c.tx.bytes[2..2 + self.size].copy_from_slice(&self.q[..self.size]);
            c.enqueue(self.size + 2, now)?;
            self.sent = true;
        }
        let link = &mut c.link;
        let end = self.used + link.rx.len();
        self.buf
            .get_mut(self.used..end)
            .ok_or(44u8)?
            .copy_from_slice(link.rx.data());
        self.used = end;
        link.consume(link.rx.len())?;
        if end >= 2 {
            let size = word(&self.buf) as usize + 2;
            if size > self.buf.len() || end > size {
                return Err(44);
            }
            if size == end {
                return answer(&self.buf[2..end], &self.q[..self.size])
                    .map(Some)
                    .ok_or(44);
            }
        }
        if link.closed { Err(44) } else { Ok(None) }
    }
}
