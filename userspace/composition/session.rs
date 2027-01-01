// A capture is a bounded transcript. Only the immediate successor may read it.
use super::{Error, Image, MAX_BINDINGS, MAX_TEXT, Scope, Stream, stream};
use libquartz::BLOCK;

pub(super) struct Capture {
    bytes: [u8; BLOCK],
    len: usize,
    overflow: bool,
}

impl Capture {
    const EMPTY: Self = Self {
        bytes: [0; BLOCK],
        len: 0,
        overflow: false,
    };

    pub(super) fn append(&mut self, data: &[u8]) -> bool {
        if data.len() > BLOCK - self.len {
            self.overflow = true;
            return false;
        }
        self.bytes[self.len..self.len + data.len()].copy_from_slice(data);
        self.len += data.len();
        true
    }
}

use super::document::Draft;

/// The caller commits the new extent before updating the process break.
pub fn growth(used: usize, pages: u32, limit: usize) -> Result<usize, i32> {
    if pages == 0 {
        return Err(libquartz::INVALID);
    }
    let end = used + pages as usize * libquartz::BLOCK;
    if end > limit || end > i32::MAX as usize - libquartz::HEAP_BASE {
        Err(libquartz::FULL)
    } else {
        Ok(end)
    }
}

pub const WIDTH: usize = 4;
pub const SLOTS: usize = WIDTH * 2;
pub type Group<'a> = [Option<Job<'a>>; SLOTS];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Exit(u8),
    Fault,
    Timeout,
    Terminated,
    Deadlock,
    NoMemory,
    HostFailure,
}
impl Outcome {
    pub fn code(self) -> u8 {
        match self {
            Self::Exit(n) => n,
            Self::Fault => 21,
            Self::Timeout => 22,
            Self::Terminated => libquartz::TERMINATED as u8,
            Self::Deadlock => 24,
            Self::NoMemory => 25,
            Self::HostFailure => 126,
        }
    }
}

pub struct Job<'a> {
    pub image: Image<'a>,
    pub scope: Scope<'a>,
    outcome: Option<Outcome>,
}

impl Job<'_> {
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    pub fn finished(&self) -> bool {
        self.outcome.is_some()
    }

    // Publish EOF immediately, even while other members of this row run.
    pub fn finish(&mut self, outcome: Outcome) {
        assert!(!self.finished());
        self.scope.close();
        self.outcome = Some(outcome);
    }
}

impl<'a> Scope<'a> {
    pub(super) fn child(&mut self, handle: u32, grants: &[u8]) -> Result<Job<'a>, i32> {
        let Some(super::Provider::Program(bytes)) =
            self.provider(handle, libquartz::EXECUTE).copied()
        else {
            return Err(libquartz::DENIED);
        };
        if grants.len() > 255 {
            return Err(libquartz::INVALID);
        }
        let image = Image::parse(bytes).map_err(|_| libquartz::INVALID)?;
        let scope = Scope::bind(image.contract, grants, &[], &[], None, Some(self))
            .map_err(|_| libquartz::DENIED)?;
        Ok(Job {
            image,
            scope,
            outcome: None,
        })
    }
}

fn prepare<'a>(
    gem: &'a [u8],
    plan: &[u8],
    docs: &[&'a [u8]],
    links: &'a [Stream],
    tree: Option<super::tree::Tree<'a>>,
) -> Result<Job<'a>, Error> {
    if docs.len() > MAX_BINDINGS {
        return Err(Error::Plan);
    }
    let image = Image::parse(gem)?;
    let scope = Scope::bind(image.contract, plan, docs, links, tree, None)?;
    Ok(Job {
        image,
        scope,
        outcome: None,
    })
}

// A row is a barrier. Failure order follows the declaration, never timing.
fn execute(group: &mut Group, run: &mut impl FnMut(&mut Group)) -> u8 {
    // One foreground media session until a compositor can route focus.
    if group
        .iter()
        .flatten()
        .filter(|j| j.scope.has_media())
        .count()
        > 1
    {
        return 20;
    }
    run(group);
    for job in group[..WIDTH].iter().flatten() {
        let result = job.outcome.unwrap_or(Outcome::HostFailure);
        if result != Outcome::Exit(0) {
            return result.code();
        }
    }
    0
}

