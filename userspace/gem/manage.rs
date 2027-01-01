//! Preview package commands. Publication always comes last.
use super::{Image, MAX_GEM, name};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

pub trait Files {
    const LIMIT: usize = BUNDLE_LIMIT;
    fn is_file(&self, app: &str) -> io::Result<bool>;
    fn exists(&self, app: &str) -> io::Result<bool>;
    fn mkdir(&self, path: &str) -> io::Result<()>;
    fn read(&self, path: &str) -> io::Result<Vec<u8>>;
    fn write(&self, path: &str, data: &[u8]) -> io::Result<()>;
    fn publish(&self, from: &str, to: &str) -> io::Result<()>;
}

pub fn bounded(file: File, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    (&file).take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other(format!(
            "file exceeds {limit} bytes ({} bytes)",
            file.metadata()?.len()
        )));
    }
    Ok(bytes)
}

pub fn linked(
    main: &[u8],
    mut asset: impl FnMut(&str) -> io::Result<Vec<u8>>,
) -> io::Result<Vec<u8>> {
    if !main.starts_with(b"QLINK 1\n") {
        return Ok(main.to_vec());
    }
    let mut bytes = Vec::new();
    for key in name::modules(main).ok_or(invalid("invalid private module list"))? {
        let part = asset(key)?;
        require(
            part.len() <= MAX_GEM - bytes.len(),
            "private modules too large",
        )?;
        bytes.extend(part);
    }
    Ok(bytes)
}

fn validate(bytes: &[u8]) -> io::Result<()> {
    Image::parse(bytes).map_err(|_| io::Error::other("invalid gem executable"))?;
    Ok(())
}

#[path = "manage/admin.rs"]
pub mod admin;
#[path = "manage/build.rs"]
pub mod build;
#[path = "manage/bundle.rs"]
pub(crate) mod bundle;
#[path = "manage/catalog.rs"]
mod catalog;
#[path = "choice.rs"]
mod choice;
#[path = "manage/portable.rs"]
pub(crate) mod portable;
#[path = "manage/sync.rs"]
mod sync;
pub use sync::RECEIPT;
pub type Selector = fn(&[u8]) -> io::Result<u32>;
pub fn select(mut input: &[u8]) -> io::Result<u32> {
    choice::choose(|buf| input.read(buf).ok())
        .ok_or(invalid("empty channel or unrecognized installation"))
}
#[path = "manage/depot.rs"]
mod depot;
#[path = "manage/digest.rs"]
pub mod digest;
#[path = "manage/history.rs"]
pub mod history;
#[path = "manage/transport.rs"]
pub(crate) mod transport;
pub use transport::host;
#[path = "manage/trust.rs"]
pub mod trust;
use bundle::Bundle;
pub use bundle::manifest;
pub const BUNDLE_LIMIT: usize = 16 * 1024 * 1024;

fn invalid(message: &str) -> io::Error {
    io::Error::other(message.to_owned())
}
fn require(ok: bool, message: &str) -> io::Result<()> {
    if ok { Ok(()) } else { Err(invalid(message)) }
}

fn encode(state: name::Selection) -> String {
    let mut text = format!("{}\n", state.active);
    if let Some(id) = state.previous {
        text.push_str(&format!("{id}\n"));
    }
    if state.bundle {
        text.push_str("@bundle\n");
    }
    if let Some((repo, channel, source)) = state.repository {
        let kind = if source { "source" } else { "repo" };
        text.push_str(&format!("@{kind} {repo} {channel}\n"));
    }
    if state.pinned {
        text.push_str("@pin\n");
    }
    text
}

