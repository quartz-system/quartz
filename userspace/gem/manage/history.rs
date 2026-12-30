//! A cache can be deleted. Trust history must survive it.
use super::{digest::digest, invalid, name, require, trust};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> io::Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs())
}

pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap();
    let temp = dir.join(format!(".publish-{}", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = file
        .write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result?;
    fs::File::open(dir)?.sync_all()
}

pub fn accept(
    policy: &Path,
    bytes: &[u8],
    signature: &[u8],
    expected: Option<(&str, Option<bool>)>,
) -> io::Result<(String, bool)> {
    let header = std::str::from_utf8(bytes)
        .map_err(|_| invalid("invalid catalog"))?
        .lines()
        .next()
        .unwrap_or("");
    let fields: Vec<_> = header.split(' ').collect();
    let [kind, "2", id, revision, start, end] = fields.as_slice() else {
        return Err(invalid("expected version 2 catalog"));
    };
    require(
        matches!(*kind, "repo" | "source") && name::release(id),
        "invalid catalog header",
    )?;
    let source = *kind == "source";
    if let Some((repo, mode)) = expected {
        require(repo == *id, "repository ID changed")?;
        require(
            mode.is_none_or(|k| k == source),
            "repository type changed, reattach explicitly",
        )?;
    }
    trust::verify(
        policy,
        trust::CATALOG,
        &format!("repository:{id}"),
        bytes,
        signature,
    )?;
    let number = |s: &str| {
        s.parse::<u64>()
            .map_err(|_| invalid("invalid catalog number"))
    };
    let (generation, issued, expires) = (number(revision)?, number(start)?, number(end)?);
    let time = now()?;
    require(
        generation > 0 && issued < expires && expires - issued <= 31 * 86400,
        "invalid catalog lifetime or generation",
    )?;
    require(issued <= time, "catalog issued in the future")?;
    require(time < expires, "catalog expired")?;

    let dir = policy.join("history");
    fs::create_dir_all(&dir)?;
    let lock = fs::File::open(&dir)?;
    lock.lock()?;
    let path = dir.join(id);
    let record = format!("{generation} {}\n", digest(bytes));
    match fs::read_to_string(&path) {
        Ok(previous) if previous == record => {}
        Ok(previous) => {
            let (old, hash) = previous
                .trim_end()
                .split_once(' ')
                .ok_or(invalid("invalid catalog history"))?;
            require(
                hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid catalog history",
            )?;
            require(
                generation > number(old)?,
                "catalog replay or conflicting generation",
            )?;
            replace(&path, record.as_bytes())?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => replace(&path, record.as_bytes())?,
        Err(e) => return Err(e),
    }
    Ok((id.to_string(), source))
}
