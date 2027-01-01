#![no_std]

pub const REVISION: u32 = 4;
pub const MAX_BINDINGS: usize = 8;
// Derived file handles do not enlarge the launch ABI.
pub const MAX_HANDLES: usize = 32;
pub const DOCUMENT: u16 = 1;
pub const TERMINAL: u16 = 2;
pub const STREAM: u16 = 3;
pub const DIRECTORY: u16 = 4;
pub const ETHERNET: u16 = 5;
pub const SHARED: u16 = 8;
pub const SHARED_BASE: usize = 0x901000;
pub const SHARED_SIZE: usize = 64 * 1024;
pub const HEAP_BASE: usize = 0xa00000;
pub const HEAP_LIMIT: usize = 256 * 1024 * 1024;
pub const GROW: u8 = 243;
pub const PROGRAM: u16 = 7;
pub const EXECUTE: u32 = 4;
pub const SPAWN: u8 = 240;
pub const WAIT: u8 = 241;
pub const TERMINATE: u8 = 242;
pub const TERMINATED: i32 = 29;
pub const CLOCK: u16 = 6;
pub const DISPLAY: u16 = 9;
pub const INPUT: u16 = 10;
pub const AUDIO: u16 = 11;
pub const DATAGRAM: u16 = 12;
pub const MATCH_PEER: u8 = 244;
pub const RESOLVE: u32 = 4;
pub const OPEN: u8 = 1;
pub const CREATE: u8 = 2;
pub const MKDIR: u8 = 3;
pub const REMOVE: u8 = 4;
pub const LIST: u8 = 5;
pub const MOVE: u8 = 6;
pub const REMOVE_TREE: u8 = 7;
pub const SEEK: u8 = 8;
pub const RELEASE: u8 = 9;
pub const MISSING: i32 = -6;
pub const CONFLICT: i32 = -7;
pub const SEAL: u32 = 3;
pub const FULL: i32 = -5;
pub const AGAIN: i32 = -4;
pub const WOULD_BLOCK: i32 = -10;
pub const READ: u32 = 1;
pub const WRITE: u32 = 2;
pub const END: i32 = 0;
pub const BLOCK: usize = 4096;
pub const INVALID: i32 = -1;
pub type ReadFn = unsafe extern "C" fn(u32, *mut u8, usize) -> i32;
pub type WriteFn = unsafe extern "C" fn(u32, *const u8, usize) -> i32;
pub const DENIED: i32 = -2;
pub const GONE: i32 = -3;

/// A description for the guest. Only the provider's copy grants access.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Binding {
    pub name: [u8; 16],
    pub handle: u32,
    pub interface: u16,
    pub revision: u8,
    pub rights: u8,
}

#[repr(C)]
pub struct Launch {
    pub revision: u32,
    pub count: u32,
    pub read_fn: ReadFn,
    pub write_fn: WriteFn,
    pub exit: extern "C" fn(u8) -> !,
    pub bindings: [Binding; MAX_BINDINGS],
    pub resolve_fn: WriteFn,
    pub seal_fn: extern "C" fn(u32) -> i32,
}

impl Launch {
    /// Append zeroed private pages. Their addresses stay valid until exit.
    #[inline(always)]
    pub fn grow(&self, pages: u32) -> Result<*mut u8, i32> {
        let address = unsafe { (self.resolve_fn)(pages, &GROW, 1) };
        if address < 0 {
            Err(address)
        } else {
            Ok(address as usize as *mut u8)
        }
    }

    /// The caller must synchronize shared accesses and respect the binding's rights.
    pub fn shared(&self, role: &[u8]) -> Option<*const u8> {
        (self.lookup(role)?.interface == SHARED).then_some(SHARED_BASE as *const u8)
    }

    /// Each line binds a child role to a local handle. Returns a positive child ID.
    pub fn spawn(&self, program: u32, grants: &str) -> i32 {
        self.resolve(program, SPAWN, grants.as_bytes())
    }

    /// Consume the child's completion once. Negative values indicate a request error.
    pub fn wait(&self, child: u32) -> i32 {
        self.resolve(child, WAIT, &[])
    }

    /// Stop a direct child's subtree. Wait still consumes its status.
    pub fn terminate(&self, child: u32) -> i32 {
        self.resolve(child, TERMINATE, &[])
    }

    /// Seek a readable snapshot relative to start (0), current (1) or end (2).
    #[inline(always)]
    pub fn seek(&self, handle: u32, offset: i64, origin: u8) -> i32 {
        let [a, b, c, d, e, f, g, h] = offset.to_le_bytes();
        let data = [SEEK, origin, a, b, c, d, e, f, g, h];
        unsafe { (self.resolve_fn)(handle, data.as_ptr(), data.len()) }
    }

    /// Move a subtree or file within a single writable directory grant.
    pub fn move_entry(&self, dir: u32, from: &[u8], to: &[u8]) -> i32 {
        if from.len() > 255 || to.len() > 255 || from.contains(&0) || to.contains(&0) {
            return INVALID;
        }
        let mut request = [0; 512];
        request[0] = MOVE;
        request[1..1 + from.len()].copy_from_slice(from);
        let end = 2 + from.len() + to.len();
        request[2 + from.len()..end].copy_from_slice(to);
        unsafe { (self.resolve_fn)(dir, request.as_ptr(), end) }
    }

