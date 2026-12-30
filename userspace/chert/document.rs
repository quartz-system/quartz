//! Only a successful sealed draft may replace the current root.
use super::{cache::Writer, layout};
use libquartz::{FULL, GONE};

pub(crate) struct Draft<'a> {
    bytes: &'a mut [u8],
    len: usize,
    directory: bool,
    indexed: bool,
    entry: Option<(usize, usize)>,
    writer: Option<Writer<'a>>,
    sealed: bool,
    failed: Option<i32>,
}

impl<'a> Draft<'a> {
    pub fn new(bytes: &'a mut [u8], directory: bool, indexed: bool) -> Self {
        let limit = if directory && !indexed {
            bytes.len()
        } else if indexed {
            layout::META - 4
        } else {
            layout::META
        };
        Self {
            bytes: &mut bytes[..limit],
            len: 0,
            directory,
            indexed,
            entry: None,
            writer: None,
            sealed: false,
            failed: None,
        }
    }
    pub fn contents(&self) -> Option<&[u8]> {
        self.sealed.then_some(&self.bytes[..self.len])
    }
    pub fn overflowed(&self) -> bool {
        self.failed == Some(FULL)
    }

    fn push(&mut self, data: &[u8], finish: bool) -> Result<(), i32> {
        if let Some(code) = self.failed {
            return Err(code);
        }
        let out = &mut self.bytes[self.len..];
        self.len += if let Some(writer) = &mut self.writer {
            writer.append(data, out, finish)?
        } else {
            out.get_mut(..data.len()).ok_or(FULL)?.copy_from_slice(data);
            data.len()
        };
        Ok(())
    }

    pub fn append(&mut self, data: &[u8]) -> i32 {
        if self.sealed {
            return GONE;
        }
        if let Err(code) = self.push(data, false) {
            self.failed = Some(code);
            return code;
        }
        data.len() as i32
    }

    pub fn begin_file(&mut self, name_len: usize, writer: Option<Writer<'a>>) {
        self.entry = Some((self.len - name_len - 4, self.len));
        self.writer = writer;
    }

    pub fn seal(&mut self) -> i32 {
        if self.sealed {
            return GONE;
        }
        if let Err(code) = self.push(&[], true) {
            self.failed = Some(code);
            return code;
        }
        if let Some((at, start)) = self.entry {
            let len = self.writer.as_ref().map_or(self.len - start, |w| w.len);
            self.bytes[at..at + 4].copy_from_slice(&(len as u32).to_le_bytes());
        }
        if self.directory && !layout::validate(&self.bytes[..self.len], self.indexed) {
            self.failed = Some(FULL);
            return FULL;
        }
        self.sealed = true;
        0
    }
}