pub fn run<F: Files>(
    files: &F,
    op: &str,
    args: &[String],
    base: &Path,
    fetch: transport::Fetch,
    select: Selector,
) -> io::Result<()> {
    let (args, policy) = match args {
        [rest @ .., flag, path] if flag == "--trust" => (rest, Some(base.join(path))),
        _ => (args, None),
    };
    let trust = || {
        policy
            .as_deref()
            .ok_or_else(|| invalid("supply --trust DIR with independently approved signers"))
    };
    let [app, rest @ ..] = args else {
        return Err(invalid("expected NAME.gem"));
    };
    require(name::candidate(app) && app.len() <= 175, "invalid gem name")?;
    if let [input] = rest
        && (matches!(op, "install" | "update")
            || (matches!(op, "rollback" | "verify") && input == "--file"))
    {
        return portable::change(files, op, app, &base.join(input), policy.as_deref());
    }
    let (rest, flags) = match op {
        "install-from" if rest.len() >= 3 => rest.split_at(3),
        "attach" if rest.len() >= 2 => rest.split_at(2),
        "sync" if !rest.is_empty() => rest.split_at(1),
        _ => (rest, &[][..]),
    };
    let install = matches!(op, "install" | "install-from");
    // A directory has a selector. A portable file carries no subscription.
    let track = format!(".track-{app}");
    let packed = if !install && files.is_file(app)? {
        Some(files.read(app)?)
    } else {
        None
    };
    let portable = packed.is_some() || op == "install-from";
    let selection = || {
        if portable {
            if files.exists(&track)? {
                files.read(&track)
            } else {
                Ok(Vec::new())
            }
        } else {
            files.read(&format!("{app}/current"))
        }
    };
    let raw = if install {
        require(!files.exists(app)?, "already installed")?;
        Vec::new()
    } else {
        selection()?
    };
    let bound = packed.as_ref().map(|data| sync::binding(data, &raw));
    let record = match &bound {
        Some(hash) => raw.strip_prefix(hash.as_bytes()).unwrap_or_default(),
        None => &raw[..],
    };
    let mut state = if install {
        name::Selection::default()
    } else if portable && record.is_empty() {
        name::Selection {
            active: "local",
            bundle: true,
            ..Default::default()
        }
    } else {
        name::selection(record).ok_or(invalid("invalid selection"))?
    };
    if portable && !install && op == "rollback" && rest.is_empty() {
        return portable::change(files, op, app, base, policy.as_deref());
    }
    if portable && op == "update" {
        return Err(invalid("update a packed gem with a single FILE argument"));
    }
    let staged = format!(".stage-{app}");
    let dir = if install { &staged } else { app };
    let active = state.active;
    let current = || {
        if let Some(data) = &packed {
            return portable::check(data, Some(trust()?))?.ok_or(invalid("unsigned release"));
        }
        let b = Bundle::installed(files, &format!("{app}/{active}"), trust()?)?;
        require(b.version == active, "wrong installed version")?;
        Ok::<_, io::Error>(b)
    };
    let mut receipt = None;
    let attached;
    let candidate;
    let repository;
    let mut bundle = None;
    let mut single = None;
    match (op, rest) {
        ("verify", []) if state.bundle => {
            let b = current()?;
            println!(
                "verified {}/{} {} {}",
                b.publisher,
                b.app,
                b.version,
                b.hash()
            );
            return Ok(());
        }
        ("status", []) => {
            if let Some(data) = &packed {
                let status = policy
                    .as_deref()
                    .and_then(|p| sync::Local::read(data, p).ok())
                    .map_or("unverified", |l| l.status());
                println!("{status}");
            }
            if portable && state.repository.is_none() {
                println!("detached");
            }
            print!("{}", encode(state));
            return Ok(());
        }
        ("export", [dest]) if state.bundle => {
            let release = current()?;
            let root = base.join(dest);
            if let Some(data) = &packed {
                use std::io::Write;
                let mut file = File::create_new(root)?;
                file.write_all(data)?;
                return file.sync_all();
            }
            std::fs::create_dir(&root)?;
            for (key, data) in release.files {
                let path = root.join(key);
                std::fs::create_dir_all(path.parent().unwrap())?;
                use std::io::Write;
                File::create_new(path)?.write_all(&data)?;
            }
            return Ok(());
        }
        ("detach", []) => state.repository = None,
        ("pin", []) => state.pinned = true,
        ("unpin", []) => state.pinned = false,
        ("install-from", [root, track, identity]) => {
            let (repo, channel) = track
                .split_once('/')
                .ok_or(invalid("expected REPOSITORY/CHANNEL"))?;
            let source;
            (repository, source, candidate) = catalog::lookup(
                select,
                &transport::Repository::new(base, root, flags, fetch)?,
                channel,
                identity,
                None,
                Some((repo, None)),
                trust()?,
            )?;
            state.bundle = true;
            state.active = &candidate.version;
            state.repository = Some((&repository, channel, source));
            bundle = Some(&candidate);
        }
        ("attach", [root, channel]) if state.bundle => {
            let old = current()?;
            let (id, source, next) = catalog::lookup(
                select,
                &transport::Repository::new(base, root, flags, fetch)?,
                channel,
                &format!("{}/{}", old.publisher, old.app),
                Some(&old),
                None,
                trust()?,
            )?;
            if portable {
                receipt = Some(sync::receipt(&old));
                attached = old.version;
                state.active = &attached;
            }
            repository = id;
            state.repository = Some((&repository, channel, source));
            println!("candidate {}", next.version);
        }
        ("sync", [root]) => {
            require(!state.pinned, "release is pinned")?;
            let (repo, channel, source) = state.repository.ok_or(invalid("detached"))?;
            let local = if let Some(data) = &packed
                && raw.starts_with(b"m")
            {
                Some(sync::Local::read(data, trust()?)?)
            } else {
                None
            };
            let exact;
            let old = if let Some(l) = &local {
                &l.release
            } else {
                exact = current()?;
                &exact
            };
            let (flags, choices) = flags.split_at(
                flags
                    .chunks(2)
                    .position(|p| matches!(p[0].as_str(), "--keep" | "--take" | "--save"))
                    .map_or(flags.len(), |i| 2 * i),
            );
            require(
                local.is_some() || choices.is_empty(),
                "no inventory receipt",
            )?;
            let (_, _, mut next) = catalog::lookup(
                select,
                &transport::Repository::new(base, root, flags, fetch)?,
                channel,
                &format!("{}/{}", old.publisher, old.app),
                Some(old),
                Some((repo, Some(source))),
                trust()?,
            )?;
            if next.version == old.version {
                return require(choices.is_empty(), "already current");
            }
            require(next.serial > old.serial, "refusing downgrade")?;
            require(
                if local.is_some() {
                    &raw[65..RECEIPT] == digest::digest(next.imports.as_bytes()).as_bytes()
                } else {
                    old.imports == next.imports
                },
                "changed imports need a manual update",
            )?;
            if let Some(l) = local {
                l.merge(&mut next, choices, base)?;
            }
            candidate = next;
            state.active = &candidate.version;
            if state.previous == Some(state.active) {
                let retained =
                    Bundle::installed(files, &format!("{app}/{}", state.active), trust()?)?;
                require(
                    retained.hash() == candidate.hash(),
                    "retained release changed",
                )?;
                state.previous = Some(active);
            } else {
                bundle = Some(&candidate);
            }
        }
        ("install" | "update", [id, input]) if name::release(id) => {
            let path = base.join(input);
            if path.is_dir() {
                candidate = Bundle::open(&path, trust()?)?;
                require(candidate.version == *id, "version mismatch")?;
                if !install {
                    require(state.bundle, "install complete bundles independently")?;
                    let old = current()?;
                    require(
                        candidate.serial > old.serial,
                        "manual update must advance the serial",
                    )?;
                    require(
                        old.publisher == candidate.publisher && old.app == candidate.app,
                        "application identity changed",
                    )?;
                }
                state.bundle = true;
                bundle = Some(&candidate);
            } else {
                require(
                    policy.is_none() && !state.bundle,
                    "expected signed bundle directory",
                )?;
                let data = bounded(File::open(path)?, F::LIMIT.min(MAX_GEM))?;
                validate(&data)?;
                single = Some(data);
            }
            state.active = id;
        }
        ("rollback", []) => {
            let id = state.previous.ok_or(invalid("no previous release"))?;
            if state.bundle {
                let prior = Bundle::installed(files, &format!("{app}/{id}"), trust()?)?;
                let old = current()?;
                require(
                    prior.publisher == old.publisher && prior.app == old.app,
                    "rollback identity changed",
                )?;
                require(prior.version == id, "wrong rollback version")?;
            } else {
                validate(&files.read(&format!("{app}/{id}/main"))?)?;
            }
            state.active = id;
            state.previous = Some(active);
            state.pinned = true;
        }
        _ => return Err(invalid("invalid command arguments or incomplete release")),
    }
    if portable {
        if !install {
            require(selection()? == raw, "subscription changed during operation")?;
        }
        let hash = if let Some(release) = bundle {
            let bytes = portable::pack(release, F::LIMIT)?;
            if let Some(old) = packed {
                portable::replace(files, app, &old, &bytes, true)?;
            } else {
                portable::install(files, app, &bytes)?;
            }
            sync::receipt(release)
        } else {
            require(
                files.read(app)? == packed.unwrap(),
                "gem changed during operation",
            )?;
            receipt.unwrap_or_else(|| bound.unwrap())
        };
        let record = format!("{hash}{}", encode(state));
        return files.write(&track, record.as_bytes()).map_err(|e| {
            if bundle.is_some() {
                invalid(&format!("gem published, subscription not saved: {e}"))
            } else {
                e
            }
        });
    }
    if bundle.is_some() || single.is_some() {
        require(
            state.active != active && state.previous != Some(state.active),
            "release already selected",
        )?;
        let release = format!("{dir}/{}", state.active);
        if let Some(b) = bundle {
            require(
                b.files.iter().all(|(key, data)| {
                    release.len() + 1 + key.len() <= 255 && data.len() <= F::LIMIT
                }),
                "release exceeds file limits",
            )?;
        }
        if install {
            files.mkdir(dir)?;
        } else {
            state.previous = Some(active);
        }
        files.mkdir(&release)?;
        if let Some(b) = bundle {
            b.stage(files, &release)?;
        }
        if let Some(bytes) = single {
            let main = format!("{release}/main");
            files.write(&main, &bytes)?;
            require(files.read(&main)? == bytes, "staged executable changed")?;
        }
    }
    if !install {
        require(selection()? == raw, "selection changed during publication")?;
    }
    files.write(&format!("{dir}/current"), encode(state).as_bytes())?;
    if install {
        files.publish(dir, app)?;
    }
    Ok(())
}

