use super::Error;
pub const MAX_CODE: usize = 4 * 1024 * 1024;
const MAX_RELOCATIONS: usize = 16384;
pub const MAX_TEXT: usize = 1024;
pub const MAGIC: &[u8; 8] = b"QGEM\x02x64";
pub const MAX_GEM: usize = 20 + MAX_TEXT + MAX_CODE + 24 * MAX_RELOCATIONS;

fn take<'a>(data: &mut &'a [u8], length: usize) -> Option<&'a [u8]> {
    let (head, tail) = data.split_at_checked(length)?;
    *data = tail;
    Some(head)
}
fn length(data: &mut &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(take(data, 4)?.try_into().ok()?) as usize)
}
fn word(bytes: &[u8]) -> usize {
    usize::from_le_bytes(bytes[..8].try_into().unwrap())
}

#[derive(Clone, Copy, Default)]
struct Module<'a> {
    code: &'a [u8],
    state: &'a [u8],
    memory: usize,
    reloc: &'a [u8],
    symbols: &'a [u8],
    names: &'a [u8],
}
impl<'a> Module<'a> {
    fn read(data: &mut &'a [u8]) -> Option<Self> {
        if take(data, 4)? != b"QMOD" {
            return None;
        }
        let code = length(data)?;
        let state = length(data)?;
        let memory = length(data)?;
        let reloc = length(data)?;
        let symbols = length(data)?;
        let names = length(data)?;
        Some(Self {
            code: take(data, code)?,
            state: take(data, state)?,
            memory,
            reloc: take(data, reloc)?,
            symbols: take(data, symbols)?,
            names: take(data, names)?,
        })
    }
    fn writable(self) -> usize {
        self.code.len().next_multiple_of(4096)
    }
    fn size(self) -> usize {
        self.writable() + self.memory
    }
    fn contains(self, at: usize, n: usize) -> bool {
        at.checked_add(n).is_some_and(|end| {
            end <= self.code.len() || (at >= self.writable() && end <= self.size())
        })
    }
    fn name(self, sym: &[u8]) -> Option<&'a [u8]> {
        let offset = u32::from_le_bytes(sym[..4].try_into().ok()?) as usize;
        let text = self.names.get(offset..)?;
        let len = text.iter().take(128).position(|&c| c == 0)?;
        (len > 0).then_some(&text[..len])
    }
}

