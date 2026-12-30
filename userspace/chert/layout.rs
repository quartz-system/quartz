//! Snapshot records and directory limits shared by the broker and disk adapter.
pub const META: usize = 8192;
pub const PAYLOAD: usize = 128 * 1024;
pub const SNAPSHOT: usize = META + PAYLOAD;
pub const LIVE: usize = PAYLOAD / 512;

pub struct Record<'a> {
    pub path: &'a str,
    pub folder: bool,
    pub header: &'a [u8],
    pub data: &'a [u8],
    pub len: usize,
}

// A snapshot contains inline bytes. The on-disk index substitutes block numbers.
// Kinds 0 and 1 preserve the original small-file and directory encodings.
pub fn record<'a>(rest: &mut &'a [u8], indexed: bool) -> Option<Record<'a>> {
    let bytes = *rest;
    let &[kind, n, lo, hi, ..] = bytes else {
        return None;
    };
    let (start, len) = match kind {
        0 => (4, u16::from_le_bytes([lo, hi]) as usize),
        1 if lo == 0 && hi == 0 => (4, 0),
        2 => (
            6,
            u32::from_le_bytes(bytes.get(2..6)?.try_into().ok()?) as usize,
        ),
        _ => return None,
    };
    if len > PAYLOAD {
        return None;
    }
    let end = start + n as usize;
    let path = core::str::from_utf8(bytes.get(start..end)?).ok()?;
    let size = end + if indexed { len.div_ceil(512) * 2 } else { len };
    let raw = bytes.get(..size)?;
    *rest = &bytes[size..];
    Some(Record {
        path,
        folder: kind == 1,
        header: &raw[..end],
        data: &raw[end..],
        len,
    })
}

pub fn take<'a>(rest: &mut &'a [u8]) -> Option<Record<'a>> {
    record(rest, false)
}
pub fn valid(path: &str) -> bool {
    path.len() <= 255
        && path.split('/').all(|name| {
            !matches!(name, "" | "." | "..")
                && !name.contains('\\')
                && !name.chars().any(char::is_control)
        })
}

pub fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

pub fn find<'a>(mut bytes: &'a [u8], path: &str, indexed: bool) -> Option<Record<'a>> {
    while let Some(entry) = record(&mut bytes, indexed) {
        if entry.path == path {
            return Some(entry);
        }
    }
    None
}

pub fn check(tree: &[u8]) -> bool {
    validate(tree, false)
}
pub fn validate(tree: &[u8], indexed: bool) -> bool {
    if tree.len() > SNAPSHOT {
        return false;
    }
    let mut metadata = 4;
    let mut blocks = 0;
    let mut rest = tree;
    while !rest.is_empty() {
        let earlier = &tree[..tree.len() - rest.len()];
        let Some(entry) = record(&mut rest, indexed) else {
            return false;
        };
        blocks += entry.len.div_ceil(512);
        metadata += entry.header.len() + entry.len.div_ceil(512) * 2;
        if blocks > LIVE || metadata > META {
            return false;
        }
        let parent = split(entry.path).0;
        if !valid(entry.path)
            || find(earlier, entry.path, indexed).is_some()
            || (!parent.is_empty() && !find(earlier, parent, indexed).is_some_and(|e| e.folder))
        {
            return false;
        }
    }
    true
}
