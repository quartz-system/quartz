//! Repository transport. Only callers supply origins. A catalog cannot add a mirror.
use super::{bundle::local, digest::digest, invalid, require};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub type Fetch<'a> = &'a (dyn Fn(&str, usize, Option<&str>) -> io::Result<Vec<u8>> + Sync);
pub struct Repository<'a> {
    fetch: Fetch<'a>,
    roots: Vec<String>,
    cache: Option<PathBuf>,
    offline: bool,
    base: PathBuf,
}

impl<'a> Repository<'a> {
    pub fn new(base: &Path, root: &str, flags: &[String], fetch: Fetch<'a>) -> io::Result<Self> {
        let mut roots = vec![root.to_owned()];
        let mut cache = None;
        let mut offline = false;
        for pair in flags.chunks(2) {
            match pair {
                [flag, value] if flag == "--mirror" && roots.len() < 8 => roots.push(value.clone()),
                [flag, value]
                    if matches!(flag.as_str(), "--cache" | "--offline") && cache.is_none() =>
                {
                    offline = flag == "--offline";
                    let path = base.join(value);
                    if !offline {
                        fs::create_dir_all(&path)?;
                    }
                    require(path.symlink_metadata()?.is_dir(), "invalid cache directory")?;
                    cache = Some(path);
                }
                _ => {
                    return Err(invalid(
                        "expected --mirror URL or --cache DIR or --offline DIR",
                    ));
                }
            }
        }
        for url in &roots {
            if let Some((scheme, rest)) = url.split_once("://") {
                let authority = rest.split('/').next().unwrap();
                let loopback = authority.strip_prefix("127.0.0.1:").is_some_and(|p| {
                    p.parse::<u16>().is_ok() && p.bytes().all(|b| b.is_ascii_digit())
                });
                require(
                    (scheme == "https" || scheme == "http" && loopback)
                        && !authority.is_empty()
                        && !url.contains(['@', '?', '#', '\\'])
                        && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
                    "expected HTTPS or loopback HTTP with explicit port",
                )?;
            }
        }
        Ok(Self {
            roots,
            fetch,
            cache,
            offline,
            base: base.into(),
        })
    }

    pub fn remote(&self) -> bool {
        !self.offline && self.roots.iter().any(|s| s.contains("://"))
    }

    pub fn read(&self, root: &str, key: &str, limit: usize) -> io::Result<Vec<u8>> {
        require(!self.offline, "offline cache miss")?;
        if root.contains("://") {
            (self.fetch)(&url(root, key), limit, None)
        } else {
            local(&self.base.join(root), key, limit)
        }
    }

    pub fn mirrors<T>(&self, mut attempt: impl FnMut(&str) -> io::Result<T>) -> io::Result<T> {
        let mut error = invalid("no repository");
        for root in &self.roots {
            match attempt(root) {
                Ok(value) => return Ok(value),
                Err(e) => error = e,
            }
            if self.offline {
                break;
            }
        }
        Err(error)
    }

    pub fn cached(&self, key: &str, limit: usize) -> io::Result<Vec<u8>> {
        local(
            self.cache.as_ref().ok_or(invalid("cache disabled"))?,
            key,
            limit,
        )
    }
    pub fn save(&self, key: &str, data: &[u8]) -> io::Result<()> {
        let Some(dir) = &self.cache else {
            return Ok(());
        };
        if self.offline {
            return Ok(());
        }
        let tmp = dir.join(format!(".incoming-{}-{key}", std::process::id()));
        let mut f = fs::File::create_new(&tmp)?;
        let result = f
            .write_all(data)
            .and_then(|_| fs::rename(&tmp, dir.join(key)));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    pub fn blob(&self, path: &str, hash: &str, limit: usize) -> io::Result<Vec<u8>> {
        require(
            hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid digest",
        )?;
        if let Ok(bytes) = self.cached(hash, limit)
            && digest(&bytes) == hash
        {
            return Ok(bytes);
        }
        let bytes = self.mirrors(|root| {
            require(!self.offline, "offline cache miss")?;
            let bytes = if root.contains("://") {
                (self.fetch)(&url(root, path), limit, Some(hash))?
            } else {
                self.read(root, path, limit)?
            };
            require(digest(&bytes) == hash, "repository content mismatch")?;
            Ok(bytes)
        })?;
        self.save(hash, &bytes)?;
        Ok(bytes)
    }

    // Store the signature and catalog together, so a failed refresh cannot tear the pair.
    pub fn catalog_key(&self, channel: &str, app: &str) -> String {
        format!(
            "catalog-{}",
            digest(format!("{}\0{channel}\0{app}", self.roots[0]).as_bytes())
        )
    }
    pub fn offline(&self) -> bool {
        self.offline
    }
}

fn url(root: &str, key: &str) -> String {
    let mut url = root.trim_end_matches('/').to_owned();
    url.push('/');
    for b in key.bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            url.push(b as char)
        } else {
            url.push_str(&format!("%{b:02X}"))
        }
    }
    url
}
pub fn host(url: &str, limit: usize, _: Option<&str>) -> io::Result<Vec<u8>> {
    let mut curl = Command::new("/usr/bin/curl");
    curl.args([
        "-q",
        "--silent",
        "--fail",
        "--globoff",
        "--proto",
        "=https,http",
        "--connect-timeout",
        "5",
        "--max-time",
        "30",
        "--max-filesize",
        &limit.to_string(),
        "--write-out",
        "%{http_code}",
    ]);
    if url.starts_with("https://") {
        curl.args(["--location", "--max-redirs", "4", "--proto-redir", "=https"]);
    } else {
        curl.args(["--noproxy", "*"]);
    }
    let mut child = curl
        .arg("--url")
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(limit as u64 + 4)
        .read_to_end(&mut bytes);
    let status = child.wait()?;
    read?;
    require(
        status.success() && bytes.len() <= limit + 3 && bytes.ends_with(b"200"),
        &format!("download failed for {url} ({status})"),
    )?;
    bytes.truncate(bytes.len() - 3);
    Ok(bytes)
}
