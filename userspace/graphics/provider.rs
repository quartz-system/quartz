// Optional bound GL dispatch. Never forward guest pointers to the driver.
use super::*;
use crate::{ENV, io::binding};
use core::ffi::{CStr, c_void};
use libquartz::{DISPLAY, READ, WRITE};

fn screen() -> Option<u32> {
    binding(b"screen", DISPLAY, READ | WRITE).map(|(_, b)| b.handle)
}

#[unsafe(no_mangle)]
extern "C" fn quartz_gl_provider() -> i32 {
    let Some(h) = screen() else { return -1 };
    unsafe {
        let Some(g) = (&mut *(&raw mut CURRENT)).as_mut() else {
            return -1;
        };
        if !g.gpu {
            return -1;
        }
        if ((*ENV).write_fn)(h, b"QGL".as_ptr(), 3) == 3 {
            g.direct = true;
            // Probe a zero-byte upload. Older providers reject it inside batches.
            let mut probe = [0u8; 16];
            probe[0] = 30;
            BATCHING = exchange(238, 0, 0, &probe) == 0;
            0
        } else {
            -1
        }
    }
}

// One current context. Copy arguments before returning to the application.
static mut BATCHING: bool = false;
static mut USED: usize = 0;
static mut BATCH: [u8; 4080] = [0; 4080];

pub(super) fn drain() -> bool {
    unsafe {
        let n = USED;
        USED = 0;
        n == 0 || exchange(238, 0, 0, &(&*(&raw const BATCH))[..n]) == 0
    }
}

fn call(op: u32, a: u32, b: u32, data: &[u8]) -> u32 {
    // Queries, buffer writebacks, glFinish and glFlush are ordering barriers.
    let queued = batchable(op);
    let size = 16 + data.len().next_multiple_of(4);
    if queued && size <= 4080 && unsafe { BATCHING } {
        unsafe {
            if USED + size > 4080 && !drain() {
                return !0;
            }
            let dst = &mut (&mut *(&raw mut BATCH))[USED..USED + size];
            for (slot, v) in dst.chunks_exact_mut(4).zip([op, a, b, data.len() as u32]) {
                slot.copy_from_slice(&v.to_le_bytes());
            }
            dst[16..16 + data.len()].copy_from_slice(data);
            USED += size;
        }
        return 0;
    }
    if !drain() {
        return !0;
    }
    exchange(op, a, b, data)
}

fn exchange(op: u32, a: u32, b: u32, data: &[u8]) -> u32 {
    let Some(h) = screen() else { return !0 };
    let mut msg = [0u8; 4096];
    let len = data.len();
    if len > 4080 {
        return !0;
    }
    for (slot, v) in msg.chunks_exact_mut(4).zip([op, a, b, len as u32]) {
        slot.copy_from_slice(&v.to_le_bytes())
    }
    msg[16..16 + len].copy_from_slice(data);
    let size = 16 + len.next_multiple_of(4);
    let mut result = 0u32;
    unsafe {
        if ((*ENV).write_fn)(h, msg.as_ptr(), size) != size as i32
            || ((*ENV).read_fn)(h, (&raw mut result).cast(), 4) != 4
        {
            return !0;
        }
    }
    result
}

extern "C" fn glShaderSource(id: u32, count: i32, strings: *const *const i8, lengths: *const i32) {
    let mut offset = 0;
    if count < 0 {
        return;
    }
    unsafe {
        for i in 0..count as usize {
            let p = *strings.add(i);
            let len = if lengths.is_null() {
                -1
            } else {
                *lengths.add(i)
            };
            let bytes = if len < 0 {
                CStr::from_ptr(p).to_bytes()
            } else {
                core::slice::from_raw_parts(p.cast(), len as usize)
            };
            for chunk in bytes.chunks(4080) {
                if call(2, id, offset, chunk) != 0 {
                    return;
                }
                offset += chunk.len() as u32;
            }
        }
    }
    if offset == 0 {
        call(2, id, 0, &[]);
    }
    call(3, id, offset, &[]);
}
extern "C" fn glCreateShader(kind: u32) -> u32 {
    call(1, kind, 0, &[])
}
extern "C" fn glCreateProgram() -> u32 {
    call(5, 0, 0, &[])
}
extern "C" fn glGetError() -> u32 {
    call(13, 0, 0, &[])
}
extern "C" fn glGetShaderiv(id: u32, key: u32, out: *mut i32) {
    unsafe { *out = call(11, id, key, &[]) as i32 }
}
extern "C" fn glGetProgramiv(id: u32, key: u32, out: *mut i32) {
    unsafe { *out = call(12, id, key, &[]) as i32 }
}
fn log(op: u32, id: u32, n: i32, len: *mut i32, out: *mut u8) {
    let mut used = 0;
    unsafe {
        if n > 0 {
            'read: while used < 1023 && used + 1 < n {
                for byte in call(op, id, used as u32, &[]).to_le_bytes() {
                    if byte == 0 || used + 1 >= n {
                        break 'read;
                    }
                    *out.add(used as usize) = byte;
                    used += 1;
                }
            }
            *out.add(used as usize) = 0;
        }
        if !len.is_null() {
            *len = used;
        }
    }
}
extern "C" fn glGetShaderInfoLog(id: u32, n: i32, len: *mut i32, out: *mut u8) {
    log(21, id, n, len, out)
}
extern "C" fn glGetProgramInfoLog(id: u32, n: i32, len: *mut i32, out: *mut u8) {
    log(22, id, n, len, out)
}

