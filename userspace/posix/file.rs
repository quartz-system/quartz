// Cooperative tasks share one descriptor namespace. Duplicates share the FILE cursor.
#![allow(unsafe_op_in_unsafe_fn)]
use super::{
    io,
    socket::{fail, vacant},
};
use core::{ffi::CStr, ptr::null_mut};
use libquartz::{DIRECTORY, READ, WRITE};

static mut FILES: [*mut io::File; 1024] = [null_mut(); 1024];

pub(super) unsafe fn occupied(fd: i32) -> bool {
    (3..1024).contains(&fd) && !FILES[fd as usize].is_null()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn open(path: *const i8, flags: i32) -> i32 {
    // Chert stages replacement on create. Never truncate for unsupported modes.
    let mode = match flags {
        0 => c"rb",
        577 => c"wb", // O_WRONLY | O_CREAT | O_TRUNC
        _ => return fail(95),
    };
    let Some(slot) = vacant() else {
        return fail(24);
    };
    let file = io::fopen(path, mode.as_ptr());
    if file.is_null() {
        return fail(if flags == 0 { 2 } else { 13 });
    }
    FILES[slot] = file;
    slot as i32
}

#[unsafe(no_mangle)]
unsafe extern "C" fn dup(fd: i32) -> i32 {
    if !occupied(fd) {
        return fail(9);
    }
    let Some(slot) = vacant() else {
        return fail(24);
    };
    FILES[slot] = FILES[fd as usize];
    slot as i32
}

pub(super) unsafe fn close_file(fd: i32) -> i32 {
    let file = FILES[fd as usize];
    FILES[fd as usize] = null_mut();
    if (3..1024).any(|i| FILES[i] == file) {
        return 0;
    }
    if io::fclose(file) != 0 {
        return fail(5);
    }
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn lseek(fd: i32, offset: i64, origin: i32) -> i64 {
    if !occupied(fd) {
        return fail(9) as i64;
    }
    let f = &mut *FILES[fd as usize];
    if (offset != 0 || origin != 1) && io::fseek(f, offset, origin) != 0 {
        return fail(22) as i64;
    }
    io::ftell(f)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn read(fd: i32, p: *mut u8, n: usize) -> isize {
    if !occupied(fd) {
        return fail(9) as isize;
    }
    let f = &mut *FILES[fd as usize];
    if f.writer {
        return fail(9) as isize;
    }
    let count = io::fread(p, 1, n, f);
    if count == 0 && io::ferror(f) != 0 {
        return fail(5) as isize;
    }
    count as isize
}

#[unsafe(no_mangle)]
unsafe extern "C" fn write(fd: i32, p: *const u8, n: usize) -> isize {
    if fd == 1 || fd == 2 {
        if n == 0 {
            return 0;
        }
        return if super::output(core::slice::from_raw_parts(p, n)) == 0 {
            n as isize
        } else {
            fail(5) as isize
        };
    }
    if !occupied(fd) {
        return fail(9) as isize;
    }
    let f = &mut *FILES[fd as usize];
    if !f.writer {
        return fail(9) as isize;
    }
    let count = io::fwrite(p, 1, n, f);
    if count == 0 && io::ferror(f) != 0 {
        return fail(5) as isize;
    }
    count as isize
}

#[unsafe(no_mangle)]
unsafe extern "C" fn unlink(path: *const i8) -> i32 {
    if io::remove(path) == 0 { 0 } else { fail(13) }
}

#[repr(C)]
struct Stat {
    mode: u32,
    size: i64,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stat(path: *const i8, out: &mut Stat) -> i32 {
    let name = CStr::from_ptr(path).to_bytes();
    let dir = name.strip_suffix(b"/").unwrap_or(name);
    let role = dir.split(|&b| b == b'/').next().unwrap();
    let writable = io::binding(role, DIRECTORY, READ | WRITE).is_some();
    let (handle, mode, size) = if let Some(h) = io::open_path(name, libquartz::OPEN) {
        (h, 0o100400, (*super::ENV).seek(h, 0, 2) as i64)
    } else if let Some(h) = io::open_path(dir, libquartz::LIST) {
        (h, 0o40500, 0)
    } else {
        return fail(2);
    };
    if io::release(handle) != 0 || size < 0 {
        return fail(5);
    }
    *out = Stat {
        mode: mode | if writable { 0o200 } else { 0 },
        size,
    };
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn access(path: *const i8, mode: u32) -> i32 {
    if mode > 7 {
        return fail(22);
    }
    let mut info = Stat { mode: 0, size: 0 };
    if stat(path, &mut info) != 0 {
        return -1;
    }
    if (info.mode >> 6) & mode == mode {
        0
    } else {
        fail(13)
    }
}
