// Private 2 MiB window per guest. Code and stubs are RX. State and stack
// are RW and NX. Leave the gap before the stack unmapped.
use composition::{Image, WIDTH};

const PAGE: usize = 4096;
const LARGE: u64 = 1 << 7;
const USER: u64 = 4;
const WRITE: u64 = 2;
const PRESENT: u64 = 1;
const NX: u64 = 1 << 63;
const WINDOW: usize = 512 * PAGE;
pub const CODE: usize = 4 * WINDOW;
pub const STUBS: usize = CODE + 1024 * 1024;
pub const STACK: usize = CODE + WINDOW;
fn base(service: bool) -> usize {
    STACK - if service { 896 * 1024 } else { 64 * 1024 }
}
// Every member of a row exits before the next row starts. The whole arena
// can therefore be reclaimed together without a free list or per-frame counts.
pub fn footprint(size: usize, service: bool) -> usize {
    size.next_multiple_of(PAGE) + PAGE + (STACK - base(service))
}

#[repr(C, align(4096))]
struct Space {
    root: [u64; 512],
    middle: [u64; 512],
    leaves: [u64; 512],
    user: [u64; 512],
}

static mut SPACES: [Space; WIDTH * 2] = [const {
    Space {
        root: [0; 512],
        middle: [0; 512],
        leaves: [0; 512],
        user: [0; 512],
    }
}; WIDTH * 2];

// The page tables are identity mapped in the supervisor region. Only lattice
// updates them, with interrupts off while the kernel root is active.
pub unsafe fn prepare(
    slot: usize,
    physical: usize,
    image: &Image,
    service: bool,
    load: impl FnOnce(),
) -> usize {
    let size = image.size();
    assert!(slot < WIDTH * 2 && (1..=STUBS - CODE).contains(&size));
    unsafe {
        let space = &mut *(&raw mut SPACES[slot]);
        let table = PRESENT | WRITE | USER;
        space.root[0] = space.middle.as_ptr() as u64 | table;
        unsafe extern "C" {
            static pci: u8;
        }
        space.middle[3] = (&raw const pci as u64) | PRESENT | WRITE | NX;
        space.middle[0] = space.leaves.as_ptr() as u64 | table;
        for i in 0..4 {
            space.leaves[i] = (i * WINDOW) as u64 | PRESENT | WRITE | LARGE;
        }
        space.leaves[4] = space.user.as_ptr() as u64 | table;
        let mut frame = physical;
        let end = CODE + size.next_multiple_of(PAGE);
        for (i, entry) in space.user.iter_mut().enumerate() {
            let va = CODE + i * PAGE;
            let address = frame as u64;
            *entry = if va < end || va == STUBS {
                address | PRESENT | WRITE | NX
            } else if va >= base(service) {
                address | table | NX
            } else {
                0
            };
            if *entry != 0 {
                frame += PAGE;
            }
        }
        assert_eq!(frame - physical, footprint(size, service));

        let root = space.root.as_ptr() as usize;
        let kernel = depth::switch_root(root);
        core::ptr::write_bytes((CODE + size) as *mut u8, 0, end - CODE - size);
        core::ptr::write_bytes(STUBS as *mut u8, 0, PAGE);
        core::ptr::write_bytes(base(service) as *mut u8, 0, STACK - base(service));
        load();
        depth::switch_root(kernel);

        for (i, entry) in space.user[..(end - CODE) / PAGE].iter_mut().enumerate() {
            *entry |= USER;
            if i * PAGE < image.writable() {
                *entry &= !(WRITE | NX);
            }
        }
        let stub = &mut space.user[(STUBS - CODE) / PAGE];
        *stub = (*stub & !(WRITE | NX)) | USER;
        root
    }
}

// Validate the whole span before forming a Rust slice. Reads into a guest
// require writable state or stack. Writes may also use image constants.
pub fn permits(service: usize, start: usize, len: usize, image: &Image, extended: bool) -> bool {
    if len > libquartz::BLOCK {
        return false;
    }
    let stack = start >= base(extended) && start <= STACK - len;
    let state = start >= CODE + image.writable() && start <= CODE + image.size() - len;
    let image = start >= CODE && start <= CODE + image.code.len() - len;
    match service {
        0 => stack || state,
        2 | 4 => stack || state || image,
        _ => false,
    }
}
