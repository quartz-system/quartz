#![no_std]
pub mod gpu;
mod imports;

use libquartz::{
    Binding, DENIED, DOCUMENT, END, GONE, Launch, MAX_BINDINGS, READ, REVISION, TERMINAL, WRITE,
};

#[path = "../gem/name.rs"]
pub mod gem;
#[path = "../gem/load.rs"]
mod load;
pub use load::{LAUNCH, ROOT, load, mount_volume, packed, read_volume, volume};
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Datagram {
    Peer(core::net::SocketAddr),
    List,
}

#[derive(Clone, Copy)]
enum Provider<'a> {
    Program(&'a [u8]),
    Shared,
    Console,
    Clock(u64),
    ProcessClock,
    Media(u16, usize),
    Datagram(Datagram),
    Ethernet,
    Serial,
    File(cache::Reader<'a>),
    Asset(&'a cache::Assets<'a>, usize, usize, usize),
    Directory(tree::Directory<'a>),
    Replacement,
    Stream(usize, &'a Stream),
    Document(&'a [u8], usize, bool),
    Gone,
}

#[path = "../chert/archive.rs"]
pub mod archive;
#[path = "../chert/cache.rs"]
pub mod cache;
#[path = "../chert/document.rs"]
mod document;
#[path = "../chert/layout.rs"]
pub mod layout;
#[path = "../chert/scan.rs"]
pub mod scan;
#[path = "../chert/store.rs"]
pub mod store;
#[path = "../chert/tree.rs"]
mod tree;
use libquartz::{CREATE, DIRECTORY, FULL, INVALID, LIST, MISSING, OPEN};
mod process;
mod session;
pub use process::Processes;
mod stream;
use libquartz::{AGAIN, STREAM};
pub use session::{Group, Job, Outcome, SLOTS, WIDTH, growth, session};
use stream::Stream;

pub struct Scope<'a> {
    bindings: [Binding; libquartz::MAX_HANDLES],
    providers: [Provider<'a>; libquartz::MAX_HANDLES],
    count: usize,
    mode: [u16; 2],
    interactive: bool,
    gpu: bool,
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
        }; libquartz::MAX_HANDLES],
        providers: [Provider::Gone; libquartz::MAX_HANDLES],
        count: 0,
        mode: [320, 200],
        interactive: false,
        gpu: false,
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
        let imports::Contract {
            mut imports,
            required,
            poll,
            count,
        } = imports::parse(contract)?;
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
            if entry.interface == libquartz::SHARED && scope.shared().is_some() {
                return Err(Error::Plan);
            }
            let provider = if let Some(parent) = parent {
                let handle = source.parse::<usize>().map_err(|_| Error::Plan)?;
                let i = handle
                    .checked_sub(1)
                    .filter(|&i| i < parent.count)
                    .ok_or(Error::Missing)?;
                let grant = parent.bindings[i];
                if grant.interface != entry.interface
                    || grant.revision != entry.revision
                    || grant.rights & entry.rights != entry.rights
                {
                    return Err(Error::Incompatible);
                }
                match parent.providers[i] {
                    Provider::Shared => Provider::Shared,
                    Provider::Document(data, pos, false) => {
                        Provider::Document(&data[pos..], 0, false)
                    }
                    Provider::Clock(_) | Provider::ProcessClock | Provider::Program(_) => {
                        parent.providers[i]
                    }
                    Provider::Stream(link, _) => {
                        if scope.providers.iter().zip(&scope.bindings).any(|(p,b)| matches!(p,Provider::Stream(n,_) if *n == link && b.rights == grant.rights)) {
                            return Err(Error::Incompatible);
                        }
                        parent.providers[i]
                    }
                    Provider::Console if parent.capture.is_none() => Provider::Console,
                    _ => return Err(Error::Incompatible),
                }
            } else if source == "shared" {
                if entry.interface != libquartz::SHARED {
                    return Err(Error::Incompatible);
                }
                Provider::Shared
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
            } else if source == "mounted" {
                if entry.interface != DIRECTORY || entry.rights != READ as u8 {
                    return Err(Error::Incompatible);
                }
                let io = tree.and_then(|t| t.1).ok_or(Error::Missing)?;
                let root = fields.next().ok_or(Error::Plan)?;
                Provider::Directory(tree::Directory::mounted(io, root).ok_or(Error::Missing)?)
            } else if matches!(source, "view" | "edit" | "archive") {
                let editable = source == "edit";
                if entry.interface != DIRECTORY
                    || editable != (entry.rights as u32 & WRITE != 0)
                    || (editable && scope.replaces())
                {
                    return Err(Error::Incompatible);
                }
                let tree = if source == "archive" {
                    let n = fields
                        .next()
                        .ok_or(Error::Plan)?
                        .parse::<usize>()
                        .map_err(|_| Error::Plan)?;
                    let bytes = *docs
                        .get(n.checked_sub(1).ok_or(Error::Plan)?)
                        .ok_or(Error::Missing)?;
                    if !layout::archive(bytes) {
                        return Err(Error::Plan);
                    }
                    Some((bytes, None))
                } else {
                    tree
                };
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
            } else if matches!(source, "video" | "events" | "playback") {
                let kind = match source {
                    "video" => libquartz::DISPLAY,
                    "events" => libquartz::INPUT,
                    _ => libquartz::AUDIO,
                };
                if entry.interface != kind {
                    return Err(Error::Incompatible);
                }
                if scope
                    .providers
                    .iter()
                    .any(|p| matches!(p,Provider::Media(k,_) if *k==kind))
                {
                    return Err(Error::Plan);
                }
                if kind == libquartz::DISPLAY && entry.rights as u32 & READ != 0 {
                    if let Some(size) = fields.next() {
                        let (w, h) = size.split_once('x').ok_or(Error::Plan)?;
                        let w: u16 = w.parse().map_err(|_| Error::Plan)?;
                        let h: u16 = h.parse().map_err(|_| Error::Plan)?;
                        if !(320..=8192).contains(&w)
                            || !(200..=8192).contains(&h)
                            || ((!cfg!(target_os = "linux")
                                || fields.clone().next() != Some("gpu"))
                                && (!(320..=1920).contains(&w)
                                    || w % 8 != 0
                                    || !(200..=1080).contains(&h)))
                        {
                            return Err(Error::Plan);
                        }
                        scope.mode = [w, h];
                        scope.interactive = match fields.next() {
                            None => false,
                            Some("interactive") => true,
                            Some("gpu") => {
                                scope.gpu = true;
                                true
                            }
                            _ => return Err(Error::Plan),
                        };
                    }
                }
                if kind == libquartz::INPUT
                    && entry.rights as u32 & WRITE != 0
                    && fields.next() != Some("capture")
                {
                    return Err(Error::Plan);
                }
                Provider::Media(kind, 0)
            } else if matches!(source, "monotonic" | "epoch" | "process-time") {
                if entry.interface != libquartz::CLOCK {
                    return Err(Error::Incompatible);
                }
                match source {
                    "process-time" => Provider::ProcessClock,
                    "epoch" => {
                        let seconds: u64 = fields
                            .next()
                            .ok_or(Error::Plan)?
                            .parse()
                            .map_err(|_| Error::Plan)?;
                        if seconds > 253402300799 {
                            return Err(Error::Plan);
                        }
                        Provider::Clock(seconds * 1000)
                    }
                    _ => Provider::Clock(0),
                }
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
            } else if source == "udp-list" && cfg!(target_os = "linux") {
                if entry.interface != libquartz::DATAGRAM {
                    return Err(Error::Incompatible);
                }
                Provider::Datagram(Datagram::List)
            } else if source == "udp" {
                if entry.interface != libquartz::DATAGRAM {
                    return Err(Error::Incompatible);
                }
                let peer: core::net::SocketAddr = fields
                    .next()
                    .ok_or(Error::Plan)?
                    .parse()
                    .map_err(|_| Error::Plan)?;
                if peer.port() == 0
                    || peer.ip().is_unspecified()
                    || peer.ip().is_multicast()
                    || match peer.ip() {
                        core::net::IpAddr::V4(ip) => ip.is_broadcast(),
                        core::net::IpAddr::V6(ip) => ip.to_ipv4_mapped().is_some(),
                    }
                {
                    return Err(Error::Plan);
                }
                Provider::Datagram(Datagram::Peer(peer))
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
                Provider::Document(data, 0, once)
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
            count: self.bindings.iter().take_while(|b| b.handle != 0).count() as u32,
            bindings: core::array::from_fn(|i| self.bindings[i]),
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

    pub fn datagram(&mut self, h: u32) -> Option<Datagram> {
        match self.provider(h, READ | WRITE)? {
            Provider::Datagram(peer) => Some(*peer),
            _ => None,
        }
    }

    pub fn resize(&mut self, mode: [u16; 2]) {
        self.mode = mode;
    }
    pub fn mode(&self) -> [u16; 2] {
        self.mode
    }
    pub fn interactive(&self) -> bool {
        self.interactive
    }
    pub fn capture(&mut self, h: u32) -> bool {
        matches!(
            self.provider(h, WRITE),
            Some(Provider::Media(libquartz::INPUT, _))
        )
    }

    pub fn has_media(&self) -> bool {
        self.providers
            .iter()
            .any(|p| matches!(p, Provider::Media(..)))
    }

    pub fn input(&mut self, h: u32) -> bool {
        matches!(
            self.provider(h, READ),
            Some(Provider::Media(libquartz::INPUT, _))
        )
    }

    pub fn graphics(&mut self, h: u32) -> bool {
        matches!(
            self.provider(h, READ | WRITE),
            Some(Provider::Media(libquartz::DISPLAY, usize::MAX))
        )
    }

    pub fn playback(
        &mut self,
        commands_available: bool,
        h: u32,
        data: &[u8],
        video: impl FnOnce(usize, &[u8], bool) -> bool,
        audio: impl FnOnce(&[u8]) -> i32,
    ) -> Option<i32> {
        let stride = self.mode[0] as usize * 4;
        let size = stride * self.mode[1] as usize;
        let interactive = self.interactive;
        let gpu = self.gpu && commands_available;
        let Provider::Media(kind, pos) = self.provider(h, WRITE)? else {
            return None;
        };
        let n = data.len();
        Some(match *kind {
            // Only switch at a frame boundary after explicit protocol selection.
            libquartz::DISPLAY if gpu && matches!(*pos, 0 | usize::MAX) && data == b"QG1" => {
                *pos = usize::MAX;
                3
            }
            libquartz::DISPLAY if *pos == usize::MAX => {
                if n == 0 || n % 4 != 0 || !video(usize::MAX, data, data == [0; 4]) {
                    return Some(-1);
                }
                n as i32
            }
            libquartz::DISPLAY if n > 0 && n % 4 == 0 && *pos + n <= size => {
                if !video(*pos, data, interactive && *pos + n == size) {
                    return Some(-1);
                }
                *pos = (*pos + n) % size;
                n as i32
            }
            libquartz::AUDIO if n == 1920 => audio(data),
            _ => -1,
        })
    }

    pub fn shared(&self) -> Option<bool> {
        self.bindings[..self.count]
            .iter()
            .find(|b| b.interface == libquartz::SHARED)
            .map(|b| b.rights as u32 & WRITE != 0)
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
        handle != 0
            && handle as usize <= MAX_BINDINGS
            && self.nonblocking & (1 << (handle - 1)) != 0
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

    pub fn read(
        &mut self,
        handle: u32,
        buffer: &mut [u8],
        now_ms: impl FnOnce() -> u64,
        cpu_ms: impl FnOnce() -> Option<u64>,
    ) -> i32 {
        let Some(provider) = self.provider(handle, READ) else {
            return DENIED;
        };
        if let Provider::Asset(source, start, pos, len) = provider {
            let n = buffer.len().min(*len - *pos);
            if n > 0 && (source.read)(*start + *pos, &mut buffer[..n]).is_none() {
                return GONE;
            }
            *pos += n;
            return n as i32;
        }
        if let Provider::File(file) = provider {
            return file.read(buffer);
        }
        if let Provider::Directory(dir) = provider {
            return dir.read(buffer);
        }
        match *provider {
            Provider::Media(libquartz::DISPLAY, _) if buffer.len() == 8 => {
                buffer[..2].copy_from_slice(&self.mode[0].to_le_bytes());
                buffer[2..4].copy_from_slice(&self.mode[1].to_le_bytes());
                buffer[4..].copy_from_slice(&u32::from(self.interactive).to_le_bytes());
                8
            }
            Provider::Clock(_) | Provider::ProcessClock => {
                if buffer.len() != 8 {
                    return libquartz::INVALID;
                }
                let ms = match *provider {
                    Provider::Clock(base) => base.checked_add(now_ms()),
                    _ => cpu_ms(),
                };
                let Some(ms) = ms else {
                    return libquartz::INVALID;
                };
                buffer.copy_from_slice(&ms.to_le_bytes());
                8
            }
            Provider::Document(data, pos, once) => {
                let bytes = &data[pos..];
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
                    Provider::Document(data, pos + count, false)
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
        if let [libquartz::SEEK, origin, rest @ ..] = request {
            let Ok(raw) = rest.try_into() else {
                return INVALID;
            };
            let (pos, len) = match self.provider(handle, READ) {
                Some(Provider::Document(data, pos, false)) => (pos, data.len()),
                Some(Provider::Asset(_, _, pos, len)) => (pos, *len),
                Some(Provider::File(file)) => (&mut file.pos, file.len),
                _ => return DENIED,
            };
            let base = match origin {
                0 => 0,
                1 => *pos,
                2 => len,
                _ => return INVALID,
            };
            let Some(next) = base
                .checked_add_signed(i64::from_le_bytes(raw) as isize)
                .filter(|n| *n <= len && *n <= i32::MAX as usize)
            else {
                return INVALID;
            };
            *pos = next;
            return next as i32;
        }
        if request == [libquartz::RELEASE] {
            let i = handle.wrapping_sub(1) as usize;
            if i >= self.count
                || self.bindings[i].handle != 0
                || self.bindings[i].rights != READ as u8
            {
                return DENIED;
            }
            self.providers[i] = Provider::Gone;
            self.bindings[i].rights = 0;
            return 0;
        }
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
        let root = action == LIST && name.is_empty();
        let path = if root { "" } else { dir.path(name, &mut buf)? };
        let i = self.bindings[..self.count]
            .iter()
            .position(|b| b.rights == 0)
            .unwrap_or(self.count);
        if i == libquartz::MAX_HANDLES {
            return Err(FULL);
        }
        let (provider, rights) = match action {
            OPEN => (dir.open(path).ok_or(MISSING)?, READ),
            LIST if root => (Provider::Directory(dir.listing()), READ),
            LIST => (Provider::Directory(dir.child(path).ok_or(MISSING)?), READ),
            _ => {
                if !dir.editable || (self.edited && !matches!(action, CREATE | libquartz::MKDIR)) {
                    return Err(DENIED);
                }
                let draft = self.draft.as_mut().ok_or(DENIED)?;
                if draft.overflowed() {
                    return Err(FULL);
                }
                if self.edited && draft.contents().is_none() {
                    return Err(DENIED);
                }
                dir.edit(action, path, destination, draft)?;
                self.edited = true;
                if action != CREATE {
                    return Ok(0);
                }
                (Provider::Replacement, WRITE)
            }
        };
        self.count = self.count.max(i + 1);
        self.providers[i] = provider;
        self.bindings[i].rights = rights as u8;
        Ok((i + 1) as i32)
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
        let result = self.draft.as_mut().map_or(DENIED, |draft| draft.seal());
        let i = handle as usize - 1;
        if result == 0 && self.bindings[i].handle == 0 {
            self.providers[i] = Provider::Gone;
            self.bindings[i].rights = 0;
        }
        result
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

#[test]
fn scoped_udp() {
    let bind =
        |plan: &[u8]| Scope::bind("udp datagram 1 duplex optional", plan, &[], &[], None, None);
    assert!(bind(b"").unwrap().datagram(1).is_none());
    assert_eq!(
        bind(b"udp udp 127.0.0.1:26000").unwrap().datagram(1),
        Some(Datagram::Peer("127.0.0.1:26000".parse().unwrap()))
    );
    assert_eq!(
        bind(b"udp udp [::1]:26000").unwrap().datagram(1),
        Some(Datagram::Peer("[::1]:26000".parse().unwrap()))
    );
    for bad in [
        "[::]:26000",
        "[ff02::1]:26000",
        "[::ffff:127.0.0.1]:26000",
        "0.0.0.0:1",
        "224.0.0.1:1",
        "255.255.255.255:1",
        "localhost:1",
        "127.0.0.1:0",
        "127.0.0.1:1 extra",
    ] {
        let mut line = [0u8; 64];
        line[..8].copy_from_slice(b"udp udp ");
        line[8..8 + bad.len()].copy_from_slice(bad.as_bytes());
        assert!(bind(&line[..8 + bad.len()]).is_err());
    }
}
