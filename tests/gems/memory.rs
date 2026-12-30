#![no_std]
#![no_main]
extern crate alloc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use libquartz::{Heap, Launch};

#[global_allocator]
static HEAP: Heap<2048> = Heap::EMPTY;
static COUNT: AtomicUsize = AtomicUsize::new(41);
static mut POINTER: *const AtomicUsize = &COUNT;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    if env.count != 2 || env.lookup(b"secret").is_some() {
        (env.exit)(9)
    }
    let input = env.lookup(b"mode").unwrap().handle;
    let output = env.lookup(b"out").unwrap().handle;
    let counter = unsafe { (&raw const POINTER).read_volatile() };
    if !core::ptr::eq(counter, &COUNT) || COUNT.fetch_add(1, Ordering::Relaxed) != 41 {
        (env.exit)(2)
    }
    #[repr(align(4096))]
    struct Page(u8);
    let page = alloc::boxed::Box::new(Page(9));
    if page.0 != 9 || !(&*page as *const Page).addr().is_multiple_of(4096) {
        (env.exit)(8)
    }
    drop(page);
    let mut bytes = Vec::<u8>::new();
    if bytes.try_reserve_exact(96 * 1024).is_err() {
        (env.exit)(3)
    }
    bytes.resize(96 * 1024, 0);
    if env.read(input, &mut bytes[..1]) != 1 {
        (env.exit)(4)
    }
    if bytes.try_reserve_exact(64 * 1024).is_ok() {
        (env.exit)(5)
    }
    let mode = bytes[0];
    bytes.fill(0xa5);
    drop(bytes);
    let mut again = Vec::new();
    again.try_reserve_exact(96 * 1024).unwrap();
    again.resize(96 * 1024, mode);
    again[0] = 0xc3; // ret would return normally if the heap were executable.
    match mode {
        b'w' => unsafe { core::arch::asm!("mov byte ptr [{}], 0",in(reg) start as *const ()) },
        b'x' => unsafe { core::arch::asm!("call {}",in(reg) again.as_ptr(),clobber_abi("C")) },
        b'f' => (env.exit)(7),
        _ => {
            if env.write(output, &again[again.len() - 1..]) == 1 {
                (env.exit)(0)
            }
        }
    }
    (env.exit)(6)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
