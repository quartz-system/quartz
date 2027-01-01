// Private loopback plus an optional, explicitly bound UDP peer.
// Cooperative scheduling only switches at explicit waits.
#![allow(unsafe_op_in_unsafe_fn)]
use super::{
    heap::{free, malloc},
    io::milliseconds,
    threads::{quartz_errno, thrd_yield},
};
use core::ptr::{copy_nonoverlapping as copy, null_mut};

const BAD: i32 = 9;
const AGAIN: i32 = 11;
const INVALID: i32 = 22;
const FAMILY: i32 = 97;
const UNREACH: i32 = 101;
pub(super) fn fail(code: i32) -> i32 {
    unsafe { *quartz_errno() = code };
    -1
}
#[unsafe(no_mangle)]
extern "C" fn strerror(e: i32) -> *const i8 {
    match e {
        BAD => c"Bad descriptor",
        AGAIN => c"Would block",
        INVALID => c"Invalid argument",
        FAMILY => c"Unsupported address family",
        UNREACH => c"Network unreachable",
        98 => c"Address in use",
        99 => c"Address unavailable",
        12 => c"Out of memory",
        93 => c"Protocol not supported",
        90 => c"Message too large",
        0 => c"Success",
        _ => c"Socket error",
    }
    .as_ptr()
}
#[repr(C, align(4))]
#[derive(Clone, Copy, Default)]
struct Address {
    family: u16,
    port: u16,
    bytes: [u8; 24],
}
impl Address {
    fn len(self) -> u32 {
        if self.family == 2 { 16 } else { 28 }
    }
    fn ip(&self) -> &[u8] {
        if self.family == 2 {
            &self.bytes[..4]
        } else {
            &self.bytes[4..20]
        }
    }
    fn local(&self) -> bool {
        self.ip() == [127, 0, 0, 1] || self.ip() == core::net::Ipv6Addr::LOCALHOST.octets()
    }
    fn loopback(&mut self) {
        if self.family == 2 {
            self.bytes[..4].copy_from_slice(&[127, 0, 0, 1])
        } else {
            self.bytes[19] = 1
        }
    }
    unsafe fn read(p: *const u8, len: u32) -> Result<Self, i32> {
        if p.is_null() || len < 2 {
            return Err(INVALID);
        }
        let mut a = Self {
            family: p.cast::<u16>().read_unaligned(),
            ..Self::default()
        };
        if !matches!(a.family, 2 | 10) {
            return Err(FAMILY);
        }
        if len < a.len() {
            return Err(INVALID);
        }
        // sockaddr_in padding may be uninitialized in C.
        a.port = p.add(2).cast::<u16>().read_unaligned();
        if a.family == 2 {
            copy(p.add(4), a.bytes.as_mut_ptr(), 4)
        } else {
            copy(p.add(8), a.bytes.as_mut_ptr().add(4), 16)
        }
        Ok(a)
    }
    unsafe fn put(&self, p: *mut u8, len: *mut u32) {
        copy(
            (self as *const Self).cast(),
            p,
            (*len).min(self.len()) as usize,
        );
        *len = self.len();
    }
}
struct Packet {
    next: *mut Packet,
    from: Address,
    len: usize,
}
struct Socket {
    address: Address,
    peer: Option<Address>,
    remote: Option<(u32, Address, bool)>,
    nonblock: bool,
    head: *mut Packet,
    tail: *mut Packet,
    queued: usize,
}
static mut TABLE: [*mut Socket; 1024] = [null_mut(); 1024];
unsafe fn lookup(fd: i32) -> *mut Socket {
    if !(3..1024).contains(&fd) {
        null_mut()
    } else {
        TABLE[fd as usize]
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn socket(family: i32, kind: i32, protocol: i32) -> i32 {
    if !matches!(family, 2 | 10) {
        return fail(FAMILY);
    }
    if kind != 2 || !matches!(protocol, 0 | 17) {
        return fail(93);
    }
    let Some(fd) = vacant() else {
        return fail(24);
    };
    let s = malloc(size_of::<Socket>()).cast::<Socket>();
    if s.is_null() {
        return fail(12);
    }
    s.write(Socket {
        address: Address {
            family: family as u16,
            ..Address::default()
        },
        peer: None,
        remote: None,
        nonblock: false,
        head: null_mut(),
        tail: null_mut(),
        queued: 0,
    });
    TABLE[fd] = s;
    fd as i32
}
unsafe fn pop(s: *mut Socket) {
    let p = (*s).head;
    (*s).head = (*p).next;
    if (*s).head.is_null() {
        (*s).tail = null_mut()
    }
    (*s).queued -= size_of::<Packet>() + (*p).len;
    free(p.cast())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn close(fd: i32) -> i32 {
    if super::file::occupied(fd) {
        return super::file::close_file(fd);
    }
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD);
    }
    if let Some((h, _, _)) = (*s).remote
        && !(3..1024).any(|i| !TABLE[i].is_null() && TABLE[i] != s && (*TABLE[i]).remote.is_some())
    {
        ((*super::ENV).seal_fn)(h);
    }
    TABLE[fd as usize] = null_mut();
    while !(*s).head.is_null() {
        pop(s)
    }
    free(s.cast());
    0
}
unsafe fn destination(a: Address) -> Option<*mut Socket> {
    (3..1024)
        .map(|i| TABLE[i])
        .find(|&s| !s.is_null() && (*s).address.family == a.family && (*s).address.port == a.port)
}
unsafe fn assign(s: *mut Socket, mut a: Address) -> i32 {
    if (*s).address.port != 0 {
        return fail(INVALID);
    }
    if a.family != (*s).address.family {
        return fail(FAMILY);
    }
    if !a.local() && a.ip().iter().any(|&x| x != 0) {
        return fail(99);
    }
    if a.port == 0 {
        for port in 49152u16..=65535 {
            a.port = port.to_be();
            if destination(a).is_none() {
                break;
            }
        }
    }
    if destination(a).is_some() {
        return fail(98);
    }
    (*s).address = a;
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn bind(fd: i32, p: *const u8, len: u32) -> i32 {
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD);
    }
    match Address::read(p, len) {
        Ok(a) => assign(s, a),
        Err(e) => fail(e),
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn getsockname(fd: i32, p: *mut u8, len: *mut u32) -> i32 {
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD);
    }
    if p.is_null() || len.is_null() {
        return fail(INVALID);
    }
    (*s).address.put(p, len);
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn quartz_nonblock(fd: i32, op: usize, value: *const i32) -> i32 {
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD);
    }
    if op != 0x5421 || value.is_null() {
        return fail(INVALID);
    }
    (*s).nonblock = *value != 0;
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn setsockopt(fd: i32, level: i32, opt: i32, p: *const i32, len: u32) -> i32 {
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD);
    }
    if len < 4 || p.is_null() {
        return fail(INVALID);
    }
    // IPv6 endpoints are always v6-only. Broadcast cannot leave this process.
    match (level, opt) {
        (41, 26) if (*s).address.family == 10 && p.read_unaligned() != 0 => 0,
        (1, 6) => 0,
        _ => fail(92),
    }
}
fn grant(a: Address) -> Option<(u32, bool)> {
    use libquartz::{DATAGRAM, MATCH_PEER, READ, WRITE};

    let (_, b) = super::io::binding(b"udp", DATAGRAM, READ | WRITE)?;
    let mut key = [0; 18];
    let n = a.ip().len();
    key[..n].copy_from_slice(a.ip());
    key[n..n + 2].copy_from_slice(&a.port.to_ne_bytes());
    let env = unsafe { &*super::ENV };
    match env.resolve(b.handle, MATCH_PEER, &key[..n + 2]) {
        0 => Some((b.handle, false)),
        1 => Some((b.handle, true)),
        _ => None,
    }
}