    /// Open a relative document or directory, or stage one directory edit.
    #[inline(always)]
    pub fn resolve(&self, dir: u32, action: u8, path: &[u8]) -> i32 {
        if path.len() > 255 {
            return INVALID;
        }
        let mut request = [0; 256];
        request[0] = action;
        // The length check leaves space for the action byte in this private buffer.
        unsafe {
            core::ptr::copy_nonoverlapping(path.as_ptr(), request.as_mut_ptr().add(1), path.len())
        };
        unsafe { (self.resolve_fn)(dir, request.as_ptr(), 1 + path.len()) }
    }

    pub fn lookup(&self, role: &[u8]) -> Option<&Binding> {
        if self.revision != REVISION || role.is_empty() || role.len() > 16 || role.contains(&0) {
            return None;
        }
        self.bindings
            .get(..self.count as usize)?
            .iter()
            .find(|binding| {
                binding.name.starts_with(role) && binding.name[role.len()..].iter().all(|b| *b == 0)
            })
    }

    #[inline(always)]
    pub fn read(&self, handle: u32, buffer: &mut [u8]) -> i32 {
        loop {
            let n = unsafe { (self.read_fn)(handle, buffer.as_mut_ptr(), buffer.len().min(BLOCK)) };
            if n != AGAIN {
                return n;
            }
        }
    }

    /// Close this stream end or finish a replacement for publication on success.
    pub fn seal(&self, handle: u32) -> i32 {
        (self.seal_fn)(handle)
    }

    pub fn write(&self, handle: u32, bytes: &[u8]) -> i32 {
        loop {
            let n = unsafe { (self.write_fn)(handle, bytes.as_ptr(), bytes.len().min(BLOCK)) };
            if n != AGAIN {
                return n;
            }
        }
    }
}

const _: () = assert!(size_of::<Binding>() == 24 && size_of::<Launch>() == 240);

use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, Ordering},
};

struct Locked<T> {
    value: UnsafeCell<T>,
    busy: AtomicBool,
}
// Only allocator metadata is locked. Live payloads stay with their owners.
unsafe impl<T: Send> Sync for Locked<T> {}
impl<T> Locked<T> {
    const fn new(value: T) -> Self {
        Self {
            value: UnsafeCell::new(value),
            busy: AtomicBool::new(false),
        }
    }
    fn edit<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        while self.busy.swap(true, Ordering::Acquire) {
            core::hint::spin_loop()
        }
        let result = unsafe { f(&mut *self.value.get()) };
        self.busy.store(false, Ordering::Release);
        result
    }
}

fn first_fit(
    used: &[bool],
    base: usize,
    unit: usize,
    layout: Layout,
) -> Option<core::ops::Range<usize>> {
    let count = layout.size().div_ceil(unit);
    let mut run = 0;
    for (i, &taken) in used.iter().enumerate() {
        if taken || (run == 0 && !(base + i * unit).is_multiple_of(layout.align())) {
            run = 0;
            continue;
        }
        run += 1;
        if run == count {
            return Some(i + 1 - run..i + 1);
        }
    }
    None
}

/// Fixed private heap of N 64-byte blocks.
#[repr(C, align(4096))]
pub struct Heap<const N: usize> {
    storage: UnsafeCell<[[u8; 64]; N]>,
    used: Locked<[bool; N]>,
}
impl<const N: usize> Heap<N> {
    pub const EMPTY: Self = Self {
        storage: UnsafeCell::new([[0; 64]; N]),
        used: Locked::new([false; N]),
    };
}
// The lock serializes allocation and release. Live ranges never overlap.
unsafe impl<const N: usize> Sync for Heap<N> {}
unsafe impl<const N: usize> GlobalAlloc for Heap<N> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let base = self.storage.get().cast::<u8>();
        self.used.edit(|used| {
            let Some(range) = first_fit(used, base.addr(), 64, layout) else {
                return core::ptr::null_mut();
            };
            let ptr = base.wrapping_add(range.start * 64);
            used[range].fill(true);
            ptr
        })
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let start = (ptr.addr() - self.storage.get().addr()) / 64;
        self.used
            .edit(|used| used[start..start + layout.size().div_ceil(64)].fill(false));
    }
}

struct Pages {
    used: [bool; HEAP_LIMIT / BLOCK],
    committed: usize,
    grow: Option<WriteFn>,
}

/// Page-granular global allocator. Freed pages stay committed for reuse.
pub struct GrowingHeap(Locked<Pages>);
impl GrowingHeap {
    pub const EMPTY: Self = Self(Locked::new(Pages {
        used: [false; HEAP_LIMIT / BLOCK],
        committed: 0,
        grow: None,
    }));
    /// # Safety
    /// Use the host launch table and give this allocator exclusive use of grow.
    pub unsafe fn start(&self, env: &Launch) {
        self.0.edit(|p| p.grow = Some(env.resolve_fn));
    }
}
unsafe impl GlobalAlloc for GrowingHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.0.edit(|p| {
            let Some(range) = first_fit(&p.used, HEAP_BASE, BLOCK, layout) else {
                return core::ptr::null_mut();
            };
            if range.end > p.committed {
                let Some(grow) = p.grow else {
                    return core::ptr::null_mut();
                };
                let count = range.end - p.committed;
                let addr = unsafe { grow(count as u32, &GROW, 1) };
                if addr as usize != HEAP_BASE + p.committed * BLOCK {
                    return core::ptr::null_mut();
                }
                p.committed = range.end;
            }
            let address = HEAP_BASE + range.start * BLOCK;
            p.used[range].fill(true);
            address as *mut u8
        })
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let start = (ptr.addr() - HEAP_BASE) / BLOCK;
        self.0
            .edit(|p| p.used[start..start + layout.size().div_ceil(BLOCK)].fill(false));
    }
}
