use core::{ffi::c_char, ptr::null_mut};
use libquartz::{AGAIN, BLOCK, Binding, CLOCK, DOCUMENT, MAX_HANDLES, READ, WRITE};

pub(super) fn binding(name: &[u8], interface: u16, rights: u32) -> Option<(usize, Binding)> {
    let env = unsafe { &*super::ENV };
    let mut key = [0; 16];
    for (i, byte) in name.iter().enumerate() {
        *key.get_mut(i)? = *byte;
    }
    for (i, b) in env.bindings.iter().take(env.count as usize).enumerate() {
        if b.interface == interface && b.rights == rights as u8 && b.name == key {
            return Some((i, *b));
        }
    }
    None
}

#[repr(C)]
pub struct Timespec {
    sec: i64,
    nsec: i64,
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn clock_gettime(id: i32, t: *mut Timespec) -> i32 {
    if id != 1 || t.is_null() {
        return -1;
    }
    let Some(ms) = milliseconds(b"time") else {
        return -1;
    };
    unsafe {
        t.write(Timespec {
            sec: ms / 1000,
            nsec: ms % 1000 * 1000000,
        })
    }
    0
}

#[derive(Clone, Copy)]
pub struct File {
    handle: u32,
    pub(super) writer: bool,
    derived: bool,
    position: usize,
    next: usize,
    end: usize,
    eof: bool,
    error: bool,
}
static mut BUFFERS: [[u8; BLOCK]; MAX_HANDLES] = [[0; BLOCK]; MAX_HANDLES];
static mut FILES: [Option<File>; MAX_HANDLES] = [None; MAX_HANDLES];

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fopen(name: *const c_char, mode: *const c_char) -> *mut File {
    unsafe {
        let bytes = core::slice::from_raw_parts(name.cast(), super::strlen(name));
        let rights = match core::slice::from_raw_parts(mode.cast(), super::strlen(mode)) {
            b"r" | b"rb" => READ,
            b"w" | b"wb" => WRITE,
            _ => return null_mut(),
        };
        let (handle, derived) = if let Some((_, b)) = binding(bytes, DOCUMENT, rights) {
            (b.handle, false)
        } else {
            let Some(h) = open_path(
                bytes,
                if rights == READ {
                    libquartz::OPEN
                } else {
                    libquartz::CREATE
                },
            ) else {
                return null_mut();
            };
            (h, true)
        };
        let slot = &mut *(&raw mut FILES)
            .cast::<Option<File>>()
            .add(handle as usize - 1);
        if slot.is_some() {
            return null_mut();
        }
        slot.insert(File {
            handle,
            derived,
            position: 0,
            next: 0,
            end: 0,
            writer: rights == WRITE,
            eof: false,
            error: false,
        })
    }
}

// Handle zero never names a document. Diagnostics use the granted console.
#[unsafe(no_mangle)]
pub extern "C" fn quartz_stderr() -> *mut File {
    static mut ERR: File = File {
        handle: 0,
        writer: true,
        derived: false,
        position: 0,
        next: 0,
        end: 0,
        eof: false,
        error: false,
    };
    &raw mut ERR
}

unsafe fn transfer(p: *mut u8, size: usize, count: usize, f: &mut File, write: bool) -> usize {
    if size == 0 || count == 0 {
        return 0;
    }
    let Some(len) = size.checked_mul(count) else {
        f.error = true;
        return 0;
    };
    if f.writer != write {
        f.error = true;
        return 0;
    }
    let env = unsafe { &*super::ENV };
    if f.handle == 0 {
        if super::output(unsafe { core::slice::from_raw_parts(p, len) }) < 0 {
            f.error = true;
            return 0;
        }
        return count;
    }
    let mut done = 0;
    while done < len && !f.eof && !f.error {
        let chunk = (len - done).min(BLOCK);
        // Pack indexes use many tiny reads. Only read ahead on private file handles.
        if !write && f.derived && (f.next < f.end || chunk < BLOCK) {
            let buf = unsafe {
                (&raw mut BUFFERS)
                    .cast::<u8>()
                    .add((f.handle as usize - 1) * BLOCK)
            };
            if f.next == f.end {
                let n = unsafe { (env.read_fn)(f.handle, buf, BLOCK) };
                if n == AGAIN {
                    continue;
                }
                if n == 0 {
                    f.eof = true;
                    break;
                }
                if n < 0 || n as usize > BLOCK {
                    f.error = true;
                    break;
                }
                f.next = 0;
                f.end = n as usize;
            }
            let n = chunk.min(f.end - f.next);
            unsafe {
                core::ptr::copy_nonoverlapping(buf.add(f.next), p.add(done), n);
            }
            f.next += n;
            done += n;
            continue;
        }
        f.next = 0;
        f.end = 0;
        let n = unsafe {
            if write {
                (env.write_fn)(f.handle, p.add(done), chunk)
            } else {
                (env.read_fn)(f.handle, p.add(done), chunk)
            }
        };
        if n == AGAIN {
            continue;
        }
        if n == 0 && !write {
            f.eof = true
        } else if n <= 0 || n as usize > chunk {
            f.error = true
        } else {
            done += n as usize
        }
    }
    f.position += done;
    done / size
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fread(p: *mut u8, size: usize, count: usize, f: &mut File) -> usize {
    unsafe { transfer(p, size, count, f, false) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwrite(p: *const u8, size: usize, count: usize, f: &mut File) -> usize {
    unsafe { transfer(p.cast_mut(), size, count, f, true) }
}
#[unsafe(no_mangle)]
pub extern "C" fn fputc(c: i32, f: &mut File) -> i32 {
    let byte = c as u8;
    if unsafe { fwrite(&byte, 1, 1, f) } == 1 {
        byte as i32
    } else {
        -1
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn feof(f: &File) -> i32 {
    f.eof as i32
}
#[unsafe(no_mangle)]
pub extern "C" fn ferror(f: &File) -> i32 {
    f.error as i32
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fclose(ptr: *mut File) -> i32 {
    unsafe {
        let f = ptr.read();
        if f.derived {
            if !f.writer && release(f.handle) != 0 {
                return -1;
            }
            (&raw mut FILES)
                .cast::<Option<File>>()
                .add(f.handle as usize - 1)
                .write(None);
        }
        if f.error || (f.handle != 0 && f.writer && ((*super::ENV).seal_fn)(f.handle) != 0) {
            return -1;
        }
        0
    }
}

pub(super) fn release(h: u32) -> i32 {
    unsafe { ((*super::ENV).resolve_fn)(h, &libquartz::RELEASE, 1) }
}

// The first component selects a granted directory. Chert validates the suffix.
pub(super) fn open_path(name: &[u8], action: u8) -> Option<u32> {
    let mut split = name.splitn(2, |&c| c == b'/');
    let role = split.next()?;
    let path = match split.next() {
        Some([]) => return None,
        Some(p) => p,
        None if action == libquartz::LIST => &[][..],
        None => return None,
    };
    let (_, root) = binding(role, libquartz::DIRECTORY, READ | WRITE)
        .or_else(|| binding(role, libquartz::DIRECTORY, READ))?;
    let h = unsafe { (*super::ENV).resolve(root.handle, action, path) };
    (h > 0 && h as usize <= MAX_HANDLES).then_some(h as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn fseek(f: &mut File, offset: i64, origin: i32) -> i32 {
    if f.writer || !(0..=2).contains(&origin) {
        return -1;
    }
    // Private file cursors can seek inside the last read without another call.
    let mut delta = offset;
    if f.derived && origin != 2 {
        let Some(target) = (if origin == 1 {
            (f.position as i64).checked_add(offset)
        } else {
            Some(offset)
        }) else {
            return -1;
        };
        if target < 0 {
            return -1;
        }
        let start = f.position - f.next;
        if (start..=start + f.end).contains(&(target as usize)) {
            f.position = target as usize;
            f.next = f.position - start;
            f.eof = false;
            return 0;
        }
        delta = target;
    }
    let whence = if f.derived && origin == 1 {
        0
    } else {
        origin as u8
    };
    let pos = unsafe { (*super::ENV).seek(f.handle, delta, whence) };
    if pos < 0 {
        return -1;
    }
    f.position = pos as usize;
    f.next = 0;
    f.end = 0;
    f.eof = false;
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn ftell(f: &File) -> i64 {
    if f.writer || f.derived {
        return f.position as i64;
    }
    unsafe { (*super::ENV).seek(f.handle, 0, 1).max(-1) as i64 }
}
#[unsafe(no_mangle)]
pub extern "C" fn rewind(f: &mut File) {
    fseek(f, 0, 0);
    f.error = false;
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fgetc(f: &mut File) -> i32 {
    let mut c = 0;
    if unsafe { fread(&mut c, 1, 1, f) } == 1 {
        c as i32
    } else {
        -1
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fgets(s: *mut c_char, n: i32, f: &mut File) -> *mut c_char {
    if n <= 0 {
        return null_mut();
    }
    let mut i = 0;
    while i < n - 1 {
        let c = unsafe { fgetc(f) };
        if c < 0 {
            if i == 0 || f.error {
                return null_mut();
            }
            break;
        }
        unsafe { *s.add(i as usize) = c as c_char }
        i += 1;
        if c == 10 {
            break;
        }
    }
    unsafe { *s.add(i as usize) = 0 }
    s
}

#[repr(C)]
pub struct Entry {
    kind: u8,
    name: [u8; 256],
}
pub struct Dir {
    handle: u32,
    entry: Entry,
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn opendir(name: *const c_char) -> *mut Dir {
    unsafe {
        let bytes = core::slice::from_raw_parts(name.cast(), super::strlen(name));
        let Some(handle) = open_path(bytes.strip_suffix(b"/").unwrap_or(bytes), libquartz::LIST) else {
            return null_mut();
        };
        let d = super::heap::calloc(1, size_of::<Dir>()).cast::<Dir>();
        if d.is_null() {
            release(handle);
        } else {
            (*d).handle = handle
        }
        d
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn readdir(d: &mut Dir) -> *mut Entry {
    let e = &mut d.entry;
    let n = unsafe { (*super::ENV).read(d.handle, &mut e.name) };
    if n <= 0 || n > 256 {
        return null_mut();
    }
    unsafe {
        let last = e.name.as_mut_ptr().add(n as usize - 1);
        if *last == b'/' {
            e.kind = 4;
            *last = 0
        } else if n < 256 {
            e.kind = 8;
            *last.add(1) = 0
        } else {
            return null_mut();
        }
    }
    e
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn closedir(d: *mut Dir) -> i32 {
    unsafe {
        let code = release((*d).handle);
        super::heap::free(d.cast());
        code
    }
}

// Writes already reach the scoped stream synchronously. Flushing must not seal it.
#[unsafe(no_mangle)]
pub extern "C" fn fflush(_: *mut File) -> i32 {
    0
}

// All quartz C streams are unbuffered. Other buffering requests fail.
#[unsafe(no_mangle)]
pub extern "C" fn setvbuf(f: *mut File, _: *mut u8, mode: i32, _: usize) -> i32 {
    if !f.is_null() && mode == 2 { 0 } else { -1 }
}

unsafe fn edit(name: *const c_char, action: u8, to: Option<*const c_char>) -> i32 {
    let path = unsafe { core::ffi::CStr::from_ptr(name) }.to_bytes();
    let Some(i) = path.iter().position(|&b| b == b'/') else {
        return -1;
    };
    let Some((_, root)) = binding(&path[..i], libquartz::DIRECTORY, READ | WRITE) else {
        return -1;
    };
    let from = &path[i + 1..];
    let env = unsafe { &*super::ENV };
    let status = if let Some(dest) = to {
        let dest = unsafe { core::ffi::CStr::from_ptr(dest) }.to_bytes();
        let Some(dest) = dest.strip_prefix(&path[..=i]) else {
            return -1;
        };
        env.move_entry(root.handle, from, dest)
    } else {
        env.resolve(root.handle, action, from)
    };
    if status == 0 { 0 } else { -1 }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn remove(name: *const c_char) -> i32 {
    unsafe { edit(name, libquartz::REMOVE, None) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rename(from: *const c_char, to: *const c_char) -> i32 {
    unsafe { edit(from, libquartz::MOVE, Some(to)) }
}

pub(super) fn milliseconds(role: &[u8]) -> Option<i64> {
    let (_, b) = binding(role, CLOCK, READ)?;
    let mut data = [0; 8];
    if unsafe { (*super::ENV).read(b.handle, &mut data) } != 8 {
        return None;
    }
    Some(i64::from_le_bytes(data))
}
#[unsafe(no_mangle)]
pub extern "C" fn clock() -> i64 {
    milliseconds(b"cpu").unwrap_or(-1)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn time(out: *mut i64) -> i64 {
    let t = milliseconds(b"wall").map_or(-1, |ms| ms / 1000);
    if !out.is_null() {
        unsafe { out.write(t) }
    }
    t
}

// UTC, Gregorian calendar, years 1970 through 9999.
#[repr(C)]
pub struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    day: i32,
    month: i32,
    year: i32,
    weekday: i32,
    yearday: i32,
    dst: i32,
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn localtime(t: *const i64) -> *mut Tm {
    static mut RESULT: core::mem::MaybeUninit<Tm> = core::mem::MaybeUninit::uninit();
    if t.is_null() {
        return null_mut();
    }
    let seconds = unsafe { *t };
    if !(0..=253402300799).contains(&seconds) {
        return null_mut();
    }
    let mut days = seconds / 86400;
    let weekday = ((days + 4) % 7) as i32;
    let mut year = 1970;
    let leap = |y: i64| i64::from(y % 4 == 0 && (y % 100 != 0 || y % 400 == 0));
    while days >= 365 + leap(year) {
        days -= 365 + leap(year);
        year += 1
    }
    let yearday = days as i32;
    let months = [31, 28 + leap(year), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut month = 0;
    while days >= months[month] {
        days -= months[month];
        month += 1
    }
    let result = (&raw mut RESULT).cast::<Tm>();
    unsafe {
        result.write(Tm {
            sec: (seconds % 60) as i32,
            min: (seconds / 60 % 60) as i32,
            hour: (seconds / 3600 % 24) as i32,
            day: days as i32 + 1,
            month: month as i32,
            year: year as i32 - 1900,
            weekday,
            yearday,
            dst: 0,
        });
    }
    result
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ctime(t: *const i64) -> *mut c_char {
    unsafe { asctime(localtime(t)) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn asctime(t: *const Tm) -> *mut c_char {
    static mut TEXT: [u8; 26] = [0; 26];
    let Some(t) = (unsafe { t.as_ref() }) else {
        return null_mut();
    };
    if !(0..7).contains(&t.weekday)
        || !(0..12).contains(&t.month)
        || !(0..=8099).contains(&t.year)
        || !(1..=31).contains(&t.day)
        || !(0..24).contains(&t.hour)
        || !(0..60).contains(&t.min)
        || !(0..=60).contains(&t.sec)
    {
        return null_mut();
    }
    let year = t.year + 1900;
    let weekday = t.weekday as usize * 3;
    let month = t.month as usize;
    let mut text = *b"Sun Jan  1 00:00:00 1970\n\0";
    text[..3].copy_from_slice(&b"SunMonTueWedThuFriSat"[weekday..weekday + 3]);
    text[4..7].copy_from_slice(&b"JanFebMarAprMayJunJulAugSepOctNovDec"[month * 3..month * 3 + 3]);
    for (i, n) in [
        (8, t.day),
        (11, t.hour),
        (14, t.min),
        (17, t.sec),
        (20, year / 100),
        (22, year % 100),
    ] {
        text[i] = b'0' + (n / 10) as u8;
        text[i + 1] = b'0' + (n % 10) as u8;
    }
    if text[8] == b'0' {
        text[8] = b' '
    }
    unsafe { TEXT = text }
    (&raw mut TEXT).cast()
}

// Directory access comes from the parent binding. Chert has no mode bits.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mkdir(name: *const c_char, _mode: u32) -> i32 {
    unsafe { edit(name, libquartz::MKDIR, None) }
}

#[unsafe(no_mangle)]
pub extern "C" fn fileno(file: *mut File) -> i32 {
    if file == quartz_stderr() {
        return 2;
    }
    // Other streams are currently direct bindings without POSIX descriptors.
    unsafe {
        *super::threads::quartz_errno() = 9;
    }
    -1
}

// Both clocks use UTC until a timezone is bound.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gmtime(t: *const i64) -> *mut Tm {
    unsafe { localtime(t) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn strftime(
    dst: *mut u8,
    cap: usize,
    fmt: *const c_char,
    time: *const Tm,
) -> usize {
    if cap == 0 || dst.is_null() || fmt.is_null() || time.is_null() {
        return 0;
    }
    let t = unsafe { &*time };
    let mut format = unsafe { core::ffi::CStr::from_ptr(fmt) }
        .to_bytes()
        .iter()
        .copied();
    let mut n = 0;
    let mut put = |bytes: &[u8]| {
        if bytes.len() >= cap - n {
            return false;
        }
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.add(n), bytes.len());
        }
        n += bytes.len();
        true
    };
    let digits = |v: i32| [b'0' + (v / 10) as u8, b'0' + (v % 10) as u8];
    if !(0..=8099).contains(&t.year)
        || !(0..12).contains(&t.month)
        || !(0..7).contains(&t.weekday)
        || !(1..=31).contains(&t.day)
        || !(0..24).contains(&t.hour)
        || !(0..60).contains(&t.min)
        || !(0..=60).contains(&t.sec)
    {
        return 0;
    }
    let year = t.year + 1900;
    while let Some(byte) = format.next() {
        let ok = if byte != b'%' {
            put(&[byte])
        } else {
            match format.next() {
                Some(b'%') => put(b"%"),
                Some(b'a') => put(&b"SunMonTueWedThuFriSat"[t.weekday as usize * 3..][..3]),
                Some(b'b') => {
                    put(&b"JanFebMarAprMayJunJulAugSepOctNovDec"[t.month as usize * 3..][..3])
                }
                Some(b'Y') => put(&digits(year / 100)) && put(&digits(year % 100)),
                Some(b'y') => put(&digits(year % 100)),
                Some(b'm') => put(&digits(t.month + 1)),
                Some(b'd') => put(&digits(t.day)),
                Some(b'H') => put(&digits(t.hour)),
                Some(b'M') => put(&digits(t.min)),
                Some(b'S') => put(&digits(t.sec)),
                Some(b'Z') => put(b"UTC"),
                Some(b'z') => put(b"+0000"),
                _ => false,
            }
        };
        if !ok {
            return 0;
        }
    }
    unsafe {
        dst.add(n).write(0);
    }
    n
}
