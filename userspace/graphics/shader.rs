// Integer uniforms share the vector slots, preserving their bits until a GLSL cast.
const BOOL: u8 = 17;
const DEPTH_SAMPLER: u8 = 18;
const INT: u8 = 0x80;
fn components(w: u8) -> usize {
    if matches!(w, BOOL | DEPTH_SAMPLER) {
        1
    } else {
        (w & !INT).max(1) as usize
    }
}
fn as_float(v: V) -> V {
    v.map(|x| x.to_bits() as i32 as f32)
}
// A small, closed GLSL subset. Source never leaves the application.
use super::*;
use core::ffi::CStr;
#[path = "preprocess.rs"]
mod preprocess;

pub(super) const PAIR: u32 = 255;
pub(super) const SAMPLE: u32 = 5;
pub(super) const SAMPLE_RGB: u32 = 8;
pub(super) const MODULATE: u32 = 9;
pub(super) const GLOW: u32 = 10;
pub(super) const MIX: u32 = 11;
pub(super) const TINT: u32 = 16;
pub(super) const ADD_SAT: u32 = 17;
const PACK: u32 = 18;
pub(super) const SHADOW: u32 = 19;
const NORMAL: u32 = 20;
const SAT: u32 = 21;
const POWER: u32 = 22;
pub(super) const PCF: u32 = 23;
const SELECT: u32 = 24;
pub(super) const LIGHTMAP: u32 = 25;
pub(super) fn textured(op: u32) -> bool {
    matches!(
        op,
        SAMPLE | SAMPLE_RGB | MODULATE | GLOW | MIX | TINT | ADD_SAT | SHADOW | PCF | LIGHTMAP
    )
}
const VERTEX: u32 = 0x8b31;
const FRAGMENT: u32 = 0x8b30;
const ATTRIBUTES: usize = 16;
type Name = [u8; 32];
const EMPTY: Name = [0; 32];

fn name(s: &[u8]) -> Option<Name> {
    if s.is_empty()
        || s.len() >= 32
        || s[0].is_ascii_digit()
        || !s.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return None;
    }
    let mut n = EMPTY;
    n[..s.len()].copy_from_slice(s);
    Some(n)
}

struct Tokens<'a>(&'a [u8]);
impl<'a> Tokens<'a> {
    fn next(&mut self) -> Option<&'a [u8]> {
        loop {
            self.0 = self.0.trim_ascii_start();
            if self.0.starts_with(b"/*") {
                self.0 = &self.0[2..];
                let end = self.0.windows(2).position(|x| x == b"*/")?;
                self.0 = &self.0[end + 2..];
                continue;
            }
            if !self.0.starts_with(b"//") {
                break;
            }
            self.0 = &self.0[self.0.iter().position(|&x| x == 10).unwrap_or(self.0.len())..];
        }
        self.0.first()?;
        let n = self
            .0
            .iter()
            .take_while(|x| x.is_ascii_alphanumeric() || **x == b'_' || **x == b'.')
            .count()
            .max(1);
        let (token, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(token)
    }
    fn expect(&mut self, t: &[u8]) -> Option<()> {
        (self.next()? == t).then_some(())
    }
    fn mentions(&self, n: Name) -> bool {
        let mut t = Tokens(self.0);
        while let Some(word) = t.next() {
            if word.split(|c| *c == b'.').next() == Some(text(&n)) {
                return true;
            }
        }
        false
    }
    fn words(&mut self, words: &[&[u8]]) -> Option<()> {
        for w in words {
            self.expect(w)?;
        }
        Some(())
    }
    // A sample can be held in a local while its RGB and alpha factors
    // are calculated independently. Only affine factors may move to vertices.
    fn material(&mut self, stage: &mut Stage, local: Name, locals: &Locals) -> Option<Expr> {
        self.words(&[b"vec4", b"("])?;
        let (slot, uv) = self.fetch(stage)?;
        stage.sampler = Some(slot);
        self.words(&[b")", b";"])?;
        if self.next()?.strip_suffix(b".a") != Some(text(&local)) {
            return None;
        }
        self.words(&[b"*", b"="])?;
        let alpha = name(self.next()?)?;
        stage.alpha_scale = Some(stage.uniforms.iter().position(|u| *u == (alpha, 1))?);
        self.words(&[b";", b"vec3"])?;
        let mut alias = name(self.next()?)?;
        self.expect(b"=")?;
        // Elide a dead normal-map read only when no subsequent expression uses it.
        if Tokens(self.0).next() == Some(b"normalize") {
            self.words(&[b"normalize", b"(", b"vec3", b"("])?;
            self.fetch(stage)?;
            self.words(&[b")", b"-", b"vec3", b"("])?;
            for end in [b",", b",", b")"] {
                if !matches!(self.operand(stage)?, Value::Scalar(_)) {
                    return None;
                }
                self.expect(end)?;
            }
            self.words(&[b")", b";"])?;
            if self.mentions(alias) {
                return None;
            }
            self.expect(b"vec3")?;
            alias = name(self.next()?)?;
            self.expect(b"=")?;
        }
        let rgb = self.next()?;
        if rgb.strip_suffix(b".rgb") != Some(text(&local)) {
            return None;
        }
        self.words(&[b";", rgb, b"=", text(&alias), b"*"])?;
        // A second lookup can supply the diffuse light at the packed ZW coordinates.
        let mut peek = Tokens(self.0);
        let mut op = SAMPLE;
        let a = if peek.next() == Some(b"(")
            && let Some(Value::Uniform(ambient)) = peek.operand(stage)
            && peek
                .words(&[b"+", b"vec3", b"(", b"texture", b"("])
                .is_some()
        {
            *self = peek;
            let light = name(self.next()?)?;
            let id = stage.uniforms.iter().position(|u| *u == (light, 0))?;
            self.expect(b",")?;
            if stage.input_width[uv] != 4
                || self.next()?.strip_suffix(b".zw") != Some(text(&stage.inputs[uv]))
            {
                return None;
            }
            self.words(&[b")", b")", b"*"])?;
            let scale = name(self.next()?)?;
            stage.diffuse = Some(stage.uniforms.iter().position(|u| *u == (scale, 3))?);
            self.words(&[b")", b";"])?;
            stage.second = Some((id, uv));
            op = LIGHTMAP;
            Value::Uniform(ambient)
        } else {
            let factor = self.expr(stage, locals)?;
            stage.emit(factor)?
        };
        if stage.width(a) != 3 || stage.per_pixel(a) {
            return None;
        }
        self.words(&[
            text(&stage.output[0]),
            b"=",
            b"vec4",
            b"(",
            text(&local),
            b")",
            b";",
            b"}",
        ])?;
        Some(Expr {
            op,
            a,
            b: Value::Input(uv),
        })
    }
    fn operand(&mut self, stage: &Stage) -> Option<Value> {
        let token = self.next()?;
        if token.first()?.is_ascii_digit() {
            let x = core::str::from_utf8(token).ok()?.parse::<f32>().ok()?;
            return x.is_finite().then_some(Value::Scalar(x));
        }
        if matches!(token, b"float" | b"vec2" | b"vec3" | b"vec4") {
            let mut peek = Tokens(self.0);
            peek.expect(b"(")?;
            let w = if token == b"float" {
                1
            } else {
                token[3] - b'0'
            };
            if let Some(n) = name(peek.next()?)
                && let Some(i) = stage.uniforms.iter().position(|u| *u == (n, INT | w))
            {
                peek.expect(b")")?;
                *self = peek;
                return Some(Value::Converted(i));
            }
        }
        if token == b"vec3" {
            self.expect(b"(")?;
            let n = name(self.next()?.strip_suffix(b".rgb")?)?;
            let i = stage.inputs.iter().position(|x| *x == n)?;
            if stage.input_width[i] < 3 {
                return None;
            }
            self.expect(b")")?;
            return Some(Value::Xyz(i));
        }
        if token == b"vec4" {
            self.expect(b"(")?;
            let mut peek = Tokens(self.0);
            if let Some(n) = name(peek.next()?)
                && let Some(rgb) = stage
                    .uniforms
                    .iter()
                    .position(|u| *u == (n, 3))
                    .map(Value::Rgb)
                    .or_else(|| {
                        stage
                            .inputs
                            .iter()
                            .position(|x| *x == n)
                            .filter(|&i| stage.input_width[i] == 3)
                            .map(Value::RgbInput)
                    })
            {
                self.0 = peek.0;
                self.expect(b",")?;
                if !matches!(self.next()?, b"1" | b"1.0") {
                    return None;
                }
                self.expect(b")")?;
                return Some(rgb);
            }
            let mut v = [0.; 4];
            for i in 0..4 {
                let mut tok = self.next()?;
                let neg = tok == b"-";
                if neg {
                    tok = self.next()?;
                }
                let x = core::str::from_utf8(tok).ok()?.parse::<f32>().ok()?;
                if !x.is_finite() {
                    return None;
                }
                v[i] = if neg { -x } else { x };
                match self.next()? {
                    b")" if i == 0 => return Some(Value::Constant([v[0]; 4])),
                    b")" if i == 3 => return Some(Value::Constant(v)),
                    b"," => (),
                    _ => return None,
                }
            }
            return None;
        }
        if let Some(base) = token.strip_suffix(b".xy") {
            let n = name(base)?;
            return Some(Value::Xy(stage.inputs.iter().position(|x| *x == n)?));
        }
        let n = name(token)?;
        if let Some(i) = stage.inputs.iter().position(|&x| x == n) {
            return Some(Value::Input(i));
        }
        let i = stage.uniforms.iter().position(|x| x.0 == n)?;
        if matches!(stage.uniforms[i].1, 0 | BOOL | DEPTH_SAMPLER) || stage.uniforms[i].1 & INT != 0
        {
            return None;
        }
        Some(if dimension(stage.uniforms[i].1) != 0 {
            Value::Matrix(i)
        } else {
            Value::Uniform(i)
        })
    }
    // Pack two vec2 coordinates into the existing second interpolator.
    fn is_sample(&self) -> bool {
        let mut look = Tokens(self.0);
        if Tokens(look.0).next() == Some(b"float") {
            look.next();
            if look.next() != Some(b"(") {
                return false;
            }
        }
        look.next() == Some(b"texture") && look.next() == Some(b"(")
    }
    fn fetch(&mut self, stage: &Stage) -> Option<(usize, usize)> {
        self.expect(b"texture")?;
        self.expect(b"(")?;
        let sampler = name(self.next()?)?;
        let slot = stage.uniforms.iter().position(|u| *u == (sampler, 0))?;
        self.expect(b",")?;
        let coord = self.next()?;
        let xy = coord.strip_suffix(b".xy");
        let n = name(xy.unwrap_or(coord))?;
        let i = stage.inputs.iter().position(|x| *x == n)?;
        if stage.input_width[i] != 2 && xy.is_none() {
            return None;
        }
        self.expect(b")")?;
        Some((slot, i))
    }
    fn sample(&mut self, stage: &mut Stage, left: Option<Value>, rgb: bool) -> Option<Expr> {
        let mut peek = Tokens(self.0);
        let cast = Tokens(self.0).next() == Some(b"float");
        if cast {
            peek.expect(b"float")?;
            peek.expect(b"(")?;
        }
        peek.expect(b"texture")?;
        peek.expect(b"(")?;
        let n = name(peek.next()?)?;
        if let Some(slot) = stage.uniforms.iter().position(|u| *u == (n, DEPTH_SAMPLER)) {
            if rgb || stage.sampler.replace(slot).is_some() {
                return None;
            }
            peek.expect(b",")?;
            let b = peek.operand(stage)?;
            let a = left?;
            if stage.width(b) != 3 || stage.width(a) != 4 || matches!(a, Value::Matrix(_)) {
                return None;
            }
            peek.expect(b")")?;
            if cast {
                peek.expect(b")")?;
            }
            peek.expect(b";")?;
            *self = peek;
            return Some(Expr { op: SHADOW, a, b });
        }
        let (slot, i) = self.fetch(stage)?;
        if stage.sampler.replace(slot).is_some() {
            return None;
        }
        if rgb {
            self.expect(b".rgb")?;
        }
        let mut op = if rgb { SAMPLE_RGB } else { SAMPLE };
        let a = match self.next()? {
            token @ (b"*" | b"+") if !rgb && self.is_sample() => {
                stage.second = Some(self.fetch(stage)?);
                self.expect(b";")?;
                op = if token == b"*" { MODULATE } else { GLOW };
                left.unwrap_or(Value::Constant([1.; 4]))
            }
            b";" => left.unwrap_or(Value::Constant([1.; 4])),
            b"*" if left.is_none() => {
                let v = self.operand(stage)?;
                self.expect(b";")?;
                v
            }
            _ => return None,
        };
        Some(Expr {
            a,
            b: Value::Input(i),
            op,
        })
    }
    fn expr(&mut self, stage: &mut Stage, locals: &Locals) -> Option<Expr> {
        let e = self.math(stage, locals, 0, 0)?;
        self.expect(b";")?;
        Some(e)
    }
    // Precedence climbing. Only nested expressions need temporary registers.
    fn math(&mut self, stage: &mut Stage, locals: &Locals, min: u8, depth: u8) -> Option<Expr> {
        if depth >= 12 {
            return None;
        }
        let mut peek = Tokens(self.0);
        let token = peek.next()?;
        let mut left = match token {
            b"float" if peek.next() == Some(b"(") => {
                let mut integer = Tokens(self.0);
                if let Some(a @ Value::Converted(_)) = integer.operand(stage) {
                    *self = integer;
                    Expr { a, b: a, op: 1 }
                } else {
                    *self = peek;
                    let e = self.math(stage, locals, 0, depth + 1)?;
                    self.expect(b")")?;
                    if stage.result_width(e) != Some(1) {
                        return None;
                    }
                    e
                }
            }
            b"(" => {
                *self = peek;
                let e = self.math(stage, locals, 0, depth + 1)?;
                self.expect(b")")?;
                e
            }
            b"-" => {
                *self = peek;
                let rhs = self.math(stage, locals, 3, depth + 1)?;
                Expr {
                    a: Value::Scalar(0.),
                    b: stage.emit(rhs)?,
                    op: 4,
                }
            }
            b"pow" | b"normalize" | b"dot" | b"min" | b"max" | b"abs" | b"clamp" | b"mix"
                if peek.next() == Some(b"(") =>
            {
                *self = peek;
                let arg = |t: &mut Tokens, stage: &mut Stage| {
                    let e = t.math(stage, locals, 0, depth + 1)?;
                    stage.emit(e)
                };
                let a = arg(self, stage)?;
                let e = if token == b"normalize" {
                    if stage.width(a) != 3 {
                        return None;
                    }
                    Expr {
                        a,
                        b: a,
                        op: NORMAL,
                    }
                } else if token == b"abs" {
                    Expr { a, b: a, op: 13 }
                } else {
                    self.expect(b",")?;
                    let b = arg(self, stage)?;
                    match token {
                        b"pow" if stage.width(a) == 1 && stage.width(b) == 1 => {
                            Expr { a, b, op: POWER }
                        }
                        b"pow" => return None,
                        b"dot" => Expr {
                            a,
                            b,
                            op: match stage.width(a) {
                                3 => 14,
                                4 => 15,
                                _ => return None,
                            },
                        },
                        b"min" | b"max" => Expr {
                            a,
                            b,
                            op: if token == b"min" { 6 } else { 7 },
                        },
                        _ => {
                            self.expect(b",")?;
                            let c = arg(self, stage)?;
                            let width = stage.width(a);
                            if stage.width(c) != 1 && stage.width(c) != width {
                                return None;
                            }
                            if token == b"clamp" {
                                if stage.width(b) != stage.width(c) {
                                    return None;
                                }
                                if b == Value::Scalar(0.) && c == Value::Scalar(1.) {
                                    Expr { a, b: a, op: SAT }
                                } else {
                                    let lo = stage.emit(Expr { a, b, op: 7 })?;
                                    Expr { a: lo, b: c, op: 6 }
                                }
                            } else {
                                if stage.width(b) != width {
                                    return None;
                                }
                                let delta = stage.emit(Expr { a: b, b: a, op: 4 })?;
                                let scaled = stage.emit(Expr {
                                    a: delta,
                                    b: c,
                                    op: 2,
                                })?;
                                Expr {
                                    a,
                                    b: scaled,
                                    op: 3,
                                }
                            }
                        }
                    }
                };
                self.expect(b")")?;
                e
            }
            _ => {
                let a =
                    if let Some((_, v)) = locals.iter().flatten().find(|(n, _)| text(n) == token) {
                        self.next()?;
                        *v
                    } else {
                        self.operand(stage)?
                    };
                Expr {
                    a,
                    b: Value::Scalar(0.),
                    op: 1,
                }
            }
        };
        loop {
            let mut peek = Tokens(self.0);
            let (prec, op) = match peek.next()? {
                b"+" => (1, 3),
                b"-" => (1, 4),
                b"*" => (2, 2),
                b"/" => (2, 12),
                _ => break,
            };
            if prec < min {
                break;
            }
            *self = peek;
            let a = stage.emit(left)?;
            let right = self.math(stage, locals, prec + 1, depth + 1)?;
            left = Expr {
                a,
                b: stage.emit(right)?,
                op,
            };
        }
        Some(left)
    }
}
const REGISTERS: usize = 12;
type Locals = [Option<(Name, Value)>; 8];
#[derive(Clone, Copy, PartialEq)]
enum Value {
    Temp(usize),
    Input(usize),
    Xy(usize),
    Xyz(usize),
    Uniform(usize),
    Converted(usize),
    Rgb(usize),
    RgbInput(usize),
    Matrix(usize),
    Scalar(f32),
    Constant(V),
}
#[derive(Clone, Copy)]
struct Expr {
    a: Value,
    b: Value,
    op: u32,
}
#[derive(Clone, Copy, Default)]
struct Stage {
    code: [Option<Expr>; REGISTERS],
    count: usize,
    widths: [u8; REGISTERS],
    varying: [bool; REGISTERS],
    pixel: [bool; REGISTERS],
    vertex: bool,
    discard_below: Option<f32>,
    diffuse: Option<usize>,
    selector: Option<(usize, usize, f32)>,
    branch: Option<(usize, u32, f32, Expr)>,
    alpha_scale: Option<usize>,
    block: Option<(Name, usize)>,
    inputs: [Name; 8],
    input_width: [u8; 8],
    output_width: [u8; 3],
    sampler: Option<usize>,
    second: Option<(usize, usize)>,

