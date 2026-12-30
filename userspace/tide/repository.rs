//! Two trusted serial request lanes use the same resolver and sockets as apps.
use super::{Connection, Link, WOULD_BLOCK, channels::wire::*, dns::Resolver};
use crate::{PEER, http, seq, word};

// One decoded frame plus terminal records. While pending, keep driving
// both TCP connections but leave new body bytes under TCP flow control.
struct Output<'a> {
    env: &'a libquartz::Launch,
    handle: u32,
    bytes: [u8; 1514],
    used: usize,
    deadline: u64,
}
impl Output<'_> {
    fn send(&mut self, bytes: &[u8], now: u64) -> Result<(), u8> {
        if self.used == 0 {
            let n = self.env.write(self.handle, bytes);
            if n == bytes.len() as i32 {
                return Ok(());
            }
            if n != WOULD_BLOCK {
                return Err(40);
            }
            self.deadline = now + 2000;
        }
        let end = self.used + bytes.len();
        self.bytes
            .get_mut(self.used..end)
            .ok_or(40u8)?
            .copy_from_slice(bytes);
        self.used = end;
        Ok(())
    }
    fn flush(&mut self, now: u64) -> Result<(), u8> {
        if self.used != 0 {
            let n = self.env.write(self.handle, &self.bytes[..self.used]);
            if n == self.used as i32 {
                self.used = 0
            } else if n != WOULD_BLOCK || now >= self.deadline {
                return Err(40);
            }
        }
        Ok(())
    }
}

struct Request {
    route: [u8; 260],
    time: u64,
    packet: [u8; 1463],
    len: usize,
    lookup: bool,
    response: http::Response,
    sent: bool,
    reused: bool,
    deadline: u64,
}

impl Request {
    fn parse(lane: u8, msg: &[u8], now: u64) -> Result<Self, u8> {
        let header = msg.get(..9).ok_or(30u8)?;
        let port = word(header);
        let flags = header[8];
        if port == 0 || flags > 4 {
            return Err(30);
        }
        let mut rest = &msg[9..];
        let expected = if flags & 1 != 0 {
            let (hash, r) = rest.split_at_checked(32).ok_or(30u8)?;
            rest = r;
            Some(hash.try_into().unwrap())
        } else {
            None
        };
        let mut route = [0; 260];
        route[4..6].copy_from_slice(&header[..2]);
        let time = if flags & 2 != 0 {
            let (stamp, r) = rest.split_at_checked(8).ok_or(30u8)?;
            rest = r;
            u64::from_be_bytes(stamp.try_into().unwrap())
        } else {
            0
        };
        let lookup = flags == 4;
        let host = if lookup || flags & 2 != 0 {
            let (&len, r) = rest.split_first().ok_or(30u8)?;
            let (host, r) = r.split_at_checked(len as usize).ok_or(30u8)?;
            rest = r;
            crate::records::query(&mut [0; 512], host, 0)?;
            route[6..6 + host.len()].copy_from_slice(host);
            host
        } else {
            route[..4].copy_from_slice(&PEER);
            b"127.0.0.1"
        };
        if rest.len() != word(&header[6..]) as usize {
            return Err(30);
        }
        let mut packet = [0; 1463];
        let len = if lookup {
            0
        } else {
            http::request(&mut packet[3..], rest, host, port)?.len()
        };
        Ok(Self {
            route,
            time,
            packet,
            len,
            lookup,
            response: http::Response::new(seq(&header[2..]) as usize, lane, expected),
            sent: false,
            reused: false,
            deadline: now + 8000,
        })
    }
}

struct Lane<'a> {
    request: Option<Request>,
    connection: Option<Connection<'a>>,
    route: [u8; 260],
}

impl<'a> Lane<'a> {
    fn close(&mut self) {
        if let Some(mut c) = self.connection.take() {
            c.finish()
        }
    }
    fn step(
        &mut self,
        base: &Link<'a>,
        i: usize,
        dns: &mut Resolver<'a>,
        frame: &[u8],
        now: u64,
        output: &mut Output,
    ) -> Result<bool, u8> {
        if let Some(c) = &mut self.connection {
            c.drive(frame, now)?;
        }
        let Some(r) = &mut self.request else {
            if self.connection.as_ref().is_some_and(|c| c.link.closed) {
                self.close()
            }
            return Ok(false);
        };
        if output.used != 0 {
            return Ok(false);
        }
        if now >= r.deadline {
            return Err(35);
        }
        if r.lookup {
            let name = r.route[6..].split(|b| *b == 0).next().unwrap();
            let Some(ip) = dns.poll(base, i + 2, name, word(&r.route[4..]), now)? else {
                return Ok(false);
            };
            let [a, b, c, d] = ip;
            output.send(&[i as u8, 0, 4, a, b, c, d], now)?;
            r.response.sent = 4;
            return Ok(true);
        }
        if self.connection.is_none() {
            let ip = match super::destination(base, dns, i + 2, &r.route, now) {
                Ok(ip) => ip,
                Err(BUSY) => return Ok(false),
                Err(_) => return Err(44),
            };

            self.connection =
                Some(Connection::open(base, 2, i, &r.route, ip, r.time, now).map_err(|_| 45u8)?);
            self.route = r.route;
            return Ok(false);
        }
        let c = self.connection.as_mut().unwrap();
        if !r.sent {
            match c.io(WRITE, r.len, &mut r.packet[3..], now) {
                Ok(_) => {
                    r.sent = true;
                    r.deadline = now + 4000;
                }
                Err(BUSY) => return Ok(false),
                Err(_) => return Err(36),
            }
        }
        // The first successful read retires the GET. Until then a stale
        // keep-alive connection can retry with the original bytes.
        loop {
            match c.io(READ, 0, &mut r.packet[3..], now) {
                Ok(n) => {
                    r.deadline = now + 4000;
                    let len = r.response.push(&mut r.packet[..3 + n])?;
                    if len != 0 {
                        output.send(&r.packet[..len], now)?;
                    }
                    if r.response.body.complete() || output.used != 0 {
                        return Ok(r.response.body.complete());
                    }
                }
                Err(BUSY) => return Ok(false),
                Err(_) => return Err(41),
            }
        }
    }
}