fn select<'a>(
    fields: &str,
    (parts, programs): (&[&'a [u8]], &[&'a [u8]]),
    current: Option<&'a [u8]>,
    reserved: usize,
    previous: Option<&'a [u8]>,
    links: &'a [Stream],
    tree: Option<super::tree::Tree<'a>>,
) -> Result<Job<'a>, Error> {
    let mut selected: [&[u8]; 2 + MAX_BINDINGS] = [&[]; 2 + MAX_BINDINGS];
    let mut count = 0;
    let mut depends = false;
    for field in fields.split_ascii_whitespace() {
        if count == selected.len() {
            return Err(Error::Plan);
        }
        selected[count] = if count >= 2 && field == "current" {
            current.ok_or(Error::Missing)?
        } else if count >= 2 && field == "previous" {
            depends = true;
            previous.ok_or(Error::Missing)?
        } else if let Some(index) = field.strip_prefix('@') {
            if count == 1 {
                return Err(Error::Plan);
            }
            let i = index.parse::<usize>().map_err(|_| Error::Plan)?;
            programs
                .get(i.checked_sub(1).ok_or(Error::Plan)?)
                .ok_or(Error::Missing)?
        } else {
            let slot = field.parse::<usize>().map_err(|_| Error::Plan)?;
            if slot == 0 || slot == reserved {
                return Err(Error::Plan);
            }
            parts.get(slot).ok_or(Error::Missing)?
        };
        count += 1;
    }
    if previous.is_some() != depends {
        return Err(Error::Plan);
    }
    let [gem, plan, docs @ ..] = &selected[..count] else {
        return Err(Error::Plan);
    };
    prepare(gem, plan, docs, links, tree)
}

