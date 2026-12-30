//! One caller per granted stream pair. BUSY lets callers service another slot.
use libquartz::Launch;
#[path = "wire.rs"]
mod wire;
pub use wire::*;

pub struct Client<'a> {
    pub env: &'a Launch,
    pub send: u32,
    pub receive: u32,
}

impl Client<'_> {
    /// OPEN and RESOLVE accept an optional one-byte or big-endian four-byte destination grant number.
    /// OPEN queues a connection. WRITE queues up to 256 bytes. READ returns up
    /// to 256 bytes. A successful CLOSE releases the local slot.
    pub fn request(
        &mut self,
        op: u8,
        slot: u32,
        payload: &[u8],
        out: &mut [u8; 256],
    ) -> Result<usize, u8> {
        if op & WIDE != 0 || payload.len() > 256 {
            return Err(INVALID);
        }
        let mut buf = [0; WIDE_SIZE];
        let tag = if slot > 255 { WIDE } else { 0 };
        let h = header(tag);
        let size = h + 256;
        let record = &mut buf[..size];
        record[0] = op | tag;
        let id = slot.to_be_bytes();
        record[1..h - 2].copy_from_slice(&id[7 - h..]);
        record[h - 2..h].copy_from_slice(&(payload.len() as u16).to_be_bytes());
        record[h..h + payload.len()].copy_from_slice(payload);
        let mut at = 0;
        while at < size {
            let n = self.env.write(self.send, &record[at..]);
            if n <= 0 {
                return Err(FAILED);
            }
            at += n as usize;
        }
        at = 0;
        while at < size {
            let n = self.env.read(self.receive, &mut record[at..]);
            if n <= 0 {
                return Err(FAILED);
            }
            at += n as usize;
        }
        let n = u16::from_be_bytes([record[h - 2], record[h - 1]]) as usize;
        if record[0] & WIDE != tag || record[1..h - 2] != id[7 - h..] || n > 256 {
            return Err(FAILED);
        }
        if record[0] & !WIDE != 0 {
            return Err(record[0] & !WIDE);
        }
        out[..n].copy_from_slice(&record[h..h + n]);
        Ok(n)
    }
}
