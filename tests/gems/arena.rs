#![no_std]
#![no_main]

mod panic;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};
use libquartz::{DENIED, FULL, HEAP_BASE, INVALID, Launch, SHARED_BASE, SHARED_SIZE};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    if env.lookup(b"early").is_some() && env.lookup(b"worker").is_none() {
        unsafe { core::arch::asm!("mov al, byte ptr [{}]",in(reg) HEAP_BASE,out("al") _) }
        (env.exit)(71)
    }
    if env.grow(0) != Err(INVALID) || env.grow(u32::MAX) != Err(FULL) {
        (env.exit)(72)
    }
    let first = env.grow(1).unwrap();
    unsafe {
        if first.read_volatile() != 0 {
            (env.exit)(73)
        }
        first.write_volatile(87);
        if env.grow(512).unwrap() != first.wrapping_add(4096)
            || env.grow(65536) != Err(FULL)
            || first.read_volatile() != 87
        {
            (env.exit)(74)
        }
    }
    if let Some(read) = env.shared(b"view") {
        if unsafe { &*read.cast::<AtomicU32>() }.load(SeqCst) != 42 {
            (env.exit)(75)
        }
        if env.spawn(2, "space 1") != DENIED {
            (env.exit)(76)
        }
        unsafe { core::arch::asm!("mov byte ptr [{}], 1",in(reg) read) }
        (env.exit)(77)
    }
    let Some(base) = env.shared(b"space") else {
        unsafe { core::arch::asm!("mov al, byte ptr [{}]",in(reg) SHARED_BASE,out("al") _) }
        (env.exit)(78)
    };
    let word = unsafe { &*base.cast::<AtomicU32>() };
    let tail = unsafe { &*base.add(SHARED_SIZE - 4).cast::<AtomicU32>() };
    if env.lookup(b"worker").is_none() {
        if word.fetch_add(1, SeqCst) != 41 {
            (env.exit)(79)
        }
        tail.store(123, SeqCst);
        unsafe { first.write_volatile(0xff) }
        (env.exit)(0)
    }
    if word.swap(41, SeqCst) != 0 || tail.load(SeqCst) != 0 {
        (env.exit)(80)
    }
    for (plan, expected) in [
        ("space 2", 0),
        ("view 2\nworker 1", 21),
        ("", 21),
        ("early 4", 21),
    ] {
        let id = env.spawn(1, plan);
        if id <= 0 || env.wait(id as u32) != expected {
            (env.exit)(81)
        }
    }
    if word.load(SeqCst) != 42 || tail.load(SeqCst) != 123 {
        (env.exit)(82)
    }
    let end =
        unsafe { core::slice::from_raw_parts_mut((HEAP_BASE + 513 * 4096 - 1) as *mut u8, 1) };
    if end[0] != 0
        || env.read(4, end) != 1
        || env.write(3, end) != 1
        || unsafe { first.read_volatile() } != 87
    {
        (env.exit)(83)
    }
    (env.exit)(0)
}
