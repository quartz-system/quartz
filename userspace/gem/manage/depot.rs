//! Promote the audited bytes, never the staging directory or its private files.
use super::{digest::digest, history, invalid, require};
use std::{collections::BTreeMap, fs, io, path::Path};

pub struct Snapshot<'a> {
    root: &'a Path,
    index: BTreeMap<String, String>,
    _lock: fs::File,
}

impl<'a> Snapshot<'a> {
    pub fn new(root: &'a Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let lock = fs::File::open(root)?;
        lock.lock()?;
        for dir in ["metadata", "objects", "history"] {
            let path = root.join(dir);
            fs::create_dir_all(&path)?;
            require(path.symlink_metadata()?.is_dir(), "invalid depot directory")?;
        }
        Ok(Self {
            root,
            index: BTreeMap::new(),
            _lock: lock,
        })
    }

    pub fn put(&mut self, key: String, data: &[u8], metadata: bool) -> io::Result<()> {
        let dir = if metadata { "metadata" } else { "objects" };
        let hash = digest(data);
        let entry = format!("{dir}/{hash}");
        if let Some(previous) = self.index.get(&key) {
            return require(previous == &entry, "conflicting release paths");
        }
        let path = self.root.join(&entry);
        if path.try_exists()? {
            require(
                path.symlink_metadata()?.is_file() && fs::read(path)? == data,
                "damaged depot object",
            )?;
        } else {
            history::replace(&path, data)?;
        }
        self.index.insert(key, entry);
        Ok(())
    }

    pub fn commit(self, catalog: &[u8]) -> io::Result<()> {
        let header = std::str::from_utf8(catalog)
            .unwrap()
            .lines()
            .next()
            .unwrap();
        let fields: Vec<_> = header.split(' ').collect();
        let generation = fields[3]
            .parse::<u64>()
            .map_err(|_| invalid("invalid generation"))?;
        let current = self.root.join("current");
        let mut index = format!("{header}\n");
        for (name, entry) in self.index {
            index.push_str(&format!("{entry} {name}\n"));
        }
        require(index.len() <= 16 * 1024 * 1024, "depot index too large")?;
        if current.try_exists()? {
            let prior = fs::read_to_string(&current)?;
            if prior == index {
                return Ok(());
            }
            let old: Vec<_> = prior.lines().next().unwrap_or("").split(' ').collect();
            require(
                old.len() == 6
                    && fields[..3] == old[..3]
                    && old[3].parse::<u64>().is_ok_and(|n| n < generation),
                "depot identity changed or generation did not advance",
            )?;
        }
        let archive = self.root.join("history").join(generation.to_string());
        if archive.try_exists()? {
            require(
                fs::read_to_string(archive)? == index,
                "conflicting archived generation",
            )?;
        } else {
            history::replace(&archive, index.as_bytes())?;
        }
        history::replace(&current, index.as_bytes())
    }
}
