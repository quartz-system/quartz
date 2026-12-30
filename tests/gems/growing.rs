#![no_std]
#![no_main]

mod panic;
extern crate alloc;
use alloc::{boxed::Box, vec::Vec};
use libquartz::{GrowingHeap, Launch};

#[global_allocator]
static HEAP: GrowingHeap = GrowingHeap::EMPTY;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    unsafe { HEAP.start(env) }
    let guard = Box::new(17u32);
    let mut bytes = Vec::<u8>::new();
    let len = 1536 * 1024;
    if bytes.try_reserve_exact(len).is_err() {
        (env.exit)(90)
    }
    bytes.resize(len, 65);
    let address = bytes.as_ptr().addr();
    let mut other = Vec::<u8>::new();
    if other.try_reserve_exact(libquartz::HEAP_LIMIT).is_ok() {
        (env.exit)(91)
    }
    drop(bytes);
    if other.try_reserve_exact(len).is_err() || other.as_ptr().addr() != address || *guard != 17 {
        (env.exit)(92)
    }
    other.resize(len, 66);
    let out = env.lookup(b"out").unwrap().handle;
    if env.write(out, &other[len - 1..]) != 1 {
        (env.exit)(93)
    }
    (env.exit)(0)
}
