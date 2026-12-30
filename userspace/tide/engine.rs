//! Drive one BearSSL engine without waiting on any other TCP flow.
use super::{Connection, Link, channels::wire};
use core::{ffi::c_void, ptr};

type Engine = *mut c_void;
const CLOSED: u32 = 1;
const SENDREC: u32 = 2;
const RECVREC: u32 = 4;
const SENDAPP: u32 = 8;
const RECVAPP: u32 = 16;

unsafe extern "C" {
    fn tls_slot(pool: Engine, index: u32) -> Engine;
    fn tls_start(t: Engine, name: *const u8, now: u64, seed: *const u64) -> i32;
    fn tls_close(t: Engine);
    fn tls_state(t: Engine) -> u32;
    fn tls_buffer(t: Engine, op: u32, len: *mut usize) -> *mut u8;
    fn tls_ack(t: Engine, op: u32, len: usize);
}

pub(super) fn open(link: &mut Link, index: usize, name: &[u8], now: u64) -> Result<(), u8> {
    // The trusted launch plan supplies the wall clock. Each open needs fresh entropy.
    let mut seed = [0u64; 4];
    unsafe {
        if index >= 2 {
            return Err(wire::FAILED);
        }
        for word in &mut seed {
            *word = crate::random().map_err(|_| wire::FAILED)?;
        }
        link.tls = tls_slot(link.tls, index as u32);
        if tls_start(link.tls, name.as_ptr(), now, seed.as_ptr()) != 0 {
            return Err(wire::FAILED);
        }
    }
    Ok(())
}

// The engine owns each buffer. Copy before acknowledging, never retain a pointer.
fn transfer(t: Engine, op: u32, bytes: &mut [u8]) -> usize {
    let mut len = 0;
    unsafe {
        let buf = tls_buffer(t, op, &mut len);
        let n = len.min(bytes.len());
        if buf.is_null() || n == 0 || (op == SENDAPP && n != bytes.len()) {
            return 0;
        }
        if op == RECVREC || op == SENDAPP {
            ptr::copy_nonoverlapping(bytes.as_ptr(), buf, n)
        } else {
            ptr::copy_nonoverlapping(buf, bytes.as_mut_ptr(), n)
        }
        tls_ack(t, op, n);
        n
    }
}

pub(super) fn pump(c: &mut Connection, now: u64) -> Result<(), u8> {
    let t = c.link.tls;
    if t.is_null() || c.syn {
        return Ok(());
    }
    loop {
        let state = unsafe { tls_state(t) };
        if state & (SENDAPP | RECVAPP) != 0 {
            c.handshake_until = 0;
        }
        if c.handshake_until != 0 && now >= c.handshake_until {
            return Err(36);
        }
        if state == 0 {
            return Err(46);
        }
        if state == CLOSED {
            return Ok(());
        }
        // A TCP FIN alone is not an authenticated TLS shutdown.
        if c.link.closed && c.link.rx.len() == 0 && state & RECVAPP == 0 {
            return Err(46);
        }
        if state & SENDREC != 0 && !c.tx.spare().is_empty() && !c.link.closed {
            let n = transfer(t, SENDREC, c.tx.spare());
            if n == 0 {
                return Err(46);
            }
            c.enqueue(n, now)?;
        } else if state & RECVREC != 0 && c.link.rx.len() > 0 {
            let link = &mut c.link;
            let n = transfer(t, RECVREC, link.rx.data());
            if n == 0 {
                return Err(46);
            }
            link.consume(n)?;
        } else {
            return Ok(());
        }
    }
}

pub(super) fn close_alert(t: Engine, tx: &mut [u8]) -> usize {
    if t.is_null() || unsafe { tls_state(t) } & SENDAPP == 0 {
        return 0;
    }
    unsafe { tls_close(t) }
    transfer(t, SENDREC, tx)
}

pub(super) fn application(
    c: &mut Connection,
    op: u8,
    len: usize,
    data: &mut [u8],
) -> Result<usize, u8> {
    let t = c.link.tls;
    if unsafe { tls_state(t) } == CLOSED {
        return Err(wire::CLOSED);
    }
    match op {
        wire::WRITE if !c.link.closed && transfer(t, SENDAPP, &mut data[..len]) != 0 => Ok(0),
        wire::READ => {
            let n = transfer(t, RECVAPP, data);
            if n != 0 {
                Ok(n)
            } else if c.link.closed && c.link.rx.len() == 0 {
                Err(wire::CLOSED)
            } else {
                Err(wire::BUSY)
            }
        }
        wire::WRITE if c.link.closed => Err(wire::CLOSED),
        wire::WRITE => Err(wire::BUSY),
        _ => Err(wire::INVALID),
    }
}
