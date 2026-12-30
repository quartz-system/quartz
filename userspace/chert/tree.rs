//! Small immutable tree. Records contain kind, path length, data length, path and bytes.
use super::{
    Provider,
    cache::{Io, Writer},
    document::Draft,
};
pub type Tree<'a> = (&'a [u8], Option<&'a Io<'a>>);
use libquartz::{CONFLICT, CREATE, FULL, INVALID, MISSING, MKDIR, MOVE, REMOVE, REMOVE_TREE};

// Keep the slash in the suffix. "app-old" is never a child of "app".
fn suffix<'a>(name: &'a str, root: &str) -> Option<&'a str> {
    name.strip_prefix(root)
        .filter(|tail| tail.is_empty() || tail.starts_with('/'))
}

#[derive(Clone, Copy)]
pub(super) struct Directory<'a> {
    tree: &'a [u8],
    io: Option<&'a Io<'a>>,
    root: &'a str,
    cursor: &'a [u8],
    pub editable: bool,
}

use super::layout::{find, record, split, valid};
impl<'a> Directory<'a> {
    pub fn bind((tree, io): Tree<'a>, path: &str, editable: bool) -> Option<Self> {
        let root = if path == "/" {
            ""
        } else {
            find(tree, path, io.is_some()).filter(|e| e.folder)?.path
        };
        Some(Self {
            tree,
            io,
            root,
            cursor: tree,
            editable,
        })
    }

    pub fn path<'b>(&self, relative: &[u8], buf: &'b mut [u8; 255]) -> Result<&'b str, i32> {
        let name = core::str::from_utf8(relative).map_err(|_| INVALID)?;
        if !valid(name) {
            return Err(INVALID);
        }
        let prefix = if self.root.is_empty() {
            0
        } else {
            self.root.len() + 1
        };
        let len = prefix + relative.len();
        if len > buf.len() {
            return Err(INVALID);
        }
        if prefix > 0 {
            buf[..prefix - 1].copy_from_slice(self.root.as_bytes());
            buf[prefix - 1] = b'/';
        }
        buf[prefix..len].copy_from_slice(relative);
        core::str::from_utf8(&buf[..len]).map_err(|_| INVALID)
    }

    pub fn child(&self, path: &str) -> Option<Self> {
        Self::bind((self.tree, self.io), path, false)
    }
    pub fn open(&self, path: &str) -> Option<Provider<'a>> {
        let file = find(self.tree, path, self.io.is_some()).filter(|e| !e.folder)?;
        Some(match self.io {
            None => Provider::Document(file.data, false),
            Some(io) => Provider::File(super::cache::Reader {
                io,
                ids: file.data,
                len: file.len,
                pos: 0,
            }),
        })
    }

    pub fn read(&mut self, out: &mut [u8]) -> i32 {
        let mut rest = self.cursor;
        while let Some(entry) = record(&mut rest, self.io.is_some()) {
            let (parent, name) = split(entry.path);
            if parent != self.root {
                continue;
            }
            let n = name.len() + usize::from(entry.folder);
            if n > out.len() {
                return FULL;
            }
            out[..name.len()].copy_from_slice(name.as_bytes());
            if entry.folder {
                out[name.len()] = b'/';
            }
            self.cursor = rest;
            return n as i32;
        }
        self.cursor = &[];
        0
    }

    pub fn edit(
        &self,
        action: u8,
        path: &str,
        destination: Option<&str>,
        draft: &mut Draft<'a>,
    ) -> Result<(), i32> {
        let parent = split(path).0;
        if !parent.is_empty() && self.child(parent).is_none() {
            return Err(MISSING);
        }
        let existing = find(self.tree, path, self.io.is_some());
        match action {
            CREATE if existing.as_ref().is_some_and(|e| e.folder) => return Err(CONFLICT),
            MKDIR if existing.is_some() => return Err(CONFLICT),
            REMOVE | REMOVE_TREE | MOVE if existing.is_none() => return Err(MISSING),
            REMOVE_TREE if !existing.is_some_and(|e| e.folder) => return Err(CONFLICT),
            CREATE | MKDIR | REMOVE | REMOVE_TREE | MOVE => (),
            _ => return Err(INVALID),
        }
        if let Some(to) = destination {
            if suffix(to, path).is_some() || find(self.tree, to, self.io.is_some()).is_some() {
                return Err(CONFLICT);
            }
            let parent = split(to).0;
            if !parent.is_empty() && self.child(parent).is_none() {
                return Err(MISSING);
            }
        }
        // Keep all validation that can fail without poisoning the draft before staging.
        let mut rest = self.tree;
        while let Some(entry) = record(&mut rest, self.io.is_some()) {
            if let Some(tail) = suffix(entry.path, path) {
                if action == REMOVE && !tail.is_empty() {
                    return Err(CONFLICT);
                }
                if destination.is_some_and(|to| to.len() + tail.len() > 255) {
                    return Err(FULL);
                }
            }
        }
        rest = self.tree;
        while let Some(entry) = record(&mut rest, self.io.is_some()) {
            if suffix(entry.path, path).is_none() {
                draft.append(entry.header);
                draft.append(entry.data);
            }
        }
        // Append after the destination parent, retaining each file's block list.
        if let Some(to) = destination {
            rest = self.tree;
            while let Some(entry) = record(&mut rest, self.io.is_some()) {
                if let Some(tail) = suffix(entry.path, path) {
                    draft.append(&[entry.header[0], (to.len() + tail.len()) as u8]);
                    draft.append(&entry.header[2..entry.header.len() - entry.path.len()]);
                    draft.append(to.as_bytes());
                    draft.append(tail.as_bytes());
                    draft.append(entry.data);
                }
            }
        }
        if matches!(action, CREATE | MKDIR) {
            if action == MKDIR {
                draft.append(&[1, path.len() as u8, 0, 0]);
            } else {
                draft.append(&[2, path.len() as u8, 0, 0, 0, 0]);
            }
            draft.append(path.as_bytes());
            if draft.overflowed() {
                return Err(FULL);
            }
        }
        if action == CREATE {
            draft.begin_file(
                path.len(),
                self.io.map(|io| Writer::new(io, self.tree, path)),
            );
        } else if draft.seal() != 0 {
            return Err(FULL);
        }
        Ok(())
    }
}
