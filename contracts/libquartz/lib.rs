#![no_std]

pub const REVISION: u32 = 4;
pub const MAX_BINDINGS: usize = 8;
pub const DOCUMENT: u16 = 1;
pub const TERMINAL: u16 = 2;
pub const STREAM: u16 = 3;
pub const DIRECTORY: u16 = 4;
pub const ETHERNET: u16 = 5;
pub const PROGRAM: u16 = 7;
pub const EXECUTE: u32 = 4;
pub const SPAWN: u8 = 240;
pub const WAIT: u8 = 241;
pub const CLOCK: u16 = 6;
pub const RESOLVE: u32 = 4;
pub const OPEN: u8 = 1;
pub const CREATE: u8 = 2;
pub const MKDIR: u8 = 3;
pub const REMOVE: u8 = 4;
pub const LIST: u8 = 5;
pub const MOVE: u8 = 6;
pub const REMOVE_TREE: u8 = 7;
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
    /// Each line binds a child role to a local handle. Returns a positive child ID.
    pub fn spawn(&self, program: u32, grants: &str) -> i32 {
        self.resolve(program, SPAWN, grants.as_bytes())
    }

    /// Consume the child's completion once. Negative values indicate a request error.
    pub fn wait(&self, child: u32) -> i32 {
        self.resolve(child, WAIT, &[])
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
    pub fn resolve(&self, dir: u32, action: u8, path: &[u8]) -> i32 {
        if path.len() > 255 {
            return INVALID;
        }
        let mut request = [0; 256];
        request[0] = action;
        request[1..1 + path.len()].copy_from_slice(path);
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

/// Private first-fit heap. N counts 64-byte blocks in the gem's zeroed state.
/// Declare one static Heap with #[global_allocator] to use Rust's alloc crate.
#[repr(C, align(4096))]
pub struct Heap<const N: usize> {
    storage: core::cell::UnsafeCell<[[u8; 64]; N]>,
    used: core::cell::UnsafeCell<[bool; N]>,
    locked: core::sync::atomic::AtomicBool,
}

impl<const N: usize> Heap<N> {
    pub const EMPTY: Self = Self {
        storage: core::cell::UnsafeCell::new([[0; 64]; N]),
        used: core::cell::UnsafeCell::new([false; N]),
        locked: core::sync::atomic::AtomicBool::new(false),
    };

    fn edit<T>(&self, f: impl FnOnce(&mut [bool; N], *mut u8) -> T) -> T {
        use core::sync::atomic::Ordering::{Acquire, Release};
        while self.locked.swap(true, Acquire) {
            core::hint::spin_loop();
        }
        // Only allocation metadata is borrowed. Live payloads stay with their owners.
        let result = unsafe { f(&mut *self.used.get(), self.storage.get().cast()) };
        self.locked.store(false, Release);
        result
    }
}

// The lock serializes allocation and release. Live ranges never overlap.
unsafe impl<const N: usize> Sync for Heap<N> {}
unsafe impl<const N: usize> core::alloc::GlobalAlloc for Heap<N> {
    unsafe fn alloc(&self, layout: core::alloc::Layout) -> *mut u8 {
        self.edit(|used, base| {
            let blocks = layout.size().div_ceil(64);
            let mut run = 0;
            for i in 0..N {
                let addr = base.wrapping_add(i * 64);
                if used[i] || (run == 0 && !addr.addr().is_multiple_of(layout.align())) {
                    run = 0;
                    continue;
                }
                run += 1;
                if run == blocks {
                    let start = i + 1 - run;
                    used[start..=i].fill(true);
                    return base.wrapping_add(start * 64);
                }
            }
            core::ptr::null_mut()
        })
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: core::alloc::Layout) {
        self.edit(|used, base| {
            let start = (ptr.addr() - base.addr()) / 64;
            used[start..start + layout.size().div_ceil(64)].fill(false);
        })
    }
}
