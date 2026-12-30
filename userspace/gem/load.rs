//! Resolve a trusted launch request against a mounted chert directory.
//! Only the executable crosses this boundary. The caller still supplies policy.
use super::{cache, gem, layout};
#[path = "disk.rs"]
pub(super) mod disk;

pub const LAUNCH: &[u8] = b"QSESSION 1\ndirectory disk\nlaunch ";

pub struct Loaded<'a> {
    pub main: &'a [u8],
    pub asset: Option<&'a [u8]>,
}

pub fn load<'a>(
    request: &[u8],
    tree: &[u8],
    io: Option<&cache::Io>,
    buffer: &'a mut [u8],
) -> Option<Loaded<'a>> {
    let path = core::str::from_utf8(request.strip_prefix(LAUNCH)?).ok()?;
    let path = path.strip_suffix('\n').unwrap_or(path);
    let (path, asset) = match path.split_once("\nasset ") {
        Some((path, key)) if gem::asset(key) => (path, Some(key)),
        Some(_) => return None,
        None => (path, None),
    };
    resolve(path, asset, tree, io, buffer)
}

// Both launch and exec snapshot the executable at the start of the buffer.
pub(super) fn resolve<'a>(
    path: &str,
    asset: Option<&str>,
    tree: &[u8],
    io: Option<&cache::Io>,
    buffer: &'a mut [u8],
) -> Option<Loaded<'a>> {
    let mut selected = [0; 255];
    let (main, directory) = entry(path, tree, io, &mut selected)?;
    if directory.is_empty() && gem::candidate(layout::split(path).1) {
        if let Some(io) = io
            && main.len >= 16
        {
            let mut reader = cache::Reader {
                io,
                ids: main.data,
                pos: 0,
                len: main.len,
            };
            let mut magic = [0; 8];
            if reader.read(&mut magic) != 8 {
                return None;
            }
            if &magic == super::archive::MAGIC {
                return disk::load(reader, asset, buffer);
            }
        }
        if io.is_none() && main.data.starts_with(super::archive::MAGIC) {
            return disk::select(main.len, asset, buffer, |at, dst| {
                dst.copy_from_slice(main.data.get(at..at.checked_add(dst.len())?)?);
                Some(())
            });
        }
    }
    if asset.is_some() && directory.is_empty() {
        return None;
    }
    let (code, rest) = snapshot(main, directory, tree, io, buffer)?;
    let asset = match asset {
        Some(key) => Some(read(
            resource(tree, io.is_some(), directory, key)?,
            io,
            rest,
        )?),
        None => None,
    };
    Some(Loaded { main: code, asset })
}

fn resource<'a>(
    mut tree: &'a [u8],
    indexed: bool,
    dir: &str,
    key: &str,
) -> Option<layout::Record<'a>> {
    while let Some(e) = layout::record(&mut tree, indexed) {
        if e.path
            .strip_prefix(dir)
            .and_then(|s| s.strip_prefix("/assets/"))
            == Some(key)
        {
            return Some(e);
        }
    }
    None
}

fn snapshot<'a>(
    entry: layout::Record,
    dir: &str,
    tree: &[u8],
    io: Option<&cache::Io>,
    buffer: &'a mut [u8],
) -> Option<(&'a [u8], &'a mut [u8])> {
    let main = read(entry, io, buffer)?;
    let mut len = main.len();
    if !dir.is_empty() && main.starts_with(b"QLINK 1\n") {
        let mut list = [0u8; 1280];
        let text = list.get_mut(..len)?;
        text.copy_from_slice(main);
        len = 0;
        for key in gem::modules(text)? {
            let file = resource(tree, io.is_some(), dir, key)?;
            len += read(file, io, &mut buffer[len..])?.len();
        }
    }
    let (bytes, rest) = buffer.split_at_mut(len);
    Some((bytes, rest))
}

fn entry<'a, 'b>(
    path: &'b str,
    tree: &'a [u8],
    io: Option<&cache::Io>,
    selected: &'b mut [u8; 255],
) -> Option<(layout::Record<'a>, &'b str)> {
    if !layout::valid(path) {
        return None;
    }
    let file = layout::find(tree, path, io.is_some())?;
    if !file.folder {
        return Some((file, ""));
    }
    if !gem::candidate(layout::split(path).1) {
        return None;
    }
    let mut state = [0; gem::STATE_LIMIT];

    let directory = if let Some(entry) = child(tree, io.is_some(), path, "current") {
        let version = gem::selection(read(entry, io, &mut state)?)?.active;
        let len = path.len() + 1 + version.len();
        let full = selected.get_mut(..len)?;
        full[..path.len()].copy_from_slice(path.as_bytes());
        full[path.len()] = b'/';
        full[path.len() + 1..].copy_from_slice(version.as_bytes());
        core::str::from_utf8(full).ok()?
    } else {
        path
    };
    Some((child(tree, io.is_some(), directory, "main")?, directory))
}

