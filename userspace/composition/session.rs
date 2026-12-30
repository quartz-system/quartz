// A capture is a bounded transcript. Only the immediate successor may read it.
use super::{Error, Image, MAX_BINDINGS, MAX_TEXT, Scope};
use libquartz::BLOCK;

pub(super) struct Capture {
    bytes: [u8; BLOCK],
    len: usize,
    overflow: bool,
}

impl Capture {
    const EMPTY: Self = Self {
        bytes: [0; BLOCK],
        len: 0,
        overflow: false,
    };

    pub(super) fn append(&mut self, data: &[u8]) -> bool {
        if data.len() > BLOCK - self.len {
            self.overflow = true;
            return false;
        }
        self.bytes[self.len..self.len + data.len()].copy_from_slice(data);
        self.len += data.len();
        true
    }
}

fn prepare<'a>(
    gem: &'a [u8],
    plan: &[u8],
    docs: &[&'a [u8]],
) -> Result<(Image<'a>, Scope<'a>), Error> {
    if docs.len() > MAX_BINDINGS {
        return Err(Error::Plan);
    }
    let image = Image::parse(gem)?;
    let scope = Scope::bind(image.contract, plan, docs)?;
    Ok((image, scope))
}

/// A host may supply one launch directly or a sequence of independent launches.
/// Rows only select pre-supplied resources. No filenames reach a guest.
pub fn session(parts: &[&[u8]], mut run: impl FnMut(&Image, Scope) -> u8) -> u8 {
    let Some(first) = parts.first() else {
        return 20;
    };
    // The first part is host policy, never the guest image.
    let Some(rows) = first.strip_prefix(b"QSESSION 1\n") else {
        let [plan, gem, docs @ ..] = parts else {
            return 20;
        };
        return match prepare(gem, plan, docs) {
            Ok((image, scope)) => run(&image, scope),
            Err(_) => 20,
        };
    };
    let Ok(text) = core::str::from_utf8(rows) else {
        return 20;
    };
    if text.is_empty() || rows.len() > MAX_TEXT || parts.len() > 32 {
        return 20;
    }
    let mut status = 0;
    // Validate the complete sequence before giving any guest control.
    for execute in [false, true] {
        let mut prior = Capture::EMPTY;
        let mut next = Capture::EMPTY;
        let mut available = false;
        let mut failed = false;
        for row in text.lines() {
            let capture = row.ends_with(" |");
            let row = row.strip_suffix(" |").unwrap_or(row);
            let mut depends = false;
            let mut selected: [&[u8]; 2 + MAX_BINDINGS] = [&[]; 2 + MAX_BINDINGS];
            let mut count = 0;
            for field in row.split_ascii_whitespace() {
                if count == selected.len() {
                    return 20;
                }
                selected[count] = if field == "previous" {
                    if !available || count < 2 {
                        return 20;
                    }
                    depends = true;
                    &prior.bytes[..prior.len]
                } else {
                    let Ok(slot) = field.parse::<usize>() else {
                        return 20;
                    };
                    if slot == 0 || slot >= parts.len() {
                        return 20;
                    }
                    parts[slot]
                };
                count += 1;
            }
            let [gem, plan, docs @ ..] = &selected[..count] else {
                return 20;
            };
            let Ok((image, mut scope)) = prepare(gem, plan, docs) else {
                return 20;
            };
            if available != depends {
                return 20;
            }
            available = capture;
            if !execute {
                continue;
            }
            if failed && depends {
                failed = capture;
                continue;
            }
            next.len = 0;
            next.overflow = false;
            if capture {
                scope.capture = Some(&mut next);
            }
            let mut result = run(&image, scope);
            if next.overflow {
                result = 23;
            }
            if status == 0 {
                status = result;
            }
            failed = result != 0;
            if capture {
                core::mem::swap(&mut prior, &mut next);
            }
        }
        if available {
            return 20;
        }
    }
    status
}
