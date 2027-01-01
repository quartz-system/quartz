//! Local releases have a canonical inventory. Only listed files are installed.
use super::{Files, Image, bounded, digest::digest, invalid, name, require};
use std::{collections::BTreeMap, fs, io, path::Path};

use super::{BUNDLE_LIMIT as LIMIT, trust};
const MANIFEST: usize = 64 * 1024;

pub struct Bundle {
    pub publisher: String,
    pub app: String,
    pub version: String,
    pub serial: u64,
    pub imports: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

pub(super) fn executable(files: &BTreeMap<String, Vec<u8>>) -> io::Result<Vec<u8>> {
    super::linked(files.get("main").ok_or(invalid("missing main"))?, |key| {
        files
            .get(&format!("assets/{key}"))
            .cloned()
            .ok_or(invalid("unlisted private module"))
    })
}

fn valid(path: &str) -> bool {
    if let Some(key) = path.strip_prefix("assets/") {
        return name::asset(key);
    }
    path.len() <= 160
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|s| !matches!(s, "" | "." | ".."))
        && (matches!(path, "main" | "LICENSE")
            || matches!(path.split_once('/'), Some(("docs" | "source", _))))
}

pub fn local(dir: &Path, path: &str, limit: usize) -> io::Result<Vec<u8>> {
    let mut file = dir.to_owned();
    for part in path.split('/') {
        file.push(part);
        require(
            !file.symlink_metadata()?.is_symlink(),
            "symlinks are not release files",
        )?;
    }
    require(file.is_file(), "expected a regular file")?;
    bounded(fs::File::open(file)?, limit)
}

fn collect(
    root: &Path,
    dir: &Path,
    entries: &mut BTreeMap<String, Vec<u8>>,
    remaining: &mut usize,
) -> io::Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        let key = path
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .ok_or(invalid("expected UTF-8 path"))?;
        if key == "manifest" {
            continue;
        }
        let kind = item.file_type()?;
        if kind.is_dir() {
            require(
                key.len() <= 160
                    && matches!(key.split('/').next(), Some("assets" | "docs" | "source")),
                "unexpected release directory",
            )?;
            collect(root, &path, entries, remaining)?;
        } else {
            require(
                entries.len() < 512 && valid(key) && kind.is_file(),
                "invalid release entry",
            )?;
            let data = local(root, key, *remaining)?;
            *remaining -= data.len();
            entries.insert(key.to_owned(), data);
        }
    }
    Ok(())
}

pub fn manifest(args: &[String]) -> io::Result<()> {
    let [path, publisher, app, version, serial, options @ ..] = args else {
        return Err(invalid(
            "manifest DIR PUBLISHER APP VERSION SERIAL [--mods]",
        ));
    };
    let root = Path::new(path);
    let mut files = BTreeMap::new();
    let mut remaining = LIMIT;
    collect(root, root, &mut files, &mut remaining)?;
    let mut text = format!("gem 1 {publisher} {app} {version} {serial}\n");
    match options {
        [] => (),
        [flag] if flag == "--mods" => text.push_str("extend mods/\n"),
        _ => return Err(invalid("expected --mods")),
    }
    for (key, data) in &files {
        text.push_str(&format!("{} {key}\n", digest(data)));
    }
    let release = Bundle::read(text.as_bytes().to_vec(), None, false, None, |key, _, _| {
        files.remove(key).ok_or(invalid("missing input"))
    })?;
    use std::io::Write;
    let mut output = fs::File::create_new(root.join("manifest"))?;
    output.write_all(text.as_bytes())?;
    output.sync_all()?;
    println!("{}", release.hash());
    Ok(())
}

