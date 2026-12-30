#![no_std]

pub const REVISION: u32 = 2;
pub const MAX_BINDINGS: usize = 8;
pub const DOCUMENT: u16 = 1;
pub const TERMINAL: u16 = 2;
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
}

impl Launch {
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
        unsafe { (self.read_fn)(handle, buffer.as_mut_ptr(), buffer.len().min(BLOCK)) }
    }

    pub fn write(&self, handle: u32, bytes: &[u8]) -> i32 {
        unsafe { (self.write_fn)(handle, bytes.as_ptr(), bytes.len().min(BLOCK)) }
    }
}

const _: () = assert!(size_of::<Binding>() == 24 && size_of::<Launch>() == 224);
