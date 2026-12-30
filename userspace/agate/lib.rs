//! The same command bodies work with a granted document or a live stream.
#![no_std]

use libquartz::{BLOCK, Launch};

pub struct Io<'a> {
    pub env: &'a Launch,
    pub input: u32,
    pub output: u32,
}

impl Io<'_> {
    fn write_all(&self, mut bytes: &[u8]) -> Result<(), i32> {
        while !bytes.is_empty() {
            let sent = self.env.write(self.output, bytes);
            if sent <= 0 {
                return Err(sent);
            }
            bytes = &bytes[sent as usize..];
        }
        Ok(())
    }

    fn consume(&self, mut visit: impl FnMut(&[u8]) -> Result<(), i32>) -> Result<(), i32> {
        let mut buffer = [0; BLOCK];
        loop {
            let n = self.env.read(self.input, &mut buffer);
            if n < 0 {
                return Err(n);
            }
            if n == 0 {
                return Ok(());
            }
            visit(&buffer[..n as usize])?;
        }
    }
}

pub fn cat(io: &Io) -> Result<(), i32> {
    io.consume(|bytes| io.write_all(bytes))
}

/// Count line feeds, whitespace-delimited words and bytes. The current word
/// may span any number of stream reads.
pub fn wc(io: &Io) -> Result<(), i32> {
    let (mut lines, mut words, mut bytes) = (0u64, 0u64, 0u64);
    let mut in_word = false;
    io.consume(|block| {
        bytes += block.len() as u64;
        for &byte in block {
            lines += u64::from(byte == b'\n');
            let word = !matches!(byte, b' ' | 9..=13);
            words += u64::from(word && !in_word);
            in_word = word;
        }
        Ok(())
    })?;

    let mut text = [0; 64];
    let mut i = text.len();
    for (mut n, separator) in [(bytes, b'\n'), (words, b' '), (lines, b' ')] {
        i -= 1;
        text[i] = separator;
        loop {
            i -= 1;
            text[i] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
    }
    io.write_all(&text[i..])
}