impl Bundle {
    pub fn hash(&self) -> String {
        digest(&self.files["manifest"])
    }
    pub fn open(root: &Path, policy: &Path) -> io::Result<Self> {
        require(
            root.symlink_metadata()?.is_dir(),
            "expected release directory",
        )?;
        Self::from_repo(root, policy, local(root, "manifest", MANIFEST)?, false)
    }
    pub fn from_repo(
        root: &Path,
        policy: &Path,
        manifest: Vec<u8>,
        source: bool,
    ) -> io::Result<Self> {
        Self::read(manifest, Some(policy), source, None, |key, _, _| {
            local(root, key, LIMIT)
        })
    }
    pub fn installed(files: &impl Files, dir: &str, policy: &Path) -> io::Result<Self> {
        Self::read(
            files.read(&format!("{dir}/manifest"))?,
            Some(policy),
            false,
            None,
            |key, _, _| files.read(&format!("{dir}/{key}")),
        )
    }
    pub(super) fn read(
        raw: Vec<u8>,
        policy: Option<&Path>,
        source: bool,
        remote: Option<(&super::transport::Repository, &str)>,
        mut read: impl FnMut(&str, Option<&str>, usize) -> io::Result<Vec<u8>>,
    ) -> io::Result<Self> {
        let (mut result, inventory) =
            Self::inventory(&raw, policy, || read("manifest.sig", None, 8192))?;
        let mut files = std::mem::take(&mut result.files);
        let mut total = 0;
        let mut entries = inventory;
        let executable = if source { entries.remove("main") } else { None };
        // Only verified remote inventories can start a second transfer. Local
        // reads may share one mutable volume and must stay in manifest order.
        let mut entries = entries.into_iter().peekable();
        while let Some((key, hash)) = entries.next() {
            let limit = LIMIT - total;
            let mut accept = |key: &str, hash: &str, data: Vec<u8>| {
                total += data.len();
                require(
                    total <= LIMIT && digest(&data) == hash,
                    "release content mismatch",
                )?;
                files.insert(key.to_string(), data);
                Ok::<_, io::Error>(())
            };
            if let Some((repo, dir)) = remote
                && let Some((other, expected)) = entries.next_if(|e| e.1 != hash)
            {
                std::thread::scope(|scope| {
                    let worker =
                        scope.spawn(|| repo.blob(&format!("{dir}/{other}"), expected, limit));
                    let first = read(key, Some(hash), limit);
                    let second = worker
                        .join()
                        .map_err(|_| invalid("download worker failed"))?;
                    accept(key, hash, first?)?;
                    accept(other, expected, second?)
                })?;
            } else {
                accept(key, hash, read(key, Some(hash), limit)?)?;
            }
        }
        if let Some(hash) = executable {
            let main = super::build::compile(&files)?;
            require(
                total + main.len() <= LIMIT && digest(&main) == hash,
                "source build differs from signed executable",
            )?;
            files.insert("main".into(), main);
        }
        for key in ["main", "LICENSE", "docs/index.md"] {
            require(
                files.get(key).is_some_and(|data| !data.is_empty()),
                "missing main, LICENSE or docs/index.md",
            )?;
        }
        let imports = Image::parse(&self::executable(&files)?)
            .map_err(|_| invalid("invalid release executable"))?
            .imports()
            .to_owned();
        require(
            files
                .iter()
                .any(|(key, bytes)| key.starts_with("source/") && !bytes.is_empty()),
            "missing source",
        )?;
        result.imports = imports;
        result.files = files;
        Ok(result)
    }

    // Authenticating the inventory alone says nothing about local file bytes.
    pub(super) fn inventory<'a>(
        raw: &'a [u8],
        policy: Option<&Path>,
        signature: impl FnOnce() -> io::Result<Vec<u8>>,
    ) -> io::Result<(Self, BTreeMap<&'a str, &'a str>)> {
        require(
            raw.len() <= MANIFEST && raw.ends_with(b"\n"),
            "invalid manifest",
        )?;
        let mut lines = std::str::from_utf8(raw)
            .map_err(|_| invalid("manifest encoding"))?
            .split_terminator('\n');
        let fields: Vec<_> = lines.next().unwrap_or("").split(' ').collect();
        let ["gem", "1", publisher, app, version, serial] = fields.as_slice() else {
            return Err(invalid("invalid manifest header"));
        };
        require(
            [publisher, app, version]
                .into_iter()
                .all(|id| name::release(id)),
            "invalid release identity",
        )?;
        let serial = serial
            .parse()
            .map_err(|_| invalid("expected numeric serial"))?;
        let mut files = BTreeMap::new();
        if let Some(policy) = policy {
            let signature = signature()?;
            trust::verify(
                policy,
                trust::RELEASE,
                &format!("publisher:{publisher}"),
                raw,
                &signature,
            )?;
            files.insert("manifest.sig".to_owned(), signature);
        }
        let mut entries = BTreeMap::new();
        let mut lines = lines.peekable();
        lines.next_if_eq(&"extend mods/");
        for line in lines {
            let (hash, key) = line.split_once(' ').ok_or(invalid("bad inventory"))?;
            require(
                entries.len() < 512
                    && valid(key)
                    && entries.last_key_value().is_none_or(|(&last, _)| key > last)
                    && hash.len() == 64
                    && hash.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid or unordered inventory",
            )?;
            entries.insert(key, hash);
        }
        files.insert("manifest".into(), raw.to_vec());
        Ok((
            Self {
                publisher: publisher.to_string(),
                app: app.to_string(),
                version: version.to_string(),
                serial,
                imports: String::new(),
                files,
            },
            entries,
        ))
    }

    pub fn stage(&self, store: &impl Files, dir: &str) -> io::Result<()> {
        let mut made = std::collections::BTreeSet::new();
        for (key, data) in &self.files {
            for (i, _) in key.match_indices('/') {
                if made.insert(&key[..i]) {
                    store.mkdir(&format!("{dir}/{}", &key[..i]))?;
                }
            }
            let path = format!("{dir}/{key}");
            store.write(&path, data)?;
            require(store.read(&path)? == *data, "staged contents changed")?;
        }
        Ok(())
    }
}