// Read at most one packet ahead so select never consumes an application datagram.
unsafe fn poll_peer(s: *mut Socket) -> i32 {
    if !(*s).head.is_null() {
        return 1;
    }
    let Some((h, mut from, list)) = (*s).remote else {
        return 0;
    };
    let mut packet = [0; libquartz::BLOCK];
    let n = (*super::ENV).read(h, &mut packet);
    if n == libquartz::WOULD_BLOCK {
        return 0;
    }
    if n < 0 {
        return fail(5);
    }
    let mut dest = s;
    let mut start = 0;
    if list {
        if n < 6 {
            return fail(5);
        }
        // Zero IPv4 is reserved as an escape for an IPv6 peer.
        from = Address::default();
        if packet[..4] == [0; 4] {
            if n < 22 {
                return fail(5);
            }
            from.family = 10;
            from.bytes[4..20].copy_from_slice(&packet[4..20]);
            start = 20;
        } else {
            from.family = 2;
            from.bytes[..4].copy_from_slice(&packet[..4]);
            start = 4;
        }
        from.port = u16::from_ne_bytes([packet[start], packet[start + 1]]);
        start += 2;
        if from.family != (*s).address.family {
            let Some(other) = remote_socket(from.family) else {
                return 0;
            };
            dest = other;
        }
    }
    if enqueue(dest, from, packet.as_ptr().add(start), n as usize - start) < 0 {
        return -1;
    }
    1
}

