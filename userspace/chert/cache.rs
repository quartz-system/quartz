//! Four direct-mapped, write-through payload sectors. Metadata bypasses the cache.
use super::layout;
use super::store::{Disk, SECTORS, Sector};
use libquartz::{FULL, GONE};

#[cfg(target_os = "none")]
pub type Access<'a> = dyn Fn(usize, Option<&Sector>) -> Option<Sector> + 'a;
#[cfg(not(target_os = "none"))]
pub type Access<'a> = dyn Fn(usize, Option<&Sector>) -> Option<Sector> + Sync + 'a;

#[cfg(target_os = "none")]
type Fetch<'a> = dyn Fn(usize, &mut [u8]) -> Option<()> + 'a;
#[cfg(not(target_os = "none"))]
type Fetch<'a> = dyn Fn(usize, &mut [u8]) -> Option<()> + Sync + 'a;

/// Optional read-only files supplied by the owner of a mounted asset tree.
pub trait Imports: Sync {
    fn get(&self, name: &str) -> Option<&[u8]>;
}
pub struct Assets<'a> {
    pub imports: Option<&'a dyn Imports>,
    pub headers: &'a [u8],
    pub read: &'a Fetch<'a>,
}
pub struct Io<'a> {
    pub assets: Option<&'a Assets<'a>>,
    pub access: &'a Access<'a>,
    pub large: bool,
}
impl Io<'_> {
    fn sectors(&self) -> usize {
        if self.large { layout::CLUSTER } else { 1 }
    }
}

const POOL: usize = layout::LIVE * 2;
pub struct Cache<D> {
    pub disk: D,
    checked: bool,
    slots: [Option<(usize, Sector)>; 4],
}

impl<D: Disk> Cache<D> {
    pub fn new(disk: D, checked: bool) -> Self {
        Self {
            disk,
            checked,
            slots: [None; 4],
        }
    }
    pub fn access(&mut self, id: usize, write: Option<&Sector>) -> Option<Sector> {
        if id >= POOL * layout::CLUSTER || SECTORS + id as u64 >= self.disk.sectors() {
            return None;
        }
        let at = SECTORS + id as u64;
        let slot = &mut self.slots[id % 4];
        if let Some(data) = write {
            *slot = None;
            super::store::payload(&mut self.disk, at, Some(data), self.checked)?;
            *slot = Some((id, *data));
        } else if slot.as_ref().map(|s| s.0) != Some(id) {
            *slot = Some((
                id,
                super::store::payload(&mut self.disk, at, None, self.checked)?,
            ));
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
        let sectors = self.io.sectors();
        let sector = self.pos / 512;
        let id = self.ids.as_chunks::<2>().0[sector / sectors];
        let Some(data) = (self.io.access)(
            u16::from_le_bytes(id) as usize * sectors + sector % sectors,
            None,
        ) else {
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
    used: [u8; POOL / 8],
    free: usize,
    cluster: usize,
    pub len: usize,
    block: Sector,
}

impl<'a> Writer<'a> {
    pub fn new(io: &'a Io<'a>, mut tree: &'a [u8], path: &str, mut staged: &[u8]) -> Self {
        let mut used = [0; POOL / 8];
        let mut prior = &[][..];
        while let Some(entry) = layout::record(&mut tree, true) {
            if entry.path == path {
                prior = entry.data;
            }
            for &pair in entry.data.as_chunks::<2>().0 {
                let id = u16::from_le_bytes(pair) as usize;
                used[id / 8] |= 1 << (id % 8);
            }
        }
        // Reserve new blocks as well as those needed by the committed root.
        while let Some(entry) = layout::record(&mut staged, true) {
            for &pair in entry.data.as_chunks::<2>().0 {
                let id = u16::from_le_bytes(pair) as usize;
                used[id / 8] |= 1 << (id % 8);
            }
        }
        Self {
            io,
            prior,
            used,
            free: 0,
            cluster: 0,
            len: 0,
            block: [0; 512],
        }
    }

    fn flush(&mut self) -> Result<Option<[u8; 2]>, i32> {
        let sectors = self.io.sectors();
        let offset = ((self.len - 1) / 512) % sectors;
        if offset != 0 {
            (self.io.access)(self.cluster * sectors + offset, Some(&self.block)).ok_or(GONE)?;
            return Ok(None);
        }
        if !self.io.large {
            if let Some((&pair, _)) = self.prior.as_chunks::<2>().0.split_first() {
                self.prior = &self.prior[2..];
                if (self.io.access)(u16::from_le_bytes(pair) as usize, None).ok_or(GONE)?
                    == self.block
                {
                    return Ok(Some(pair));
                }
            }
        }
        while self.free < POOL && self.used[self.free / 8] & (1 << (self.free % 8)) != 0 {
            self.free += 1;
        }
        if self.free == POOL {
            return Err(FULL);
        }
        let id = self.free;
        self.free += 1;
        self.cluster = id;
        (self.io.access)(id * sectors, Some(&self.block)).ok_or(GONE)?;
        Ok(Some((id as u16).to_le_bytes()))
    }

    pub fn append(&mut self, mut bytes: &[u8], out: &mut [u8], finish: bool) -> Result<usize, i32> {
        if self.len + bytes.len() > layout::PAYLOAD * self.io.sectors() {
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
                if let Some(pair) = self.flush()? {
                    out.get_mut(n..n + 2).ok_or(FULL)?.copy_from_slice(&pair);
                    n += 2;
                }
                self.block = [0; 512];
                if finish {
                    break;
                }
            }
        }
        Ok(n)
    }
}
