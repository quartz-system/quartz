#![no_std]
use libquartz::{AGAIN, BLOCK, Launch, TERMINAL, WRITE};
unsafe extern "C" {
    fn main() -> i32;
}
static mut ENV: *const Launch = core::ptr::null();

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
/// # Safety
/// The launcher supplies a valid environment for this process.
pub unsafe extern "C" fn start(env: &Launch) -> ! {
    unsafe {
        ENV = env;
        (env.exit)(main() as u8)
    }
}

fn output(mut bytes: &[u8]) -> i32 {
    let env = unsafe { &*ENV };
    let Some((_, out)) = io::binding(b"out", TERMINAL, WRITE) else {
        return -1;
    };
    while !bytes.is_empty() {
        let n = unsafe { (env.write_fn)(out.handle, bytes.as_ptr(), bytes.len().min(BLOCK)) };
        if n == AGAIN {
            continue;
        }
        if n <= 0 {
            return -1;
        }
        let Some(rest) = bytes.get(n as usize..) else {
            return -1;
        };
        bytes = rest;
    }
    0
}

#[unsafe(no_mangle)]
/// # Safety
/// Pass a readable NUL-terminated string after startup.
pub unsafe extern "C" fn puts(s: *const core::ffi::c_char) -> i32 {
    unsafe {
        let n = strlen(s);
        if output(core::slice::from_raw_parts(s.cast(), n)) < 0 {
            return -1;
        }
    }
    output(b"\n")
}

#[unsafe(no_mangle)]
/// # Safety
/// The string must be readable through its terminating NUL.
pub unsafe extern "C" fn strlen(s: *const core::ffi::c_char) -> usize {
    let mut n = 0;
    while unsafe { s.add(n).read_volatile() } != 0 {
        n += 1
    }
    n
}

mod decimal;
mod format;
mod heap;
mod io;
mod math;
mod media;
mod strings;
mod threads;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}
#[path = "../posix/socket.rs"]
mod socket;
#[path = "../posix/file.rs"]
mod file;
mod standard;

// Launch bindings never expose the host environment.
#[unsafe(no_mangle)]
pub extern "C" fn getenv(_: *const u8) -> *mut u8 {
    core::ptr::null_mut()
}

#[unsafe(no_mangle)]
pub extern "C" fn umask(mask: u32) -> u32 {
    static MASK: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0o022);
    MASK.swap(mask & 0o777, core::sync::atomic::Ordering::Relaxed)
}

// Optional software provider. The gem linker retains only referenced exports.
#[path = "../graphics/gl.rs"]
mod graphics;
mod inflate;

#[cfg(feature = "zune-jpeg")]
mod jpeg;

// The host-target alloc archive references unwinding even with panic=abort.
// Freestanding guests cannot unwind across the C boundary.
#[cfg(feature = "zune-jpeg")]
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() -> ! {
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}
#[cfg(feature = "zune-jpeg")]
#[unsafe(no_mangle)]
extern "C" fn _Unwind_Resume() -> ! {
    rust_eh_personality()
}
