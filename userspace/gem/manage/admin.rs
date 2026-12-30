//! Rebuild the signed index from a maintainer's ordered channel list.
use super::{
    bundle::{Bundle, local},
    depot::Snapshot,
    history, invalid, name, require, trust,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
    process::Command,
};

pub fn run(op: &str, args: &[String]) -> io::Result<()> {
    match op {
        "rotate" => trust::rotate(args),
        "audit" | "promote" => {
            let (root, store, flag, policy) = match args {
                [root, flag, policy] if op == "audit" => (root, None, flag, policy),
                [root, store, flag, policy] if op == "promote" => {
                    (root, Some(Path::new(store)), flag, policy)
                }
                _ => {
                    return Err(invalid(
                        "audit ROOT --trust POLICY or promote ROOT STORE --trust POLICY",
                    ));
                }
            };
            require(flag == "--trust", "expected --trust")?;
            let root = Path::new(root);
            let policy = Path::new(policy);
            let catalog = local(root, "catalog", 256 * 1024)?;
            let signature = local(root, "catalog.sig", 8192)?;
            let (id, source) = history::accept(policy, &catalog, &signature, None)?;
            let mut snapshot = store.map(Snapshot::new).transpose()?;
            let (_, rows) = std::str::from_utf8(&catalog)
                .unwrap()
                .split_once('\n')
                .ok_or(invalid("missing rows"))?;
            require(
                inventory(root, policy, source, rows, true, snapshot.as_mut())? == rows,
                "catalog contents changed",
            )?;
            if let Some(mut snapshot) = snapshot {
                snapshot.put("catalog".into(), &catalog, true)?;
                snapshot.put("catalog.sig".into(), &signature, true)?;
                snapshot.commit(&catalog)?;
            }
            println!("verified {id} ({} releases)", rows.lines().count());
            Ok(())
        }
        "publish" => publish(args),
        _ => Err(invalid("unknown repository command")),
    }
}

fn publish(args: &[String]) -> io::Result<()> {
    let [dir, kind, id, generation, key, flag, policy] = args else {
        return Err(invalid(
            "publish ROOT repo|source ID GENERATION KEY --trust POLICY",
        ));
    };
    require(
        flag == "--trust" && name::release(id) && matches!(kind.as_str(), "repo" | "source"),
        "invalid publication arguments",
    )?;
    let generation = generation
        .parse::<u64>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or(invalid("expected positive catalog generation"))?;
    let root = Path::new(dir);
    let policy = Path::new(policy);
    let lock = fs::File::open(root)?;
    lock.lock()?;
    let channels = fs::read_to_string(root.join("channels"))?;
    let rows = inventory(root, policy, kind == "source", &channels, false, None)?;
    let now = history::now()?;
    let bytes = format!(
        "{kind} 2 {id} {generation} {now} {}\n{rows}",
        now + 7 * 86400
    );
    require(bytes.len() <= 256 * 1024, "catalog too large")?;
    let scratch = trust::Scratch::new()?;
    let file = scratch.0.join("catalog");
    fs::write(&file, &bytes)?;
    let status = Command::new(trust::TOOL)
        .args(["-q", "-Y", "sign", "-n", trust::CATALOG, "-f", key])
        .arg(&file)
        .status()?;
    require(status.success(), "signing failed")?;
    let signature = fs::read(file.with_extension("sig"))?;
    history::accept(
        policy,
        bytes.as_bytes(),
        &signature,
        Some((id, Some(kind == "source"))),
    )?;
    history::replace(&root.join("catalog.sig"), &signature)?;
    history::replace(&root.join("catalog"), bytes.as_bytes())?;
    println!("published {id} generation {generation}");
    Ok(())
}

fn inventory(
    root: &Path,
    policy: &Path,
    source: bool,
    rows: &str,
    audit: bool,
    mut snapshot: Option<&mut Snapshot>,
) -> io::Result<String> {
    let mut seen = BTreeSet::new();
    let mut last = BTreeMap::new();
    let mut text = String::new();
    for row in rows.lines() {
        let fields: Vec<_> = row.split(' ').collect();
        let [channel, owner, app, version, rest @ ..] = fields.as_slice() else {
            return Err(invalid("expected CHANNEL PUBLISHER APP VERSION"));
        };
        require(
            rest.len() == usize::from(audit)
                && fields[..4].iter().all(|s| name::release(s))
                && seen.insert((*channel, *owner, *app, *version)),
            "invalid or duplicate release",
        )?;
        let path = format!("{owner}/{app}/{version}");
        let bytes = local(root, &format!("{path}/manifest"), 65536)?;
        let bundle = Bundle::from_repo(&root.join(&path), policy, bytes, source)?;
        require(
            bundle.publisher == *owner && bundle.app == *app && bundle.version == *version,
            "wrong release identity",
        )?;
        require(
            last.insert((*channel, *owner, *app), bundle.serial)
                .is_none_or(|old| old < bundle.serial),
            "channel serial must increase",
        )?;
        if let Some(store) = snapshot.as_mut() {
            for (file, data) in &bundle.files {
                if source && file == "main" {
                    continue;
                }
                store.put(
                    format!("{path}/{file}"),
                    data,
                    matches!(file.as_str(), "manifest" | "manifest.sig"),
                )?;
            }
        }
        text.push_str(&format!(
            "{channel} {owner} {app} {version} {}\n",
            bundle.hash()
        ));
    }
    require(!text.is_empty(), "empty repository")?;
    Ok(text)
}