unsafe fn remote_socket(family: u16) -> Option<*mut Socket> {
    (3..1024)
        .map(|i| TABLE[i])
        .find(|&s| !s.is_null() && (*s).address.family == family && (*s).remote.is_some())
}

unsafe fn route(s: *mut Socket, a: Address, allowed: bool) -> i32 {
    if a.family != (*s).address.family {
        return fail(FAMILY);
    }
    if !a.local() && !allowed {
        return fail(UNREACH);
    }
    if a.port == 0 {
        return fail(INVALID);
    }
    if (*s).address.port == 0 {
        return assign(s, (*s).address);
    }
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn connect(fd: i32, p: *const u8, len: u32) -> i32 {
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD);
    }
    let a = match Address::read(p, len) {
        Ok(a) => a,
        Err(e) => return fail(e),
    };
    if route(s, a, grant(a).is_some()) < 0 {
        return -1;
    }
    (*s).peer = Some(a);
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn sendto(
    fd: i32,
    data: *const u8,
    n: usize,
    flags: i32,
    p: *const u8,
    len: u32,
) -> isize {
    let s = lookup(fd);
    if s.is_null() {
        return fail(BAD) as isize;
    }
    if flags != 0 || (n > 0 && data.is_null()) {
        return fail(INVALID) as isize;
    }
    if n > 65507 {
        return fail(90) as isize;
    }
    let addr = if p.is_null() {
        (*s).peer.ok_or(89)
    } else {
        Address::read(p, len)
    };
    let a = match addr {
        Ok(a) => a,
        Err(e) => return fail(e) as isize,
    };
    let remote = grant(a);
    if route(s, a, remote.is_some()) < 0 {
        return -1;
    }
    if let Some((h, list)) = remote {
        let header = if a.family == 2 { 6 } else { 22 };
        if n > libquartz::BLOCK - if list { header } else { 0 } {
            return fail(90) as isize;
        }
        if (*s).remote.is_none() {
            if remote_socket(a.family).is_some() {
                return fail(98) as isize;
            }
            (*s).remote = Some((h, a, list));
        }
        let sent = if list {
            let mut packet = [0; libquartz::BLOCK];
            packet[header - 2 - a.ip().len()..header - 2].copy_from_slice(a.ip());
            packet[header - 2..header].copy_from_slice(&a.port.to_ne_bytes());
            if n > 0 {
                copy(data, packet.as_mut_ptr().add(header), n);
            }
            let result = (*super::ENV).write(h, &packet[..header + n]);
            if result < 0 {
                result
            } else {
                result - header as i32
            }
        } else {
            ((*super::ENV).write_fn)(h, data, n)
        };
        return match sent {
            libquartz::WOULD_BLOCK => fail(AGAIN) as isize,
            ..0 => fail(5) as isize,
            _ => sent as isize,
        };
    }
    let Some(d) = destination(a) else {
        return n as isize;
    };
    let mut from = (*s).address;
    from.loopback();
    enqueue(d, from, data, n)
}