extern "C" fn glGetUniformLocation(id: u32, name: *const i8) -> i32 {
    call(
        24,
        id,
        0,
        unsafe { CStr::from_ptr(name) }.to_bytes_with_nul(),
    ) as i32
}
macro_rules! scalars {
    ($($op:literal $name:ident($($arg:ident: $ty:ty),*);)*) => {
        $(#[allow(unused_mut)]
        extern "C" fn $name($($arg:$ty),*) {
            let mut data = [0u8; 0 $(+ size_of::<$ty>())*];
            let mut cursor = data.iter_mut();
            $(for byte in $arg.to_le_bytes(){ *cursor.next().unwrap()=byte; })*
            debug_assert_eq!(cursor.len(),0);
            call($op, 0, 0, &data);
        })*
        fn scalar(name:&[u8])->*const c_void {
            $(if name==stringify!($name).as_bytes(){return $name as *const c_void})*
            core::ptr::null()
        }
    }
}
macro_rules! objects {
    ($($op:literal $gen:ident $del:ident;)*) => {
        $(extern "C" fn $gen(n:i32, p:*mut u32){
            for i in 0..n {unsafe{*p.add(i as usize)=call($op,0,0,&[])}}
        }
        extern "C" fn $del(n:i32, p:*const u32){
            for i in 0..n {call($op+1,unsafe{*p.add(i as usize)},0,&[]);}
        })*
        fn object(name:&[u8])->*const c_void{
            $(if name==stringify!($gen).as_bytes(){return $gen as *const c_void}
              if name==stringify!($del).as_bytes(){return $del as *const c_void})*
            scalar(name)
        }
    }
}
macro_rules! queries {
    ($($op:literal $get:ident $ty:ty;)*) => {
        $(extern "C" fn $get(a:u32)->$ty {call($op,a,0,&[]) as $ty})*
        fn query(name:&[u8])->*const c_void{
            $(if name==stringify!($get).as_bytes(){return $get as *const c_void})*
            object(name)
        }
    }
}
macro_rules! vectors {
    ($($op:literal $fn:ident $ty:ident $n:literal;)*)=>{
        $(extern "C" fn $fn(i:u32,p:*const $ty){send($op,i,0,p.cast(),$n*size_of::<$ty>());})*
        fn vector(name:&[u8])->*const c_void{
            $(if name==stringify!($fn).as_bytes(){return $fn as *const c_void})*
            query(name)
        }
    }
}
macro_rules! uniforms {
    ($($op:literal $fn:ident $ty:ident $n:literal;)*)=>{
        $(extern "C" fn $fn(loc:i32,n:i32,p:*const $ty){
            if n>0 {send($op,loc as u32,n as u32,p.cast(),n as usize*$n*4);}
        })*
        fn uniform(name:&[u8])->*const c_void{
            $(if name==stringify!($fn).as_bytes(){return $fn as *const c_void})*
            vector(name)
        }
    }
}
include!("transfer.rs");
include!("scalars.rs");

#[unsafe(no_mangle)]
extern "C" fn quartz_gl_proc(name: *const i8) -> *const c_void {
    if name.is_null() || !unsafe { (&*(&raw const CURRENT)).as_ref().is_some_and(|g| g.direct) } {
        return core::ptr::null();
    }
    let name = unsafe { CStr::from_ptr(name) }.to_bytes();
    macro_rules! resolve {
        ($($f:ident),*) => {
            $(if name==stringify!($f).as_bytes(){return $f as *const c_void})*
        }
    }
    resolve!(
        glGetUniformLocation,
        glTexImage2D,
        glShaderSource,
        glCreateShader,
        glCreateProgram,
        glGetShaderiv,
        glGetProgramiv,
        glGetShaderInfoLog,
        glGetProgramInfoLog,
        glGetError,
        glReadPixels
    );
    extra(name)
}
