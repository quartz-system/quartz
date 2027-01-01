// One virtual display, single producer. Hosted GL extends the frame region for desktop displays.
use core::sync::atomic::{AtomicU32, Ordering};
pub const SIZE: usize = 16 << 20;
const FRAME: usize = SIZE / 2;
pub struct Queue {
    base: *mut u8,
    used: usize,
    snapshot: u32,
    capacity: usize,
    direct: bool,
    swap: bool,
    wait: Option<fn(&AtomicU32) -> bool>,
    reply: Option<(usize, usize)>,
}
impl Queue {
    /// # Safety
    /// The provider owns the aligned mailbox for the entire session.
    pub unsafe fn new(base: *mut u8) -> Self {
        Self {
            base,
            used: 0,
            snapshot: 0,
            capacity: FRAME,
            direct: false,
            swap: false,
            wait: None,
            reply: None,
        }
    }
    /// # Safety
    /// The mapping must include an 8192 x 8192 RGBA frame after the command area.
    pub unsafe fn hosted(base: *mut u8, wait: fn(&AtomicU32) -> bool) -> Self {
        Self {
            wait: Some(wait),
            capacity: 256 << 20,
            ..unsafe { Self::new(base) }
        }
    }
    pub fn resize(&mut self, [w, h]: [u16; 2]) -> bool {
        if !self.direct
            || self.used != 0
            || self.capacity == FRAME
            || !(320..=8192).contains(&w)
            || !(200..=8192).contains(&h)
        {
            return false;
        }
        self.snapshot = 0;
        unsafe {
            self.base
                .add(12)
                .cast::<u32>()
                .write_volatile(w as u32 | ((h as u32) << 16));
        }
        self.submit(6)
    }
    fn submit(&mut self, op: u32) -> bool {
        unsafe {
            let flag = &*self.base.cast::<AtomicU32>();
            if flag.load(Ordering::Acquire) != 0 {
                return false;
            }
            self.base
                .add(4)
                .cast::<u32>()
                .write_volatile(self.used as u32);
            flag.store(op, Ordering::Release);
            self.used = 0;
            if let Some(wait) = self.wait {
                return wait(flag);
            }
            for _ in 0..50_000_000 {
                match flag.load(Ordering::Acquire) {
                    0 => return true,
                    1..=7 => core::hint::spin_loop(),
                    _ => return false,
                }
            }
        }
        false
    }
    // An explicit handshake keeps legacy command streams on QG1.
    pub fn open_gl(&mut self, drawable: impl FnOnce() -> Option<u32>) -> bool {
        if self.used != 0
            || unsafe { self.base.add(8).cast::<u32>().read_volatile() }
                != u32::from_le_bytes(*b"QGL1")
        {
            return false;
        }
        if !self.direct
            && self.capacity > FRAME
            && unsafe { self.base.add(16).read_volatile() } == 1
        {
            let Some(window) = drawable() else {
                return false;
            };
            unsafe {
                self.base.add(12).cast::<u32>().write_volatile(window);
            }
            if !self.submit(7) {
                return false;
            }
            self.swap = unsafe { self.base.add(16).read_volatile() } == 2;
        }
        self.direct = true;
        true
    }
    pub fn read_pixels(&mut self, out: &mut [u8]) -> Option<i32> {
        let (offset, n) = self.reply.take()?;
        if n != out.len() {
            return Some(-1);
        }
        unsafe {
            core::ptr::copy_nonoverlapping(self.base.add(FRAME + offset), out.as_mut_ptr(), n)
        }
        Some(n as i32)
    }
    pub fn push(&mut self, mode: [u16; 2], b: &[u8], show: impl FnOnce(&[u8]) -> bool) -> bool {
        if b.len() > 4096 {
            return false;
        }
        self.reply = None;
        if self.direct && b != [0; 4] && !(b.len() == 16 && b.starts_with(&9u32.to_le_bytes())) {
            self.snapshot = 0;
            if b.len() < 16 || b.len() % 4 != 0 {
                return false;
            }
            unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), self.base.add(4096), b.len()) }
            self.used = b.len();
            if !self.submit(5) {
                return false;
            }
            self.reply = Some((
                0,
                if b.starts_with(&33u32.to_le_bytes()) {
                    4096
                } else {
                    4
                },
            ));
            return true;
        }
        if b.len() == 16 && b[..4] == 9u32.to_le_bytes() {
            let word = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
            let (id, offset, n) = (word(4), word(8) as usize, word(12) as usize);
            let size = mode[0] as usize * mode[1] as usize * 4;
            if !matches!(id, 2 | 3)
                || n == 0
                || n > 4096
                || offset + n > size
                || size > self.capacity
            {
                return false;
            }
            if self.snapshot != id && !self.submit(id + 1) {
                return false;
            }
            self.snapshot = id;
            self.reply = Some((offset, n));
            return true;
        }
        self.snapshot = 0;
        if b == [0; 4] {
            let n = mode[0] as usize * mode[1] as usize * 4;
            if n > self.capacity || !self.submit(2) {
                return false;
            }
            return self.swap
                || show(unsafe { core::slice::from_raw_parts(self.base.add(FRAME), n) });
        }
        if self.used + b.len() > FRAME - 4096 && !self.submit(1) {
            return false;
        }
        unsafe {
            core::ptr::copy_nonoverlapping(b.as_ptr(), self.base.add(4096 + self.used), b.len())
        }
        self.used += b.len();
        true
    }
}
