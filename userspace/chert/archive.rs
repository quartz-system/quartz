//! One uncompressed chert snapshot with an explicit version and length.
use super::layout;

pub const MAGIC: &[u8; 8] = b"QCHERT\x01\0";

pub fn open(bytes: &[u8]) -> Option<&[u8]> {
    let (size, tree) = bytes.strip_prefix(MAGIC)?.split_at_checked(8)?;
    let len = u64::from_le_bytes(size.try_into().ok()?);
    (len == tree.len() as u64 && layout::archive(tree)).then_some(tree)
}

pub fn file<'a>(tree: &'a [u8], path: &str) -> Option<&'a [u8]> {
    let e = layout::find(tree, path, false)?;
    (!e.folder).then_some(e.data)
}

pub fn asset<'a>(tree: &'a [u8], key: &str) -> Option<&'a [u8]> {
    let mut rest = tree;
    while let Some(e) = layout::take(&mut rest) {
        if !e.folder && e.path.strip_prefix("assets/") == Some(key) {
            return Some(e.data);
        }
    }
    None
}
