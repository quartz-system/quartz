// Collect only headers. Each payload stays on disk until explicitly selected.
use super::{Loaded, cache, gem, layout};
use crate::scan;

pub(crate) fn read(file: &mut cache::Reader, offset: usize, out: &mut [u8]) -> Option<()> {
    if offset.checked_add(out.len())? > file.len {
        return None;
    }
    file.pos = offset;
    let mut done = 0;
    while done < out.len() {
        let n = file.read(&mut out[done..]);
        if n <= 0 {
            return None;
        }
        done += n as usize;
    }
    Some(())
}

pub(super) fn load<'a>(
    mut file: cache::Reader,
    asset: Option<&str>,
    out: &'a mut [u8],
) -> Option<Loaded<'a>> {
    select(file.len, asset, out, |offset, buf| {
        read(&mut file, offset, buf)
    })
}

pub(super) fn select<'a>(
    len: usize,
    asset: Option<&str>,
    out: &'a mut [u8],
    mut fetch: impl FnMut(usize, &mut [u8]) -> Option<()>,
) -> Option<Loaded<'a>> {
    // Earlier exec rows may already own part of the executable buffer.
    let capacity = out
        .len()
        .checked_sub(layout::DEFAULT_INDEX)?
        .min(crate::MAX_GEM);
    let (out, headers) = out.split_at_mut(capacity);
    let used = scan::index(len, headers, &mut fetch)?;
    from_index(&headers[..used], asset, out, fetch)
}

pub(super) fn from_index<'a>(
    headers: &[u8],
    asset: Option<&str>,
    out: &'a mut [u8],
    mut fetch: impl FnMut(usize, &mut [u8]) -> Option<()>,
) -> Option<Loaded<'a>> {
    let mut copy = |prefix, key: &str, buf: &mut [u8]| {
        let range = scan::find(headers, prefix, key, false)?;
        fetch(range.start, buf.get_mut(..range.len())?)?;
        Some(range.len())
    };
    let mut len = copy("", "main", out)?;
    if out[..len].starts_with(b"QLINK 1\n") {
        let mut list = [0; 1280];
        let text = list.get_mut(..len)?;
        text.copy_from_slice(&out[..len]);
        len = 0;
        for key in gem::modules(text)? {
            len += copy("assets/", key, &mut out[len..])?;
        }
    }
    let (main, rest) = out.split_at_mut(len);
    let asset = match asset {
        Some(key) => {
            let n = copy("assets/", key, rest)?;
            Some(&rest[..n])
        }
        None => None,
    };
    Some(Loaded { main, asset })
}

// Resolve the executable and its private asset range from one committed file.
pub(crate) fn mount<'a, 'b>(
    path: &str,
    key: &str,
    tree: &'a [u8],
    io: &'a cache::Io<'a>,
    out: &'b mut [u8],
    headers: &mut [u8],
) -> Option<(&'b [u8], cache::Reader<'a>, core::ops::Range<usize>)> {
    if !gem::candidate(layout::split(path).1) || !gem::asset(key) {
        return None;
    }
    let e = layout::find(tree, path, true)?;
    let mut file = cache::Reader {
        io,
        ids: e.data,
        len: e.len,
        pos: 0,
    };
    let n = scan::index(file.len, headers, |p, b| read(&mut file, p, b))?;
    let range = scan::find(&headers[..n], "assets/", key, false)?;
    let main = from_index(&headers[..n], None, out, |p, b| read(&mut file, p, b))?.main;
    Some((main, file, range))
}
