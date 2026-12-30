//! Two alternating roots. Named files on new volumes use copy-on-write sectors.
use super::layout;
#[path = "blocks.rs"]
mod blocks;
pub const OLD_TREE_SECTORS: u64 = SECTORS + 512;
pub const TREE_SECTORS: u64 = SECTORS + 2 * layout::LIVE as u64;
const TAGS: u64 = SECTORS + 2 * layout::LIVE as u64 * layout::CLUSTER as u64;
// One checksum sector covers 128 consecutive payload sectors. Cluster boundaries
// align with checksum sectors, so new writes never touch a live cluster's tags.
const INDEX: u64 = TAGS + (TAGS - SECTORS) / 128;
pub const LARGE_SECTORS: u64 = INDEX + 2 * (layout::DEFAULT_INDEX / 512) as u64;
pub type Sector = [u8; 512];
pub const LIMIT: usize = layout::META;
pub const SECTORS: u64 = 35;
const MAGIC: &[u8; 8] = b"CHERT001";

pub trait Disk {
    fn sectors(&self) -> u64;
    fn read(&mut self, sector: u64) -> Option<Sector>;
    fn write(&mut self, sector: u64, bytes: &Sector) -> Option<()>;
    fn flush(&mut self) -> Option<()>;
}

fn checksum(data: &[u8]) -> u32 {
    !update(!0, data)
}
fn update(mut crc: u32, data: &[u8]) -> u32 {
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    crc
}

