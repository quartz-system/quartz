//! Same decisions for memory-backed and streaming inventories. None means absent.
use std::{collections::BTreeMap, io};
#[derive(Default)]
pub struct Resolution<'a> {
    choices: BTreeMap<&'a str, &'a str>,
    conflicts: Vec<String>,
}
impl<'a> Resolution<'a> {
    pub fn new(flags: &'a [String]) -> io::Result<Self> {
        let mut result = Self::default();
        for pair in flags.chunks(2) {
            if let [action, path] = pair
                && matches!(action.as_str(), "--keep" | "--take" | "--save")
                && result.choices.insert(path, action).is_none()
            {
                continue;
            }
            return Err(io::Error::other("invalid or duplicate conflict choice"));
        }
        Ok(result)
    }
    pub fn decide(
        &mut self,
        path: &str,
        before: Option<&str>,
        local: Option<&str>,
        incoming: Option<&str>,
        mods: bool,
    ) -> &'static str {
        if local == incoming || local == before {
            return "take";
        }
        if incoming == before
            && path != "main"
            && !path.starts_with("assets/lib/")
            && (before.is_some() || (mods && path.starts_with("mods/")))
        {
            return "keep";
        }
        match self.choices.remove(path) {
            Some("--keep") => "keep",
            Some("--take") => "take",
            Some("--save") if local.is_some() => "save",
            _ => {
                self.conflicts.push(path.into());
                "take"
            }
        }
    }
    pub fn finish(self) -> io::Result<()> {
        if !self.choices.is_empty() {
            return Err(io::Error::other("choice does not match a conflict"));
        }
        if !self.conflicts.is_empty() {
            return Err(io::Error::other(format!(
                "resolve each with --keep PATH, --take PATH or --save PATH: {:?}",
                self.conflicts
            )));
        }
        Ok(())
    }
}
