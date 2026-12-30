use core::ffi::{c_char, c_void};

// Volatile byte operations keep LLVM from calling these same primitives recursively.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn memset(dst: *mut c_void, c: i32, n: usize) -> *mut c_void {
    for i in 0..n {
        unsafe { dst.cast::<u8>().add(i).write_volatile(c as u8) }
    }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn memcpy(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    for i in 0..n {
        unsafe {
            dst.cast::<u8>()
                .add(i)
                .write_volatile(src.cast::<u8>().add(i).read_volatile())
        }
    }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn memmove(dst: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    if dst.cast_const() <= src {
        return unsafe { memcpy(dst, src, n) };
    }
    for i in (0..n).rev() {
        unsafe {
            dst.cast::<u8>()
                .add(i)
                .write_volatile(src.cast::<u8>().add(i).read_volatile())
        }
    }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn memcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    for i in 0..n {
        let d = unsafe { *a.cast::<u8>().add(i) as i32 - *b.cast::<u8>().add(i) as i32 };
        if d != 0 {
            return d;
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strncmp(a: *const c_char, b: *const c_char, n: usize) -> i32 {
    for i in 0..n {
        let (x, y) = unsafe { (*a.add(i) as u8, *b.add(i) as u8) };
        if x == 0 || x != y {
            return x as i32 - y as i32;
        }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcmp(a: *const c_char, b: *const c_char) -> i32 {
    unsafe { strncmp(a, b, usize::MAX) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcpy(dst: *mut c_char, src: *const c_char) -> *mut c_char {
    unsafe { memcpy(dst.cast(), src.cast(), super::strlen(src) + 1).cast() }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strchr(mut s: *const c_char, c: i32) -> *mut c_char {
    unsafe {
        loop {
            if *s == c as c_char {
                return s.cast_mut();
            }
            if *s == 0 {
                return core::ptr::null_mut();
            }
            s = s.add(1);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn strrchr(mut s: *const c_char, c: i32) -> *mut c_char {
    let mut last = core::ptr::null_mut();
    unsafe {
        loop {
            if *s == c as c_char {
                last = s.cast_mut()
            }
            if *s == 0 {
                return last;
            }
            s = s.add(1)
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strstr(mut s: *const c_char, needle: *const c_char) -> *mut c_char {
    unsafe {
        let n = super::strlen(needle);
        while *s != 0 && strncmp(s, needle, n) != 0 {
            s = s.add(1)
        }
        if *s != 0 || n == 0 {
            s.cast_mut()
        } else {
            core::ptr::null_mut()
        }
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strpbrk(mut s: *const c_char, set: *const c_char) -> *mut c_char {
    unsafe {
        while *s != 0 {
            if !strchr(set, *s as i32).is_null() {
                return s.cast_mut();
            }
            s = s.add(1)
        }
    }
    core::ptr::null_mut()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strncpy(dst: *mut c_char, src: *const c_char, n: usize) -> *mut c_char {
    unsafe {
        let mut i = 0;
        while i < n && *src.add(i) != 0 {
            *dst.add(i) = *src.add(i);
            i += 1
        }
        if i < n {
            memset(dst.add(i).cast(), 0, n - i);
        }
    }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strncat(dst: *mut c_char, src: *const c_char, n: usize) -> *mut c_char {
    unsafe {
        let tail = dst.add(super::strlen(dst));
        let mut i = 0;
        while i < n && *src.add(i) != 0 {
            *tail.add(i) = *src.add(i);
            i += 1
        }
        *tail.add(i) = 0;
    }
    dst
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcat(dst: *mut c_char, src: *const c_char) -> *mut c_char {
    unsafe { strncat(dst, src, usize::MAX) }
}

// LLVM may lower slice equality to bcmp in freestanding builds.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn bcmp(a: *const c_void, b: *const c_void, n: usize) -> i32 {
    unsafe { memcmp(a, b, n) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memchr(src: *const c_void, c: i32, n: usize) -> *mut c_void {
    for i in 0..n {
        let p = unsafe { src.cast::<u8>().add(i) };
        if unsafe { p.read() } == c as u8 {
            return p.cast_mut().cast();
        }
    }
    core::ptr::null_mut()
}

// The runtime supports the C locale.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcasecmp(a: *const c_char, b: *const c_char) -> i32 {
    unsafe { strncasecmp(a, b, usize::MAX) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn strncasecmp(a: *const c_char, b: *const c_char, n: usize) -> i32 {
    for i in 0..n {
        let x = unsafe { *a.add(i) as u8 }.to_ascii_lowercase();
        let y = unsafe { *b.add(i) as u8 }.to_ascii_lowercase();
        if x == 0 || x != y {
            return x as i32 - y as i32;
        }
    }
    0
}

unsafe fn span(mut s: *const c_char, set: *const c_char, accept: bool) -> usize {
    let mut n = 0;
    unsafe {
        while *s != 0 && strchr(set, *s as i32).is_null() != accept {
            n += 1;
            s = s.add(1);
        }
    }
    n
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strspn(s: *const c_char, set: *const c_char) -> usize {
    unsafe { span(s, set, true) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strcspn(s: *const c_char, set: *const c_char) -> usize {
    unsafe { span(s, set, false) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn memccpy(dst: *mut u8, src: *const u8, c: i32, n: usize) -> *mut u8 {
    for i in 0..n {
        unsafe {
            let byte = *src.add(i);
            *dst.add(i) = byte;
            if byte == c as u8 {
                return dst.add(i + 1);
            }
        }
    }
    core::ptr::null_mut()
}
