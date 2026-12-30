#![no_std]

use libquartz::{
    Binding, DENIED, DOCUMENT, END, GONE, Launch, MAX_BINDINGS, READ, REVISION, TERMINAL, WRITE,
};

#[path = "../gem/name.rs"]
pub mod gem;
#[path = "../gem/load.rs"]
mod load;
pub use load::{LAUNCH, load};
#[path = "../linker/image.rs"]
mod image;
pub use image::{Image, MAX_GEM, MAX_TEXT};

#[derive(Debug, PartialEq)]
pub enum Error {
    Image,
    Contract,
    Plan,
    Missing,
    Incompatible,
}

#[derive(Clone, Copy)]
enum Provider<'a> {
    Program(&'a [u8]),
    Console,
    Clock,
    Ethernet,
    Serial,
    File(cache::Reader<'a>),
    Directory(tree::Directory<'a>),
    Replacement,
    Stream(usize, &'a Stream),
    Document(&'a [u8], bool),
    Gone,
}

#[path = "../chert/cache.rs"]
pub mod cache;
#[path = "../chert/document.rs"]
mod document;
#[path = "../chert/layout.rs"]
pub mod layout;
#[path = "../chert/store.rs"]
pub mod store;
#[path = "../chert/tree.rs"]
mod tree;
use libquartz::{CREATE, DIRECTORY, FULL, INVALID, LIST, MISSING, OPEN};
mod session;
mod stream;
use libquartz::{AGAIN, STREAM};
pub use session::{Group, Job, Outcome, WIDTH, session};
use stream::Stream;

pub struct Scope<'a> {
    bindings: [Binding; MAX_BINDINGS],
    providers: [Provider<'a>; MAX_BINDINGS],
    count: usize,
    edited: bool,
    waiting: Option<usize>,
    nonblocking: u8,
    draft: Option<document::Draft<'a>>,
    capture: Option<&'a mut session::Capture>,
}

impl<'a> Scope<'a> {
    pub const EMPTY: Self = Self {
        bindings: [Binding {
            name: [0; 16],
            handle: 0,
            interface: 0,
            revision: 0,
            rights: 0,
        }; MAX_BINDINGS],
        providers: [Provider::Gone; MAX_BINDINGS],
        count: 0,
        edited: false,
        waiting: None,
        nonblocking: 0,
        capture: None,
        draft: None,
    };

    /// Only the host supplies the plan and document list. A manifest cannot open a path.
    fn bind(
        contract: &str,
        plan: &[u8],
        docs: &[&'a [u8]],
        links: &'a [Stream],
        tree: Option<tree::Tree<'a>>,
        parent: Option<&Self>,
    ) -> Result<Self, Error> {
        if plan.len() > MAX_TEXT {
            return Err(Error::Plan);
        }
        let plan = core::str::from_utf8(plan).map_err(|_| Error::Plan)?;
        let mut scope = Self::EMPTY;
        let mut imports = [Binding::default(); MAX_BINDINGS];
        let mut required = [false; MAX_BINDINGS];
        let mut poll = [false; MAX_BINDINGS];
        let mut count = 0;
        for line in contract.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let mut fields = line.split_ascii_whitespace();
            let name = fields.next().ok_or(Error::Contract)?.as_bytes();
            if name.len() > 16
                || !name.iter().all(|c| c.is_ascii_lowercase() || *c == b'-')
                || count == MAX_BINDINGS
            {
                return Err(Error::Contract);
            }
            let mut entry = Binding::default();
            entry.name[..name.len()].copy_from_slice(name);
            if imports[..count].iter().any(|old| old.name == entry.name) {
                return Err(Error::Contract);
            }
            (entry.interface, entry.rights) = match (fields.next(), fields.next(), fields.next()) {
                (Some("document"), Some("1"), Some("read")) => (DOCUMENT, READ as u8),
                (Some("document"), Some("1"), Some("write")) => (DOCUMENT, WRITE as u8),
                (Some("directory"), Some("1"), Some("read")) => (DIRECTORY, READ as u8),
                (Some("directory"), Some("1"), Some("edit")) => (DIRECTORY, (READ | WRITE) as u8),
                (Some("program"), Some("1"), Some("execute")) => {
                    (libquartz::PROGRAM, libquartz::EXECUTE as u8)
                }
                (Some("clock"), Some("1"), Some("read")) => (libquartz::CLOCK, READ as u8),
                (Some("ethernet"), Some("1"), Some("frames")) => {
                    (libquartz::ETHERNET, (READ | WRITE) as u8)
                }
                (Some("terminal"), Some("1"), Some("write")) => (TERMINAL, WRITE as u8),
                (Some("stream"), Some("1"), Some(mode @ ("try-read" | "try-write"))) => {
                    poll[count] = true;
                    (STREAM, if mode == "try-read" { READ } else { WRITE } as u8)
                }
                (Some("stream"), Some("1"), Some("try-duplex")) => {
                    poll[count] = true;
                    (STREAM, (READ | WRITE) as u8)
                }
                (Some("stream"), Some("1"), Some("read")) => (STREAM, READ as u8),
                (Some("stream"), Some("1"), Some("write")) => (STREAM, WRITE as u8),
                _ => return Err(Error::Incompatible),
            };
            entry.revision = 1;
            required[count] = match fields.next() {
                Some("required") => true,
                Some("optional") => false,
                _ => return Err(Error::Contract),
            };
            if fields.next().is_some() {
                return Err(Error::Contract);
            }
            imports[count] = entry;
            count += 1;
        }

        for line in plan.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let mut fields = line.split_ascii_whitespace();
            let role = fields.next().ok_or(Error::Plan)?.as_bytes();
            let index = imports[..count]
                .iter()
                .position(|entry| entry.name.split(|c| *c == 0).next() == Some(role))
                .ok_or(Error::Plan)?;
            let entry = &mut imports[index];
            if entry.handle != 0 {
                return Err(Error::Plan);
            }
            let source = fields.next().ok_or(Error::Plan)?;
            let provider = if let Some(parent) = parent {
                let handle = source.parse::<usize>().map_err(|_| Error::Plan)?;
                let i = handle
                    .checked_sub(1)
                    .filter(|&i| i < parent.count)
                    .ok_or(Error::Missing)?;
                let grant = parent.bindings[i];
                if grant.interface != entry.interface
                    || grant.revision != entry.revision
                    || grant.rights != entry.rights
                {
                    return Err(Error::Incompatible);
                }
                match parent.providers[i] {
                    Provider::Document(_, false) | Provider::Clock => parent.providers[i],
                    Provider::Console if parent.capture.is_none() => Provider::Console,
                    _ => return Err(Error::Incompatible),
                }
            } else if source == "program" {
                if entry.interface != libquartz::PROGRAM {
                    return Err(Error::Incompatible);
                }
                let n = fields
                    .next()
                    .ok_or(Error::Plan)?
                    .parse::<usize>()
                    .map_err(|_| Error::Plan)?;
                let bytes = *docs
                    .get(n.checked_sub(1).ok_or(Error::Plan)?)
                    .ok_or(Error::Missing)?;
                Image::parse(bytes)?;
                Provider::Program(bytes)
            } else if matches!(source, "view" | "edit") {
                let editable = source == "edit";
                if entry.interface != DIRECTORY
                    || editable != (entry.rights as u32 & WRITE != 0)
                    || (editable && scope.replaces())
                {
                    return Err(Error::Incompatible);
                }
                let root = fields.next().ok_or(Error::Plan)?;
                Provider::Directory(
                    tree::Directory::bind(tree.ok_or(Error::Missing)?, root, editable)
                        .ok_or(Error::Missing)?,
                )
            } else if source == "replace" {
                if tree.is_some() {
                    return Err(Error::Incompatible);
                }
                if entry.interface != DOCUMENT || entry.rights != WRITE as u8 || scope.replaces() {
                    return Err(Error::Incompatible);
                }
                Provider::Replacement
            } else if source == "link" {
                if entry.interface != STREAM || entry.rights == (READ | WRITE) as u8 {
                    return Err(Error::Incompatible);
                }
                let number = fields
                    .next()
                    .ok_or(Error::Plan)?
                    .parse::<usize>()
                    .map_err(|_| Error::Plan)?;
                let i = number.checked_sub(1).ok_or(Error::Plan)?;
                Provider::Stream(i, links.get(i).ok_or(Error::Missing)?)
            } else if source == "monotonic" {
                if entry.interface != libquartz::CLOCK {
                    return Err(Error::Incompatible);
                }
                Provider::Clock
            } else if source == "serial-console" {
                if entry.interface != STREAM || entry.rights != (READ | WRITE) as u8 {
                    return Err(Error::Incompatible);
                }
                Provider::Serial
            } else if source == "serial" {
                if entry.interface != STREAM || entry.rights != READ as u8 {
                    return Err(Error::Incompatible);
                }
                Provider::Serial
            } else if source == "ethernet" {
                if entry.interface != libquartz::ETHERNET {
                    return Err(Error::Incompatible);
                }
                Provider::Ethernet
            } else if source == "console" {
                if entry.interface != TERMINAL {
                    return Err(Error::Incompatible);
                }
                Provider::Console
            } else {
                if entry.interface != DOCUMENT || entry.rights != READ as u8 {
                    return Err(Error::Incompatible);
                }
                let slot = source.parse::<usize>().map_err(|_| Error::Plan)?;
                let data = docs
                    .get(slot.checked_sub(1).ok_or(Error::Missing)?)
                    .ok_or(Error::Missing)?;
                let once = match fields.next() {
                    None => false,
                    Some("once") => true,
                    _ => return Err(Error::Plan),
                };
                Provider::Document(data, once)
            };
            if fields.next().is_some() {
                return Err(Error::Plan);
            }
            if poll[index] {
                scope.nonblocking |= 1 << scope.count;
            }
            entry.handle = scope.count as u32 + 1;
            scope.bindings[scope.count] = *entry;
            scope.providers[scope.count] = provider;
            scope.count += 1;
        }
        for i in 0..count {
            if required[i] && imports[i].handle == 0 {
                return Err(Error::Missing);
            }
        }
        Ok(scope)
    }

    pub fn launch(
        &self,
        read_fn: libquartz::ReadFn,
        write_fn: libquartz::WriteFn,
        exit: extern "C" fn(u8) -> !,
        seal_fn: extern "C" fn(u32) -> i32,
        resolve_fn: libquartz::WriteFn,
    ) -> Launch {
        Launch {
            revision: REVISION,
            count: self.count as u32,
            bindings: self.bindings,
            read_fn,
            write_fn,
            resolve_fn,
            seal_fn,
            exit,
        }
    }

    fn provider(&mut self, handle: u32, right: u32) -> Option<&mut Provider<'a>> {
        let index = handle.checked_sub(1)? as usize;
        if index >= self.count || self.bindings[index].rights as u32 & right != right {
            return None;
        }
        Some(&mut self.providers[index])
    }

    pub fn has_ethernet(&self) -> bool {
        self.providers
            .iter()
            .any(|p| matches!(p, Provider::Ethernet))
    }

    pub fn has_serial_input(&self) -> bool {
        self.providers.iter().any(|p| matches!(p, Provider::Serial))
    }

    pub fn nonblocking(&self, handle: u32) -> bool {
        handle != 0 && handle as usize <= self.count && self.nonblocking & (1 << (handle - 1)) != 0
    }

    pub fn serial(&mut self, handle: u32) -> bool {
        matches!(self.provider(handle, READ), Some(Provider::Serial))
    }

    pub fn ethernet(&mut self, handle: u32) -> bool {
        matches!(
            self.provider(handle, READ | WRITE),
            Some(Provider::Ethernet)
        )
    }

    pub fn read(&mut self, handle: u32, buffer: &mut [u8], now_ms: impl FnOnce() -> u64) -> i32 {
        let Some(provider) = self.provider(handle, READ) else {
            return DENIED;
        };
        if let Provider::File(file) = provider {
            return file.read(buffer);
        }
        if let Provider::Directory(dir) = provider {
            return dir.read(buffer);
        }
        match *provider {
            Provider::Clock => {
                if buffer.len() != 8 {
                    return libquartz::INVALID;
                }
                buffer.copy_from_slice(&now_ms().to_le_bytes());
                8
            }
            Provider::Document(bytes, once) => {
                let count =
                    bytes
                        .len()
                        .min(buffer.len())
                        .min(if once { 1 } else { libquartz::BLOCK });
                if count == 0 {
                    return END;
                }
                buffer[..count].copy_from_slice(&bytes[..count]);
                *provider = if once {
                    Provider::Gone
                } else {
                    Provider::Document(&bytes[count..], false)
                };
                count as i32
            }
            Provider::Stream(_, stream) => {
                let n = stream.read(buffer);
                self.record(handle, n)
            }
            Provider::Gone => GONE,
            _ => DENIED,
        }
    }

    fn replaces(&self) -> bool {
        self.providers.iter().any(|p| {
            matches!(p, Provider::Replacement)
                || matches!(p,Provider::Directory(dir) if dir.editable)
        })
    }

    pub fn resolve(&mut self, handle: u32, request: &[u8]) -> i32 {
        match self.resolve_checked(handle, request) {
            Ok(handle) => handle,
            Err(error) => error,
        }
    }

    fn resolve_checked(&mut self, handle: u32, request: &[u8]) -> Result<i32, i32> {
        let Some(Provider::Directory(dir)) = self.provider(handle, READ).copied() else {
            return Err(DENIED);
        };
        let (&action, name) = request.split_first().ok_or(INVALID)?;
        let mut target = [0; 255];
        let (name, destination) = if action == libquartz::MOVE {
            let i = name.iter().position(|&b| b == 0).ok_or(INVALID)?;
            (&name[..i], Some(dir.path(&name[i + 1..], &mut target)?))
        } else {
            (name, None)
        };
        let mut buf = [0; 255];
        let path = dir.path(name, &mut buf)?;
        if self.count == MAX_BINDINGS {
            return Err(FULL);
        }
        let (provider, rights) = match action {
            OPEN => (dir.open(path).ok_or(MISSING)?, READ),
            LIST => (Provider::Directory(dir.child(path).ok_or(MISSING)?), READ),
            _ => {
                if !dir.editable || self.edited {
                    return Err(DENIED);
                }
                let draft = self.draft.as_mut().ok_or(DENIED)?;
                if draft.overflowed() {
                    return Err(FULL);
                }
                dir.edit(action, path, destination, draft)?;
                self.edited = true;
                if action != CREATE {
                    return Ok(0);
                }
                (Provider::Replacement, WRITE)
            }
        };
        let i = self.count;
        self.count += 1;
        self.providers[i] = provider;
        self.bindings[i].rights = rights as u8;
        Ok(self.count as i32)
    }

    pub fn seal(&mut self, handle: u32) -> i32 {
        if let Some(Provider::Stream(_, stream)) = self.provider(handle, 0).copied() {
            self.providers[handle as usize - 1] = Provider::Gone;
            stream.close(self.bindings[handle as usize - 1].rights as u32);
            return 0;
        }
        if !matches!(self.provider(handle, WRITE), Some(Provider::Replacement)) {
            return DENIED;
        }
        self.draft.as_mut().map_or(DENIED, |draft| draft.seal())
    }

    pub fn write(&mut self, handle: u32, bytes: &[u8], output: fn(&[u8]) -> i32) -> i32 {
        match self.provider(handle, WRITE) {
            Some(Provider::Console | Provider::Serial) => (),
            Some(Provider::Replacement) => {
                return self
                    .draft
                    .as_mut()
                    .map_or(DENIED, |draft| draft.append(bytes));
            }
            Some(Provider::Stream(_, stream)) => {
                let n = stream.write(bytes);
                return self.record(handle, n);
            }
            _ => return DENIED,
        }
        match &mut self.capture {
            Some(capture) => {
                if capture.append(bytes) {
                    bytes.len() as i32
                } else {
                    GONE
                }
            }
            None => output(bytes),
        }
    }

    fn record(&mut self, handle: u32, n: i32) -> i32 {
        if n == AGAIN && self.nonblocking(handle) {
            return libquartz::WOULD_BLOCK;
        }
        self.waiting = if n == AGAIN {
            Some(handle as usize - 1)
        } else {
            None
        };
        n
    }

    pub fn ready(&self) -> bool {
        let Some(i) = self.waiting else { return true };
        let Provider::Stream(_, stream) = self.providers[i] else {
            return true;
        };
        stream.ready(self.bindings[i].rights as u32)
    }

    pub fn close(&self) {
        for (i, provider) in self.providers.iter().enumerate() {
            if let Provider::Stream(_, stream) = provider {
                stream.close(self.bindings[i].rights as u32);
            }
        }
    }
}