    uniforms: [(Name, u8); 8],
    output: [Name; 3],
    position: Option<Expr>,
    result: [Option<Expr>; 3],
}
impl Stage {
    fn width(&self, v: Value) -> u8 {
        match v {
            Value::Temp(i) => self.widths[i],
            Value::Scalar(_) => 1,
            Value::Xy(_) => 2,
            Value::Xyz(_) => 3,
            Value::Input(i) => self.input_width[i],
            Value::Converted(i) => self.uniforms[i].1 & !INT,
            Value::Uniform(i) => self.uniforms[i].1,
            _ => 4,
        }
    }
    fn depends_on_input(&self, v: Value) -> bool {
        match v {
            Value::Temp(i) => self.varying[i],
            Value::Input(_) | Value::Xyz(_) | Value::Xy(_) | Value::RgbInput(_) => true,
            _ => false,
        }
    }
    fn result_width(&self, e: Expr) -> Option<u8> {
        let (a, b) = (self.width(e.a), self.width(e.b));
        if matches!(e.b, Value::Matrix(_)) {
            return None;
        }
        if let Value::Matrix(i) = e.a {
            return (e.op == 2 && dimension(self.uniforms[i].1) == b as usize).then_some(b);
        }
        match e.op {
            PACK => Some(4),
            op if textured(op) => matches!(a, 1 | 4).then_some(4),
            14 | 15 => (a == b).then_some(1),
            6 | 7 => (a == b || b == 1).then_some(a),
            1 | 13 => Some(a),
            _ => (a == b || a == 1 || b == 1).then_some(a.max(b)),
        }
    }
    fn emit(&mut self, e: Expr) -> Option<Value> {
        if e.op == 1 {
            return Some(e.a);
        }
        let width = self.result_width(e)?;
        let a = self.depends_on_input(e.a);
        let b = self.depends_on_input(e.b);
        let nonlinear = self.per_pixel(e.a)
            || self.per_pixel(e.b)
            || match e.op {
                3 | 4 => false,
                2 | 14 | 15 => a && b,
                12 => b,
                _ => a || b,
            };
        let i = self.count;
        *self.code.get_mut(i)? = Some(e);
        self.pixel[i] = !self.vertex && nonlinear;
        self.widths[i] = width;
        self.varying[i] = a || b;
        self.count += 1;
        Some(Value::Temp(i))
    }
    fn per_pixel(&self, v: Value) -> bool {
        matches!(v,Value::Temp(i) if self.pixel[i])
    }
    fn lower(&self, e: Expr) -> Option<Expr> {
        if !matches!(e.op, NORMAL | SAT | POWER) && !self.per_pixel(e.a) && !self.per_pixel(e.b) {
            return Some(e);
        }
        let mut p = PixelCode::default();
        p.emit(self, e)?;
        let a = p.inputs[0]?;
        Some(Expr {
            op: p.bits | PIXEL,
            a,
            b: p.inputs[1].unwrap_or(a),
        })
    }
    fn execute(&self, matrices: &[Mat; 16], leaf: impl Fn(Value) -> V) -> [V; REGISTERS] {
        let mut regs = [[0.; 4]; REGISTERS];
        for (i, e) in self.code[..self.count].iter().flatten().enumerate() {
            if self.pixel[i] {
                continue;
            }
            let read = |v| match v {
                Value::Temp(j) => regs[j],
                _ => leaf(v),
            };
            regs[i] = match e.a {
                Value::Matrix(j) => draw::transform(&matrices[j], read(e.b)),
                _ => combine(e.op, read(e.a), read(e.b)),
            };
        }
        regs
    }
}
// QG1 carries up to three instructions in the draw operation. Each byte
// stores opcode:4, left:2 and right:2. Sources 0/1 are interpolated values,
// 2/3 refer to earlier instructions. No application shader text crosses hosts.
const PIXEL: u32 = 1 << 24;
#[derive(Default)]
struct PixelCode {
    inputs: [Option<Value>; 2],
    slots: [Option<u32>; REGISTERS],
    count: u32,
    bits: u32,
}
impl PixelCode {
    fn source(&mut self, s: &Stage, v: Value) -> Option<u32> {
        if let Value::Temp(i) = v
            && s.pixel[i]
        {
            if let Some(j) = self.slots[i] {
                return Some(j);
            }
            let j = self.emit(s, s.code[i]?)?;
            self.slots[i] = Some(j);
            return Some(j);
        }
        let i = self
            .inputs
            .iter()
            .position(|x| x.is_none() || *x == Some(v))?;
        self.inputs[i] = Some(v);
        Some(i as u32)
    }
    fn emit(&mut self, s: &Stage, e: Expr) -> Option<u32> {
        // A scalar result already occupies all four lanes.
        if e.op == 2 {
            for (x, y) in [(e.a, e.b), (e.b, e.a)] {
                if x == Value::Constant([1.; 4]) && s.per_pixel(y) {
                    return self.source(s, y);
                }
            }
        }
        let a = self.source(s, e.a)?;
        if e.op == 1 {
            return Some(a);
        }
        let b = self.source(s, e.b)?;
        // Encoded instructions have their own four-bit opcode space.
        let op = match e.op {
            NORMAL => 5,
            SAT => 8,
            POWER => 9,
            _ => e.op,
        };
        if self.count >= 3 || !matches!(op, 2..=9 | 12..=15) {
            return None;
        }
        self.bits |= (op | (a << 4) | (b << 6)) << (8 * self.count);
        self.count += 1;
        Some(1 + self.count)
    }
}
fn compile(src: &[u8], vertex: bool) -> Option<Stage> {
    let mut t = Tokens(src);
    let mut stage = Stage {
        vertex,
        ..Stage::default()
    };
    let mut locals: Locals = [None; 8];
    let mut token = t.next()?;
    if token == b"#" {
        t.expect(b"version")?;
        if !matches!(t.next()?, b"130" | b"140" | b"150") {
            return None;
        }
        token = t.next()?;
        if token == b"core" {
            token = t.next()?
        }
    }
    while token != b"void" {
        if token == b"precision" || token == b"invariant" && vertex {
            if token == b"precision" {
                t.words(&[b"highp", b"float", b";"])?;
            } else {
                t.words(&[b"gl_Position", b";"])?;
            }
            token = t.next()?;
            continue;
        }
        // First std140 layout: a single column-major vertex transform.
        if token == b"layout" && vertex && stage.block.is_none() {
            for word in [b"(".as_slice(), b"std140", b")", b"uniform"] {
                t.expect(word)?;
            }
            let block = name(t.next()?)?;
            t.expect(b"{")?;
            t.expect(b"mat4")?;
            let member = name(t.next()?)?;
            if member.starts_with(b"gl_")
                || stage.inputs.contains(&member)
                || stage.output.contains(&member)
                || stage.uniforms.iter().any(|x| x.0 == member)
            {
                return None;
            }
            let i = stage.uniforms.iter().position(|x| x.0 == EMPTY)?;
            stage.uniforms[i] = (member, 16);
            stage.block = Some((block, i));
            for word in [b";".as_slice(), b"}", b";"] {
                t.expect(word)?;
            }
            token = t.next()?;
            continue;
        }
        let ty = t.next()?;
        let n = name(t.next()?)?;
        if n.starts_with(b"gl_")
            || stage.inputs.contains(&n)
            || stage.uniforms.iter().any(|u| u.0 == n)
            || stage.output.contains(&n)
        {
            return None;
        }
        if token == b"in" && !vertex && !t.mentions(n) {
            t.expect(b";")?;
            token = t.next()?;
            continue;
        }
        match (token, ty) {
            (b"in", b"vec4" | b"vec3" | b"vec2") => {
                if !vertex && stage.inputs[2] != EMPTY {
                    return None;
                }
                let i = stage.inputs.iter().position(|x| *x == EMPTY)?;
                stage.inputs[i] = n;
                stage.input_width[i] = ty[3] - b'0';
            }
            (b"out", b"vec4" | b"vec3" | b"vec2") if vertex || ty == b"vec4" => {
                let i = stage.output.iter().position(|x| *x == EMPTY)?;
                if !vertex && i == 2 {
                    return None;
                }
                stage.output[i] = n;
                stage.output_width[i] = ty[3] - b'0';
            }
            (b"uniform", ty) => {
                let width = match ty {
                    b"sampler2D" if !vertex => 0,
                    b"sampler2DShadow" if !vertex => DEPTH_SAMPLER,
                    b"bool" => BOOL,
                    b"int" => INT | 1,
                    b"ivec2" | b"ivec3" | b"ivec4" => INT | (ty[4] - b'0'),
                    b"float" => 1,
                    b"vec2" => 2,
                    b"vec3" => 3,
                    b"vec4" => 4,
                    b"mat2" if vertex => 6, // distinct from vec4
                    b"mat3" if vertex => 9,
                    b"mat4" if vertex => 16,
                    _ => return None,
                };
                if t.mentions(n) {
                    *stage.uniforms.iter_mut().find(|x| x.0 == EMPTY)? = (n, width);
                }
            }
            _ => return None,
        }
        t.expect(b";")?;
        token = t.next()?;
    }
    t.expect(b"main")?;
    t.expect(b"(")?;
    if t.0.trim_ascii_start().starts_with(b"void") {
        t.expect(b"void")?;
    }
    t.expect(b")")?;
    t.expect(b"{")?;
    loop {
        let dst = t.next()?;
        if dst == b"}" {
            break;
        }
        if matches!(dst, b"float" | b"vec2" | b"vec3" | b"vec4") {
            let mut peek = Tokens(t.0);
            let n = name(peek.next()?)?;
            peek.expect(b"=")?;
            if !peek.is_sample() {
                if n.starts_with(b"gl_")
                    || stage.inputs.contains(&n)
                    || stage.output.contains(&n)
                    || stage.uniforms.iter().any(|u| u.0 == n)
                    || locals.iter().flatten().any(|u| u.0 == n)
                {
                    return None;
                }
                t = peek;
                if !vertex
                    && dst == b"vec4"
                    && stage.result[0].is_none()
                    && Tokens(t.0).next() == Some(b"vec4")
                {
                    let mut start = Tokens(t.0);
                    start.words(&[b"vec4", b"("])?;
                    if start.is_sample() {
                        stage.result[0] = Some(t.material(&mut stage, n, &locals)?);
                        break;
                    }
                }
                let e = t.expr(&mut stage, &locals)?;
                let w = if dst == b"float" { 1 } else { dst[3] - b'0' };
                if stage.result_width(e) != Some(w) {
                    return None;
                }
                *locals.iter_mut().find(|x| x.is_none())? = Some((n, stage.emit(e)?));
                continue;
            }
        }
        if !vertex && dst == b"if" {
            t.expect(b"(")?;
            let invert = Tokens(t.0).next() == Some(b"!");
            if invert {
                t.next()?;
            }
            let condition = t.next()?;
            // A final alpha cutoff uses the existing pre-depth-write test.
            if let Some(base) = condition.strip_suffix(b".a")
                && name(base)? == stage.output[0]
            {
                if invert
                    || stage.result[0].is_none()
                    || name(base)? != stage.output[0]
                    || stage.output[1] != EMPTY
                {
                    return None;
                }
                t.expect(b"<")?;
                let Value::Scalar(limit) = t.operand(&stage)? else {
                    return None;
                };
                if !(0.0..=1.0).contains(&limit) {
                    return None;
                }
                t.expect(b")")?;
                let first = t.next()?;
                if first == b"{" {
                    t.expect(b"discard")?
                } else if first != b"discard" {
                    return None;
                }
                t.expect(b";")?;
                if first == b"{" {
                    t.expect(b"}")?
                }
                stage.discard_below = Some(limit);
                t.expect(b"}")?;
                break;
            }
            // A uniform predicate has the same result for every fragment.
            if stage.sampler.is_some() || stage.alpha_scale.is_some() || stage.output[1] != EMPTY {
                return None;
            }
            let mut component = None;
            let (slot, kind) = if let Some(dot) = condition.iter().position(|x| *x == b'.') {
                let key = name(&condition[..dot])?;
                let i = stage.inputs.iter().position(|x| *x == key)?;
                let field = &condition[dot + 1..];
                let lane = b"xyzwrgba".iter().position(|x| field == [*x])? % 4;
                if lane >= stage.input_width[i] as usize {
                    return None;
                }
                component = Some(lane);
                (i, 1)
            } else {
                let flag = name(condition)?;
                let i = stage.uniforms.iter().position(|u| u.0 == flag)?;
                (i, stage.uniforms[i].1)
            };
            let (cmp, limit) = match kind {
                BOOL => (if invert { 0x202 } else { 0x205 }, 0.),
                1 if !invert => {
                    let op = t.next()?;
                    let eq = Tokens(t.0).next() == Some(b"=");
                    if eq {
                        t.next()?;
                    }
                    let cmp = match (op, eq) {
                        (b"<", false) => 0x201,
                        (b"<", true) => 0x203,
                        (b">", false) => 0x204,
                        (b">", true) => 0x206,
                        (b"=", true) => 0x202,
                        (b"!", true) => 0x205,
                        _ => return None,
                    };
                    let Value::Scalar(limit) = t.operand(&stage)? else {
                        return None;
                    };
                    (cmp, limit)
                }
                _ => return None,
            };
            t.expect(b")")?;
            let fallback = stage.result[0];
            let mut arm = |t: &mut Tokens| -> Option<Expr> {
                let first = t.next()?;
                let brace = first == b"{";
                if name(if brace { t.next()? } else { first })? != stage.output[0] {
                    return None;
                }
                t.expect(b"=")?;
                let e = t.expr(&mut stage, &locals)?;
                if brace {
                    t.expect(b"}")?;
                }
                (stage.result_width(e) == Some(4)).then_some(e)
            };
            let yes = arm(&mut t)?;
            let no = if let Some(prev) = fallback {
                prev
            } else {
                t.expect(b"else")?;
                arm(&mut t)?
            };
            if let Some(lane) = component {
                // Two opaque colors leave alpha free for a signed distance.
                let opaque = |e: Expr| e.op == 1 && matches!(e.a,Value::Constant(c) if c[3]==1.);
                if !opaque(yes) || !opaque(no) || !matches!(cmp, 0x201 | 0x206) {
                    return None;
                }
                let (a, b) = if cmp == 0x201 {
                    (yes.a, no.a)
                } else {
                    (no.a, yes.a)
                };
                stage.selector = Some((slot, lane, limit));
                stage.result[0] = Some(Expr { a, b, op: SELECT });
            } else {
                stage.result[0] = Some(yes);
                stage.branch = Some((slot, cmp, limit, no));
            }
            t.expect(b"}")?;
            break;
        }
        if !vertex && dst == b"vec4" {
            // A local texture result can feed a multiply, addition or alpha mix.
            let local = name(t.next()?)?;
            if stage.inputs.contains(&local)
                || stage.output.contains(&local)
                || stage.uniforms.iter().any(|u| u.0 == local)
            {
                return None;
            }
            t.expect(b"=")?;
            let second = t.fetch(&stage)?;
            t.expect(b";")?;
            let output = stage.output[0];
            if name(t.next()?)? != output {
                return None;
            }
            let op = match t.next()? {
                b"*" => MODULATE,
                b"+" => GLOW,
                b"=" => {
                    t.expect(b"mix")?;
                    t.expect(b"(")?;
                    if name(t.next()?)? != output {
                        return None;
                    }
                    t.expect(b",")?;
                    if name(t.next()?)? != local {
                        return None;
                    }
                    t.expect(b",")?;
                    if name(t.next()?.strip_suffix(b".a")?)? != local {
                        return None;
                    }
                    t.expect(b")")?;
                    MIX
                }
                _ => return None,
            };
            if op != MIX {
                t.expect(b"=")?;
                if name(t.next()?)? != local {
                    return None;
                }
            }
            t.expect(b";")?;
            let first = stage.result[0].as_mut()?;
            if first.op != SAMPLE || stage.alpha_scale.is_some() {
                return None;
            }
            first.op = op;
            stage.second = Some(second);
            continue;
        }
        // Uniform alpha scaling commutes with interpolation and modulation.
        if !vertex && let Some(base) = dst.strip_suffix(b".a") {
            if name(base)? != stage.output[0]
                || stage.alpha_scale.is_some()
                || !matches!(stage.result[0]?.op, 1 | SAMPLE | SAMPLE_RGB)
            {
                return None;
            }
            t.expect(b"*")?;
            t.expect(b"=")?;
            let n = name(t.next()?)?;
            stage.alpha_scale = Some(stage.uniforms.iter().position(|u| *u == (n, 1))?);
            t.expect(b";")?;
            continue;
        }
        // Pack two adjacent vec2 writes into a single vec4 varying.
        if vertex
            && let Some(base) = dst.strip_suffix(b".xy")
            && let Some(i) = stage.output.iter().position(|n| text(n) == base)
            && stage.output_width[i] == 4
        {
            t.expect(b"=")?;
            let first = t.expr(&mut stage, &locals)?;
            if t.next()?.strip_suffix(b".zw") != Some(base) {
                return None;
            }
            t.expect(b"=")?;
            let second = t.expr(&mut stage, &locals)?;
            let a = stage.emit(first)?;
            let b = stage.emit(second)?;
            if stage.width(a) != 2 || stage.width(b) != 2 || stage.result[i].is_some() {
                return None;
            }
            stage.result[i] = Some(Expr { a, b, op: PACK });
            continue;
        }
        let add = !vertex && Tokens(t.0).next() == Some(b"+");
        if add {
            t.expect(b"+")?;
        }
        let multiply = match t.next()? {
            b"=" => false,
            b"*" if !vertex => {
                t.expect(b"=")?;
                true
            }
            _ => return None,
        };
        let rgb = dst.strip_suffix(b".rgb");
        if rgb.is_some() && !multiply {
            return None;
        }
        let dst = rgb.unwrap_or(dst);
        let position = vertex && dst == b"gl_Position";
        let out = if position {
            0
        } else {
            let xy = dst.strip_suffix(b".xy");
            let n = name(xy.unwrap_or(dst))?;
            let i = stage.output.iter().position(|x| *x == n)?;
            if xy.is_some() && stage.output_width[i] != 2 {
                return None;
            }
            i
        };
        // Reuse the color interpolator for the bias or tint of a raw sample.
        if !vertex
            && !multiply
            && out == 0
            && let Some(first) = stage.result[0]
        {
            if first.op != SAMPLE
                || first.a != Value::Constant([1.; 4])
                || stage.alpha_scale.is_some()
            {
                return None;
            }
            if add {
                // sample(xy) + clamp(sample(zw) - bias, 0, 1)
                let Value::Input(i) = first.b else {
                    return None;
                };
                if stage.input_width[i] != 4 {
                    return None;
                }
                for word in [b"clamp".as_slice(), b"(", b"texture", b"("] {
                    t.expect(word)?;
                }
                let sampler = name(t.next()?)?;
                let slot = stage.uniforms.iter().position(|u| *u == (sampler, 0))?;
                t.expect(b",")?;
                if t.next()?.strip_suffix(b".zw") != Some(text(&stage.inputs[i])) {
                    return None;
                }
                t.expect(b")")?;
                t.expect(b"-")?;
                let a = t.operand(&stage)?;
                if matches!(a, Value::Matrix(_)) || stage.width(a) != 4 {
                    return None;
                }
                for word in [b",".as_slice(), b"0", b",", b"1", b")", b";"] {
                    t.expect(word)?;
                }
                stage.second = Some((slot, i));
                stage.result[0] = Some(Expr {
                    op: ADD_SAT,
                    a,
                    b: first.b,
                });
                continue;
            }
            t.expect(b"mix")?;
            t.expect(b"(")?;
            t.expect(dst)?;
            t.expect(b",")?;
            let color = t.next()?;
            let slot = stage
                .uniforms
                .iter()
                .position(|u| text(&u.0) == color && u.1 == 4)?;
            t.expect(b",")?;
            if t.next()?.strip_suffix(b".a") != Some(color) {
                return None;
            }
            t.expect(b")")?;
            t.expect(b";")?;
            stage.result[0] = Some(Expr {
                op: TINT,
                a: Value::Uniform(slot),
                b: first.b,
            });
            continue;
        }
        if add {
            return None;
        }
        let mut ctor = Tokens(t.0);
        let expr = if vertex && ctor.words(&[b"vec4", b"(", b"("]).is_some() {
            t = ctor;
            let xy = t.math(&mut stage, &locals, 0, 0)?;
            let a = stage.emit(xy)?;
            if stage.width(a) < 2 {
                return None;
            }
            t.words(&[b")", b".xy", b","])?;
            let b = if Tokens(t.0).next() == Some(b"0.0") {
                t.words(&[b"0.0", b",", b"0.0"])?;
                Value::Constant([0.; 4])
            } else {
                let v = t.operand(&stage)?;
                if stage.width(v) != 2 {
                    return None;
                }
                v
            };
            t.words(&[b")", b";"])?;
            Expr { op: PACK, a, b }
        } else if multiply {
            let prev = stage.result[out].take()?;
            if prev.op != 1 {
                return None;
            }
            t.sample(&mut stage, Some(prev.a), rgb.is_some())?
        } else if !vertex && t.is_sample() {
            t.sample(&mut stage, None, false)?
        } else if !vertex {
            let mut peek = Tokens(t.0);
            if let Some(a) = peek.operand(&stage)
                && peek.next() == Some(b"*")
                && peek.is_sample()
            {
                t = peek;
                t.sample(&mut stage, Some(a), false)?
            } else {
                t.expr(&mut stage, &locals)?
            }
        } else {
            t.expr(&mut stage, &locals)?
        };
        if stage.result_width(expr) != Some(if position { 4 } else { stage.output_width[out] }) {
            return None;
        }
        let slot = if position {
            &mut stage.position
        } else {
            &mut stage.result[out]
        };
        if slot.replace(expr).is_some() {
            return None;
        }
    }
    if t.next().is_some()
        || vertex != stage.position.is_some()
        || !vertex && stage.result[0].is_none()
    {
        return None;
    }
    // Two direct color outputs share the existing pair of interpolators.
    if !vertex && stage.output[1] != EMPTY && (stage.result[0]?.op != 1 || stage.result[1]?.op != 1)
    {
        return None;
    }
    if !vertex {
        let e = stage.result[0]?;
        if (stage.output[1] != EMPTY || stage.alpha_scale.is_some())
            && (stage.per_pixel(e.a) || stage.per_pixel(e.b))
        {
            return None;
        }
        stage.result[0] = Some(stage.lower(e)?);
        if let Some((flag, cmp, limit, no)) = stage.branch {
            stage.branch = Some((flag, cmp, limit, stage.lower(no)?))
        }
        if let Some(e) = stage.result[1]
            && stage.per_pixel(e.a)
        {
            return None;
        }
    }
    Some(stage)
}