fn child<'a>(
    mut tree: &'a [u8],
    indexed: bool,
    parent: &str,
    name: &str,
) -> Option<layout::Record<'a>> {
    while let Some(entry) = layout::record(&mut tree, indexed) {
        if layout::split(entry.path) == (parent, name) {
            return Some(entry);
        }
    }
    None
}

pub(super) fn read<'a>(
    entry: layout::Record,
    io: Option<&cache::Io>,
    buffer: &'a mut [u8],
) -> Option<&'a [u8]> {
    if entry.folder {
        return None;
    }
    let bytes = buffer.get_mut(..entry.len)?;
    if let Some(io) = io {
        let mut reader = cache::Reader {
            io,
            ids: entry.data,
            pos: 0,
            len: entry.len,
        };
        while reader.pos < reader.len {
            if reader.read(&mut bytes[reader.pos..]) <= 0 {
                return None;
            }
        }
    } else {
        bytes.copy_from_slice(entry.data);
    }
    Some(bytes)
}

// Direct images borrow the archive. Only private module linking needs scratch.
pub fn packed<'a>(bytes: &'a [u8], scratch: &'a mut [u8]) -> Option<&'a [u8]> {
    use super::archive;
    let tree = archive::open(bytes)?;
    let main = archive::file(tree, "main")?;
    if !main.starts_with(b"QLINK 1\n") {
        return Some(main);
    }
    let mut len = 0usize;
    for key in gem::modules(main)? {
        let module = archive::asset(tree, key)?;
        let end = len.checked_add(module.len())?;
        scratch.get_mut(len..end)?.copy_from_slice(module);
        len = end;
    }
    Some(&scratch[..len])
}

// A serialized gem may itself be a read-only, sector-padded volume.
// Only the host may select this mode, and it supplies the launch plan.
pub const ROOT: &[u8] = b"QSESSION 1\ndirectory disk\nlaunch /";
pub fn volume<'a>(
    request: &[u8],
    disk: &mut impl super::store::Disk,
    out: &'a mut [u8],
) -> Option<Loaded<'a>> {
    let asset = match request.strip_prefix(ROOT)? {
        b"" => None,
        tail => {
            let key = core::str::from_utf8(tail.strip_prefix(b"\nasset ")?).ok()?;
            if !gem::asset(key) {
                return None;
            }
            Some(key)
        }
    };
    let len = volume_len(disk)?;
    disk::select(len, asset, out, |pos, dst| read_volume(disk, pos, dst))
}

pub fn mount_volume<'a>(
    key: &str,
    disk: &mut impl super::store::Disk,
    out: &'a mut [u8],
    headers: &mut [u8],
) -> Option<(&'a [u8], core::ops::Range<usize>)> {
    if !gem::asset(key) {
        return None;
    }
    let len = volume_len(disk)?;
    let mut fetch = |p, b: &mut [u8]| read_volume(disk, p, b);
    let n = super::scan::index(len, headers, &mut fetch)?;
    let range = super::scan::find(&headers[..n], "assets/", key, false)?;
    let main = disk::from_index(&headers[..n], None, out, fetch)?.main;
    Some((main, range))
}

fn volume_len(disk: &mut impl super::store::Disk) -> Option<usize> {
    let head = disk.read(0)?;
    let len = usize::from_le_bytes(head[8..16].try_into().ok()?).checked_add(16)?;
    if len.div_ceil(512) as u64 != disk.sectors() {
        return None;
    }
    Some(len)
}

pub fn read_volume(
    disk: &mut impl super::store::Disk,
    mut pos: usize,
    mut dst: &mut [u8],
) -> Option<()> {
    if pos.checked_add(dst.len())?.div_ceil(512) as u64 > disk.sectors() {
        return None;
    }
    while !dst.is_empty() {
        let block = disk.read((pos / 512) as u64)?;
        let bytes = &block[pos % 512..];
        let n = bytes.len().min(dst.len());
        dst[..n].copy_from_slice(&bytes[..n]);
        dst = &mut dst[n..];
        pos += n;
    }
    Some(())
}