pub(super) struct Service<'a> {
    input: u32,
    output: Output<'a>,
    first: usize,
    lanes: [Lane<'a>; 2],
    msg: [u8; 1664],
    used: usize,
}
impl<'a> Service<'a> {
    pub(super) fn new(base: &Link<'a>, input: u32, output: u32) -> Self {
        Self {
            input,
            output: Output {
                env: base.env,
                handle: output,
                bytes: [0; 1514],
                used: 0,
                deadline: 0,
            },
            first: 0,
            lanes: core::array::from_fn(|_| Lane {
                request: None,
                connection: None,
                route: [0; 260],
            }),
            msg: [0; 1664],
            used: 0,
        }
    }
    pub(super) fn start(&mut self, base: &Link) -> Result<(), u8> {
        self.output.send(b"T4", base.now()?)
    }
    pub(super) fn poll(
        &mut self,
        base: &Link<'a>,
        dns: &mut Resolver<'a>,
        frame: &[u8],
        now: u64,
    ) -> Result<bool, u8> {
        let env = base.env;
        let output = &mut self.output;
        output.flush(now)?;
        let msg = &mut self.msg;
        let lanes = &mut self.lanes;
        let end = if self.used < 3 {
            3
        } else {
            3 + word(&msg[1..]) as usize
        };
        let n = if output.used == 0 {
            env.read(self.input, msg.get_mut(self.used..end).ok_or(30u8)?)
        } else {
            WOULD_BLOCK
        };
        if n > 0 {
            self.used += n as usize;
            if self.used == 3 && word(&msg[1..]) == 0 {
                return Ok(false);
            }
            if self.used == end && end > 3 {
                let lane = lanes.get_mut(msg[0] as usize).ok_or(30u8)?;
                if lane.request.is_some() {
                    return Err(30);
                }
                match Request::parse(msg[0], &msg[3..end], now) {
                    Ok(mut r) => {
                        if r.lookup || r.route != lane.route {
                            lane.close()
                        }
                        r.reused = lane.connection.is_some();
                        lane.request = Some(r);
                    }
                    Err(code) => {
                        output.send(&[msg[0], 0, 0, code, 0, 0, 0, 0], now)?;
                    }
                }
                self.used = 0;
            }
        } else if n != WOULD_BLOCK {
            return Err(30);
        }
        // Give the other lane first use of the port after a blocked write.
        let first = self.first;
        for i in [first, first ^ 1] {
            let lane = &mut lanes[i];
            if output.used == 0 {
                self.first = i ^ 1;
            }
            let result = lane.step(base, i, dns, frame, now, output);
            if matches!(result, Ok(false)) {
                continue;
            }
            let Some(mut r) = lane.request.take() else {
                lane.close();
                continue;
            };
            let mut code = result.err().unwrap_or(0);
            if matches!(code, 35 | 36 | 41)
                && r.reused
                && r.route[6] == 0
                && r.response.body.untouched()
            {
                lane.close();
                r.reused = false;
                r.sent = false;
                r.deadline = now + 4000;
                lane.request = Some(r);
                continue;
            }
            if code == 0
                && r.response
                    .digest
                    .is_some_and(|(expected, hash)| hash.finish() != expected)
            {
                code = 42
            }
            if code != 0
                || !r.response.body.reusable
                || lane.connection.as_ref().is_some_and(|c| c.link.closed)
            {
                lane.close()
            }
            if code == 47 {
                if let Some(target) = r.response.body.location().filter(|_| r.route[6] != 0) {
                    let [a, b] = (0x8000 | target.len() as u16).to_be_bytes();
                    output.send(&[i as u8, a, b], now)?;
                    output.send(target, now)?;
                    continue;
                }
                code = 38;
            }
            let [a, b, c, d] = r.response.sent.to_be_bytes();
            output.send(&[i as u8, 0, 0, code, a, b, c, d], now)?;
        }

        Ok(true)
    }
}
pub(crate) fn serve(base: Link, input: u32, output: u32) -> Result<(), u8> {
    let mut service = Service::new(&base, input, output);
    service.start(&base)?;
    let mut dns = Resolver::new();
    let mut frame = [0; 1514];
    loop {
        let n = base.env.read(base.nic, &mut frame);
        if n < 0 {
            return Err(32);
        }
        let now = base.now()?;
        let frame = &frame[..n as usize];
        dns.advance(frame, now);
        if !service.poll(&base, &mut dns, frame, now)? {
            return Ok(());
        }
    }
}