/// The first part is host policy. Validate the entire sequence before running it.
pub fn session(
    parts: &[&[u8]],
    persisted: Option<&[u8]>,
    io: Option<&super::cache::Io>,
    executable: &mut [u8],
    buffers: &mut [impl AsMut<[u8]>; 2],
    mut run: impl FnMut(&mut Group),
    mut publish: impl FnMut(&[u8]) -> bool,
) -> u8 {
    let [plan, gem, docs @ ..] = parts else {
        return 20;
    };
    let single = |gem: &[u8], plan: &[u8], docs: &[&[u8]], run: &mut _| {
        let Ok(job) = prepare(gem, plan, docs, &[], None) else {
            return 20;
        };
        if job.scope.replaces() {
            return 20;
        }
        let mut group = [const { None }; SLOTS];
        group[0] = Some(job);
        execute(&mut group, run)
    };
    if plan.starts_with(super::LAUNCH) {
        let input;
        let Some(tree) = persisted else { return 20 };
        let Some(image) = super::load(plan, tree, io, executable) else {
            return 20;
        };
        if gem.starts_with(b"QSESSION ") {
            return 20;
        }
        let documents = if let Some(asset) = image.asset {
            if !docs.is_empty() {
                return 20;
            }
            input = [asset];
            &input[..]
        } else {
            docs
        };
        return single(image.main, gem, documents, &mut run);
    }
    let Some(rows) = plan.strip_prefix(b"QSESSION 1\n") else {
        if gem.starts_with(super::archive::MAGIC) {
            let Some(main) = super::packed(gem, buffers[0].as_mut()) else {
                return 20;
            };
            return single(main, plan, docs, &mut run);
        }
        return single(gem, plan, docs, &mut run);
    };
    let Ok(text) = core::str::from_utf8(rows) else {
        return 20;
    };
    if text.is_empty() || rows.len() > MAX_TEXT || parts.len() > 32 {
        return 20;
    }
    let mut reserved = 0;
    let directory = text.starts_with("directory ");
    let (initial, text) = if let Some(rest) = text
        .strip_prefix("document ")
        .or_else(|| text.strip_prefix("directory "))
    {
        let Some((number, rows)) = rest.split_once('\n') else {
            return 20;
        };
        if number == "disk" {
            if rows.is_empty() || persisted.is_none() {
                return 20;
            }
            (persisted, rows)
        } else {
            let Ok(slot) = number.parse::<usize>() else {
                return 20;
            };
            if slot == 0 || slot >= parts.len() || rows.is_empty() {
                return 20;
            }
            // A hosted tree is backing storage, never a selectable raw document.
            if directory {
                reserved = slot;
            }
            (Some(parts[slot]), rows)
        }
    } else {
        (None, text)
    };
    if directory && !initial.is_some_and(|bytes| super::layout::validate(bytes, io.is_some())) {
        return 20;
    }
    // Snapshot explicitly named binaries before any job can edit the tree.
    let mut programs: [&[u8]; 32] = [&[]; 32];
    let mut count = 0;
    let mut text = text;
    let mut space = executable;
    let (fetch, assets, mounted);
    let mut io = io;
    if let Some(rest) = text.strip_prefix("mount ") {
        let (Some(backing), Some(tree), Some((path, rest))) = (io, initial, rest.split_once('\n'))
        else {
            return 20;
        };
        let Some((key, rows)) = rest.strip_prefix("asset ").and_then(|s| s.split_once('\n')) else {
            return 20;
        };
        if !directory || rows.is_empty() || backing.assets.is_some() {
            return 20;
        }
        let Some((code, headers)) = space.split_at_mut_checked(super::MAX_GEM) else {
            return 20;
        };
        let Some((main, file, range)) =
            super::load::disk::mount(path, key, tree, backing, code, headers)
        else {
            return 20;
        };
        if Image::parse(main).is_err() {
            return 20;
        }
        let size = range.len();
        fetch = move |pos: usize, bytes: &mut [u8]| {
            if pos.checked_add(bytes.len())? > range.len() {
                return None;
            }
            let mut reader = file;
            super::load::disk::read(&mut reader, range.start + pos, bytes)
        };
        let Some(n) = super::scan::tree(size, headers, &fetch) else {
            return 20;
        };
        assets = super::cache::Assets {
            imports: None,
            headers: &headers[..n],
            read: &fetch,
        };
        mounted = super::cache::Io {
            assets: Some(&assets),
            ..*backing
        };
        io = Some(&mounted);
        programs[0] = main;
        count = 1;
        space = &mut [];
        text = rows;
    }
    while let Some(rest) = text.strip_prefix("exec ") {
        let Some((path, rows)) = rest.split_once('\n') else {
            return 20;
        };
        if !directory || count == programs.len() || rows.is_empty() {
            return 20;
        }
        let Some(image) = super::load::resolve(path, None, initial.unwrap(), io, space) else {
            return 20;
        };
        let len = image.main.len();
        let (bytes, next) = space.split_at_mut(len);
        if Image::parse(bytes).is_err() {
            return 20;
        }
        programs[count] = bytes;
        count += 1;
        space = next;
        text = rows;
    }
    let mut status = 0;
    for active in [false, true] {
        let mut saved_len = None;
        let [mut saved, mut draft] = buffers.each_mut().map(|b| b.as_mut());
        let mut prior = Capture::EMPTY;
        let mut next = Capture::EMPTY;
        let mut available = false;
        let mut failed = false;
        for row in text.lines() {
            let capture = row.ends_with(" |");
            let row = row.strip_suffix(" |").unwrap_or(row);
            if (capture || available) && row.contains('&') {
                return 20;
            }
            let previous = available.then_some(&prior.bytes[..prior.len]);
            let links = [const { Stream::EMPTY }; WIDTH];
            let mut group = [const { None }; SLOTS];
            let current = saved_len.map(|n| &saved[..n]).or(initial);
            let mut writer = None;
            for (i, fields) in row.split('&').enumerate() {
                if i >= WIDTH {
                    return 20;
                }
                let Ok(job) = select(
                    fields,
                    (parts, &programs[..count]),
                    if directory { None } else { current },
                    reserved,
                    previous,
                    &links,
                    if directory {
                        current.map(|bytes| (bytes, io))
                    } else {
                        None
                    },
                ) else {
                    return 20;
                };
                if job.scope.replaces() && (current.is_none() || writer.replace(i).is_some()) {
                    return 20;
                }
                group[i] = Some(job);
            }
            // Raw Ethernet has one consumer. Applications share it through streams.
            let nics = group
                .iter()
                .flatten()
                .flat_map(|job| job.scope.providers.iter())
                .filter(|p| matches!(p, super::Provider::Ethernet))
                .count();
            if nics > 1 || !stream::valid(&group) {
                return 20;
            }
            available = capture;
            if !active {
                continue;
            }
            if failed {
                failed = capture;
                continue;
            }
            next.len = 0;
            next.overflow = false;
            if capture {
                group[0].as_mut().unwrap().scope.capture = Some(&mut next);
            }
            if let Some(i) = writer {
                group[i].as_mut().unwrap().scope.draft =
                    Some(Draft::new(draft, directory, io.is_some()));
            }
            let mut result = execute(&mut group, &mut run);
            if let Some(i) = writer {
                let job = group.into_iter().nth(i).unwrap().unwrap();
                let success = job.outcome == Some(Outcome::Exit(0));
                let transaction = job.scope.draft.unwrap();
                if success && !job.scope.capture.is_some_and(|capture| capture.overflow) {
                    if let Some(bytes) = transaction.contents() {
                        if publish(bytes) {
                            saved_len = Some(bytes.len());
                            core::mem::swap(&mut saved, &mut draft);
                        } else if result == 0 {
                            result = 27;
                        }
                    } else if transaction.overflowed() && result == 0 {
                        result = 26;
                    }
                }
            }
            if next.overflow {
                result = 23;
            }
            if status == 0 {
                status = result;
            }
            failed = capture && result != 0;
            if capture {
                core::mem::swap(&mut prior, &mut next);
            }
        }
        if available {
            return 20;
        }
    }
    status
}
