//! A directory name identifies a candidate, never a publisher or a grant.
pub fn candidate(name: &str) -> bool {
    name.strip_suffix(".gem").is_some_and(|stem| {
        !stem.is_empty()
            && !stem.starts_with('.')
            && name.len() <= 255
            && !name.contains(['/', '\\'])
            && !name.chars().any(char::is_control)
    })
}

// The selector is ordinary text. Never interpret a release id as a path.
pub const STATE_LIMIT: usize = 320;

pub fn release(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        && !matches!(id, "current" | "main")
}

#[derive(Default, Clone, Copy)]
pub struct Selection<'a> {
    pub active: &'a str,
    pub previous: Option<&'a str>,
    pub bundle: bool,
    pub repository: Option<(&'a str, &'a str, bool)>,
    pub pinned: bool,
}

pub fn selection(data: &[u8]) -> Option<Selection<'_>> {
    if data.len() > STATE_LIMIT {
        return None;
    }
    let text = core::str::from_utf8(data).ok()?.strip_suffix('\n')?;
    let mut lines = text.split('\n').peekable();
    let active = lines.next().filter(|v| release(v))?;
    let previous = lines.next_if(|v| release(v));
    if previous == Some(active) {
        return None;
    }
    let bundle = lines.next_if_eq(&"@bundle").is_some();
    let source = lines
        .peek()
        .is_some_and(|line| line.starts_with("@source "));
    let prefix = if source { "@source " } else { "@repo " };
    let repository = if let Some(line) = lines.next_if(|line| line.starts_with(prefix)) {
        let (repo, channel) = line[prefix.len()..].split_once(' ')?;
        if !bundle || !release(repo) || !release(channel) {
            return None;
        }
        Some((repo, channel, source))
    } else {
        None
    };
    let pinned = lines.next_if_eq(&"@pin").is_some();
    if lines.next().is_some() {
        return None;
    }
    Some(Selection {
        active,
        previous,
        bundle,
        repository,
        pinned,
    })
}

/// An asset name is relative to the selected release's assets directory.
pub fn asset(path: &str) -> bool {
    path.len() <= 153
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|p| !matches!(p, "" | "." | ".."))
}

// A directory may keep the executable and its private modules in separate assets.
pub fn modules(main: &[u8]) -> Option<core::str::Lines<'_>> {
    let list = core::str::from_utf8(main.strip_prefix(b"QLINK 1\n")?).ok()?;
    let names = list.lines();
    if !(1..=8).contains(&names.clone().count())
        || !names
            .clone()
            .all(|key| key.starts_with("lib/") && asset(key))
    {
        return None;
    }
    Some(names)
}
