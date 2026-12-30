//! Verify the catalog independently from the installed and candidate releases.
use super::{bundle::Bundle, invalid, name, require, transport::Repository};
use std::{io, path::Path};

pub fn lookup(
    select: super::Selector,
    repo: &Repository,
    channel: &str,
    identity: &str,
    installed: Option<&Bundle>,
    expected: Option<(&str, Option<bool>)>,
    policy: &Path,
) -> io::Result<(String, bool, Bundle)> {
    let key = repo.catalog_key(channel, identity);
    let (bytes, sig, id, source) = repo.mirrors(|root| {
        let (bytes, sig) = if repo.offline() {
            let pair = repo.cached(&key, 256 * 1024 + 8193)?;
            let split = pair
                .iter()
                .position(|b| *b == 0)
                .ok_or(invalid("invalid cached catalog"))?;
            (pair[split + 1..].to_vec(), pair[..split].to_vec())
        } else if root.contains("://") {
            std::thread::scope(|scope| {
                let signature = scope.spawn(|| repo.read(root, "catalog.sig", 8192));
                let catalog = repo.read(root, "catalog", 256 * 1024);
                let sig = signature
                    .join()
                    .map_err(|_| invalid("signature worker failed"))?;
                Ok::<_, io::Error>((catalog?, sig?))
            })?
        } else {
            (
                repo.read(root, "catalog", 256 * 1024)?,
                repo.read(root, "catalog.sig", 8192)?,
            )
        };
        let (id, source) = super::history::accept(policy, &bytes, &sig, expected)?;
        Ok((bytes, sig, id, source))
    })?;
    let mut lines = std::str::from_utf8(&bytes)
        .map_err(|_| invalid("invalid catalog"))?
        .lines();
    let (owner, application) = identity
        .split_once('/')
        .filter(|(p, a)| name::release(p) && name::release(a))
        .ok_or(invalid("expected PUBLISHER/APP"))?;
    lines.next();
    require(name::release(channel), "invalid channel")?;
    let prefix = format!("{channel} {owner} {application} ");
    let old = installed
        .map(|app| format!("{} {}", app.version, app.hash()))
        .unwrap_or_default();
    let mut request = format!("{prefix}|{old}\n");
    let mut seen = std::collections::BTreeSet::new();
    for line in lines {
        let fields: Vec<_> = line.split(' ').collect();
        require(
            fields.len() == 5
                && fields[..4].iter().all(|v| name::release(v))
                && fields[4].len() == 64
                && fields[4].bytes().all(|b| b.is_ascii_hexdigit())
                && seen.insert((fields[0], fields[1], fields[2], fields[3])),
            "invalid or duplicate catalog row",
        )?;
        request.push_str(line);
        request.push('\n');
    }
    let index = select(request.as_bytes())?;
    let (version, hash) = request
        .lines()
        .skip(1)
        .nth(index as usize)
        .and_then(|row| row.strip_prefix(&prefix))
        .and_then(|release| release.split_once(' '))
        .ok_or(invalid("invalid selection"))?;
    let dir = format!("{owner}/{application}/{version}");
    let manifest = repo.blob(&format!("{dir}/manifest"), hash, 65536)?;
    require(
        manifest.starts_with(format!("gem 1 {owner} {application} {version} ").as_bytes()),
        "unexpected candidate identity",
    )?;
    let sig_key = format!("sig-{hash}");
    let signed = manifest.clone();
    let next = Bundle::read(
        manifest,
        Some(policy),
        source,
        repo.remote().then_some((repo, dir.as_str())),
        |file, expected, limit| {
            let path = format!("{dir}/{file}");
            if let Some(hash) = expected {
                return repo.blob(&path, hash, limit);
            }
            if repo.offline() {
                return repo.cached(&sig_key, 8192);
            }
            repo.mirrors(|root| {
                let signature = repo.read(root, &path, 8192)?;
                super::trust::verify(
                    policy,
                    super::trust::RELEASE,
                    &format!("publisher:{owner}"),
                    &signed,
                    &signature,
                )?;
                Ok(signature)
            })
        },
    )?;
    repo.save(&sig_key, &next.files["manifest.sig"])?;
    repo.save(&key, &[sig.as_slice(), &[0], &bytes].concat())?;
    Ok((id, source, next))
}