fn header(version: u64, data: &[u8]) -> Sector {
    let mut sector = [0; 512];
    sector[..8].copy_from_slice(MAGIC);
    sector[8..16].copy_from_slice(&version.to_le_bytes());
    sector[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
    sector[20..24].copy_from_slice(&checksum(data).to_le_bytes());
    let crc = checksum(&sector[..24]);
    sector[24..28].copy_from_slice(&crc.to_le_bytes());
    sector
}

fn slot(version: u64) -> u64 {
    1 + 17 * (version % 2)
}

// Interleave the two index copies. Extending a disk never moves an existing page.
fn page(version: u64, i: usize) -> u64 {
    INDEX + 2 * i as u64 + version % 2
}

pub fn capacity(disk: &mut impl Disk) -> Option<usize> {
    if disk.read(0)? != header(0, b"tree-v4") {
        return Some(LIMIT);
    }
    let pages = disk.sectors().checked_sub(INDEX)? / 2;
    let bytes = usize::try_from(pages).ok()?.checked_mul(512)?;
    (bytes >= LIMIT && bytes <= u32::MAX as usize).then_some(bytes)
}

pub fn payload(
    disk: &mut impl Disk,
    sector: u64,
    write: Option<&Sector>,
    checked: bool,
) -> Option<Sector> {
    if !(SECTORS..TAGS).contains(&sector) {
        return None;
    }
    if !checked {
        if let Some(bytes) = write {
            disk.write(sector, bytes)?;
            return Some(*bytes);
        }
        return disk.read(sector);
    }
    let id = sector - SECTORS;
    let at = TAGS + id / 128;
    let offset = (id % 128) as usize * 4;
    let mut tags = disk.read(at)?;
    let tag = &mut tags[offset..offset + 4];
    if let Some(bytes) = write {
        tag.copy_from_slice(&checksum(bytes).to_le_bytes());
        disk.write(sector, bytes)?;
        disk.write(at, &tags)?;
        return Some(*bytes);
    }
    let data = disk.read(sector)?;
    (checksum(&data).to_le_bytes() == *tag).then_some(data)
}

fn valid_index(mut data: &[u8]) -> bool {
    if !layout::validate(data, true) {
        return false;
    }
    let mut seen = [false; 2 * layout::LIVE];
    while let Some(e) = layout::record(&mut data, true) {
        if !e.folder && e.header[0] != 3 {
            return false;
        }
        for &pair in e.data.as_chunks::<2>().0 {
            let Some(bit) = seen.get_mut(u16::from_le_bytes(pair) as usize) else {
                return false;
            };
            if core::mem::replace(bit, true) {
                return false;
            }
        }
    }
    true
}

pub struct Store {
    pub checked: bool,
    version: u64,
    pub large: bool,
    index: Option<blocks::Index>,
}

impl Store {
    /// Only an explicitly formatted image can be mounted. Invalid metadata
    /// permits fallback. A transport error instead stops the mount.
    pub fn open(disk: &mut impl Disk, directory: bool, buffer: &mut [u8]) -> Option<(Self, usize)> {
        Self::read_root(disk, directory, buffer, false)
    }

    pub fn mount(disk: &mut impl Disk, directory: bool, root: &mut [u8]) -> Option<(Self, usize)> {
        Self::select(disk, directory, root, false)
    }

    pub fn select(
        disk: &mut impl Disk,
        directory: bool,
        root: &mut [u8],
        previous: bool,
    ) -> Option<(Self, usize)> {
        if !directory || disk.read(0)? != header(0, b"tree-v4") {
            if previous || root.len() < LIMIT {
                return None;
            }
            return Self::read_root(disk, directory, root, true);
        }
        let limit = capacity(disk)?;
        let mut heads = [(0, disk.read(slot(0))?), (1, disk.read(slot(1))?)];
        heads.sort_unstable_by_key(|(_, h)| {
            core::cmp::Reverse(u64::from_le_bytes(h[8..16].try_into().unwrap()))
        });
        let mut skip = previous;
        for (parity, h) in heads {
            let version = u64::from_le_bytes(h[8..16].try_into().ok()?);
            let len = u32::from_le_bytes(h[16..20].try_into().ok()?) as usize;
            if version % 2 != parity
                || &h[..8] != MAGIC
                || h[24..28] != checksum(&h[..24]).to_le_bytes()
                || len > limit
            {
                continue;
            }
            let data = root.get_mut(..len)?;
            for (i, part) in data.chunks_mut(512).enumerate() {
                part.copy_from_slice(&disk.read(page(version, i))?[..part.len()]);
            }
            if h != header(version, data) || !valid_index(data) {
                continue;
            }
            if skip {
                skip = false;
                continue;
            }
            return Some((
                Self {
                    version,
                    large: true,
                    checked: true,
                    index: None,
                },
                len,
            ));
        }
        None
    }

    pub fn indexed(&self) -> bool {
        self.checked || self.index.is_some()
    }

    fn read_root(
        disk: &mut impl Disk,
        directory: bool,
        buffer: &mut [u8],
        stream: bool,
    ) -> Option<(Self, usize)> {
        let signature = disk.read(0)?;
        let large = directory && signature == header(0, b"tree-v3");
        if large && (!stream || disk.sectors() < TAGS) {
            return None;
        }
        let indexed = large || directory && signature == header(0, b"tree-v2");
        if disk.sectors() < if indexed { TREE_SECTORS } else { SECTORS }
            && !(indexed && !stream && disk.sectors() == OLD_TREE_SECTORS)
        {
            return None;
        }
        if !indexed && signature != marker(directory) {
            return None;
        }
        let mut candidates = [None; 2];
        for i in 0..2 {
            let h = disk.read(slot(i))?;
            let version = u64::from_le_bytes(h[8..16].try_into().ok()?);
            let len = u32::from_le_bytes(h[16..20].try_into().ok()?) as usize;
            if &h[..8] == MAGIC
                && version % 2 == i
                && len <= LIMIT
                && h[24..28] == checksum(&h[..24]).to_le_bytes()
            {
                candidates[i as usize] = Some((version, len, h));
            }
        }
        if candidates[0].as_ref().map(|x| x.0) < candidates[1].as_ref().map(|x| x.0) {
            candidates.swap(0, 1);
        }
        let mut root = [0; LIMIT];
        for (version, len, h) in candidates.into_iter().flatten() {
            for (i, chunk) in root[..len].chunks_mut(512).enumerate() {
                let sector = disk.read(slot(version) + 1 + i as u64)?;
                chunk.copy_from_slice(&sector[..chunk.len()]);
            }
            if h != header(version, &root[..len]) {
                continue;
            }
            if indexed {
                let index = blocks::Index::new(root, len);
                if stream {
                    if !index.valid(disk, large)? {
                        continue;
                    }
                    let entries = index.entries();
                    buffer[..entries.len()].copy_from_slice(entries);
                    return Some((
                        Self {
                            version,
                            large,
                            checked: false,
                            index: Some(index),
                        },
                        len.saturating_sub(4),
                    ));
                }
                if let Some(size) = index.load(disk, buffer)? {
                    return Some((
                        Self {
                            version,
                            large,
                            checked: false,
                            index: Some(index),
                        },
                        size,
                    ));
                }
            } else if !directory || layout::check(&root[..len]) {
                buffer.get_mut(..len)?.copy_from_slice(&root[..len]);
                return Some((
                    Self {
                        version,
                        large,
                        checked: false,
                        index: None,
                    },
                    len,
                ));
            }
        }
        None
    }

    pub fn save(&mut self, disk: &mut impl Disk, data: &[u8]) -> Option<()> {
        if self.large {
            return None;
        }
        let pending = match &self.index {
            Some(index) => Some(index.stage(disk, data)?),
            None => None,
        };
        self.commit(disk, data, pending)
    }

    pub fn publish(&mut self, disk: &mut impl Disk, data: &[u8]) -> Option<()> {
        if self.checked {
            if data.len() > capacity(disk)? || !valid_index(data) {
                return None;
            }
            return self.commit(disk, data, None);
        }
        let pending = if self.indexed() {
            Some(blocks::Index::from_entries(disk, data, self.large)?)
        } else {
            None
        };
        self.commit(disk, data, pending)
    }

    fn commit(
        &mut self,
        disk: &mut impl Disk,
        data: &[u8],
        pending: Option<blocks::Index>,
    ) -> Option<()> {
        let data = pending.as_ref().map_or(data, |index| index.bytes());
        if !self.checked && data.len() > LIMIT {
            return None;
        }
        let next = self.version.checked_add(1)?;
        let base = slot(next);
        for (i, chunk) in data.chunks(512).enumerate() {
            let mut bytes = [0; 512];
            bytes[..chunk.len()].copy_from_slice(chunk);
            let sector = if self.checked {
                page(next, i)
            } else {
                base + 1 + i as u64
            };
            disk.write(sector, &bytes)?;
        }
        disk.flush()?;
        disk.write(base, &header(next, data))?;
        disk.flush()?;
        self.version = next;
        self.index = pending;
        Some(())
    }
}

fn marker(directory: bool) -> Sector {
    header(0, if directory { b"tree-v1" } else { b"" })
}

/// Initial marker and empty root. The image builder zeroes the other sectors.
pub fn initial_large() -> [Sector; 2] {
    [header(0, b"tree-v4"), header(0, &[])]
}

pub fn initial(directory: bool) -> [Sector; 2] {
    [
        if directory {
            header(0, b"tree-v2")
        } else {
            marker(false)
        },
        header(0, &[]),
    ]
}
