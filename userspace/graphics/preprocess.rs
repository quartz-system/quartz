// Resolve the active GLSL source before parsing declarations. All references
// borrow the original shader. Limit both expansion work and output size.
use super::{Stage, Tokens, calloc, free};

type Bytes<'a> = &'a [u8];
struct Defines<'a> {
    items: [(Bytes<'a>, Bytes<'a>); 96],
    work: usize,
}
impl<'a> Defines<'a> {
    fn find(&self, key: &[u8]) -> Option<Bytes<'a>> {
        self.items.iter().find(|x| x.0 == key).map(|x| x.1)
    }

    fn condition(&self, t: &mut Tokens, min: u8, depth: u8) -> Option<bool> {
        if depth >= 16 {
            return None;
        }
        let mut value = match t.next()? {
            b"defined" => {
                let paren = Tokens(t.0).next() == Some(b"(");
                if paren {
                    t.next()?;
                }
                let found = self.find(t.next()?).is_some();
                if paren {
                    t.expect(b")")?;
                }
                found
            }
            b"(" => {
                let v = self.condition(t, 0, depth + 1)?;
                t.expect(b")")?;
                v
            }
            b"!" => !self.condition(t, 3, depth + 1)?,
            b"0" => false,
            b"1" => true,
            _ => return None,
        };
        loop {
            let mut peek = Tokens(t.0);
            let (op, prec) = match peek.next() {
                Some(b"&") => (b"&", 2),
                Some(b"|") => (b"|", 1),
                _ => break,
            };
            if prec < min {
                break;
            }
            peek.expect(op)?;
            *t = peek;
            let rhs = self.condition(t, prec + 1, depth + 1)?;
            value = if prec == 2 {
                value && rhs
            } else {
                value || rhs
            };
        }
        Some(value)
    }

    fn expand(
        &mut self,
        src: &[u8],
        arg: Option<(&[u8], &[u8])>,
        out: &mut [u8],
        depth: u8,
    ) -> Option<usize> {
        if depth >= 12 {
            return None;
        }
        let mut n = 0;
        let mut t = Tokens(src);
        while let Some(word) = t.next() {
            self.work = self.work.checked_sub(1)?;
            if let Some((param, actual)) = arg
                && param == word
            {
                n += self.expand(actual, None, &mut out[n..], depth + 1)?;
            } else if let Some(body) = self.find(word) {
                let mut body = Tokens(body);
                let mut binding = None;
                if body.0.starts_with(b"(") {
                    body.expect(b"(")?;
                    let param = body.next()?;
                    body.expect(b")")?;
                    t.expect(b"(")?;
                    let rest = t.0;
                    let mut level = 0;
                    let actual = loop {
                        let before = t.0.len();
                        match t.next()? {
                            b"(" => level += 1,
                            b")" if level == 0 => break rest[..rest.len() - before].trim_ascii(),
                            b")" => level -= 1,
                            b"," if level == 0 => return None,
                            _ => (),
                        }
                    };
                    let actual = match arg {
                        Some((p, v)) if actual == p => v,
                        _ => actual,
                    };
                    binding = Some((param, actual));
                }
                n += self.expand(body.0, binding, &mut out[n..], depth + 1)?;
            } else {
                out.get_mut(n..n + word.len())?.copy_from_slice(word);
                n += word.len();
                *out.get_mut(n)? = b' ';
                n += 1;
            }
        }
        Some(n)
    }

    fn run(&mut self, src: Bytes<'a>, out: &mut [u8]) -> Option<usize> {
        let mut stack = [(false, false); 32];
        let (mut depth, mut active, mut n) = (0, true, 0);
        for line in src.split(|b| *b == b'\n') {
            let mut t = Tokens(line);
            if t.next() != Some(b"#") {
                if active {
                    n += self.expand(line, None, &mut out[n..], 0)?;
                }
                continue;
            }
            let directive = t.next()?;
            match directive {
                b"if" | b"ifdef" | b"ifndef" => {
                    *stack.get_mut(depth)? = (active, false);
                    depth += 1;
                    if active {
                        active = if directive == b"if" {
                            self.condition(&mut t, 0, 0)?
                        } else {
                            self.find(t.next()?).is_some() == (directive == b"ifdef")
                        };
                        if t.next().is_some() {
                            return None;
                        }
                    }
                }
                b"else" if depth > 0 => {
                    let (parent, seen) = &mut stack[depth - 1];
                    if *seen {
                        return None;
                    }
                    *seen = true;
                    active = *parent && !active;
                }
                b"endif" if depth > 0 => {
                    depth -= 1;
                    active = stack[depth].0;
                }
                b"else" | b"endif" | b"elif" => return None,
                _ if !active => (),
                b"define" => {
                    let key = t.next()?;
                    if self.find(key).is_some() {
                        return None;
                    }
                    *self.items.iter_mut().find(|x| x.0.is_empty())? = (key, t.0);
                }
                b"undef" => {
                    let key = t.next()?;
                    if let Some(x) = self.items.iter_mut().find(|x| x.0 == key) {
                        *x = (b"", b"");
                    }
                }
                b"version" => n += self.expand(line, None, &mut out[n..], 0)?,
                _ => return None,
            }
        }
        (depth == 0).then_some(n)
    }
}

pub(super) fn compile(src: &[u8], vertex: bool) -> Option<Stage> {
    if !src.contains(&b'#') {
        return super::compile(src, vertex);
    }
    let mut defs = Defines {
        items: [(b"", b""); 96],
        work: 65536,
    };
    unsafe {
        let ptr = calloc(32768, 1);
        if ptr.is_null() {
            return None;
        }
        let out = core::slice::from_raw_parts_mut(ptr, 32768);
        let result = defs
            .run(src, out)
            .and_then(|n| super::compile(&out[..n], vertex));
        free(ptr);
        result
    }
}
