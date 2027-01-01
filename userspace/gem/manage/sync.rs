//! The receipt identifies the signed baseline even after local edits.
#[path = "resolution.rs"]
mod resolution;
use super::super::{archive, layout};
use super::{Bundle, Image, bundle, digest::digest, invalid, require};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};

// Marker, signed inventory digest, approved import digest, then the selection.
pub const RECEIPT: usize = 1 + 64 + 64;
pub fn receipt(b: &Bundle) -> String {
    format!("m{}{}", b.hash(), digest(b.imports.as_bytes()))
}

pub fn binding(data: &[u8], raw: &[u8]) -> String {
    if raw.starts_with(b"m")
        && raw.len() >= RECEIPT
        && raw[65..RECEIPT].iter().all(u8::is_ascii_hexdigit)
        && let Some(manifest) = archive::open(data).and_then(|t| archive::file(t, "manifest"))
    {
        return format!(
            "m{}{}",
            digest(manifest),
            std::str::from_utf8(&raw[65..RECEIPT]).unwrap()
        );
    }
    digest(data)
}

pub struct Local<'a> {
    pub release: Bundle,
    baseline: BTreeMap<&'a str, &'a str>,
    files: BTreeMap<&'a str, &'a [u8]>,
}

fn mods(raw: &[u8]) -> bool {
    raw.split(|&b| b == b'\n').nth(1) == Some(b"extend mods/")
}

impl<'a> Local<'a> {
    pub fn read(data: &'a [u8], policy: &Path) -> io::Result<Self> {
        let mut tree = archive::open(data).ok_or(invalid("invalid gem"))?;
        let mut files = BTreeMap::new();
        let mut folders = BTreeSet::new();
        while let Some(e) = layout::take(&mut tree) {
            if let Some((parent, _)) = e.path.rsplit_once('/') {
                folders.remove(parent);
            }
            if e.folder {
                folders.insert(e.path);
            } else {
                files.insert(e.path, e.data);
            }
        }

        let raw = files
            .remove("manifest")
            .ok_or(invalid("missing inventory"))?;
        let (release, baseline) = Bundle::inventory(raw, Some(policy), || {
            files
                .remove("manifest.sig")
                .map(Vec::from)
                .ok_or(invalid("missing signature"))
        })?;
        // An emptied publisher directory follows its last file. Never drop a new empty directory.
        for path in baseline.keys() {
            for (end, _) in path.match_indices('/') {
                folders.remove(&path[..end]);
            }
        }
        require(
            folders.is_empty(),
            "empty local directories need manual review",
        )?;
        Ok(Self {
            release,
            baseline,
            files,
        })
    }
    fn allowed(&self, path: &str) -> bool {
        path.starts_with("mods/") && mods(&self.release.files["manifest"])
    }
    pub fn status(&self) -> &'static str {
        if self
            .baseline
            .iter()
            .any(|(k, &h)| self.files.get(k).is_none_or(|v| digest(v) != h))
            || self
                .files
                .keys()
                .any(|k| !self.baseline.contains_key(k) && !self.allowed(k))
        {
            "modified"
        } else if self.files.len() > self.baseline.len() {
            "extended"
        } else {
            "verified"
        }
    }
    pub fn merge(&self, next: &mut Bundle, flags: &[String], base: &Path) -> io::Result<()> {
        let mut choices = resolution::Resolution::new(flags)?;
        let mut saves = Vec::new();
        let allow_mods = mods(&next.files["manifest"]);
        for key in self
            .baseline
            .keys()
            .chain(self.files.keys())
            .copied()
            .collect::<BTreeSet<_>>()
        {
            let before = self.baseline.get(key).copied();
            let local = self.files.get(key).copied();
            let incoming = next.files.get(key).map(Vec::as_slice);
            match choices.decide(
                key,
                before,
                local.map(digest).as_deref(),
                incoming.map(digest).as_deref(),
                self.allowed(key) && allow_mods,
            ) {
                "save" => {
                    saves.push((key, local.unwrap()));
                    continue;
                }
                "keep" => (),
                _ => continue,
            }
            if let Some(bytes) = local {
                next.files.insert(key.into(), bytes.to_vec());
            } else {
                next.files.remove(key);
            }
        }
        choices.finish()?;
        let exe = bundle::executable(&next.files)?;
        require(
            Image::parse(&exe).is_ok_and(|image| image.imports() == next.imports),
            "local executable invalid or imports changed",
        )?;
        use std::io::Write;
        for (i, (key, bytes)) in saves.into_iter().enumerate() {
            let path = base.join(format!("quartz-local-{i}"));
            let mut out = std::fs::File::create_new(&path)?;
            out.write_all(bytes)?;
            out.sync_all()?;
            println!("saved {key} to {}", path.display());
        }
        Ok(())
    }
}
