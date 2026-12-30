//! Socket and grant numbers are wire identifiers. Only live entries consume pool space.
#[path = "pool.rs"]
mod pool;
use core::mem::MaybeUninit;
use pool::{Item, Pool, Storage};
// Each live socket needs at least one Connection in the pool.
const SLOTS: usize = pool::BYTES / core::mem::size_of::<Connection>();
struct Entry<'a> {
    id: u32,
    grant: u32,
    socket: Option<Socket<'a>>,
}
struct Socket<'a> {
    conn: Item<'a, Connection<'a>>,
    #[cfg(tls)]
    _tls: Option<Item<'a, MaybeUninit<[u64; 4096]>>>,
}
use super::{ACK, Connection, FIN, Link, WOULD_BLOCK, word};
use crate::put;

#[path = "wire.rs"]
pub(super) mod wire;
use wire::*;

struct Client<'a> {
    input: u32,
    output: u32,
    pool: &'a Pool<'a>,
    grants: [Option<Item<'a, (u32, [u8; 260])>>; pool::UNITS],
    sockets: [Option<Entry<'a>>; SLOTS],
    packet: [u8; WIDE_SIZE],
    offset: usize,
    reply: bool,
}

impl<'a> Client<'a> {
    // Only the separately granted control stream can replace a destination.
    fn grant(&mut self, id: u32, route: &[u8]) -> Result<(), u8> {
        let old = self
            .grants
            .iter()
            .position(|r| r.as_ref().is_some_and(|x| x.0 == id));
        if route != [0; 260] {
            let name = &route[6..];
            let end = name.iter().position(|x| *x == 0).ok_or(30u8)?;
            if word(&route[4..]) == 0
                || name[end..].iter().any(|x| *x != 0)
                || (end == 0 && route[..4] == [0; 4])
            {
                return Err(30);
            }
            if end != 0 {
                crate::records::query(&mut [0; 512], &name[..end], 0)?;
            }
        }
        if let Some(i) = old {
            let r = self.grants[i].as_mut().unwrap();
            if r.1 == route {
                return Ok(());
            }
            for slot in &mut self.sockets {
                if let Some(entry) = slot
                    && entry.grant == id
                {
                    if let Some(c) = &mut entry.socket {
                        c.conn.finish()
                    }
                    *slot = None;
                }
            }
            if route == [0; 260] {
                self.grants[i] = None
            } else {
                r.1.copy_from_slice(route)
            }
        } else if route != [0; 260] {
            let spot = self.grants.iter_mut().find(|e| e.is_none()).ok_or(31u8)?;
            *spot = Some(self.pool.put((id, route.try_into().unwrap())).ok_or(31u8)?);
        }
        Ok(())
    }
    fn shutdown(&mut self, base: &Link) {
        for c in self
            .sockets
            .iter_mut()
            .flatten()
            .filter_map(|e| e.socket.as_mut())
        {
            c.conn.finish()
        }
        base.env.seal(self.input);
        base.env.seal(self.output);
    }
    fn command(
        &mut self,
        base: &Link<'a>,
        index: usize,
        epoch: u64,
        dns: &mut super::dns::Resolver<'a>,
        now: u64,
    ) -> Result<usize, u8> {
        let op = self.packet[0] & !WIDE;
        let h = header(self.packet[0]);
        let id = if h == 4 {
            self.packet[1] as u32
        } else {
            crate::seq(&self.packet[1..])
        };
        let len = word(&self.packet[h - 2..]) as usize;
        let data = &mut self.packet[h..h + 256];
        let slot = self
            .sockets
            .iter()
            .position(|s| s.as_ref().is_some_and(|e| e.id == id));
        if len > data.len()
            || !matches!(
                (op, len),
                (OPEN | RESOLVE, 0 | 1 | 4) | (READ | CLOSE, 0) | (WRITE, 1..=256)
            )
        {
            return Err(INVALID);
        }
        if op == OPEN || op == RESOLVE {
            if op == OPEN
                && slot.is_some_and(|i| self.sockets[i].as_ref().unwrap().socket.is_some())
            {
                return Err(INVALID);
            }
            let id_route = match len {
                0 => 0,
                1 => data[0] as u32,
                _ => crate::seq(data),
            };
            let route = &self
                .grants
                .iter()
                .flatten()
                .find(|r| r.0 == id_route)
                .ok_or(INVALID)?
                .1;
            let ip = super::destination(base, dns, index, route, now)?;
            if op == RESOLVE {
                data[..4].copy_from_slice(&ip);
                return Ok(4);
            }
            let i = slot
                .or_else(|| self.sockets.iter().position(Option::is_none))
                .or_else(|| {
                    self.sockets
                        .iter()
                        .position(|e| e.as_ref().is_some_and(|e| e.socket.is_none()))
                })
                .ok_or(FAILED)?;
            #[cfg(tls)]
            let mut tls = None;
            #[cfg(tls)]
            let mut link = base.clone();
            #[cfg(not(tls))]
            let link = base.clone();
            #[cfg(tls)]
            if route[6] != 0 {
                let mut buf = self
                    .pool
                    .put(MaybeUninit::<[u64; 4096]>::uninit())
                    .ok_or(FAILED)?;
                link.tls = buf.as_mut_ptr().cast();
                tls = Some(buf);
            }
            let c = Connection::open(&link, index, 0, route, ip, epoch + now / 1000, now)?;
            self.sockets[i] = Some(Entry {
                id,
                grant: id_route,
                socket: Some(Socket {
                    conn: self.pool.put(c).ok_or(FAILED)?,
                    #[cfg(tls)]
                    _tls: tls,
                }),
            });
            return Ok(0);
        }
        let slot = &mut self.sockets[slot.ok_or(CLOSED)?];
        let Some(c) = slot.as_mut().unwrap().socket.as_mut() else {
            *slot = None;
            return Err(FAILED);
        };
        if op == CLOSE {
            if c.conn.tx.len != 0 {
                if c.conn.link.closed {
                    *slot = None;
                    return Err(FAILED);
                }
                return Err(BUSY);
            }
            c.conn.finish();
            *slot = None;
            return Ok(0);
        }
        c.conn.io(op, len, data, now)
    }

    fn service(
        &mut self,
        base: &Link<'a>,
        index: usize,
        epoch: u64,
        dns: &mut super::dns::Resolver<'a>,
        now: u64,
    ) -> bool {
        // Finish at most one command and its reply before serving the next client.
        loop {
            let size = if self.offset == 0 && !self.reply {
                SIZE
            } else {
                header(self.packet[0]) + 256
            };
            let bytes = &mut self.packet[self.offset..size];
            let n = if self.reply {
                base.env.write(self.output, bytes)
            } else {
                base.env.read(self.input, bytes)
            };
            if n == WOULD_BLOCK {
                return true;
            }
            if n <= 0 {
                return false;
            }
            self.offset += n as usize;
            if self.offset == header(self.packet[0]) + 256 {
                self.offset = 0;
                self.reply = !self.reply;
                if self.reply {
                    let result = self.command(base, index, epoch, dns, now);
                    let n = result.unwrap_or(0);
                    let h = header(self.packet[0]);
                    self.packet[0] = (self.packet[0] & WIDE) | result.err().unwrap_or(0);
                    put(&mut self.packet[h - 2..], n as u16);
                    self.packet[h + n..].fill(0);
                    continue;
                }
            }
            return true;
        }
    }
}

impl<'a> Connection<'a> {
    pub(super) fn io(
        &mut self,
        op: u8,
        len: usize,
        data: &mut [u8],
        now: u64,
    ) -> Result<usize, u8> {
        if self.syn {
            return Err(BUSY);
        }
        #[cfg(tls)]
        if !self.link.tls.is_null() {
            return super::engine::application(self, op, len, data);
        }
        match op {
            WRITE if self.link.closed => Err(CLOSED),
            WRITE if self.tx.spare().len() < len => Err(BUSY),
            WRITE => {
                self.tx.spare()[..len].copy_from_slice(&data[..len]);
                self.enqueue(len, now).map_err(|_| FAILED)?;
                Ok(0)
            }
            READ if self.link.rx.len() > 0 => {
                let n = data.len().min(self.link.rx.len());
                data[..n].copy_from_slice(&self.link.rx.data()[..n]);
                self.link.consume(n).map_err(|_| FAILED)?;
                Ok(n)
            }
            READ if self.link.closed => Err(CLOSED),
            READ => Err(BUSY),
            _ => Err(INVALID),
        }
    }

    pub(super) fn finish(&mut self) {
        if !self.syn && !self.link.closed {
            if self.tx.len != 0 {
                let _ = self.link.tcp(crate::RST | ACK, &[]);
                return;
            }
            #[cfg(tls)]
            let n = super::engine::close_alert(self.link.tls, &mut self.tx.bytes[..1460]);
            #[cfg(not(tls))]
            let n = 0;
            let _ = self.link.tcp(FIN | ACK, &self.tx.bytes[..n]);
        }
    }
}

pub(super) fn serve<'a>(
    base: Link<'a>,
    slots: [Option<(u32, u32)>; 2],
    routes: &[u8],
    handle: u32,
) -> Result<(), u8> {
    let mut left = Storage(MaybeUninit::uninit());
    let mut right = Storage(MaybeUninit::uninit());
    let pools = [Pool::new(&mut left), Pool::new(&mut right)];
    let mut clients = [None, None];
    let read = |buf: &mut [u8]| {
        if base.env.read(handle, buf) == buf.len() as i32 {
            Ok(())
        } else {
            Err(30u8)
        }
    };
    let mut dns = super::dns::Resolver::new();
    for (i, slot) in slots.into_iter().enumerate() {
        let Some((input, output)) = slot else {
            continue;
        };
        let count = if routes.starts_with(b"QNG2") {
            let mut n = [0; 4];
            read(&mut n)?;
            u32::from_be_bytes(n) as usize
        } else if routes.starts_with(b"QNG1") {
            let mut n = [0];
            read(&mut n)?;
            n[0] as usize
        } else {
            1
        };

        let mut client = Client {
            input,
            output,
            pool: &pools[i],
            grants: [const { None }; pool::UNITS],
            sockets: [const { None }; SLOTS],
            packet: [0; WIDE_SIZE],
            offset: 0,
            reply: false,
        };
        for id in 0..count {
            let mut r = [0; 260];
            read(&mut r)?;
            if word(&r[4..]) == 0 {
                return Err(30);
            }
            client.grant(id as u32, &r)?;
        }
        clients[i] = Some(client);
    }
    if base.env.read(handle, &mut [0]) != 0 {
        return Err(30);
    }
    let epoch = u64::from_be_bytes(routes[4..12].try_into().unwrap());
    if epoch > 253402300799 {
        return Err(30);
    }

    let mut control = base.env.lookup(b"grants").map(|x| x.handle);
    let mut change = [0; 265];
    let start = if routes.starts_with(b"QNG2") { 5 } else { 2 };
    let mut used = 0;
    let mut frame = [0; 1514];
    let mut repo = base
        .env
        .lookup(b"repository")
        .map(|io| super::repository::Service::new(&base, io.handle, io.handle));
    if let Some(service) = &mut repo {
        service.start(&base)?;
    }
    while repo.is_some() || clients.iter().any(Option::is_some) {
        if let Some(handle) = control {
            match base.env.read(handle, &mut change[used..start + 260]) {
                WOULD_BLOCK => {}
                0 if used == 0 => control = None,
                n if n > 0 => {
                    used += n as usize;
                    if used == start + 260 {
                        let entry = clients.get_mut(change[0] as usize).ok_or(30u8)?;
                        if let Some(client) = entry {
                            let id = if start == 5 {
                                crate::seq(&change[1..])
                            } else {
                                change[1] as u32
                            };
                            match client.grant(id, &change[start..start + 260]) {
                                Ok(()) => {}
                                Err(31) => {
                                    client.shutdown(&base);
                                    *entry = None;
                                }
                                Err(e) => return Err(e),
                            }
                        }
                        used = 0;
                    }
                }
                _ => return Err(30),
            }
        }
        let n = base.env.read(base.nic, &mut frame);
        if n < 0 {
            return Err(32);
        }
        let now = base.now()?;
        dns.advance(&frame[..n as usize], now);
        if let Some(service) = &mut repo {
            match service.poll(&base, &mut dns, &frame[..n as usize], now) {
                Ok(true) => (),
                // A failed host output port belongs only to the repository.
                Ok(false) | Err(40) => repo = None,
                Err(code) => return Err(code),
            }
        }
        for (i, client) in clients.iter_mut().enumerate() {
            let Some(app) = client else { continue };
            for slot in app.sockets.iter_mut().flatten().map(|e| &mut e.socket) {
                let Some(c) = slot else { continue };
                let result = c.conn.drive(&frame[..n as usize], now);
                if result.is_err() {
                    c.conn.finish();
                    *slot = None
                }
            }
            if !app.service(&base, i, epoch, &mut dns, now) {
                app.shutdown(&base);
                *client = None;
            }
        }
    }
    Ok(())
}