pub struct Image<'a> {
    pub package: &'a [u8],
    pub(super) contract: &'a str,
    first: Module<'a>,
    rest: &'a [u8],
    size: usize,
}
impl<'a> Image<'a> {
    pub fn imports(&self) -> &'a str {
        self.contract
    }
    pub fn size(&self) -> usize {
        self.size
    }
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_GEM {
            return Err(Error::Image);
        }
        let mut data = bytes;
        let magic = take(&mut data, 8).ok_or(Error::Image)?;
        let header = length(&mut data)
            .filter(|&n| n <= MAX_TEXT)
            .ok_or(Error::Image)?;
        let (text, first, count) = if magic == b"QGEM\x04x64" {
            let count = length(&mut data)
                .filter(|n| (1..=8).contains(n))
                .ok_or(Error::Image)?;
            (
                take(&mut data, header).ok_or(Error::Image)?,
                Module::read(&mut data).ok_or(Error::Image)?,
                count,
            )
        } else {
            let code = length(&mut data).ok_or(Error::Image)?;
            let reloc = length(&mut data).ok_or(Error::Image)?;
            let (init, memory) = if magic == b"QGEM\x03x64" {
                (
                    length(&mut data).ok_or(Error::Image)?,
                    length(&mut data).filter(|&n| n > 0).ok_or(Error::Image)?,
                )
            } else if magic == MAGIC {
                (0, 0)
            } else {
                return Err(Error::Image);
            };
            let text = take(&mut data, header).ok_or(Error::Image)?;
            (
                text,
                Module {
                    code: take(&mut data, code).ok_or(Error::Image)?,
                    state: take(&mut data, init).ok_or(Error::Image)?,
                    memory,
                    reloc: take(&mut data, reloc).ok_or(Error::Image)?,
                    ..Module::default()
                },
                1,
            )
        };
        let mut size = 0;
        let mut symbols = 0;
        let mut relocations = 0;
        let mut tail = data;
        for i in 0..count {
            let m = if i == 0 {
                first
            } else {
                Module::read(&mut tail).ok_or(Error::Image)?
            };
            if m.code.is_empty()
                || m.memory < m.state.len()
                || !m.reloc.len().is_multiple_of(24)
                || !m.symbols.len().is_multiple_of(24)
            {
                return Err(Error::Image);
            }
            size += m.size().next_multiple_of(4096);
            symbols += m.symbols.len() / 24;
            relocations += m.reloc.len() / 24;
            if size > 64 * 1024 * 1024 || symbols > 4096 || relocations > MAX_RELOCATIONS {
                return Err(Error::Image);
            }
        }
        if !tail.is_empty() {
            return Err(Error::Image);
        }
        let image = Self {
            package: bytes,
            contract: core::str::from_utf8(text).map_err(|_| Error::Contract)?,
            first,
            rest: data,
            size,
        };
        image.link(None).ok_or(Error::Image)?;
        Ok(image)
    }

    fn modules(&self) -> impl Iterator<Item = (usize, Module<'a>)> {
        let mut data = self.rest;
        let mut offset = 0;
        core::iter::once(self.first)
            .chain(core::iter::from_fn(move || Module::read(&mut data)))
            .map(move |m| {
                let start = offset;
                offset += m.size().next_multiple_of(4096);
                (start, m)
            })
    }
    pub fn regions(&self) -> impl Iterator<Item = (usize, usize, usize, usize)> {
        self.modules().map(|(base, m)| {
            (
                base,
                base + m.code.len(),
                base + m.writable(),
                base + m.size(),
            )
        })
    }

    // Resolve only strong definitions in this package. No process-global search.
    fn symbol(&self, name: &[u8]) -> Option<usize> {
        let mut target = None;
        for (base, m) in self.modules() {
            for s in m.symbols.as_chunks::<24>().0.iter().skip(1) {
                if s[6..8] == [0, 0] || m.name(s)? != name {
                    continue;
                }
                let addr = word(&s[8..]);
                if !matches!(s[4], 0x11 | 0x12) || !m.contains(addr, 1) || target.is_some() {
                    return None;
                }
                target = Some(base + addr);
            }
        }
        target
    }
    // Validate and apply the same ELF64 RELA records before sealing code pages.
    fn link(&self, mut dst: Option<&mut [u8]>) -> Option<()> {
        for (base, m) in self.modules() {
            if let Some(out) = dst.as_deref_mut() {
                out[base..base + m.code.len()].copy_from_slice(m.code);
                let start = base + m.writable();
                out[start..start + m.state.len()].copy_from_slice(m.state);
            }
            for r in m.reloc.as_chunks::<24>().0 {
                let at = word(r);
                let info = word(&r[8..]);
                let addend = word(&r[16..]);
                if !m.contains(at, 8) {
                    return None;
                }
                let value = match info as u32 {
                    8 if info == 8 && m.contains(addend, 1) => base + addend,
                    // R_X86_64_64 callback slots and GLOB_DAT resolve package-local symbols.
                    1 | 6 if addend == 0 => {
                        let sym = m.symbols.as_chunks::<24>().0.get(info >> 32)?;
                        self.symbol(m.name(sym)?)?
                    }
                    _ => return None,
                };
                if let Some(out) = dst.as_deref_mut() {
                    let ptr = out.as_ptr() as usize + value;
                    out[base + at..base + at + 8].copy_from_slice(&ptr.to_le_bytes());
                }
            }
        }
        Some(())
    }
    pub fn load(&self, destination: &mut [u8]) {
        assert_eq!(destination.len(), self.size());
        destination.fill(0);
        self.link(Some(destination)).unwrap();
    }
}
