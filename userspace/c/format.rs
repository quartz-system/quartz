use super::io::{File, fgetc, fseek, fwrite};
unsafe extern "C" {
    fn q_next(ap: *mut u8, kind: i32) -> usize;
}

struct Output {
    file: *mut File,
    dst: *mut u8,
    cap: usize,
    count: usize,
    buf: [u8; 128],
    used: usize,
}

impl Output {
    unsafe fn flush(&mut self) -> bool {
        let n = self.used;
        self.used = 0;
        if n == 0 {
            return true;
        }
        unsafe {
            if self.file.is_null() {
                super::output(core::slice::from_raw_parts(self.buf.as_ptr(), n)) == 0
            } else {
                fwrite(self.buf.as_ptr(), 1, n, &mut *self.file) == n
            }
        }
    }
    unsafe fn put(&mut self, c: u8) -> bool {
        unsafe {
            if self.count == i32::MAX as usize {
                return false;
            }
            if !self.file.is_null() || (self.dst.is_null() && self.cap == usize::MAX) {
                if self.used == 128 && !self.flush() {
                    return false;
                }
                *self.buf.as_mut_ptr().add(self.used) = c;
                self.used += 1;
            } else if self.count + 1 < self.cap {
                *self.dst.add(self.count) = c
            }
            self.count += 1;
            true
        }
    }
}

unsafe fn width(fmt: &mut *const u8) -> Option<usize> {
    let mut n = 0;
    unsafe {
        while (**fmt).is_ascii_digit() {
            n = n * 10 + (**fmt - b'0') as usize;
            if n > 65535 {
                return None;
            }
            *fmt = fmt.add(1);
        }
    }
    Some(n)
}

