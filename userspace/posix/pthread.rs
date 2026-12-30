// POSIX callbacks return a pointer. Preserve it across the common scheduler.
use super::{Entry, create, finish, join, thrd_current};
const EAGAIN: i32 = 11;
const EINVAL: i32 = 22;
const EDEADLK: i32 = 35;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pthread_create(
    id: *mut usize,
    attr: *const u8,
    run: unsafe extern "C" fn(*mut u8) -> *mut u8,
    arg: *mut u8,
) -> i32 {
    if !attr.is_null() {
        return EINVAL;
    }
    if unsafe { create(id, Entry::Pointer(run), arg) } == 0 {
        0
    } else {
        EAGAIN
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pthread_exit(value: *mut u8) -> ! {
    unsafe { finish(value as usize) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pthread_join(id: usize, out: *mut *mut u8) -> i32 {
    if id == thrd_current() {
        return EDEADLK;
    }
    let Some(value) = (unsafe { join(id) }) else {
        return EINVAL;
    };
    if !out.is_null() {
        unsafe { *out = value as *mut u8 }
    }
    0
}
