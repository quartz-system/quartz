// Guests switch cooperatively. Allocation never yields to another thread.
use core::ptr::{copy_nonoverlapping, null_mut, write_bytes};
use libquartz::{BLOCK, HEAP_LIMIT};

#[repr(C, align(16))]
struct Block {
    size: usize,
    used: usize,
}
const HEADER: usize = size_of::<Block>();
// Keep only free extents in address order. A live allocation never needs
// to be visited to find space for another one.
static mut FREE: *mut Block = null_mut();
static mut END: *mut u8 = null_mut();

unsafe fn link(b: *mut Block) -> *mut *mut Block {
    unsafe { b.add(1).cast() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn malloc(n: usize) -> *mut u8 {
    if n == 0 || n > HEAP_LIMIT - HEADER {
        return null_mut();
    }
    let need = HEADER + n.next_multiple_of(16);
    unsafe {
        let mut slot = &raw mut FREE;
        while !(*slot).is_null() && (**slot).size < need {
            if (*slot).cast::<u8>().add((**slot).size) == END {
                break;
            }
            slot = link(*slot);
        }
        let mut b = *slot;
        let (mut size, next) = if b.is_null() {
            (0, null_mut())
        } else {
            ((*b).size, *link(b))
        };
        if size < need {
            let pages = (need - size).div_ceil(BLOCK);
            let Ok(start) = (*super::ENV).grow(pages as u32) else {
                return null_mut();
            };
            if !END.is_null() && start != END {
                return null_mut();
            }
            if b.is_null() {
                b = start.cast();
            }
            END = start.add(pages * BLOCK);
            size += pages * BLOCK;
        }
        if size >= need + HEADER + 16 {
            let tail = b.cast::<u8>().add(need).cast::<Block>();
            tail.write(Block {
                size: size - need,
                used: 0,
            });
            *link(tail) = next;
            *slot = tail;
            size = need;
        } else {
            *slot = next;
        }
        b.write(Block { size, used: n });
        b.add(1).cast()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn free(p: *mut u8) {
    if p.is_null() {
        return;
    }
    unsafe {
        let b = p.cast::<Block>().sub(1);
        let mut slot = &raw mut FREE;
        let mut prev: *mut Block = null_mut();
        while !(*slot).is_null() && *slot < b {
            prev = *slot;
            slot = link(prev);
        }
        let next = *slot;
        if !next.is_null() && b.cast::<u8>().add((*b).size) == next.cast() {
            (*b).size += (*next).size;
            *slot = *link(next);
        }
        if !prev.is_null() && prev.cast::<u8>().add((*prev).size) == b.cast() {
            (*prev).size += (*b).size;
        } else {
            *link(b) = *slot;
            *slot = b;
        }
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
