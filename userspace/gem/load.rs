//! Resolve a trusted launch request against a mounted chert directory.
//! Only the executable crosses this boundary. The caller still supplies policy.
use super::{cache, gem, layout};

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
    if !layout::valid(path) || !gem::candidate(layout::split(path).1) {
        return None;
    }
    let mut state = [0; gem::STATE_LIMIT];
    let mut selected = [0; 255];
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
    let main = child(tree, io.is_some(), directory, "main")?;
    let (code, rest) = buffer.split_at_mut_checked(main.len)?;
    let asset = if let Some(key) = asset {
        let mut entries = tree;
        let entry = loop {
            let e = layout::record(&mut entries, io.is_some())?;
            if e.path
                .strip_prefix(directory)
                .and_then(|s| s.strip_prefix("/assets/"))
                == Some(key)
            {
                break e;
            }
        };
        Some(read(entry, io, rest)?)
    } else {
        None
    };
    Some(Loaded {
        main: read(main, io, code)?,
        asset,
    })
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

fn read<'a>(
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