#[derive(Clone, Copy, Default)]
struct Shader {
    kind: u32,
    source: *mut u8,
    len: usize,
    code: Option<Stage>,
    deleted: bool,
}
#[derive(Clone, Copy, Default)]
struct Program {
    binding: usize,
    attached: [usize; 2],
    vertex: Stage,
    fragment: Stage,
    linked: bool,
    validated: bool,
    varyings: [usize; 3],
    locations: [usize; 8],
    colors: [Name; 2],
    bindings: [Name; ATTRIBUTES],
    uniforms: [Mat; 16],
    deleted: bool,
}
impl Program {
    fn link(&mut self, v: Stage, f: Stage) -> bool {
        for i in 0..3 {
            if f.inputs[i] == EMPTY {
                break;
            }
            let Some(j) = v.output.iter().position(|x| *x == f.inputs[i]) else {
                return false;
            };
            if v.output_width[j] != f.input_width[i] || v.result[j].is_none() {
                return false;
            }
            self.varyings[i] = j;
        }
        for (n, width) in f.uniforms {
            if n != EMPTY && v.uniforms.iter().any(|u| u.0 == n && u.1 != width) {
                return false;
            }
        }
        let mut used = [false; ATTRIBUTES];
        for (i, n) in v.inputs.iter().enumerate() {
            if *n == EMPTY {
                break;
            }
            let loc = self.bindings.iter().position(|x| x == n).or_else(|| {
                (0..ATTRIBUTES).find(|&j| {
                    !used[j] && (self.bindings[j] == EMPTY || !v.inputs.contains(&self.bindings[j]))
                })
            });
            let Some(loc) = loc else { return false };
            if used[loc] {
                return false;
            }
            used[loc] = true;
            self.locations[i] = loc;
        }
        if let Some((_, i)) = v.block
            && f.uniforms.iter().any(|x| x.0 == v.uniforms[i].0)
        {
            return false;
        }
        self.binding = 0;
        self.vertex = v;
        self.fragment = f;
        // A dead texture lookup must not reserve a sampler in the linked program.
        for (i, u) in self.fragment.uniforms.iter_mut().enumerate() {
            if u.1 == 0 && f.sampler != Some(i) && f.second.map(|s| s.0) != Some(i) {
                u.0 = EMPTY;
            }
        }
        // Resolve names only at link time, before draw-buffer routing.
        if self.colors[1] != EMPTY && self.colors[1] == f.output[0]
            || self.colors[0] != EMPTY && self.colors[0] == f.output[1]
        {
            if f.output[1] == EMPTY || f.alpha_scale.is_some() {
                return false;
            }
            self.fragment.output.swap(0, 1);
            self.fragment.result.swap(0, 1);
        }
        self.uniforms = [[[0.; 4]; 4]; 16];
        true
    }
    fn uniform(&self, n: Name) -> Option<usize> {
        self.vertex
            .uniforms
            .iter()
            .chain(&self.fragment.uniforms)
            .position(|x| x.0 == n)
    }
    fn run(&self, inputs: &[V; ATTRIBUTES], expr: Expr) -> (V, V, V) {
        let rgb = |mut c: V| {
            c[3] = 1.;
            c
        };
        let input = |v| match v {
            Value::Input(i) | Value::Xyz(i) | Value::Xy(i) => inputs[self.locations[i]],
            Value::Converted(i) => as_float(self.uniforms[i][0]),
            Value::Uniform(i) => self.uniforms[i][0],
            Value::RgbInput(i) => rgb(inputs[self.locations[i]]),
            Value::Rgb(i) => rgb(self.uniforms[i][0]),
            Value::Scalar(x) => [x; 4],
            Value::Constant(c) => c,
            Value::Temp(_) | Value::Matrix(_) => unreachable!(),
        };
        let vertex = self.vertex.execute(&self.uniforms, input);
        let fetch = |v| match v {
            Value::Temp(j) => vertex[j],
            _ => input(v),
        };
        let eval = |e: Expr| match e.a {
            Value::Matrix(i) => draw::transform(&self.uniforms[i], fetch(e.b)),
            _ => combine(e.op, fetch(e.a), fetch(e.b)),
        };
        let pos = eval(self.vertex.position.unwrap());

        let varying = |v| match v {
            Value::Input(i) | Value::Xyz(i) | Value::Xy(i) => {
                eval(self.vertex.result[self.varyings[i]].unwrap())
            }
            Value::RgbInput(i) => rgb(eval(self.vertex.result[self.varyings[i]].unwrap())),
            Value::Converted(i) | Value::Uniform(i) | Value::Rgb(i) => {
                let c = self.uniforms[self.uniform(self.fragment.uniforms[i].0).unwrap()][0];
                if matches!(v, Value::Converted(_)) {
                    as_float(c)
                } else if matches!(v, Value::Rgb(_)) {
                    rgb(c)
                } else {
                    c
                }
            }
            Value::Scalar(x) => [x; 4],
            Value::Constant(c) => c,
            Value::Temp(_) | Value::Matrix(_) => unreachable!(),
        };

        let fragment = self.fragment.execute(&self.uniforms, varying);
        let operand = |v| match v {
            Value::Temp(j) => fragment[j],
            _ => varying(v),
        };
        let mut color = operand(expr.a);
        if let Some((slot, lane, limit)) = self.fragment.selector {
            color[3] = operand(Value::Input(slot))[lane] - limit;
        }
        if let Some(i) = self.fragment.alpha_scale {
            let alpha = operand(Value::Uniform(i))[0];
            if self.fragment.width(expr.a) == 3 {
                color[3] = alpha;
            } else {
                color[3] *= alpha;
            }
        }
        let mut other = operand(self.fragment.result[1].map_or(expr.b, |e| e.a));
        if let Some((_, i)) = self.fragment.second
            && !matches!(expr.op, ADD_SAT | LIGHTMAP)
        {
            let uv = operand(Value::Input(i));
            other[2..].copy_from_slice(&uv[..2]);
        }
        (pos, color, other)
    }
}

