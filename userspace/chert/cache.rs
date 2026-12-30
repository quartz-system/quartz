//! Four direct-mapped, write-through payload sectors. Metadata bypasses the cache.
use super::layout;
use super::store::{Disk, SECTORS, Sector};
use libquartz::{FULL, GONE};

#[cfg(target_os = "none")]
pub type Io<'a> = dyn Fn(usize, Option<&Sector>) -> Option<Sector> + 'a;
#[cfg(not(target_os = "none"))]
pub type Io<'a> = dyn Fn(usize, Option<&Sector>) -> Option<Sector> + Sync + 'a;

const POOL: usize = layout::LIVE * 2;
pub struct Cache<D> {
    pub disk: D,
    slots: [Option<(usize, Sector)>; 4],
}

impl<D: Disk> Cache<D> {
    pub fn new(disk: D) -> Self {
        Self {
            disk,
            slots: [None; 4],
        }
    }
    pub fn access(&mut self, id: usize, write: Option<&Sector>) -> Option<Sector> {
        if id >= POOL {
            return None;
        }
        let at = SECTORS + id as u64;
        let slot = &mut self.slots[id % 4];
        if let Some(data) = write {
            *slot = None;
            self.disk.write(at, data)?;
            *slot = Some((id, *data));
        } else if slot.as_ref().map(|s| s.0) != Some(id) {
            *slot = Some((id, self.disk.read(at)?));
        }
        Some(slot.as_ref()?.1)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    pub io: &'a Io<'a>,
    pub ids: &'a [u8],
    pub pos: usize,
    pub len: usize,
}

impl Reader<'_> {
    pub fn read(&mut self, out: &mut [u8]) -> i32 {
        if self.pos == self.len {
            return 0;
        }
        let id = self.ids.as_chunks::<2>().0[self.pos / 512];
        let Some(data) = (self.io)(u16::from_le_bytes(id) as usize, None) else {
            return GONE;
        };
        let start = self.pos % 512;
        let n = (512 - start).min(out.len()).min(self.len - self.pos);
        out[..n].copy_from_slice(&data[start..start + n]);
        self.pos += n;
        n as i32
    }
}

pub(crate) struct Writer<'a> {
    io: &'a Io<'a>,
    prior: &'a [u8],
    used: [bool; POOL],
    free: usize,
    pub len: usize,
    block: Sector,
}

impl<'a> Writer<'a> {
    pub fn new(io: &'a Io<'a>, mut tree: &'a [u8], path: &str) -> Self {
        let mut used = [false; POOL];
        let mut prior = &[][..];
        while let Some(entry) = layout::record(&mut tree, true) {
            if entry.path == path {
                prior = entry.data;
            }
            for &pair in entry.data.as_chunks::<2>().0 {
                used[u16::from_le_bytes(pair) as usize] = true;
            }
        }
        Self {
            io,
            prior,
            used,
            free: 0,
            len: 0,
            block: [0; 512],
        }
    }

    fn flush(&mut self) -> Result<[u8; 2], i32> {
        if let Some((&pair, _)) = self.prior.as_chunks::<2>().0.split_first() {
            self.prior = &self.prior[2..];
            if (self.io)(u16::from_le_bytes(pair) as usize, None).ok_or(GONE)? == self.block {
                return Ok(pair);
            }
        }
        while self.used.get(self.free) == Some(&true) {
            self.free += 1;
        }
        if self.free == POOL {
            return Err(FULL);
        }
        let id = self.free;
        self.free += 1;
        (self.io)(id, Some(&self.block)).ok_or(GONE)?;
        Ok((id as u16).to_le_bytes())
    }

    pub fn append(&mut self, mut bytes: &[u8], out: &mut [u8], finish: bool) -> Result<usize, i32> {
        if self.len + bytes.len() > layout::PAYLOAD {
            return Err(FULL);
        }
        let mut n = 0;
        while !bytes.is_empty() || (finish && self.len % 512 != 0) {
            let at = self.len % 512;
            let count = bytes.len().min(512 - at);
            self.block[at..at + count].copy_from_slice(&bytes[..count]);
            bytes = &bytes[count..];
            self.len += count;
            if finish || self.len % 512 == 0 {
                let pair = out.get_mut(n..n + 2).ok_or(FULL)?;
                pair.copy_from_slice(&self.flush()?);
                self.block = [0; 512];
                n += 2;
                if finish {
                    break;
                }
            }
        }
        Ok(n)
    }
}
