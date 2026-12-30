pub const MAX_CODE: usize = 1024 * 1024;
pub const MAX_TEXT: usize = 1024;
pub const MAGIC: &[u8; 8] = b"QGEM\x02x64";
pub const MAX_GEM: usize = 20 + MAX_TEXT + MAX_CODE + 24 * 4096;

use super::Error;

pub struct Image<'a> {
    pub package: &'a [u8],
    pub code: &'a [u8],
    relocations: &'a [u8],
    pub(super) contract: &'a str,
}

impl<'a> Image<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() < 20 || !bytes.starts_with(MAGIC) {
            return Err(Error::Image);
        }
        let header = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let size = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let reloc_size = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
        if reloc_size > 4096 * 24
            || reloc_size % 24 != 0
            || header > MAX_TEXT
            || !(1..=MAX_CODE).contains(&size)
            || bytes.len() != 20 + header + size + reloc_size
        {
            return Err(Error::Image);
        }
        let (text, rest) = bytes[20..].split_at(header);
        let (code, relocations) = rest.split_at(size);
        let contract = core::str::from_utf8(text).map_err(|_| Error::Contract)?;
        let image = Self {
            package: bytes,
            code,
            contract,
            relocations,
        };
        for (offset, kind, target) in image.fixups() {
            if kind != 8 || size < 8 || offset > size - 8 || target >= size {
                return Err(Error::Image);
            }
        }
        Ok(image)
    }

    // Accept only ELF64 R_X86_64_RELATIVE entries with no external symbol.
    fn fixups(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.relocations.chunks_exact(24).map(|entry| {
            let word = |i| usize::from_le_bytes(entry[i..i + 8].try_into().unwrap());
            (word(0), word(8), word(16))
        })
    }

    pub fn load(&self, destination: &mut [u8]) {
        destination.copy_from_slice(self.code);
        let base = destination.as_ptr() as usize;
        for (offset, _, target) in self.fixups() {
            destination[offset..offset + 8].copy_from_slice(&(base + target).to_le_bytes());
        }
    }
}