pub(super) fn combine(op: u32, a: V, b: V) -> V {
    if op < PIXEL {
        return arithmetic(op, a, b);
    }
    let mut code = op ^ PIXEL;
    let mut regs = [a, b, [0.; 4], [0.; 4]];
    for i in 2..=4 {
        let v = arithmetic(
            match code & 15 {
                5 => NORMAL,
                8 => SAT,
                9 => POWER,
                n => n,
            },
            regs[((code >> 4) & 3) as usize],
            regs[((code >> 6) & 3) as usize],
        );
        code >>= 8;
        if code == 0 || i == 4 {
            return v;
        }
        regs[i] = v;
    }
    unreachable!()
}
fn arithmetic(op: u32, a: V, b: V) -> V {
    if op == POWER {
        return [libm::powf(a[0], b[0]); 4];
    }
    if op == SELECT {
        let mut color = if a[3] < 0. { a } else { b };
        color[3] = 1.;
        return color;
    }
    if op == SAT {
        return a.map(|x| x.clamp(0., 1.));
    }
    if op == NORMAL {
        let len = libm::sqrtf(a[0] * a[0] + a[1] * a[1] + a[2] * a[2]);
        return [a[0] / len, a[1] / len, a[2] / len, 0.];
    }
    if op == PACK {
        return [a[0], a[1], b[0], b[1]];
    }
    if matches!(op, 14 | 15) {
        let mut sum = 0.;
        for i in 0..(op - 11) as usize {
            sum += a[i] * b[i];
        }
        return [sum; 4];
    }
    core::array::from_fn(|i| match op {
        2 => a[i] * b[i],
        3 => a[i] + b[i],
        4 => a[i] - b[i],
        12 => a[i] / b[i],
        13 => a[i].abs(),
        6 => a[i].min(b[i]),
        7 => a[i].max(b[i]),
        _ => a[i],
    })
}