fn kind(c: u8, wide: bool) -> u8 {
    match (c, wide) {
        (b'd' | b'i', false) => b'd',
        (b'd' | b'i', true) => b'l',
        (b'u' | b'x' | b'X', false) => b'u',
        (b'u' | b'x' | b'X', true) => b'z',
        (b's' | b'c', false) => c,
        _ => 0,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn q_print(
    file: *mut File,
    dst: *mut u8,
    cap: usize,
    mut fmt: *const u8,
    ap: *mut u8,
) -> i32 {
    let mut out = Output {
        file,
        dst,
        cap,
        count: 0,
        buf: [0; 128],
        used: 0,
    };
    unsafe {
        while *fmt != 0 {
            let ch = *fmt;
            fmt = fmt.add(1);
            if ch != b'%' {
                if !out.put(ch) {
                    return -1;
                }
                continue;
            }
            let mut zero = false;
            let mut alternate = false;
            let mut sign = 0;
            let mut left = false;
            loop {
                match *fmt {
                    b'0' => zero = true,
                    b'#' => alternate = true,
                    b'-' => left = true,
                    b'+' => sign = b'+',
                    b' ' => {
                        if sign == 0 {
                            sign = b' '
                        }
                    }
                    _ => break,
                }
                fmt = fmt.add(1);
            }
            let w = if *fmt == b'*' {
                fmt = fmt.add(1);
                let arg = q_next(ap, b'd' as i32) as i32;
                left |= arg < 0;
                arg.unsigned_abs() as usize
            } else {
                let Some(w) = width(&mut fmt) else { return -1 };
                w
            };
            if w > 65535 {
                return -1;
            }
            let mut precision = None;
            if *fmt == b'.' {
                fmt = fmt.add(1);
                if *fmt == b'*' {
                    let arg = q_next(ap, b'd' as i32) as i32;
                    if arg >= 0 {
                        precision = Some(arg as usize)
                    }
                    fmt = fmt.add(1);
                } else {
                    let Some(n) = width(&mut fmt) else { return -1 };
                    precision = Some(n);
                }
            }
            if *fmt == b'l' && *fmt.add(1) == b'l' {
                fmt = fmt.add(1)
            }
            let mut narrow = 0;
            while narrow < 2 && *fmt == b'h' {
                narrow += 1;
                fmt = fmt.add(1);
            }
            let wide = matches!(*fmt, b'l' | b'z' | b'j' | b't');
            fmt = fmt.add(wide as usize);
            let c = *fmt;
            if c == b'%' && !wide && w == 0 {
                if !out.put(c) {
                    return -1;
                }
                fmt = fmt.add(1);
                continue;
            }
            let k = if b"fFeEgG".contains(&c) {
                b'f'
            } else {
                kind(c, wide)
            };
            let integer = matches!(k, b'd' | b'l' | b'u' | b'z');
            if integer && precision.is_some() {
                zero = false;
            }
            if k == 0 {
                return -1;
            }
            fmt = fmt.add(1);
            let mut value = q_next(ap, if c == b'c' { b'd' } else { k } as i32);
            value = match (narrow, k) {
                (0, _) => value,
                (1, b'd') => value as i16 as usize,
                (1, b'u') => value as u16 as usize,
                (2, b'd') => value as i8 as usize,
                (2, b'u') => value as u8 as usize,
                _ => return -1,
            };
            let mut buf = super::decimal::Decimal {
                bytes: [0; 384],
                len: 0,
            };
            let mut start = buf.bytes.as_mut_ptr().add(24);
            let mut len = 0;
            let mut negative = false;
            let prefix = alternate && value != 0 && matches!(c, b'x' | b'X');
            if !matches!(k, b'd' | b'l' | b'f') {
                sign = 0
            }
            if k == b'f' {
                let x = f64::from_bits(value as u64);
                negative = x.is_sign_negative();
                if !x.is_finite() {
                    zero = false
                }
                if buf.render(x.abs(), c, precision.unwrap_or(6)).is_err() {
                    return -1;
                }
                start = buf.bytes.as_mut_ptr();
                len = buf.len;
            } else if c == b's' {
                start = if value == 0 {
                    c"(null)".as_ptr() as *mut u8
                } else {
                    value as *mut u8
                };
                while len < precision.unwrap_or(usize::MAX) && *start.add(len) != 0 {
                    len += 1
                }
            } else if c == b'c' {
                start = start.sub(1);
                *start = value as u8;
                len = 1;
            } else {
                negative = matches!(k, b'd' | b'l') && (value as isize) < 0;
                if negative {
                    value = value.wrapping_neg()
                }
                let base = if matches!(c, b'x' | b'X') { 16 } else { 10 };
                loop {
                    let digit = (value % base) as u8;
                    start = start.sub(1);
                    *start = if digit < 10 {
                        b'0' + digit
                    } else if c == b'X' {
                        b'A' + digit - 10
                    } else {
                        b'a' + digit - 10
                    };
                    len += 1;
                    value /= base;
                    if value == 0 {
                        break;
                    }
                }
            }
            if negative {
                sign = b'-'
            }
            let digits = if integer {
                if precision == Some(0) && len == 1 && *start == b'0' {
                    len = 0
                }
                precision.unwrap_or(0).saturating_sub(len)
            } else {
                0
            };
            if digits > 65535 {
                return -1;
            }
            let pad =
                w.saturating_sub(digits + len + usize::from(sign != 0) + 2 * usize::from(prefix));
            if !left && !zero {
                for _ in 0..pad {
                    if !out.put(b' ') {
                        return -1;
                    }
                }
            }
            if sign != 0 && !out.put(sign) {
                return -1;
            }
            if prefix && (!out.put(b'0') || !out.put(c)) {
                return -1;
            }
            let zeros = if !left && zero { pad } else { digits };
            for _ in 0..zeros {
                if !out.put(b'0') {
                    return -1;
                }
            }
            for i in 0..len {
                if !out.put(*start.add(i)) {
                    return -1;
                }
            }
            if left {
                for _ in 0..pad {
                    if !out.put(b' ') {
                        return -1;
                    }
                }
            }
        }
        if !dst.is_null() && cap > 0 {
            *dst.add(out.count.min(cap - 1)) = 0
        }
        if !out.flush() {
            return -1;
        }
    }
    out.count as i32
}

// Keep one lookahead byte. Return it to a seekable file before leaving.
struct Input {
    file: *mut File,
    s: *const u8,
    c: i32,
}
impl Input {
    unsafe fn advance(&mut self) {
        unsafe {
            if self.file.is_null() {
                self.c = if *self.s == 0 { -1 } else { *self.s as i32 };
                self.s = self.s.add(1);
            } else {
                self.c = fgetc(&mut *self.file)
            }
        }
    }
    unsafe fn skip(&mut self) {
        while space(self.c) {
            unsafe { self.advance() }
        }
    }
}
fn space(c: i32) -> bool {
    matches!(c, 9..=13 | 32)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn q_scan(
    file: *mut File,
    s: *const u8,
    mut fmt: *const u8,
    ap: *mut u8,
) -> i32 {
    let mut input = Input { file, s, c: -1 };
    let mut count = 0;
    unsafe {
        input.advance();
        while *fmt != 0 {
            let ch = *fmt;
            fmt = fmt.add(1);
            if space(ch as i32) {
                input.skip();
                continue;
            }
            if ch != b'%' || *fmt == b'%' {
                if input.c != ch as i32 {
                    if input.c < 0 && count == 0 {
                        count = -1
                    }
                    break;
                }
                if ch == b'%' {
                    fmt = fmt.add(1)
                }
                input.advance();
                continue;
            }
            let Some(w) = width(&mut fmt) else { break };
            let wide = matches!(*fmt, b'l' | b'z');
            fmt = fmt.add(wide as usize);
            let c = *fmt;
            let k = if b"fFeEgG".contains(&c) {
                if wide { b'G' } else { b'F' }
            } else {
                kind(c, wide)
            };
            if k == 0 {
                break;
            }
            fmt = fmt.add(1);
            if c != b'c' {
                input.skip()
            }
            if input.c < 0 {
                if count == 0 {
                    count = -1
                }
                break;
            }
            let limit = if w != 0 {
                w
            } else if c == b'c' {
                1
            } else {
                usize::MAX
            };
            let mut n = 0;
            if matches!(k, b'F' | b'G') {
                let mut buf = [0; 384];
                while n < limit
                    && n < buf.len()
                    && matches!(input.c,43|45|46|48..=57|65..=90|97..=122)
                {
                    buf[n] = input.c as u8;
                    n += 1;
                    input.advance();
                }
                let used = super::decimal::prefix(&buf[..n]);
                let back = n - used;
                if back != 0 {
                    if file.is_null() {
                        input.s = input.s.sub(back + 1)
                    } else if fseek(&mut *file, -((back + usize::from(input.c >= 0)) as i64), 1)
                        != 0
                    {
                        return -1;
                    }
                    input.advance();
                }
                if used == 0 {
                    break;
                }
                let Ok(text) = core::str::from_utf8(&buf[..used]) else {
                    break;
                };
                if wide {
                    let Ok(value) = text.parse::<f64>() else {
                        break;
                    };
                    *(q_next(ap, k as i32) as *mut f64) = value;
                } else {
                    let Ok(value) = text.parse::<f32>() else {
                        break;
                    };
                    *(q_next(ap, k as i32) as *mut f32) = value;
                }
            } else if matches!(c, b's' | b'c') {
                let dst = q_next(ap, b's' as i32) as *mut u8;
                while n < limit && input.c >= 0 && (c == b'c' || !space(input.c)) {
                    *dst.add(n) = input.c as u8;
                    n += 1;
                    input.advance();
                }
                if c == b's' {
                    *dst.add(n) = 0
                } else if n != limit {
                    if count == 0 {
                        count = -1
                    }
                    break;
                }
            } else {
                let neg = input.c == 45;
                if neg || input.c == 43 {
                    input.advance();
                    n += 1
                }
                let mut base = if matches!(c, b'x' | b'X') { 16 } else { 10 };
                let mut value = 0usize;
                let mut digits = 0;
                if n < limit && input.c == 48 && (base == 16 || c == b'i') {
                    input.advance();
                    n += 1;
                    if n < limit && matches!(input.c, 88 | 120) {
                        input.advance();
                        n += 1;
                        base = 16;
                    } else {
                        digits = 1;
                        if c == b'i' {
                            base = 8
                        }
                    }
                }
                while n < limit {
                    let d = match input.c {
                        48..=57 => input.c - 48,
                        65..=70 => input.c - 55,
                        97..=102 => input.c - 87,
                        _ => break,
                    } as usize;
                    if d >= base {
                        break;
                    }
                    value = value.wrapping_mul(base).wrapping_add(d);
                    input.advance();
                    n += 1;
                    digits += 1;
                }
                if digits == 0 {
                    break;
                }
                if neg {
                    value = value.wrapping_neg()
                }
                let dst = q_next(ap, k.to_ascii_uppercase() as i32);
                if wide {
                    *(dst as *mut usize) = value
                } else {
                    *(dst as *mut u32) = value as u32
                }
            }
            count += 1;
        }
        if !file.is_null() && input.c >= 0 && fseek(&mut *file, -1, 1) != 0 {
            return -1;
        }
    }
    count
}
