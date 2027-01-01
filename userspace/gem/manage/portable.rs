//! The active file is the commit point. History is local to the installation.
use super::super::{archive, layout};
use super::{Bundle, Files, bounded, digest::digest, invalid, linked, require, validate};
use std::{fs::File, io, path::Path};

pub(crate) fn check(data: &[u8], policy: Option<&Path>) -> io::Result<Option<Bundle>> {
    let tree = archive::open(data).ok_or(invalid("invalid chert directory"))?;
    if let Some(policy) = policy {
        return signed(tree, policy).map(Some);
    }
    require(
        archive::file(tree, "manifest.sig").is_none(),
        "signed release requires --trust DIR",
    )?;
    let main = archive::file(tree, "main").ok_or(invalid("missing main"))?;
    validate(&linked(main, |key| {
        archive::asset(tree, key)
            .map(Vec::from)
            .ok_or(invalid("missing module"))
    })?)?;
    Ok(None)
}

pub(super) fn signed(tree: &[u8], policy: &Path) -> io::Result<Bundle> {
    let read = |path: &str| {
        archive::file(tree, path)
            .map(Vec::from)
            .ok_or(invalid("missing release file"))
    };
    let bundle = Bundle::read(read("manifest")?, Some(policy), false, None, |key, _, _| {
        read(key)
    })?;
    let mut rest = tree;
    while let Some(entry) = layout::take(&mut rest) {
        require(
            entry.folder || bundle.files.contains_key(entry.path),
            "unlisted release file",
        )?;
    }
    Ok(bundle)
}

pub fn change<F: Files>(
    files: &F,
    op: &str,
    app: &str,
    input: &Path,
    policy: Option<&Path>,
) -> io::Result<()> {
    let backup = format!(".rollback-{app}");
    if op == "install" {
        require(!files.exists(app)?, "already installed")?;
        let data = bounded(File::open(input)?, F::LIMIT)?;
        check(&data, policy)?;
        return install(files, app, &data);
    }
    let old = files.read(app)?;
    let inspect = |data: &[u8]| {
        if op == "rollback"
            && let Some(p) = policy
        {
            return super::sync::Local::read(data, p).map(|l| Some(l.release));
        }
        check(data, policy)
    };
    let current = inspect(&old)?;
    if op == "verify" {
        let release = current.ok_or(invalid("verification requires --trust DIR"))?;
        println!(
            "verified {}/{} {}",
            release.publisher, release.app, release.version
        );
        return Ok(());
    }
    let next = if op == "rollback" {
        let mut saved = files.read(&backup)?;
        require(
            saved.len() >= 128
                && saved[..64] == *digest(&old).as_bytes()
                && saved[64..128] == *digest(&saved[128..]).as_bytes(),
            "rollback mismatch or local edits",
        )?;
        saved.split_off(128)
    } else {
        bounded(File::open(input)?, F::LIMIT)?
    };
    let mut customized = false;
    let release = match check(&next, policy) {
        Err(_) if op == "rollback" && policy.is_some() => {
            customized = true;
            let tree = archive::open(&next).ok_or(invalid("invalid rollback"))?;
            let main = archive::file(tree, "main").ok_or(invalid("missing main"))?;
            validate(&linked(main, |key| {
                archive::asset(tree, key)
                    .map(Vec::from)
                    .ok_or(invalid("missing module"))
            })?)?;
            inspect(&next)?
        }
        result => result?,
    };
    if let (Some(a), Some(b)) = (&current, &release) {
        require(
            a.publisher == b.publisher && a.app == b.app,
            "release identity changed",
        )?;
        require(
            op == "rollback" || b.serial > a.serial,
            "release must advance",
        )?;
    }
    require(old != next, "already selected")?;
    let track = format!(".track-{app}");
    let raw = if files.exists(&track)? {
        files.read(&track)?
    } else {
        Vec::new()
    };
    let binding = raw
        .strip_prefix(super::sync::binding(&old, &raw).as_bytes())
        .and_then(super::name::selection);
    replace(files, app, &old, &next, op == "update")?;
    if let (Some(mut state), Some(b)) = (binding, release) {
        state.active = &b.version;
        state.pinned |= op == "rollback";
        let hash = if customized {
            super::sync::binding(&next, &raw)
        } else {
            super::sync::receipt(&b)
        };
        files.write(&track, format!("{hash}{}", super::encode(state)).as_bytes())?;
    }
    Ok(())
}

pub(super) fn replace<F: Files>(
    files: &F,
    app: &str,
    old: &[u8],
    next: &[u8],
    save: bool,
) -> io::Result<()> {
    if save {
        let backup = format!(".rollback-{app}");
        require(old.len() + 128 <= F::LIMIT, "rollback copy too large")?;
        let mut saved = format!("{}{}", digest(next), digest(old)).into_bytes();
        saved.extend_from_slice(old);
        files.write(&backup, &saved)?;
    }
    require(files.read(app)? == old, "installed gem changed")?;
    files.write(app, next)
}

// Catalog releases have a flat inventory. Emit each parent before its children.
pub(super) fn pack(b: &Bundle, limit: usize) -> io::Result<Vec<u8>> {
    pack_files(&b.files, limit)
}

pub(crate) fn pack_files(
    files: &std::collections::BTreeMap<String, Vec<u8>>,
    limit: usize,
) -> io::Result<Vec<u8>> {
    let mut bytes = archive::MAGIC.to_vec();
    bytes.extend([0; 8]);
    let mut dirs = std::collections::BTreeSet::new();
    for (path, data) in files {
        require(layout::valid(path), "invalid archive path")?;
        for (i, _) in path.match_indices('/') {
            if dirs.insert(&path[..i]) {
                bytes.extend([1, i as u8, 0, 0]);
                bytes.extend(&path.as_bytes()[..i]);
            }
        }
        bytes.extend([2, path.len() as u8]);
        bytes.extend((data.len() as u32).to_le_bytes());
        bytes.extend(path.as_bytes());
        bytes.extend(data);
        require(bytes.len() <= limit, "gem exceeds volume limit")?;
    }
    let len = bytes.len() - 16;
    bytes[8..16].copy_from_slice(&(len as u64).to_le_bytes());
    archive::open(&bytes).ok_or(invalid("release exceeds chert metadata limits"))?;
    Ok(bytes)
}

pub(super) fn install(files: &impl Files, app: &str, data: &[u8]) -> io::Result<()> {
    let track = format!(".track-{app}");
    if files.exists(&track)? {
        files.write(&track, b"detached")?;
    }
    let stage = format!(".incoming-{app}");
    files.write(&stage, data)?;
    require(files.read(&stage)? == data, "staged gem changed")?;
    files.publish(&stage, app)
}
