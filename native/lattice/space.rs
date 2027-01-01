// Private guest pages come from one pool. Only the shared region aliases.
use composition::{Image, SLOTS};
use libquartz::{HEAP_BASE, HEAP_LIMIT, SHARED_BASE, SHARED_SIZE};

#[repr(align(4096))]
struct Region([u8; SHARED_SIZE]);
static mut SHARED: Region = Region([0; SHARED_SIZE]);

// Single CPU, interrupts disabled. Free frames store their own next pointer.
// Both roots map physical RAM at DIRECT for supervisor access to page tables.
pub const DIRECT: usize = 1 << 32;
const MASK: usize = 0x3ffff000;
struct Frames {
    next: usize,
    free: usize,
    available: usize,
}
static mut POOL: Frames = Frames {
    next: ARENA,
    free: 0,
    available: 0,
};

impl Frames {
    unsafe fn take(&mut self) -> u64 {
        assert!(self.available > 0);
        self.available -= 1;
        let mut frame = self.free;
        if frame == 0 {
            frame = self.next;
            self.next += PAGE;
        } else {
            self.free = unsafe { *((DIRECT + frame) as *const usize) };
        }
        frame as u64
    }
    unsafe fn give(&mut self, entry: u64) {
        let frame = entry as usize & MASK;
        if frame >= ARENA {
            unsafe { *((DIRECT + frame) as *mut usize) = self.free };
            self.free = frame;
            self.available += 1;
        }
    }
}

// Boot modules remain immutable for every job in the session.
static mut FIRST: usize = ARENA;
pub unsafe fn reserve(end: usize) {
    unsafe { FIRST = FIRST.max(end.next_multiple_of(PAGE)) }
}

// Boot only, after reserving modules and before creating any address spaces.
pub unsafe fn scratch(top: usize, len: usize) -> Option<&'static mut [u8]> {
    unsafe {
        let start = FIRST;
        let end = start.checked_add(len)?;
        if end > top.min(1 << 30) {
            return None;
        }
        reserve(end);
        let bytes = (DIRECT + start) as *mut u8;
        core::ptr::write_bytes(bytes, 0, len);
        Some(core::slice::from_raw_parts_mut(bytes, len))
    }
}

pub unsafe fn begin(top: usize) {
    unsafe {
        core::ptr::write_bytes((&raw mut SHARED.0).cast::<u8>(), 0, SHARED_SIZE);
        POOL = Frames {
            next: FIRST,
            free: 0,
            available: top.min(1 << 30).saturating_sub(FIRST) / PAGE,
        };
    }
}

unsafe fn entries(entry: u64) -> *mut [u64; 512] {
    (DIRECT + (entry as usize & MASK)) as *mut _
}

// Called once for a finished process, under the kernel root.
pub unsafe fn release(slot: usize) {
    unsafe {
        let pool = &mut *(&raw mut POOL);
        let space = &mut *(&raw mut SPACES[slot]);
        for &page in &space.user {
            pool.give(page);
        }
        for &table in &space.leaves[5..] {
            if table == 0 {
                continue;
            }
            for &page in &*entries(table) {
                pool.give(page);
            }
            pool.give(table);
        }
    }
}

// Both regions grow from a 2 MiB boundary. Charge page tables up front
// so failed requests leave mappings and the free list untouched.
unsafe fn map(space: &mut Space, start: usize, end: usize, flags: u64, extra: usize) -> bool {
    unsafe {
        let pool = &mut *(&raw mut POOL);
        let tables = end.div_ceil(WINDOW) - start.div_ceil(WINDOW);
        if (end - start) / PAGE + tables + extra > pool.available {
            return false;
        }
        for va in (start..end).step_by(PAGE) {
            let table = &mut space.leaves[va / WINDOW];
            if *table == 0 {
                let frame = pool.take();
                entries(frame).write([0; 512]);
                *table = frame | PRESENT | WRITE | USER;
            }
            (*entries(*table))[va / PAGE % 512] = pool.take() | PRESENT | WRITE | NX | flags;
        }
        true
    }
}

pub unsafe fn grow(root: usize, used: &mut usize, pages: u32) -> i32 {
    let end = match composition::growth(*used, pages, HEAP_LIMIT) {
        Ok(n) => n,
        Err(e) => return e,
    };
    unsafe {
        let space = &mut *(root as *mut Space);
        if !map(space, HEAP_BASE + *used, HEAP_BASE + end, USER, 0) {
            return libquartz::FULL;
        }
        depth::switch_root(root);
        let address = HEAP_BASE + *used;
        core::ptr::write_bytes(address as *mut u8, 0, end - *used);
        *used = end;
        address as i32
    }
}