struct State {
    shaders: &'static mut [Option<Shader>],
    programs: &'static mut [Option<Program>],
    current: usize,
    ubo: usize,
    ranges: [Binding; 8],
    buffers: [Option<Buffer>; 64],
    arrays: [Option<Vao>; 16],
    constants: [V; ATTRIBUTES],
    array: usize,
    pack: usize,
    buffer: usize,
}
// Initialize at context creation so empty shader slots occupy BSS only.
// All access goes through with() while the context is live, or close().
static mut STATE: core::mem::MaybeUninit<State> = core::mem::MaybeUninit::uninit();
pub(super) fn open() {
    let mut arrays = [None; 16];
    arrays[0] = Some(Vao::default());
    unsafe {
        (&raw mut STATE).write(core::mem::MaybeUninit::new(State {
            shaders: &mut [],
            programs: &mut [],
            buffers: [None; 64],
            arrays,
            constants: [[0., 0., 0., 1.]; ATTRIBUTES],
            ranges: [Binding::EMPTY; 8],
            current: 0,
            ubo: 0,
            array: 0,
            pack: 0,
            buffer: 0,
        }));
    }
}
fn api(f: impl FnOnce(&mut State) -> Result<(), u32>) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if let Err(e) = f(unsafe { (&mut *(&raw mut STATE)).assume_init_mut() }) {
            g.fail(e)
        }
    })
}
pub(super) fn close() {
    let s = unsafe { (&mut *(&raw mut STATE)).assume_init_mut() };
    for x in s.shaders.iter_mut() {
        if let Some(sh) = x.take() {
            unsafe { free(sh.source) }
        }
    }
    release(&mut s.shaders);
    release(&mut s.programs);
    for x in &mut s.buffers {
        if let Some(b) = x.take() {
            unsafe { free(b.ptr) }
        }
    }
}
// GL names are indices. The tables own their storage until context close.
// Copying a table transfers ownership of the source pointers unchanged.
fn release<T>(slots: &mut &mut [Option<T>]) {
    let old = core::mem::take(slots);
    if !old.is_empty() {
        unsafe { free(old.as_mut_ptr().cast()) }
    }
}
fn insert<T: Copy>(slots: &mut &'static mut [Option<T>], value: T) -> Result<u32, u32> {
    if let Ok(id) = alloc(slots, value) {
        return Ok(id);
    }
    let n = slots.len().checked_mul(2).ok_or(OUT)?.max(4);
    let ptr = unsafe { calloc(n, size_of::<Option<T>>()) }.cast::<Option<T>>();
    if ptr.is_null() {
        return Err(OUT);
    }
    for i in 0..n {
        unsafe { ptr.add(i).write(slots.get(i).copied().flatten()) }
    }
    let id = slots.len().max(1);
    release(slots);
    *slots = unsafe { core::slice::from_raw_parts_mut(ptr, n) };
    slots[id] = Some(value);
    Ok(id as u32)
}
fn alloc<T>(slots: &mut [Option<T>], object: T) -> Result<u32, u32> {
    let id = (1..slots.len()).find(|&i| slots[i].is_none()).ok_or(OUT)?;
    slots[id] = Some(object);
    Ok(id as u32)
}
impl State {
    fn shader(&mut self, id: u32) -> Result<&mut Shader, u32> {
        self.shaders
            .get_mut(id as usize)
            .and_then(Option::as_mut)
            .ok_or(VALUE)
    }
    fn program(&mut self, id: u32) -> Result<&mut Program, u32> {
        self.programs
            .get_mut(id as usize)
            .and_then(Option::as_mut)
            .ok_or(VALUE)
    }
    fn collect(&mut self) {
        for (i, p) in self.programs.iter_mut().enumerate() {
            if i != self.current && p.is_some_and(|p| p.deleted) {
                *p = None;
            }
        }
        for (i, x) in self.shaders.iter_mut().enumerate() {
            if x.is_some_and(|s| s.deleted)
                && !self
                    .programs
                    .iter()
                    .flatten()
                    .any(|p| p.attached.contains(&i))
            {
                unsafe { free(x.take().unwrap().source) }
            }
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn glCreateShader(kind: u32) -> u32 {
    let mut id = 0;
    api(|s| {
        if !matches!(kind, VERTEX | FRAGMENT) {
            return Err(ENUM);
        }
        id = insert(
            &mut s.shaders,
            Shader {
                kind,
                ..Shader::default()
            },
        )?;
        Ok(())
    });
    id
}
#[unsafe(no_mangle)]
extern "C" fn glShaderSource(id: u32, count: i32, strings: *const *const i8, lengths: *const i32) {
    api(|s| unsafe {
        let sh = s.shader(id)?;
        if count < 0 || strings.is_null() {
            return Err(VALUE);
        }
        let mut len = 0usize;
        let mut buf: *mut u8 = null_mut();
        for pass in 0..2 {
            let mut offset = 0;
            for i in 0..count as usize {
                let src = *strings.add(i);
                if src.is_null() {
                    return Err(VALUE);
                }
                let n = if lengths.is_null() {
                    -1
                } else {
                    *lengths.add(i)
                };
                let size = if n < 0 {
                    CStr::from_ptr(src).to_bytes().len()
                } else {
                    n as usize
                };
                if pass == 0 {
                    len = len.checked_add(size).filter(|n| *n <= 131072).ok_or(OUT)?;
                } else {
                    core::ptr::copy_nonoverlapping(src.cast::<u8>(), buf.add(offset), size);
                    offset += size;
                }
            }
            if pass == 0 {
                buf = calloc(len + 1, 1);
                if buf.is_null() {
                    return Err(OUT);
                }
            }
        }
        free(sh.source);
        sh.source = buf;
        sh.len = len;
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glCompileShader(id: u32) {
    api(|s| {
        let sh = s.shader(id)?;
        sh.code = if sh.source.is_null() {
            None
        } else {
            preprocess::compile(
                unsafe { core::slice::from_raw_parts(sh.source, sh.len) },
                sh.kind == VERTEX,
            )
        };
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glCreateProgram() -> u32 {
    let mut id = 0;
    api(|s| {
        id = insert(&mut s.programs, Program::default())?;
        Ok(())
    });
    id
}
#[unsafe(no_mangle)]
extern "C" fn glAttachShader(id: u32, shader: u32) {
    api(|s| {
        let slot = (s.shader(shader)?.kind == FRAGMENT) as usize;
        let p = s.program(id)?;
        if p.attached[slot] != 0 {
            return Err(INVALID);
        }
        p.attached[slot] = shader as usize;
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDetachShader(id: u32, shader: u32) {
    api(|s| {
        let slot = (s.shader(shader)?.kind == FRAGMENT) as usize;
        let attached = &mut s.program(id)?.attached[slot];
        if *attached != shader as usize {
            return Err(INVALID);
        }
        *attached = 0;
        s.collect();
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glLinkProgram(id: u32) {
    api(|s| {
        let stages = s
            .program(id)?
            .attached
            .map(|i| s.shaders.get(i)?.as_ref()?.code);
        let p = s.program(id)?;
        p.validated = false;
        p.linked = match stages {
            [Some(v), Some(f)] => p.link(v, f),
            _ => false,
        };
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glUseProgram(id: u32) {
    api(|s| {
        if id != 0 && !s.program(id)?.linked {
            return Err(INVALID);
        }
        s.current = id as usize;
        s.collect();
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteShader(id: u32) {
    if id != 0 {
        api(|s| {
            s.shader(id)?.deleted = true;
            s.collect();
            Ok(())
        })
    }
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteProgram(id: u32) {
    if id != 0 {
        api(|s| {
            s.program(id)?.deleted = true;
            s.collect();
            Ok(())
        })
    }
}

const COMPILE: &[u8] = b"Unsupported GLSL or invalid syntax";
const LINK: &[u8] = b"Missing stage or incompatible shader interfaces";
#[unsafe(no_mangle)]
extern "C" fn glGetShaderiv(id: u32, key: u32, out: *mut i32) {
    api(|s| {
        let sh = s.shader(id)?;
        let ok = sh.code.is_some();
        let v = match key {
            0x8b81 => ok as i32,
            0x8b84 => {
                if ok {
                    0
                } else {
                    COMPILE.len() as i32 + 1
                }
            }
            0x8b4f => sh.kind as i32,
            0x8b88 => sh.len as i32 + 1,
            _ => return Err(ENUM),
        };
        unsafe { *out = v };
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetProgramiv(id: u32, key: u32, out: *mut i32) {
    api(|s| {
        let p = s.program(id)?;
        let v = match key {
            0x8b82 => p.linked as i32,
            0x8b83 => p.validated as i32,
            0x8a36 => p.vertex.block.is_some() as i32,
            0x8a35 => p.vertex.block.map_or(0, |(n, _)| text(&n).len() as i32 + 1),
            0x8b86 | 0x8b89 => p.variables(key == 0x8b86).count() as i32,
            0x8b87 | 0x8b8a => p
                .variables(key == 0x8b87)
                .map(|(n, _)| text(&n).len() + 1)
                .max()
                .unwrap_or(0) as i32,
            0x8b84 => {
                if p.linked {
                    0
                } else {
                    LINK.len() as i32 + 1
                }
            }
            0x8b85 => p.attached.iter().filter(|&&x| x != 0).count() as i32,
            _ => return Err(ENUM),
        };
        unsafe { *out = v };
        Ok(())
    })
}
fn log(text: &[u8], capacity: i32, len: *mut i32, out: *mut u8) -> Result<(), u32> {
    if capacity < 0 {
        return Err(VALUE);
    }
    let n = text.len().min((capacity as usize).saturating_sub(1));
    unsafe {
        if capacity > 0 {
            core::ptr::copy_nonoverlapping(text.as_ptr(), out, n);
            *out.add(n) = 0;
        }
        if !len.is_null() {
            *len = n as i32;
        }
    }
    Ok(())
}
#[unsafe(no_mangle)]
extern "C" fn glGetShaderSource(id: u32, n: i32, len: *mut i32, out: *mut u8) {
    api(|s| {
        let sh = s.shader(id)?;
        let text = if sh.len == 0 {
            &[]
        } else {
            unsafe { core::slice::from_raw_parts(sh.source, sh.len) }
        };
        log(text, n, len, out)
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetAttachedShaders(id: u32, n: i32, count: *mut i32, out: *mut u32) {
    api(|s| {
        if n < 0 {
            return Err(VALUE);
        }
        let mut written = 0;
        for shader in s.program(id)?.attached {
            if shader != 0 && written < n {
                unsafe { *out.add(written as usize) = shader as u32 };
                written += 1;
            }
        }
        if !count.is_null() {
            unsafe { *count = written };
        }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetShaderInfoLog(id: u32, n: i32, len: *mut i32, out: *mut u8) {
    api(|s| {
        log(
            if s.shader(id)?.code.is_some() {
                b""
            } else {
                COMPILE
            },
            n,
            len,
            out,
        )
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetProgramInfoLog(id: u32, n: i32, len: *mut i32, out: *mut u8) {
    api(|s| log(if s.program(id)?.linked { b"" } else { LINK }, n, len, out))
}
fn label(p: *const i8) -> Result<Name, u32> {
    if p.is_null() {
        return Err(VALUE);
    }
    name(unsafe { CStr::from_ptr(p) }.to_bytes()).ok_or(VALUE)
}
#[unsafe(no_mangle)]
extern "C" fn glBindAttribLocation(id: u32, slot: u32, key: *const i8) {
    api(|s| bind(&mut s.program(id)?.bindings, slot, key))
}
fn bind(slots: &mut [Name], slot: u32, key: *const i8) -> Result<(), u32> {
    let n = label(key)?;
    if n.starts_with(b"gl_") {
        return Err(INVALID);
    }
    if slot as usize >= slots.len() {
        return Err(VALUE);
    }
    for old in slots.iter_mut() {
        if *old == n {
            *old = EMPTY
        }
    }
    slots[slot as usize] = n;
    Ok(())
}
#[unsafe(no_mangle)]
extern "C" fn glBindFragDataLocation(id: u32, slot: u32, key: *const i8) {
    api(|s| bind(&mut s.program(id)?.colors, slot, key))
}
#[unsafe(no_mangle)]
extern "C" fn glGetFragDataLocation(id: u32, key: *const i8) -> i32 {
    let mut result = -1;
    api(|s| {
        let p = s.program(id)?;
        if !p.linked {
            return Err(INVALID);
        }
        if let Ok(n) = label(key)
            && let Some(i) = p.fragment.output.iter().position(|x| *x == n)
        {
            result = i as i32
        }
        Ok(())
    });
    result
}
fn location(id: u32, key: *const i8, uniform: bool) -> i32 {
    let mut result = -1;
    api(|s| {
        let p = s.program(id)?;
        if !p.linked {
            return Err(INVALID);
        }
        if let Ok(n) = label(key) {
            let loc = if uniform {
                p.uniform(n)
                    .filter(|i| Some(*i) != p.vertex.block.map(|b| b.1))
            } else {
                p.vertex
                    .inputs
                    .iter()
                    .position(|x| *x == n)
                    .map(|i| p.locations[i])
            };
            if let Some(i) = loc {
                result = i as i32
            }
        }
        Ok(())
    });
    result
}
#[unsafe(no_mangle)]
extern "C" fn glGetAttribLocation(id: u32, n: *const i8) -> i32 {
    location(id, n, false)
}
#[unsafe(no_mangle)]
extern "C" fn glGetUniformLocation(id: u32, n: *const i8) -> i32 {
    location(id, n, true)
}
fn uniform(loc: i32, count: i32, data: *const f32, width: u8, transpose: bool) {
    if loc == -1 {
        return;
    }
    api(|s| {
        if count < 0 {
            return Err(VALUE);
        }
        if count == 0 {
            return Ok(());
        }
        let p = s.program(s.current as u32)?;
        let i = loc as usize;
        let decl = p
            .vertex
            .uniforms
            .iter()
            .chain(&p.fragment.uniforms)
            .nth(i)
            .ok_or(INVALID)?;
        if p.vertex.block.map(|b| b.1) == Some(i) {
            return Err(INVALID);
        }
        let sampler = matches!(decl.1, 0 | DEPTH_SAMPLER) && width == INT | 1;
        let boolean = decl.1 == BOOL && (width == 1 || width == INT | 1);
        if decl.0 == EMPTY
            || (!boolean && !sampler && decl.1 != width)
            || count != 1
            || data.is_null()
        {
            return Err(INVALID);
        }
        if dimension(width) == 0 {
            let v = &mut p.uniforms[i][0];
            let n = components(width);
            if n == 1 {
                let x = unsafe { *data };
                v.fill(if boolean {
                    (if width == 1 {
                        x != 0.
                    } else {
                        x.to_bits() != 0
                    }) as u8 as f32
                } else if sampler {
                    x.to_bits() as i32 as f32
                } else {
                    x
                });
            } else {
                v[..n].copy_from_slice(unsafe { core::slice::from_raw_parts(data, n) });
            }
            return Ok(());
        }
        let side = dimension(width);
        for col in 0..side {
            for row in 0..side {
                p.uniforms[i][col][row] = unsafe {
                    *data.add(if transpose {
                        side * row + col
                    } else {
                        side * col + row
                    })
                };
            }
        }
        Ok(())
    })
}
macro_rules! uniforms {
    ($one:ident, $many:ident, $ty:ty, $width:expr, $($arg:ident),+) => {
        #[unsafe(no_mangle)]
        extern "C" fn $one(loc:i32, $($arg:$ty),+) {
            $many(loc, 1, [$($arg),+].as_ptr())
        }
        #[unsafe(no_mangle)]
        extern "C" fn $many(loc:i32, n:i32, p:*const $ty) {
            uniform(loc, n, p.cast(), $width, false)
        }
    };
}
uniforms!(glUniform1i, glUniform1iv, i32, INT | 1, x);
uniforms!(glUniform2i, glUniform2iv, i32, INT | 2, x, y);
uniforms!(glUniform3i, glUniform3iv, i32, INT | 3, x, y, z);
uniforms!(glUniform4i, glUniform4iv, i32, INT | 4, x, y, z, w);
uniforms!(glUniform1f, glUniform1fv, f32, 1, x);
uniforms!(glUniform2f, glUniform2fv, f32, 2, x, y);
uniforms!(glUniform3f, glUniform3fv, f32, 3, x, y, z);
uniforms!(glUniform4f, glUniform4fv, f32, 4, x, y, z, w);
#[unsafe(no_mangle)]
extern "C" fn glUniformMatrix4fv(i: i32, n: i32, t: u8, p: *const f32) {
    uniform(i, n, p, 16, t != 0)
}

#[derive(Clone, Copy, Default)]
struct Buffer {
    bound: bool,
    access: u32,
    usage: u32,
    mapped: bool,
    ptr: *mut u8,
    size: usize,
}
impl Buffer {
    fn range(&self, offset: usize, n: usize) -> Result<*mut u8, u32> {
        if self.mapped {
            return Err(INVALID);
        }
        if self.ptr.is_null() || offset > self.size || n > self.size - offset {
            return Err(INVALID);
        }
        Ok(unsafe { self.ptr.add(offset) })
    }
}
#[derive(Clone, Copy, Default)]
struct Attribute {
    requested_stride: i32,
    buffer: usize,
    offset: usize,
    stride: usize,
    n: usize,
    kind: u32,
    bytes: usize,
    normalized: bool,
    enabled: bool,
}
impl Attribute {
    // The draw validates all enabled attribute ranges before fetching vertices.
    unsafe fn component(self, p: *const u8) -> f32 {
        let (v, max) = unsafe {
            match self.kind {
                0x1400 => (*p as i8 as f32, i8::MAX as f32),
                0x1401 => (*p as f32, u8::MAX as f32),
                0x1402 => (p.cast::<i16>().read_unaligned() as f32, i16::MAX as f32),
                0x1403 => (p.cast::<u16>().read_unaligned() as f32, u16::MAX as f32),
                0x1404 => (p.cast::<i32>().read_unaligned() as f32, i32::MAX as f32),
                0x1405 => (p.cast::<u32>().read_unaligned() as f32, u32::MAX as f32),
                0x1406 => return p.cast::<f32>().read_unaligned(),
                0x140a => return p.cast::<f64>().read_unaligned() as f32,
                _ => unreachable!(),
            }
        };
        if self.normalized {
            (v / max).max(-1.)
        } else {
            v
        }
    }
}
#[derive(Clone, Copy, Default)]
struct Vao {
    attrs: [Attribute; ATTRIBUTES],
    index: usize,
}
impl State {
    fn vao(&mut self) -> &mut Vao {
        self.arrays[self.array].as_mut().unwrap()
    }
    fn buffer(&mut self, target: u32) -> Result<&mut Buffer, u32> {
        let id = match target {
            0x8a11 => self.ubo,
            0x88eb => self.pack,
            0x8892 => self.buffer,
            0x8893 => self.vao().index,
            _ => return Err(ENUM),
        };
        self.buffers[id].as_mut().ok_or(INVALID)
    }
}
fn objects(n: i32, ids: *mut u32, vao: bool, delete: bool) {
    api(|s| {
        if n < 0 || n > 0 && ids.is_null() {
            return Err(VALUE);
        }
        for i in 0..n as usize {
            let ptr = unsafe { ids.add(i) };
            if !delete {
                let id = if vao {
                    alloc(&mut s.arrays, Vao::default())?
                } else {
                    alloc(&mut s.buffers, Buffer::default())?
                };
                unsafe { *ptr = id };
                continue;
            }
            let id = unsafe { *ptr } as usize;
            if id == 0 {
                continue;
            }
            if vao {
                if let Some(a) = s.arrays.get_mut(id) {
                    *a = None
                }
                if s.array == id {
                    s.array = 0
                }
            } else if let Some(b) = s.buffers.get_mut(id).and_then(Option::take) {
                unsafe { free(b.ptr) }
                if s.ubo == id {
                    s.ubo = 0
                }
                for b in &mut s.ranges {
                    if b.id == id {
                        *b = Binding::EMPTY
                    }
                }
                if s.pack == id {
                    s.pack = 0
                }
                if s.buffer == id {
                    s.buffer = 0
                }
                for a in s.arrays.iter_mut().flatten() {
                    if a.index == id {
                        a.index = 0
                    }
                    for attr in &mut a.attrs {
                        if attr.buffer == id {
                            attr.buffer = 0
                        }
                    }
                }
            }
        }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGenBuffers(n: i32, p: *mut u32) {
    objects(n, p, false, false)
}
#[unsafe(no_mangle)]
extern "C" fn glGenVertexArrays(n: i32, p: *mut u32) {
    objects(n, p, true, false)
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteBuffers(n: i32, p: *mut u32) {
    objects(n, p, false, true)
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteVertexArrays(n: i32, p: *mut u32) {
    objects(n, p, true, true)
}
#[unsafe(no_mangle)]
extern "C" fn glBindVertexArray(id: u32) {
    api(|s| {
        if !s.arrays.get(id as usize).is_some_and(Option::is_some) {
            return Err(INVALID);
        }
        s.array = id as usize;
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBindBuffer(target: u32, id: u32) {
    api(|s| {
        if id != 0 && !s.buffers.get(id as usize).is_some_and(Option::is_some) {
            return Err(INVALID);
        }
        match target {
            0x8a11 => s.ubo = id as usize,
            0x88eb => s.pack = id as usize,
            0x8892 => s.buffer = id as usize,
            0x8893 => s.vao().index = id as usize,
            _ => return Err(ENUM),
        }
        if let Some(b) = s.buffers[id as usize].as_mut() {
            b.bound = true;
        }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBufferData(target: u32, n: isize, data: *const u8, usage: u32) {
    api(|s| unsafe {
        if n < 0 {
            return Err(VALUE);
        }
        if !matches!(usage,0x88e0..=0x88e2|0x88e4..=0x88e6|0x88e8..=0x88ea) {
            return Err(ENUM);
        }
        let b = s.buffer(target)?;
        let size = n as usize;
        let ptr = calloc(size.max(1), 1);
        if ptr.is_null() {
            return Err(OUT);
        }
        if !data.is_null() {
            core::ptr::copy_nonoverlapping(data, ptr, size)
        }
        free(b.ptr);
        *b = Buffer {
            bound: true,
            ptr,
            size,
            usage,
            access: 0x88ba,
            mapped: false,
        };
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glMapBuffer(target: u32, access: u32) -> *mut u8 {
    let mut ptr = null_mut();
    api(|s| {
        if !(0x88b8..=0x88ba).contains(&access) {
            return Err(ENUM);
        }
        let b = s.buffer(target)?;
        ptr = b.range(0, b.size)?;
        b.mapped = true;
        b.access = access;
        Ok(())
    });
    ptr
}
#[unsafe(no_mangle)]
extern "C" fn glUnmapBuffer(target: u32) -> u8 {
    let mut ok = 0;
    api(|s| {
        let b = s.buffer(target)?;
        if !b.mapped {
            return Err(INVALID);
        }
        b.mapped = false;
        ok = 1;
        Ok(())
    });
    ok
}
#[unsafe(no_mangle)]
extern "C" fn glGetBufferParameteriv(target: u32, key: u32, out: *mut i32) {
    api(|s| {
        let b = s.buffer(target)?;
        let value = match key {
            0x8764 => b.size.min(i32::MAX as usize) as i32,
            0x8765 => {
                if b.usage == 0 {
                    0x88e4
                } else {
                    b.usage as i32
                }
            }
            0x88bb => {
                if b.access == 0 {
                    0x88ba
                } else {
                    b.access as i32
                }
            }
            0x88bc => b.mapped as i32,
            _ => return Err(ENUM),
        };
        unsafe { *out = value }
        Ok(())
    })
}
fn transfer(target: u32, offset: isize, n: isize, p: *mut u8, read: bool) {
    api(|s| {
        let b = s.buffer(target)?;
        if b.mapped {
            return Err(INVALID);
        }
        if n < 0 || offset < 0 || (n > 0 && p.is_null()) || offset as usize > b.size {
            return Err(VALUE);
        }
        if n == 0 {
            return Ok(());
        }
        let data = b.range(offset as usize, n as usize).map_err(|_| VALUE)?;
        let (src, dst) = if read { (data, p) } else { (p, data) };
        unsafe { core::ptr::copy(src, dst, n as usize) }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBufferSubData(target: u32, offset: isize, n: isize, p: *const u8) {
    transfer(target, offset, n, p.cast_mut(), false)
}
#[unsafe(no_mangle)]
extern "C" fn glGetBufferSubData(target: u32, offset: isize, n: isize, p: *mut u8) {
    transfer(target, offset, n, p, true)
}
fn enable(i: u32, on: bool) {
    api(|s| {
        s.vao().attrs.get_mut(i as usize).ok_or(VALUE)?.enabled = on;
        Ok(())
    })
}
// Current attribute values belong to the context, independent of the bound VAO.
fn constant(i: u32, values: &[f32]) {
    api(|s| {
        let v = s.constants.get_mut(i as usize).ok_or(VALUE)?;
        *v = [0., 0., 0., 1.];
        v[..values.len()].copy_from_slice(values);
        Ok(())
    })
}

// OpenGL spells each scalar type and vector width as a separate ABI symbol.
macro_rules! attrib {
    ($scalar:ident, $vector:ident, $ty:ty, $($v:ident),+) => {
        #[unsafe(no_mangle)]
        extern "C" fn $scalar(i: u32, $($v: $ty),+) {
            constant(i, &[$($v as f32),+])
        }
        #[unsafe(no_mangle)]
        extern "C" fn $vector(i: u32, ptr: *const $ty) {
            let [$($v),+] = unsafe { ptr.cast::<[_; _]>().read_unaligned() };
            $scalar(i, $($v),+)
        }
    };
}
attrib!(glVertexAttrib1f, glVertexAttrib1fv, f32, x);
attrib!(glVertexAttrib2f, glVertexAttrib2fv, f32, x, y);
attrib!(glVertexAttrib3f, glVertexAttrib3fv, f32, x, y, z);
attrib!(glVertexAttrib4f, glVertexAttrib4fv, f32, x, y, z, w);
attrib!(glVertexAttrib1s, glVertexAttrib1sv, i16, x);
attrib!(glVertexAttrib2s, glVertexAttrib2sv, i16, x, y);
attrib!(glVertexAttrib3s, glVertexAttrib3sv, i16, x, y, z);
attrib!(glVertexAttrib4s, glVertexAttrib4sv, i16, x, y, z, w);
attrib!(glVertexAttrib1d, glVertexAttrib1dv, f64, x);
attrib!(glVertexAttrib2d, glVertexAttrib2dv, f64, x, y);
attrib!(glVertexAttrib3d, glVertexAttrib3dv, f64, x, y, z);
attrib!(glVertexAttrib4d, glVertexAttrib4dv, f64, x, y, z, w);
macro_rules! integer_color {
    ($name:ident, $ty:ty, $scale:expr) => {
        #[unsafe(no_mangle)]
        extern "C" fn $name(i: u32, ptr: *const $ty) {
            let v = unsafe { ptr.cast::<[$ty; 4]>().read_unaligned() };
            constant(
                i,
                &v.map(|x| {
                    if $scale {
                        (x as f32 / <$ty>::MAX as f32).max(-1.)
                    } else {
                        x as f32
                    }
                }),
            )
        }
    };
}
integer_color!(glVertexAttrib4bv, i8, false);
integer_color!(glVertexAttrib4iv, i32, false);
integer_color!(glVertexAttrib4ubv, u8, false);
integer_color!(glVertexAttrib4uiv, u32, false);
integer_color!(glVertexAttrib4usv, u16, false);
integer_color!(glVertexAttrib4Nbv, i8, true);
integer_color!(glVertexAttrib4Niv, i32, true);
integer_color!(glVertexAttrib4Nsv, i16, true);
integer_color!(glVertexAttrib4Nubv, u8, true);
integer_color!(glVertexAttrib4Nuiv, u32, true);
integer_color!(glVertexAttrib4Nusv, u16, true);

#[unsafe(no_mangle)]
extern "C" fn glVertexAttrib4Nub(i: u32, x: u8, y: u8, z: u8, w: u8) {
    glVertexAttrib4Nubv(i, [x, y, z, w].as_ptr())
}
#[unsafe(no_mangle)]
extern "C" fn glEnableVertexAttribArray(i: u32) {
    enable(i, true)
}
#[unsafe(no_mangle)]
extern "C" fn glDisableVertexAttribArray(i: u32) {
    enable(i, false)
}
#[unsafe(no_mangle)]
extern "C" fn glVertexAttribPointer(
    i: u32,
    n: i32,
    kind: u32,
    norm: u8,
    stride: i32,
    offset: usize,
) {
    api(|s| {
        if !(1..=4).contains(&n) || stride < 0 {
            return Err(VALUE);
        }
        let bytes = match kind {
            0x1400 | 0x1401 => 1,
            0x1402 | 0x1403 => 2,
            0x1404..=0x1406 => 4,
            0x140a => 8,
            _ => return Err(ENUM),
        };
        let buffer = s.buffer;
        if buffer == 0 {
            return Err(INVALID);
        }
        let attr = s.vao().attrs.get_mut(i as usize).ok_or(VALUE)?;
        let requested_stride = stride;
        let stride = if stride == 0 { n * bytes } else { stride };
        *attr = Attribute {
            requested_stride,
            buffer,
            offset,
            stride: stride as usize,
            n: n as usize,
            kind,
            bytes: bytes as usize,
            normalized: norm != 0,
            enabled: attr.enabled,
        };
        Ok(())
    })
}

pub(super) fn query(key: u32) -> Option<i32> {
    let s = unsafe { (&*(&raw const STATE)).assume_init_ref() };
    Some(match key {
        0x8b8d => s.current,
        0x85b5 => s.array,
        0x88ed => s.pack,
        0x8a28 => s.ubo,
        0x8a2f => s.ranges.len(),
        0x8a34 => 16,
        0x8a30 => 64,
        0x8a2b | 0x8a2e => 1,
        0x8a2d => 0,
        0x8894 => s.buffer,
        0x8895 => s.arrays[s.array]?.index,
        0x8869 => ATTRIBUTES,
        _ => return None,
    } as i32)
}

pub(super) fn draw(
    g: &mut Context,
    m: u32,
    first: i32,
    n: i32,
    indices: Option<(u32, usize)>,
) -> bool {
    let s = unsafe { (&*(&raw const STATE)).assume_init_ref() };
    if s.current == 0 {
        return false;
    }
    let vao = s.arrays[s.array].as_ref().unwrap();
    let p = s.programs[s.current].as_ref().unwrap();
    let result = (|| {
        if !p.linked || g.primitive != !0 {
            return Err(INVALID);
        }
        if first < 0 || n < 0 {
            return Err(VALUE);
        }
        if n == 0 {
            return Ok(());
        }
        let mut resolved;
        let p = if let Some((_, slot)) = p.vertex.block {
            let b = s.ranges[p.binding];
            if b.size != 0 && b.size < 64 {
                return Err(INVALID);
            }
            let data = s.buffers[b.id]
                .as_ref()
                .ok_or(INVALID)?
                .range(b.offset, 64)?;
            resolved = *p;
            resolved.uniforms[slot] = unsafe { data.cast::<Mat>().read_unaligned() };
            &resolved
        } else {
            p
        };
        let mut last = (first as usize + n as usize) - 1;
        let mut index = null_mut::<u8>();
        let mut size = 0;
        if let Some((kind, offset)) = indices {
            size = match kind {
                0x1401 => 1,
                0x1403 => 2,
                0x1405 => 4,
                _ => return Err(ENUM),
            };
            index = s.buffers[vao.index]
                .ok_or(INVALID)?
                .range(offset, size * n as usize)?;
        }
        let element = |i: usize| unsafe {
            match size {
                1 => *index.add(i) as usize,
                2 => index.cast::<u16>().add(i).read_unaligned() as usize,
                4 => index.cast::<u32>().add(i).read_unaligned() as usize,
                _ => first as usize + i,
            }
        };
        if size != 0 {
            last = (0..n as usize).map(element).max().unwrap();
        }
        for a in vao.attrs.iter().filter(|a| a.enabled) {
            let end = last
                .checked_mul(a.stride)
                .and_then(|x| x.checked_add(a.offset))
                .ok_or(INVALID)?;
            s.buffers[a.buffer]
                .ok_or(INVALID)?
                .range(end, a.n * a.bytes)?;
        }
        let old = g.color;
        let alpha = (g.flags, g.alpha_func, g.alpha_ref);
        if p.fragment.discard_below.is_some() && g.flags & ALPHA != 0 && g.alpha_func != 0x207 {
            return Err(INVALID);
        }
        // Only the selected textures occupy the two draw lanes.
        let saved = [g.units[0], g.units[1]];
        let mut expr = p.fragment.result[0].unwrap();
        if let Some((slot, cmp, limit, no)) = p.fragment.branch {
            let key = p.fragment.uniforms[slot].0;
            if !draw::test(cmp, p.uniforms[p.uniform(key).ok_or(INVALID)?][0][0], limit) {
                expr = no
            }
        }
        let mut op = if p.fragment.result[1].is_some() && g.targets.bound != 0 {
            PAIR
        } else {
            expr.op
        };
        if textured(op) {
            let mut units = [Unit::NEW; 2];
            for (i, slot) in [p.fragment.sampler, p.fragment.second.map(|x| x.0)]
                .into_iter()
                .flatten()
                .enumerate()
            {
                let unit = p.uniforms[8 + slot][0][0] as i32;
                let mut u = *g.units.get(unit as usize).ok_or(INVALID)?;
                if u.texture.is_null() || !unsafe { &*u.texture }.sampleable(op == SHADOW) {
                    return Err(INVALID);
                }
                if op == SHADOW && unsafe { (*u.texture).mag } == 0x2601 {
                    op = PCF;
                }
                u.enabled = true;
                u.mode = 0x2100;
                units[i] = u;
            }
            g.units[..2].copy_from_slice(&units);
        }
        if let Some(limit) = p.fragment.discard_below {
            g.flags |= ALPHA;
            g.alpha_func = 0x206;
            g.alpha_ref = limit;
        }
        if let Some(i) = p.fragment.diffuse {
            g.diffuse = p.uniforms[p.uniform(p.fragment.uniforms[i].0).ok_or(INVALID)?][0];
        }
        g.operation = op;
        g.begin(m);
        if g.primitive != !0 {
            for k in 0..n as usize {
                let mut values = s.constants;
                for (a, v) in vao.attrs.iter().zip(&mut values) {
                    if !a.enabled {
                        continue;
                    }
                    *v = [0., 0., 0., 1.];
                    let b = s.buffers[a.buffer].unwrap();
                    unsafe {
                        let ptr = b.ptr.add(a.offset + a.stride * element(k));
                        for (j, x) in v[..a.n].iter_mut().enumerate() {
                            *x = a.component(ptr.add(j * a.bytes));
                        }
                    }
                }
                let (pos, c, uv) = p.run(&values, expr);
                g.color = c;
                g.submit(pos, pos, uv);
            }
            g.end();
        }
        (g.flags, g.alpha_func, g.alpha_ref) = alpha;
        g.units[..2].copy_from_slice(&saved);
        g.operation = 0;
        g.color = old;
        Ok(())
    })();
    if let Err(e) = result {
        g.fail(e)
    }
    true
}

pub(super) fn pack_destination(dst: *mut u8, n: usize) -> Result<*mut u8, u32> {
    let s = unsafe { (&*(&raw const STATE)).assume_init_ref() };
    if s.pack == 0 {
        if dst.is_null() && n != 0 {
            return Err(VALUE);
        }
        return Ok(dst);
    }
    s.buffers[s.pack].ok_or(INVALID)?.range(dst as usize, n)
}

fn dimension(width: u8) -> usize {
    match width {
        6 => 2,
        9 => 3,
        16 => 4,
        _ => 0,
    }
}
fn gl_type(width: u8) -> u32 {
    match width {
        BOOL => 0x8b56,
        0 => 0x8b5e,
        DEPTH_SAMPLER => 0x8b62,
        129 => 0x1404,
        130..=132 => 0x8b53 + width as u32 - 130,
        1 => 0x1406,
        2..=4 => 0x8b50 + width as u32 - 2,
        6 => 0x8b5a,
        9 => 0x8b5b,
        16 => 0x8b5c,
        _ => 0,
    }
}
fn text(n: &Name) -> &[u8] {
    &n[..n.iter().position(|&b| b == 0).unwrap_or(n.len())]
}
impl Program {
    // A uniform shared between stages has one active index and one location.
    fn variables(&self, uniforms: bool) -> impl Iterator<Item = (Name, u8)> + '_ {
        (0..16).filter_map(move |i| {
            if !self.linked {
                return None;
            }
            if !uniforms {
                let n = *self.vertex.inputs.get(i)?;
                return (n != EMPTY).then_some((n, self.vertex.input_width[i]));
            }
            let u = self.decl(i)?;
            (u.0 != EMPTY && self.uniform(u.0) == Some(i)).then_some(u)
        })
    }
    fn decl(&self, i: usize) -> Option<(Name, u8)> {
        self.vertex
            .uniforms
            .iter()
            .chain(&self.fragment.uniforms)
            .nth(i)
            .copied()
    }
}
#[unsafe(no_mangle)]
extern "C" fn glValidateProgram(id: u32) {
    api(|s| {
        let p = s.program(id)?;
        p.validated = p.linked
            && [p.fragment.sampler, p.fragment.second.map(|x| x.0)]
                .into_iter()
                .flatten()
                .all(|i| (0.0..TEXTURE_SLOTS as f32).contains(&p.uniforms[i + 8][0][0]));
        Ok(())
    })
}
fn active(
    id: u32,
    i: u32,
    uniform: bool,
    cap: i32,
    len: *mut i32,
    size: *mut i32,
    ty: *mut u32,
    out: *mut u8,
) {
    api(|s| {
        let (n, w) = s
            .program(id)?
            .variables(uniform)
            .nth(i as usize)
            .ok_or(VALUE)?;
        log(text(&n), cap, len, out)?;
        unsafe {
            if !size.is_null() {
                *size = 1;
            }
            if !ty.is_null() {
                *ty = gl_type(w);
            }
        }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetActiveUniform(
    id: u32,
    i: u32,
    cap: i32,
    len: *mut i32,
    size: *mut i32,
    ty: *mut u32,
    out: *mut u8,
) {
    active(id, i, true, cap, len, size, ty, out)
}
#[unsafe(no_mangle)]
extern "C" fn glGetActiveAttrib(
    id: u32,
    i: u32,
    cap: i32,
    len: *mut i32,
    size: *mut i32,
    ty: *mut u32,
    out: *mut u8,
) {
    active(id, i, false, cap, len, size, ty, out)
}
#[unsafe(no_mangle)]
extern "C" fn glGetActiveUniformName(id: u32, i: u32, cap: i32, len: *mut i32, out: *mut u8) {
    active(id, i, true, cap, len, null_mut(), null_mut(), out)
}
#[unsafe(no_mangle)]
extern "C" fn glGetUniformIndices(id: u32, count: i32, names: *const *const i8, indices: *mut u32) {
    api(|s| {
        if count < 0 {
            return Err(VALUE);
        }
        let p = s.program(id)?;
        for i in 0..count as usize {
            let key = label(unsafe { *names.add(i) });
            let index = p.variables(true).position(|(n, _)| Some(n) == key.ok());
            unsafe {
                *indices.add(i) = index.map_or(u32::MAX, |j| j as u32);
            }
        }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetActiveUniformsiv(
    id: u32,
    count: i32,
    indices: *const u32,
    key: u32,
    out: *mut i32,
) {
    api(|s| {
        if count < 0 {
            return Err(VALUE);
        }
        let p = s.program(id)?;
        for i in 0..count as usize {
            let (n, w) = p
                .variables(true)
                .nth(unsafe { *indices.add(i) } as usize)
                .ok_or(VALUE)?;
            let v = match key {
                0x8a37 => gl_type(w) as i32,
                0x8a38 => 1,
                0x8a39 => text(&n).len() as i32 + 1,
                0x8a3a..=0x8a3d
                    if p.vertex
                        .block
                        .is_some_and(|(_, i)| p.vertex.uniforms[i].0 == n) =>
                {
                    if key == 0x8a3d {
                        16
                    } else {
                        0
                    }
                }
                0x8a3a..=0x8a3d => -1,
                0x8a3e => 0,
                _ => return Err(ENUM),
            };
            unsafe {
                *out.add(i) = v;
            }
        }
        Ok(())
    })
}
fn read_uniform(id: u32, loc: i32, mut put: impl FnMut(usize, f64)) {
    api(|s| {
        let p = s.program(id)?;
        let i = loc as usize;
        let (name, w) = p.decl(i).ok_or(INVALID)?;
        if p.vertex.block.map(|b| b.1) == Some(i)
            || !p.linked
            || name == EMPTY
            || p.uniform(name) != Some(i)
        {
            return Err(INVALID);
        }
        let m = dimension(w);
        let cols = m.max(1);
        let rows = if m == 0 { components(w) } else { m };
        for c in 0..cols {
            for r in 0..rows {
                let x = p.uniforms[i][c][r];
                put(
                    c * rows + r,
                    if w & INT != 0 {
                        x.to_bits() as i32 as f64
                    } else {
                        x as f64
                    },
                );
            }
        }
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetUniformfv(id: u32, loc: i32, out: *mut f32) {
    read_uniform(id, loc, |i, v| unsafe { *out.add(i) = v as f32 })
}
#[unsafe(no_mangle)]
extern "C" fn glGetUniformiv(id: u32, loc: i32, out: *mut i32) {
    read_uniform(id, loc, |i, v| unsafe {
        *out.add(i) = libm::round(v) as i32
    })
}
#[unsafe(no_mangle)]
extern "C" fn glUniformMatrix2fv(i: i32, n: i32, t: u8, p: *const f32) {
    uniform(i, n, p, 6, t != 0)
}
#[unsafe(no_mangle)]
extern "C" fn glUniformMatrix3fv(i: i32, n: i32, t: u8, p: *const f32) {
    uniform(i, n, p, 9, t != 0)
}

#[unsafe(no_mangle)]
extern "C" fn glIsBuffer(id: u32) -> u8 {
    let mut result = false;
    api(|s| {
        result = s
            .buffers
            .get(id as usize)
            .and_then(Option::as_ref)
            .is_some_and(|b| b.bound);
        Ok(())
    });
    result as u8
}
fn attribute(i: u32, k: u32, mut put: impl FnMut(usize, f32)) {
    api(|s| {
        let i = i as usize;
        let a = *s.vao().attrs.get(i).ok_or(VALUE)?;
        if k == 0x8626 {
            for (j, v) in s.constants[i].iter().enumerate() {
                put(j, *v);
            }
            return Ok(());
        }
        let v = match k {
            0x8622 => a.enabled as usize,
            0x8623 => {
                if a.n == 0 {
                    4
                } else {
                    a.n
                }
            }
            0x8624 => a.requested_stride as usize,
            0x8625 => {
                if a.kind == 0 {
                    0x1406
                } else {
                    a.kind as usize
                }
            }
            0x886a => a.normalized as usize,
            0x889f => a.buffer,
            0x88fd => 0,
            _ => return Err(ENUM),
        };
        put(0, v as f32);
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetVertexAttribfv(i: u32, k: u32, p: *mut f32) {
    attribute(i, k, |j, v| unsafe { *p.add(j) = v })
}
#[unsafe(no_mangle)]
extern "C" fn glGetVertexAttribdv(i: u32, k: u32, p: *mut f64) {
    attribute(i, k, |j, v| unsafe { *p.add(j) = v.into() })
}
#[unsafe(no_mangle)]
extern "C" fn glGetVertexAttribiv(i: u32, k: u32, p: *mut i32) {
    attribute(i, k, |j, v| unsafe { *p.add(j) = libm::roundf(v) as i32 })
}
#[unsafe(no_mangle)]
extern "C" fn glGetVertexAttribPointerv(i: u32, k: u32, p: *mut usize) {
    api(|s| {
        if k != 0x8645 {
            return Err(ENUM);
        }
        unsafe {
            *p = s.vao().attrs.get(i as usize).ok_or(VALUE)?.offset;
        }
        Ok(())
    })
}

#[derive(Clone, Copy)]
struct Binding {
    id: usize,
    offset: usize,
    size: usize,
}
impl Binding {
    const EMPTY: Self = Self {
        id: 0,
        offset: 0,
        size: 0,
    };
}
fn bind_range(target: u32, index: u32, id: u32, range: Option<(isize, isize)>) {
    api(|s| {
        if target != 0x8a11 {
            return Err(ENUM);
        }
        let dst = s.ranges.get_mut(index as usize).ok_or(VALUE)?;
        let id = id as usize;
        let mut b = Binding {
            id,
            ..Binding::EMPTY
        };
        if id != 0 {
            let buffer = s
                .buffers
                .get_mut(id)
                .and_then(Option::as_mut)
                .ok_or(INVALID)?;
            if let Some((offset, size)) = range {
                if offset < 0 || offset % 16 != 0 || size <= 0 {
                    return Err(VALUE);
                }
                b.offset = offset as usize;
                b.size = size as usize;
            }
            buffer.bound = true;
        }
        s.ubo = id;
        *dst = b;
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBindBufferBase(t: u32, i: u32, id: u32) {
    bind_range(t, i, id, None)
}
#[unsafe(no_mangle)]
extern "C" fn glBindBufferRange(t: u32, i: u32, id: u32, o: isize, n: isize) {
    bind_range(t, i, id, Some((o, n)))
}
#[unsafe(no_mangle)]
extern "C" fn glGetIntegeri_v(k: u32, i: u32, out: *mut i32) {
    api(|s| {
        let b = s.ranges.get(i as usize).ok_or(VALUE)?;
        let v = match k {
            0x8a28 => b.id,
            0x8a29 => b.offset,
            0x8a2a => b.size,
            _ => return Err(ENUM),
        };
        unsafe { *out = v as i32 };
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetUniformBlockIndex(id: u32, key: *const i8) -> u32 {
    let mut index = u32::MAX;
    api(|s| {
        let p = s.program(id)?;
        if !p.linked {
            return Err(INVALID);
        }
        if let Some((n, _)) = p.vertex.block
            && label(key).ok() == Some(n)
        {
            index = 0
        }
        Ok(())
    });
    index
}
impl Program {
    fn block(&self, index: u32) -> Result<(Name, usize), u32> {
        if !self.linked {
            return Err(INVALID);
        }
        self.vertex.block.filter(|_| index == 0).ok_or(VALUE)
    }
}
#[unsafe(no_mangle)]
extern "C" fn glUniformBlockBinding(id: u32, index: u32, b: u32) {
    api(|s| {
        if b as usize >= s.ranges.len() {
            return Err(VALUE);
        }
        let p = s.program(id)?;
        p.block(index)?;
        p.binding = b as usize;
        Ok(())
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetActiveUniformBlockName(
    id: u32,
    index: u32,
    n: i32,
    len: *mut i32,
    out: *mut u8,
) {
    api(|s| log(text(&s.program(id)?.block(index)?.0), n, len, out))
}
#[unsafe(no_mangle)]
extern "C" fn glGetActiveUniformBlockiv(id: u32, index: u32, key: u32, out: *mut i32) {
    api(|s| {
        let p = s.program(id)?;
        let (name, i) = p.block(index)?;
        let v = match key {
            0x8a3f => p.binding,
            0x8a40 => 64,
            0x8a41 => text(&name).len() + 1,
            0x8a42 | 0x8a44 => 1,
            0x8a43 => i,
            0x8a45 | 0x8a46 => 0,
            _ => return Err(ENUM),
        };
        unsafe { *out = v as i32 };
        Ok(())
    })
}
