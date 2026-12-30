// Guests switch cooperatively. Allocation never yields to another thread.
use core::ptr::{copy_nonoverlapping, null_mut, write_bytes};
use libquartz::{BLOCK, HEAP_LIMIT};

#[repr(C, align(16))]
struct Block {
    size: usize,
    used: usize,
}
const HEADER: usize = size_of::<Block>();
static mut BASE: *mut u8 = null_mut();
static mut END: *mut u8 = null_mut();

#[unsafe(no_mangle)]
pub unsafe extern "C" fn malloc(n: usize) -> *mut u8 {
    if n == 0 || n > HEAP_LIMIT - HEADER {
        return null_mut();
    }
    let need = HEADER + n.next_multiple_of(16);
    unsafe {
        let mut p = BASE;
        loop {
            let mut available = 0;
            while p.wrapping_add(available) != END {
                let b = p.add(available).cast::<Block>();
                if (*b).used != 0 {
                    break;
                }
                available += (*b).size;
                if available >= need {
                    break;
                }
            }
            if available < need && p.wrapping_add(available) == END {
                let pages = (need - available).div_ceil(BLOCK);
                let Ok(start) = (*super::ENV).grow(pages as u32) else {
                    return null_mut();
                };
                if BASE.is_null() {
                    BASE = start;
                    p = start
                } else if start != END {
                    return null_mut();
                }
                END = start.add(pages * BLOCK);
                available += pages * BLOCK;
            }
            if available >= need {
                let mut size = available;
                if available >= need + HEADER + 16 {
                    size = need;
                    p.add(size).cast::<Block>().write(Block {
                        size: available - size,
                        used: 0,
                    });
                }
                p.cast::<Block>().write(Block { size, used: n });
                return p.add(HEADER);
            }
            p = p.add(available);
            p = p.add((*p.cast::<Block>()).size);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn free(p: *mut u8) {
    if !p.is_null() {
        unsafe { (*p.cast::<Block>().sub(1)).used = 0 }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn calloc(count: usize, size: usize) -> *mut u8 {
    let Some(n) = count.checked_mul(size) else {
        return null_mut();
    };
    unsafe {
        let p = malloc(n);
        if !p.is_null() {
            write_bytes(p, 0, n)
        }
        p
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn realloc(p: *mut u8, n: usize) -> *mut u8 {
    unsafe {
        if p.is_null() {
            return malloc(n);
        }
        if n == 0 {
            free(p);
            return null_mut();
        }
        let b = p.cast::<Block>().sub(1);
        if n <= (*b).size - HEADER {
            (*b).used = n;
            return p;
        }
        let next = malloc(n);
        if !next.is_null() {
            copy_nonoverlapping(p, next, (*b).used);
            free(p);
        }
        next
    }
}