const PAGE: usize = 4096;
const LARGE: u64 = 1 << 7;
const USER: u64 = 4;
const WRITE: u64 = 2;
const PRESENT: u64 = 1;
const NX: u64 = 1 << 63;
const WINDOW: usize = 512 * PAGE;
pub const ARENA: usize = 4 * WINDOW;
pub const CODE: usize = 0x2000_0000;
pub const STUBS: usize = ARENA + 1024 * 1024;
pub const STACK: usize = ARENA + WINDOW;
const _: () = assert!(HEAP_BASE + HEAP_LIMIT <= CODE);
fn base(service: bool) -> usize {
    STACK - if service { 896 * 1024 } else { 384 * 1024 }
}
#[repr(C, align(4096))]
struct Space {
    root: [u64; 512],
    middle: [u64; 512],
    leaves: [u64; 512],
    user: [u64; 512],
}

static mut SPACES: [Space; SLOTS] = [const {
    Space {
        root: [0; 512],
        middle: [0; 512],
        leaves: [0; 512],
        user: [0; 512],
    }
}; SLOTS];

// The page tables are identity mapped in the supervisor region. Only lattice
// updates them, with interrupts off while the kernel root is active.
pub unsafe fn prepare(
    slot: usize,
    image: &Image,
    service: bool,
    shared: Option<bool>,
    load: impl FnOnce(),
) -> usize {
    let size = image.size();
    assert!(slot < SLOTS && (1..=(1 << 30) - CODE).contains(&size));
    unsafe {
        let space = &mut *(&raw mut SPACES[slot]);
        let table = PRESENT | WRITE | USER;
        space.root[0] = space.middle.as_ptr() as u64 | table;
        unsafe extern "C" {
            static pci: u8;
            static ram: u8;
        }
        space.middle[4] = (&raw const ram as u64) | PRESENT | WRITE | NX;
        space.middle[3] = (&raw const pci as u64) | PRESENT | WRITE | NX;
        space.middle[0] = space.leaves.as_ptr() as u64 | table;
        for i in 0..4 {
            space.leaves[i] = (i * WINDOW) as u64 | PRESENT | WRITE | LARGE;
        }
        space.leaves[4] = space.user.as_ptr() as u64 | table;
        space.leaves[5..].fill(0);
        let end = CODE + size.next_multiple_of(PAGE);
        if !map(space, CODE, end, 0, 1 + (STACK - base(service)) / PAGE) {
            return 0;
        }
        let pool = &mut *(&raw mut POOL);
        space.user.fill(0);
        space.user[(STUBS - ARENA) / PAGE] = pool.take() | PRESENT | WRITE | NX;
        for entry in &mut space.user[(base(service) - ARENA) / PAGE..] {
            *entry = pool.take() | table | NX;
        }
        if let Some(edit) = shared {
            let base = (&raw mut SHARED.0) as usize;
            for offset in (0..SHARED_SIZE).step_by(PAGE) {
                space.user[(SHARED_BASE - ARENA + offset) / PAGE] =
                    (base + offset) as u64 | PRESENT | USER | NX | if edit { WRITE } else { 0 };
            }
        }
        let root = space.root.as_ptr() as usize;
        let kernel = depth::switch_root(root);
        core::ptr::write_bytes((CODE + size) as *mut u8, 0, end - CODE - size);
        core::ptr::write_bytes(STUBS as *mut u8, 0, PAGE);
        core::ptr::write_bytes(base(service) as *mut u8, 0, STACK - base(service));
        load();
        depth::switch_root(kernel);

        for (start, _, data, limit) in image.regions() {
            for offset in (start..limit).step_by(PAGE) {
                let va = CODE + offset;
                let entry = &mut (*entries(space.leaves[va / WINDOW]))[va / PAGE % 512];
                *entry |= USER;
                if offset < data {
                    *entry &= !(WRITE | NX);
                }
            }
        }
        let stub = &mut space.user[(STUBS - ARENA) / PAGE];
        *stub = (*stub & !(WRITE | NX)) | USER;
        root
    }
}

// Validate the whole span before forming a Rust slice. Reads into a guest
// require writable state or stack. Writes may also use image constants.
pub fn permits(
    service: usize,
    start: usize,
    len: usize,
    image: &Image,
    extended: bool,
    heap: usize,
) -> bool {
    if len > libquartz::BLOCK {
        return false;
    }
    let stack = start >= base(extended) && start <= STACK - len;
    let dynamic = start >= HEAP_BASE && start <= HEAP_BASE + heap - len;
    matches!(service, 0 | 2 | 4)
        && (stack
            || dynamic
            || image.regions().any(|(base, end, data, limit)| {
                (start >= CODE + data && start <= CODE + limit - len)
                    || (service != 0 && start >= CODE + base && start <= CODE + end - len)
            }))
}