unsafe fn enqueue(d: *mut Socket, from: Address, data: *const u8, n: usize) -> isize {
    if (*d)
        .peer
        .is_some_and(|peer| peer.port != from.port || peer.ip() != from.ip())
    {
        return n as isize;
    }
    let size = size_of::<Packet>() + n;
    if (*d).queued + size > 256 * 1024 {
        return fail(AGAIN) as isize;
    }
    let pkt = malloc(size).cast::<Packet>();
    if pkt.is_null() {
        return fail(12) as isize;
    }
    pkt.write(Packet {
        next: null_mut(),
        from,
        len: n,
    });
    if n > 0 {
        copy(data, pkt.add(1).cast(), n)
    }
    if (*d).head.is_null() {
        (*d).head = pkt
    } else {
        (*(*d).tail).next = pkt
    }
    (*d).tail = pkt;
    (*d).queued += size;
    n as isize
}
#[unsafe(no_mangle)]
unsafe extern "C" fn recvfrom(
    fd: i32,
    data: *mut u8,
    n: usize,
    flags: i32,
    p: *mut u8,
    len: *mut u32,
) -> isize {
    if flags != 0 || (n > 0 && data.is_null()) || (!p.is_null() && len.is_null()) {
        return fail(INVALID) as isize;
    }
    loop {
        let s = lookup(fd);
        if s.is_null() {
            return fail(BAD) as isize;
        }
        if poll_peer(s) < 0 {
            return -1;
        }
        let pkt = (*s).head;
        if !pkt.is_null() {
            let count = n.min((*pkt).len);
            if count > 0 {
                copy(pkt.add(1).cast(), data, count)
            }
            if !p.is_null() {
                (*pkt).from.put(p, len)
            }
            pop(s);
            return count as isize;
        }
        if (*s).nonblock {
            return fail(AGAIN) as isize;
        }
        thrd_yield()
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn send(fd: i32, data: *const u8, n: usize, flags: i32) -> isize {
    sendto(fd, data, n, flags, null_mut(), 0)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn recv(fd: i32, data: *mut u8, n: usize, flags: i32) -> isize {
    recvfrom(fd, data, n, flags, null_mut(), null_mut())
}

type Set = [u64; 16];
#[unsafe(no_mangle)]
unsafe extern "C" fn select(
    n: i32,
    r: *mut Set,
    w: *mut Set,
    x: *mut Set,
    t: *const [i64; 2],
) -> i32 {
    if !(0..=1024).contains(&n) {
        return fail(INVALID);
    }
    let deadline = if let Some(&[sec, us]) = t.as_ref() {
        if sec < 0 || !(0..1000000).contains(&us) {
            return fail(INVALID);
        }
        let delay = sec.saturating_mul(1000).saturating_add((us + 999) / 1000);
        if delay == 0 {
            0
        } else {
            let Some(now) = milliseconds(b"time") else {
                return fail(1);
            };
            now.saturating_add(delay)
        }
    } else {
        i64::MAX
    };
    loop {
        let mut ready = [[0u64; 16]; 3];
        let mut count = 0;
        for fd in 0..n {
            let word = fd as usize / 64;
            let bit = 1u64 << (fd % 64);
            for (i, set) in [r, w, x].into_iter().enumerate() {
                if set.is_null() || (*set)[word] & bit == 0 {
                    continue;
                }
                let s = lookup(fd);
                if s.is_null() {
                    return fail(BAD);
                }
                if i == 0 && poll_peer(s) < 0 {
                    return -1;
                }
                if i == 1 || (i == 0 && !(*s).head.is_null()) {
                    ready[i][word] |= bit;
                    count += 1
                }
            }
        }
        if count != 0
            || deadline == 0
            || (!t.is_null() && milliseconds(b"time").is_none_or(|now| now >= deadline))
        {
            for (i, set) in [r, w, x].into_iter().enumerate() {
                if !set.is_null() {
                    *set = ready[i]
                }
            }
            return count;
        }
        thrd_yield();
    }
}
#[path = "address.rs"]
mod address;

pub(super) unsafe fn vacant() -> Option<usize> {
    (3..1024).find(|&i| TABLE[i].is_null() && !super::file::occupied(i as i32))
}