// A verified launch consumes the checked bytes. Never reopen the executable
// or reinterpret a caller's binding plan as a multi-program session.
pub fn snapshot(
    files: &impl Files,
    dir: &str,
    expected: &str,
    policy: &Path,
    plan: &Path,
    docs: &[String],
    base: &Path,
) -> io::Result<Vec<Vec<u8>>> {
    launch(
        Bundle::installed(files, dir, policy)?,
        expected,
        plan,
        docs,
        base,
    )
}

pub fn packed_snapshot(
    data: &[u8],
    expected: &str,
    policy: &Path,
    plan: &Path,
    docs: &[String],
    base: &Path,
) -> io::Result<Vec<Vec<u8>>> {
    let tree = super::archive::open(data).ok_or(invalid("invalid archive"))?;
    launch(portable::signed(tree, policy)?, expected, plan, docs, base)
}

fn launch(
    release: Bundle,
    expected: &str,
    plan: &Path,
    docs: &[String],
    base: &Path,
) -> io::Result<Vec<Vec<u8>>> {
    require(
        format!("{}/{}", release.publisher, release.app) == expected,
        "unexpected publisher or application",
    )?;
    let plan = bounded(File::open(plan)?, 1024)?;
    require(
        !plan.starts_with(b"QSESSION ") && docs.len() <= 8,
        "expected a single launch plan",
    )?;
    let mut parts = vec![plan, bundle::executable(&release.files)?];
    let mut remaining = 5 * 1024 * 1024;
    for arg in docs {
        let data = if let Some(key) = arg.strip_prefix("--asset=") {
            require(name::asset(key), "invalid asset path")?;
            release
                .files
                .get(&format!("assets/{key}"))
                .ok_or(invalid("unlisted asset"))?
                .clone()
        } else {
            bounded(File::open(base.join(arg))?, remaining)?
        };
        remaining = remaining
            .checked_sub(data.len())
            .ok_or(invalid("launch inputs too large"))?;
        parts.push(data);
    }
    Ok(parts)
}
