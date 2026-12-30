pub const MAX_CODE: usize = 1024 * 1024;
pub const MAX_TEXT: usize = 1024;
pub const MAGIC: &[u8; 8] = b"QGEM\x02x64";
pub const MAX_GEM: usize = 20 + MAX_TEXT + MAX_CODE + 24 * 4096;

use super::Error;

pub struct Image<'a> {
    pub package: &'a [u8],
    pub code: &'a [u8],
    state: &'a [u8],
    memory: usize,
    relocations: &'a [u8],
    pub(super) contract: &'a str,
}

impl<'a> Image<'a> {
    pub fn imports(&self) -> &'a str {
        self.contract
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let extended = bytes.starts_with(b"QGEM\x03x64");
        if bytes.len() < 20 || (!extended && !bytes.starts_with(MAGIC)) {
            return Err(Error::Image);
        }
        let header = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let reloc_size = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
        let (prefix, init, memory) = if extended {
            if bytes.len() < 28 {
                return Err(Error::Image);
            }
            let init = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
            let memory = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
            if memory == 0 || init > memory || size.next_multiple_of(4096) + memory > MAX_CODE {
                return Err(Error::Image);
            }
            (28, init, memory)
        } else {
            (20, 0, 0)
        };
        if reloc_size > 4096 * 24
            || !reloc_size.is_multiple_of(24)
            || header > MAX_TEXT
            || !(1..=MAX_CODE).contains(&size)
            || bytes.len() > MAX_GEM
            || bytes.len() != prefix + header + size + init + reloc_size
        {
            return Err(Error::Image);
        }
        let (text, rest) = bytes[prefix..].split_at(header);
        let (code, rest) = rest.split_at(size);
        let (state, relocations) = rest.split_at(init);
        let contract = core::str::from_utf8(text).map_err(|_| Error::Contract)?;
        let image = Self {
            package: bytes,
            code,
            state,
            memory,
            contract,
            relocations,
        };
        for (offset, kind, target) in image.fixups() {
            let valid = |at: usize, n: usize| {
                at.checked_add(n).is_some_and(|end| {
                    end <= size || (at >= image.writable() && end <= image.size())
                })
            };
            if kind != 8 || !valid(offset, 8) || !valid(target, 1) {
                return Err(Error::Image);
            }
        }
        Ok(image)
    }

    // Accept only ELF64 R_X86_64_RELATIVE entries with no external symbol.
    fn fixups(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.relocations.as_chunks::<24>().0.iter().map(|entry| {
            let word = |i| usize::from_le_bytes(entry[i..i + 8].try_into().unwrap());
            (word(0), word(8), word(16))
        })
    }

    pub fn writable(&self) -> usize {
        self.code.len().next_multiple_of(4096)
    }
    pub fn size(&self) -> usize {
        self.writable() + self.memory
    }
    pub fn load(&self, destination: &mut [u8]) {
        assert_eq!(destination.len(), self.size());
        destination.fill(0);
        destination[..self.code.len()].copy_from_slice(self.code);
        destination[self.writable()..][..self.state.len()].copy_from_slice(self.state);
        let base = destination.as_ptr() as usize;
        for (offset, _, target) in self.fixups() {
            destination[offset..offset + 8].copy_from_slice(&(base + target).to_le_bytes());
        }
    }
}
