// Only numeric hosts and the private loopback name are available without a DNS grant.
use super::{Address, FAMILY, copy, fail, free, malloc, null_mut};
use core::{
    ffi::CStr,
    fmt::{self, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

unsafe fn parse(p: *const i8) -> Option<IpAddr> {
    if p.is_null() {
        return None;
    }
    CStr::from_ptr(p).to_str().ok()?.parse().ok()
}
fn address(ip: IpAddr) -> Address {
    let mut a = Address::default();
    match ip {
        IpAddr::V4(v) => {
            a.family = 2;
            a.bytes[..4].copy_from_slice(&v.octets())
        }
        IpAddr::V6(v) => {
            a.family = 10;
            a.bytes[4..20].copy_from_slice(&v.octets())
        }
    }
    a
}

struct Text<'a>(&'a mut [u8], usize);
impl Write for Text<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.1 + s.len();
        if end >= self.0.len() {
            return Err(fmt::Error);
        }
        self.0[self.1..end].copy_from_slice(s.as_bytes());
        self.1 = end;
        self.0[end] = 0;
        Ok(())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn inet_pton(f: i32, src: *const i8, dst: *mut u8) -> i32 {
    if !matches!(f, 2 | 10) {
        return fail(FAMILY);
    }
    let Some(ip) = parse(src) else { return 0 };
    let a = address(ip);
    if a.family as i32 != f {
        return 0;
    }
    copy(a.ip().as_ptr(), dst, a.ip().len());
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn inet_ntop(f: i32, src: *const u8, dst: *mut u8, n: u32) -> *mut u8 {
    let ip = match f {
        2 => IpAddr::V4(Ipv4Addr::from(src.cast::<[u8; 4]>().read())),
        10 => IpAddr::V6(Ipv6Addr::from(src.cast::<[u8; 16]>().read())),
        _ => {
            fail(FAMILY);
            return null_mut();
        }
    };
    let mut buf = [0; 46];
    let mut text = Text(&mut buf, 0);
    if write!(text, "{ip}").is_err() || text.1 >= n as usize {
        fail(28);
        return null_mut();
    }
    copy(text.0.as_ptr(), dst, text.1 + 1);
    dst
}
#[repr(C)]
struct Info {
    flags: i32,
    family: i32,
    kind: i32,
    protocol: i32,
    len: u32,
    addr: *mut Address,
    name: *mut i8,
    next: *mut Info,
}
#[repr(C)]
struct Answer {
    info: Info,
    addr: Address,
}
#[unsafe(no_mangle)]
unsafe extern "C" fn getaddrinfo(
    host: *const i8,
    service: *const i8,
    hints: *const Info,
    out: *mut *mut Info,
) -> i32 {
    *out = null_mut();
    let (family, kind, proto) = hints
        .as_ref()
        .map_or((0, 0, 0), |h| (h.family, h.kind, h.protocol));
    if !matches!(family, 0 | 2 | 10) || !matches!(kind, 0 | 1 | 2) {
        return -6;
    }
    let local = if family == 10 {
        IpAddr::V6(Ipv6Addr::LOCALHOST)
    } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let ip = if host.is_null() || CStr::from_ptr(host) == c"localhost" {
        local
    } else if let Some(ip) = parse(host) {
        ip
    } else {
        return -2;
    };
    let mut a = address(ip);
    if family != 0 && family != a.family as i32 {
        return -2;
    }
    if !service.is_null() {
        let Some(port) = CStr::from_ptr(service)
            .to_str()
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
        else {
            return -8;
        };
        a.port = port.to_be()
    }
    let p = malloc(size_of::<Answer>()).cast::<Answer>();
    if p.is_null() {
        return -10;
    }
    (*p).addr = a;
    (*p).info = Info {
        flags: 0,
        family: a.family as i32,
        kind,
        protocol: proto,
        len: a.len(),
        addr: &raw mut (*p).addr,
        name: null_mut(),
        next: null_mut(),
    };
    *out = p.cast();
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn freeaddrinfo(p: *mut Info) {
    free(p.cast())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn getnameinfo(
    p: *const u8,
    n: u32,
    host: *mut u8,
    len: u32,
    service: *mut u8,
    size: u32,
    flags: i32,
) -> i32 {
    if flags & !3 != 0 {
        return -1;
    }
    let Ok(a) = Address::read(p, n) else {
        return -6;
    };
    if !host.is_null() && inet_ntop(a.family as i32, a.ip().as_ptr(), host, len).is_null() {
        return -12;
    }
    if !service.is_null() {
        let mut text = Text(core::slice::from_raw_parts_mut(service, size as usize), 0);
        if write!(text, "{}", u16::from_be(a.port)).is_err() {
            return -12;
        }
    }
    0
}
#[unsafe(no_mangle)]
extern "C" fn gai_strerror(e: i32) -> *const i8 {
    match e {
        -2 => c"Unknown host",
        -6 => c"Unsupported family",
        -8 => c"Unknown service",
        -10 => c"Out of memory",
        -12 => c"Buffer too small",
        _ => c"Address error",
    }
    .as_ptr()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gethostname(p: *mut u8, n: usize) -> i32 {
    if n < 10 {
        return fail(36);
    }
    copy(c"localhost".as_ptr().cast(), p, 10);
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn if_nametoindex(p: *const i8) -> u32 {
    if CStr::from_ptr(p) == c"lo" {
        1
    } else {
        fail(19);
        0
    }
}
#[repr(C)]
struct Host {
    name: *const i8,
    aliases: *mut *mut i8,
    family: i32,
    len: i32,
    addresses: *mut *mut u8,
}
#[unsafe(no_mangle)]
unsafe extern "C" fn gethostbyname(p: *const i8) -> *mut Host {
    static mut IP: [u8; 4] = [0; 4];
    static mut LIST: [*mut u8; 2] = [null_mut(); 2];
    static mut ALIASES: *mut i8 = null_mut();
    static mut HOST: Host = Host {
        name: null_mut(),
        aliases: &raw mut ALIASES,
        family: 2,
        len: 4,
        addresses: (&raw mut LIST).cast(),
    };
    IP = if CStr::from_ptr(p) == c"localhost" {
        [127, 0, 0, 1]
    } else if let Some(IpAddr::V4(v)) = parse(p) {
        v.octets()
    } else {
        return null_mut();
    };
    LIST[0] = (&raw mut IP).cast();
    static mut NAME: [i8; 16] = [0; 16];
    let bytes = CStr::from_ptr(p).to_bytes_with_nul();
    if bytes.len() > 16 {
        return null_mut();
    }
    copy(p, (&raw mut NAME).cast(), bytes.len());
    HOST.name = (&raw const NAME).cast();
    &raw mut HOST
}

// Present only the private loopback interface. Both records share one allocation.
#[repr(C)]
struct Interface {
    next: *mut Interface,
    name: *const i8,
    flags: u32,
    addr: *mut Address,
    mask: *mut Address,
}
#[repr(C)]
struct Loopback {
    entry: Interface,
    ip: Address,
    mask: Address,
}
#[unsafe(no_mangle)]
unsafe extern "C" fn getifaddrs(out: *mut *mut Interface) -> i32 {
    *out = null_mut();
    let list = malloc(2 * size_of::<Loopback>()).cast::<Loopback>();
    if list.is_null() {
        return fail(12);
    }
    for (index, family) in [2, 10].into_iter().enumerate() {
        let p = list.add(index);
        let mut ip = Address {
            family,
            ..Address::default()
        };
        ip.loopback();
        let mut mask = Address {
            family,
            ..Address::default()
        };
        if family == 2 {
            mask.bytes[0] = 255
        } else {
            mask.bytes[4..20].fill(255)
        }
        (*p).ip = ip;
        (*p).mask = mask;
        (*p).entry = Interface {
            next: if index == 0 {
                list.add(1).cast()
            } else {
                null_mut()
            },
            name: c"lo".as_ptr(),
            flags: 1,
            addr: &raw mut (*p).ip,
            mask: &raw mut (*p).mask,
        };
    }
    *out = list.cast();
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn freeifaddrs(p: *mut Interface) {
    free(p.cast())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn if_indextoname(index: u32, p: *mut i8) -> *mut i8 {
    if index != 1 || p.is_null() {
        fail(6); // ENXIO
        return null_mut();
    }
    core::ptr::copy_nonoverlapping(c"lo".as_ptr(), p, 3);
    p
}
