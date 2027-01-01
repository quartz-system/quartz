//! Validate required interfaces without granting access or executing code.
use super::Error;
use libquartz::{Binding, DIRECTORY, DOCUMENT, MAX_BINDINGS, READ, STREAM, TERMINAL, WRITE};

pub struct Contract {
    pub imports: [Binding; MAX_BINDINGS],
    pub required: [bool; MAX_BINDINGS],
    pub poll: [bool; MAX_BINDINGS],
    pub count: usize,
}

pub fn parse(contract: &str) -> Result<Contract, Error> {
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
            (Some("shared"), Some("1"), Some("read")) => (libquartz::SHARED, READ as u8),
            (Some("shared"), Some("1"), Some("edit")) => (libquartz::SHARED, (READ | WRITE) as u8),
            (Some("program"), Some("1"), Some("execute")) => {
                (libquartz::PROGRAM, libquartz::EXECUTE as u8)
            }
            (Some("display"), Some("1"), Some("duplex")) => {
                (libquartz::DISPLAY, (READ | WRITE) as u8)
            }
            (Some("input"), Some("1"), Some("duplex")) => (libquartz::INPUT, (READ | WRITE) as u8),
            (Some("display"), Some("1"), Some("write")) => (libquartz::DISPLAY, WRITE as u8),
            (Some("audio"), Some("1"), Some("write")) => (libquartz::AUDIO, WRITE as u8),
            (Some("datagram"), Some("1"), Some("duplex")) => {
                (libquartz::DATAGRAM, (READ | WRITE) as u8)
            }
            (Some("input"), Some("1"), Some("read")) => (libquartz::INPUT, READ as u8),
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

    Ok(Contract {
        imports,
        required,
        poll,
        count,
    })
}
