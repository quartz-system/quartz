//! Validate a seekable chert archive without buffering file bodies.
use super::{archive::MAGIC, layout};
use core::ops::Range;
pub fn find(headers: &[u8], prefix: &str, key: &str, folder: bool) -> Option<Range<usize>> {
    locate(headers, prefix, key, folder, 16)
}

pub fn locate(
    mut headers: &[u8],
    prefix: &str,
    key: &str,
    folder: bool,
    mut pos: usize,
) -> Option<Range<usize>> {
    while !headers.is_empty() {
        let e = layout::header(headers)?;
        headers = &headers[e.header.len()..];
        pos += e.header.len();
        if e.path.strip_prefix(prefix) == Some(key) && e.folder == folder {
            return Some(pos..pos + e.len);
        }
        pos += e.len;
    }
    None
}

// A caller owns the index storage. Hosted callers can grow it as records arrive.
pub trait Headers {
    fn space(&mut self, len: usize) -> Option<&mut [u8]>;
}
impl Headers for [u8] {
    fn space(&mut self, len: usize) -> Option<&mut [u8]> {
        self.get_mut(..len)
    }
}

pub fn index(
    len: usize,
    headers: &mut (impl Headers + ?Sized),
    mut read: impl FnMut(usize, &mut [u8]) -> Option<()>,
) -> Option<usize> {
    if len < 16 {
        return None;
    }
    let mut head = [0; 16];
    read(0, &mut head)?;
    if !head.starts_with(MAGIC) || head[8..] != ((len - 16) as u64).to_le_bytes() {
        return None;
    }
    tree(len - 16, headers, |at, bytes| read(at + 16, bytes))
}

// Embedded trees omit the outer archive envelope.
pub fn tree(
    len: usize,
    headers: &mut (impl Headers + ?Sized),
    mut read: impl FnMut(usize, &mut [u8]) -> Option<()>,
) -> Option<usize> {
    let mut used = 0;
    let mut pos = 0;
    while pos < len {
        let mut record = [0; 261];
        let rest = &mut record[..];
        if len - pos < 4 {
            return None;
        }
        read(pos, rest.get_mut(..4)?)?;
        let n = (if rest[0] == 2 { 6 } else { 4 }) + rest[1] as usize;
        if n > len - pos {
            return None;
        }
        read(pos + 4, rest.get_mut(4..n)?)?;
        let e = layout::header(&rest[..n])?;
        let (prior, dst) = headers.space(used + n)?.split_at_mut(used);
        let parent = layout::split(e.path).0;
        if !layout::valid(e.path)
            || find(prior, "", e.path, true).is_some()
            || find(prior, "", e.path, false).is_some()
            || (!parent.is_empty() && find(prior, "", parent, true).is_none())
        {
            return None;
        }
        dst.copy_from_slice(e.header);
        used += n;
        pos += n + e.len;
    }
    if pos != len {
        return None;
    }
    Some(used)
}
