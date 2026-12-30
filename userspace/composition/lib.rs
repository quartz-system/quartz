#![no_std]

use libquartz::{
    Binding, DENIED, DOCUMENT, END, GONE, Launch, MAX_BINDINGS, READ, REVISION, TERMINAL, WRITE,
};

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
    Console,
    Document(&'a [u8], bool),
    Gone,
}

mod session;
pub use session::session;

pub struct Scope<'a> {
    bindings: [Binding; MAX_BINDINGS],
    providers: [Provider<'a>; MAX_BINDINGS],
    count: usize,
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
        capture: None,
    };

    /// Only the host supplies the plan and document list. A manifest cannot open a path.
    fn bind(contract: &str, plan: &[u8], docs: &[&'a [u8]]) -> Result<Self, Error> {
        if plan.len() > MAX_TEXT {
            return Err(Error::Plan);
        }
        let plan = core::str::from_utf8(plan).map_err(|_| Error::Plan)?;
        let mut scope = Self::EMPTY;
        let mut imports = [Binding::default(); MAX_BINDINGS];
        let mut required = [false; MAX_BINDINGS];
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
                (Some("terminal"), Some("1"), Some("write")) => (TERMINAL, WRITE as u8),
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
            let provider = if source == "console" {
                if entry.interface != TERMINAL {
                    return Err(Error::Incompatible);
                }
                Provider::Console
            } else {
                if entry.interface != DOCUMENT {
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
    ) -> Launch {
        Launch {
            revision: REVISION,
            count: self.count as u32,
            bindings: self.bindings,
            read_fn,
            write_fn,
            exit,
        }
    }

    fn provider(&mut self, handle: u32, right: u32) -> Option<&mut Provider<'a>> {
        let index = handle.checked_sub(1)? as usize;
        if index >= self.count || self.bindings[index].rights as u32 != right {
            return None;
        }
        Some(&mut self.providers[index])
    }

    pub fn read(&mut self, handle: u32, buffer: &mut [u8]) -> i32 {
        let Some(provider) = self.provider(handle, READ) else {
            return DENIED;
        };
        match *provider {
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
            Provider::Gone => GONE,
            _ => DENIED,
        }
    }

    pub fn write(&mut self, handle: u32, bytes: &[u8], output: fn(&[u8]) -> bool) -> i32 {
        if !matches!(self.provider(handle, WRITE), Some(Provider::Console)) {
            return DENIED;
        }
        let written = match &mut self.capture {
            Some(capture) => capture.append(bytes),
            None => output(bytes),
        };
        if written { bytes.len() as i32 } else { GONE }
    }
}
