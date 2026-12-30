// Rust rounds the magnitude. The C adapter supplies the sign and field padding.
use core::fmt::{self, Write};

pub struct Decimal {
    pub bytes: [u8; 384],
    pub len: usize,
}
impl Write for Decimal {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let end = self.len + text.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.len = end;
        Ok(())
    }
}

impl Decimal {
    pub fn render(&mut self, x: f64, code: u8, precision: usize) -> fmt::Result {
        if precision > 64 {
            return Err(fmt::Error);
        }
        let upper = code.is_ascii_uppercase();
        if !x.is_finite() {
            return self.write_str(match (x.is_nan(), upper) {
                (true, true) => "NAN",
                (true, false) => "nan",
                (false, true) => "INF",
                _ => "inf",
            });
        }
        if code.eq_ignore_ascii_case(&b'f') {
            return write!(self, "{x:.precision$}");
        }
        let general = code.eq_ignore_ascii_case(&b'g');
        let p = if general {
            precision.saturating_sub(1)
        } else {
            precision
        };
        write!(self, "{x:.p$e}")?;
        // Choose %g notation from the rounded exponent, including carry to 10.
        let text = core::str::from_utf8(&self.bytes[..self.len]).map_err(|_| fmt::Error)?;
        let (mantissa, exp) = text.split_once('e').ok_or(fmt::Error)?;
        let exp = exp.parse::<i32>().map_err(|_| fmt::Error)?;
        self.len = mantissa.len();
        let fixed = general && (-4..=p as i32).contains(&exp);
        if fixed {
            self.len = 0;
            let places = (p as i32 - exp) as usize;
            write!(self, "{x:.places$}")?;
        }
        if general && self.bytes[..self.len].contains(&b'.') {
            while self.bytes[self.len - 1] == b'0' {
                self.len -= 1
            }
            if self.bytes[self.len - 1] == b'.' {
                self.len -= 1
            }
        }
        if !fixed {
            self.write_char(if upper { 'E' } else { 'e' })?;
            write!(self, "{exp:+03}")?;
        }
        Ok(())
    }
}

// Number of bytes belonging to a decimal token, excluding leading whitespace.
pub fn prefix(s: &[u8]) -> usize {
    let mut i = usize::from(matches!(s.first(), Some(b'+' | b'-')));
    for word in ["infinity", "inf", "nan"] {
        if s[i..]
            .get(..word.len())
            .is_some_and(|v| v.eq_ignore_ascii_case(word.as_bytes()))
        {
            return i + word.len();
        }
    }
    let start = i;
    while s.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1
    }
    let mut digits = i - start;
    if s.get(i) == Some(&b'.') {
        i += 1;
        while s.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            digits += 1
        }
    }
    if digits == 0 {
        return 0;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(s.get(j), Some(b'+' | b'-')) {
            j += 1
        }
        if s.get(j).is_some_and(u8::is_ascii_digit) {
            i = j;
            while s.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1
            }
        }
    }
    i
}

use core::ffi::c_char;
unsafe fn number<'a>(s: *const c_char, end: *mut *mut c_char) -> &'a str {
    unsafe {
        let text = core::slice::from_raw_parts(s.cast::<u8>(), super::strlen(s));
        let start = text
            .iter()
            .take_while(|&&c| matches!(c, 9..=13 | 32))
            .count();
        let n = prefix(&text[start..]);
        if !end.is_null() {
            *end = s.add(if n == 0 { 0 } else { start + n }).cast_mut()
        }
        core::str::from_utf8(&text[start..start + n]).unwrap_or("")
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strtod(s: *const c_char, end: *mut *mut c_char) -> f64 {
    unsafe { number(s, end) }.parse().unwrap_or(0.0)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn strtof(s: *const c_char, end: *mut *mut c_char) -> f32 {
    unsafe { number(s, end) }.parse().unwrap_or(0.0)
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atof(s: *const c_char) -> f64 {
    unsafe { strtod(s, core::ptr::null_mut()) }
}
