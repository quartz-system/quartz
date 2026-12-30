//! Read-only release discovery. A tag is a lead for review, never a new pin.
use super::*;
use std::io::Read;
use std::process::Stdio;

fn version(text: &str) -> Option<Vec<u64>> {
    let mut parts = text
        .split('.')
        .map(|part| {
            if part.len() > 1 && part.starts_with('0') || !part.bytes().all(|c| c.is_ascii_digit())
            {
                return None;
            }
            part.parse().ok()
        })
        .collect::<Option<Vec<_>>>()?;
    while parts.len() > 1 && parts.last() == Some(&0) {
        parts.pop();
    }
    Some(parts)
}

fn tags(url: &str) -> Result<Vec<u8>> {
    let scratch = crate::folders::packages::Temp::new()?;
    let protocol = if url.starts_with("https://") {
        "https"
    } else {
        "http"
    };
    let mut child = upstream::git(&scratch.0)
        .env("GIT_ALLOW_PROTOCOL", protocol)
        .args([
            "-c",
            "http.followRedirects=false",
            "ls-remote",
            "--tags",
            "--",
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    child
        .stdout
        .take()
        .unwrap()
        .take(BUNDLE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if !child.wait()?.success() || bytes.len() > BUNDLE_LIMIT {
        return Err(Error::other("tag query failed or too large"));
    }
    Ok(bytes)
}

fn latest(text: &str, prefix: Option<&str>, current: &str, pin: Option<&str>) -> Result<String> {
    let installed = version(current).ok_or(Error::other("expected a numeric release version"))?;
    let mut releases = BTreeMap::new();
    for line in text.lines() {
        let Some((id, reference)) = line.split_once("\trefs/tags/") else {
            continue;
        };
        let tag = reference.strip_suffix("^{}").unwrap_or(reference);
        let value = match prefix {
            Some(p) => tag.strip_prefix(p),
            None => Some(tag.strip_prefix('v').unwrap_or(tag)),
        };
        let Some(number) = value.and_then(version) else {
            continue;
        };
        if id.len() != 40 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::other("invalid tag object"));
        }
        // Annotated tags have a second row for the object they point at.
        if tag != reference || !releases.contains_key(tag) {
            releases.insert(tag, (number, id));
        }
    }
    if let Some(expected) = pin {
        for (tag, (_, commit)) in &releases {
            let same = Some(current) == tag.strip_prefix(prefix.unwrap_or("v"))
                || prefix.is_none() && *tag == current;
            if same && *commit != expected {
                return Err(Error::other(format!(
                    "tag {tag} points to {commit}, pinned {expected}"
                )));
            }
        }
    }
    let (tag, (newest, id)) = releases
        .iter()
        .max_by_key(|(_, (number, _))| number)
        .ok_or(Error::other("no matching stable tags"))?;
    Ok(match newest.cmp(&installed) {
        std::cmp::Ordering::Greater => format!("update\t{tag}\t{id}"),
        std::cmp::Ordering::Equal => format!("current\t{tag}"),
        std::cmp::Ordering::Less => format!("ahead\t{tag}"),
    })
}

fn check(dir: &Path, audit: bool) -> Result<()> {
    let raw = local(dir, "recipe.mica", 8192)?;
    let recipe = parse(std::str::from_utf8(&raw).map_err(Error::other)?)?;
    let git = recipe
        .revision
        .and_then(|_| recipe.inputs["upstream.tar"].map(|(url, _)| url));
    let mut count = 0;
    if audit {
        for (path, origin) in &recipe.inputs {
            let Some((url, sha)) = origin else { continue };
            let data = if path == "upstream.tar"
                && let Some(rev) = recipe.revision
            {
                upstream::export(url, rev)?
            } else {
                transport::host(url, BUNDLE_LIMIT, None)?
            };
            if hash(&data) != *sha {
                return Err(Error::other(format!("upstream digest changed for {path}")));
            }
            count += 1;
        }
    }
    let status = if let Some(url) = recipe.watch.map(|w| w.0).or(git) {
        let bytes = tags(url)?;
        let text = std::str::from_utf8(&bytes).map_err(Error::other)?;
        latest(
            text,
            recipe.watch.map(|w| w.1),
            recipe.version,
            recipe.revision,
        )?
    } else {
        "untracked".into()
    };
    print!(
        "{}\t{}\t{}\t{status}",
        dir.display(),
        recipe.name,
        recipe.version
    );
    if audit {
        print!("\tverified={count}")
    }
    println!();
    Ok(())
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let audit = args.first().is_some_and(|s| s == "--audit");
    let mut dirs = std::collections::BTreeSet::new();
    for arg in &args[usize::from(audit)..] {
        let path = Path::new(arg);
        if path.join("recipe.mica").try_exists()? {
            dirs.insert(path.to_owned());
            continue;
        }
        let mut found = false;
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() && entry.path().join("recipe.mica").try_exists()? {
                dirs.insert(entry.path());
                found = true;
            }
        }
        if !found {
            return Err(Error::other(format!("no recipes in {arg}")));
        }
    }
    if dirs.is_empty() {
        return Err(Error::other("updates [--audit] DIR ..."));
    }
    let mut failures = 0;
    for dir in dirs {
        if let Err(e) = check(&dir, audit) {
            eprintln!("{}\terror\t{e}", dir.display());
            failures += 1;
        }
    }
    if failures > 0 {
        return Err(Error::other(format!("{failures} update checks failed")));
    }
    Ok(())
}

#[test]
fn stable_tags() {
    let a = "1".repeat(40);
    let b = "2".repeat(40);
    let rows = format!(
        "{a}\trefs/tags/v1.9\n{a}\trefs/tags/v1.10\n{b}\trefs/tags/v1.10^{{}}\n{a}\trefs/tags/v2.0-rc1\n{b}\trefs/tags/other-7"
    );
    assert_eq!(
        latest(&rows, None, "1.9", Some(&a)).unwrap(),
        format!("update\tv1.10\t{b}")
    );
    assert!(latest(&rows, Some("v"), "1.10", Some(&a)).is_err());
    assert_eq!(
        latest(&rows, None, "1.10", Some(&b)).unwrap(),
        "current\tv1.10"
    );
    assert_eq!(
        latest(&rows, Some("other-"), "7.0", None).unwrap(),
        "current\tother-7"
    );
    assert!(latest(&rows, Some("missing"), "1", None).is_err());
}
