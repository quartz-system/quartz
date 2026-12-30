pub const OPEN: u8 = 1;
pub const WRITE: u8 = 2;
pub const READ: u8 = 3;
pub const CLOSE: u8 = 4;

pub const BUSY: u8 = 1;
pub const CLOSED: u8 = 2;
pub const INVALID: u8 = 3;
pub const FAILED: u8 = 4;
pub const SIZE: usize = 260;

pub const RESOLVE: u8 = 5;

pub const WIDE: u8 = 128;
pub const WIDE_SIZE: usize = SIZE + 3;
pub fn header(tag: u8) -> usize {
    if tag & WIDE != 0 { 7 } else { 4 }
}
