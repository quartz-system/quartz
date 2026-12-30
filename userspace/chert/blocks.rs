//! Derive allocation from the mounted index. No free list to commit or replay.
use super::{Disk, LIMIT, SECTORS, checksum, layout};

const POOL: usize = layout::LIVE * 2;
pub(super) struct Index {
    bytes: [u8; LIMIT],
    len: usize,
}

fn number(pair: &[u8]) -> usize {
    u16::from_le_bytes([pair[0], pair[1]]) as usize
}

impl Index {
    pub fn new(bytes: [u8; LIMIT], len: usize) -> Self {
        Self { bytes, len }
    }
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.len]
    }

    // A failed read stops mounting. A bad reference or checksum only
    // invalidates this candidate, so the other root can still be tried.
    pub fn load(&self, disk: &mut impl Disk, out: &mut [u8]) -> Option<Option<usize>> {
        if self.len == 0 {
            return Some(Some(0));
        }
        let Some(mut rest) = self.bytes().get(4..) else {
            return Some(None);
        };
        let mut seen = [false; POOL];
        let mut pos = 0;
        while !rest.is_empty() {
            let Some(entry) = layout::record(&mut rest, true) else {
                return Some(None);
            };
            if entry.header[0] == 3 {
                return Some(None);
            }
            let end = pos + entry.header.len() + entry.len;
            if end > out.len() {
                return Some(None);
            }
            out[pos..pos + entry.header.len()].copy_from_slice(entry.header);
            pos += entry.header.len();
            for (chunk, pair) in out[pos..end]
                .chunks_mut(512)
                .zip(entry.data.as_chunks::<2>().0)
            {
                let id = number(pair);
                if id >= POOL || seen[id] {
                    return Some(None);
                }
                seen[id] = true;
                let block = disk.read(SECTORS + id as u64)?;
                chunk.copy_from_slice(&block[..chunk.len()]);
            }
            pos = end;
        }
        let valid =
            self.bytes[..4] == checksum(&out[..pos]).to_le_bytes() && layout::check(&out[..pos]);
        Some(valid.then_some(pos))
    }

    // The on-disk checksum covers logical records. Verify in sector order
    // within each file, without allocating a reconstructed snapshot.
    fn digest(&self, disk: &mut impl Disk, large: bool) -> Option<Option<u32>> {
        let mut rest = self.entries();
        if !layout::validate(rest, true) {
            return Some(None);
        }
        let mut crc = !0;
        let mut seen = [false; POOL];
        while let Some(entry) = layout::record(&mut rest, true) {
            if !entry.folder && (entry.header[0] == 3) != large {
                return Some(None);
            }
            let sectors = entry.unit() / 512;
            crc = super::update(crc, entry.header);
            let mut left = entry.len;
            for pair in entry.data.as_chunks::<2>().0 {
                let id = number(pair);
                if id >= POOL || seen[id] {
                    return Some(None);
                }
                seen[id] = true;
                for offset in 0..sectors.min(left.div_ceil(512)) {
                    let bytes = disk.read(SECTORS + (id * sectors + offset) as u64)?;
                    let n = left.min(512);
                    crc = super::update(crc, &bytes[..n]);
                    left -= n;
                }
            }
        }
        Some(Some(!crc))
    }

    pub(super) fn valid(&self, disk: &mut impl Disk, large: bool) -> Option<bool> {
        if self.len == 0 {
            return Some(true);
        }
        let expected = self.bytes().get(..4);
        Some(
            self.digest(disk, large)?
                .is_some_and(|crc| expected == Some(&crc.to_le_bytes()[..])),
        )
    }

    pub(super) fn from_entries(disk: &mut impl Disk, data: &[u8], large: bool) -> Option<Self> {
        let mut next = Self::new([0; LIMIT], 4);
        next.push(data)?;
        let crc = next.digest(disk, large)??;
        next.bytes[..4].copy_from_slice(&crc.to_le_bytes());
        Some(next)
    }

    pub(super) fn entries(&self) -> &[u8] {
        self.bytes().get(4..).unwrap_or_default()
    }

    fn prior(&self, path: &str) -> &[u8] {
        let mut rest = self.entries();
        while let Some(entry) = layout::record(&mut rest, true) {
            if entry.path == path {
                return entry.data;
            }
        }
        &[]
    }

    fn push(&mut self, data: &[u8]) -> Option<()> {
        self.bytes
            .get_mut(self.len..self.len + data.len())?
            .copy_from_slice(data);
        self.len += data.len();
        Some(())
    }

    pub fn stage(&self, disk: &mut impl Disk, snapshot: &[u8]) -> Option<Self> {
        if !layout::check(snapshot) {
            return None;
        }
        let mut used = [false; POOL];
        let mut old = self.entries();
        while !old.is_empty() {
            let entry = layout::record(&mut old, true)?;
            for pair in entry.data.as_chunks::<2>().0 {
                *used.get_mut(number(pair))? = true;
            }
        }
        // At most half the pool belongs to the current root. Even a full
        // rewrite fits without touching a sector that recovery depends on.
        let mut free = (0..POOL).filter(|&id| !used[id]);
        let mut next = Self::new([0; LIMIT], 0);
        next.push(&checksum(snapshot).to_le_bytes())?;
        let mut rest = snapshot;
        while !rest.is_empty() {
            let entry = layout::take(&mut rest)?;
            next.push(entry.header)?;
            let mut prior = self.prior(entry.path).as_chunks::<2>().0.iter();
            for chunk in entry.data.chunks(512) {
                let mut block = [0; 512];
                block[..chunk.len()].copy_from_slice(chunk);
                if let Some(pair) = prior.next()
                    && disk.read(SECTORS + number(pair) as u64)? == block
                {
                    next.push(pair)?;
                    continue;
                }
                let id = free.next()?;
                disk.write(SECTORS + id as u64, &block)?;
                next.push(&(id as u16).to_le_bytes())?;
            }
        }
        Some(next)
    }
}
