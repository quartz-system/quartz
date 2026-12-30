use super::*;
#[derive(Clone, Copy, Default)]
pub(super) struct Vertex {
    pos: V,
    color: V,
    uv: V,
    eye: V,
}
#[derive(Clone, Copy, Default)]
pub(super) struct Array {
    p: *const u8,
    n: usize,
    stride: usize,
    bytes: bool,
    enabled: bool,
}
pub(super) fn transform(m: &Mat, v: V) -> V {
    core::array::from_fn(|i| m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2] + m[3][i] * v[3])
}
fn matrix(g: &mut Context) -> Option<&mut Stack> {
    let i = if g.matrix == 2 {
        2 + g.active
    } else {
        g.matrix
    };
    if i >= g.matrices.len() {
        g.fail(INVALID);
        return None;
    }
    Some(&mut g.matrices[i])
}
fn multiply(m: Mat) {
    with(|g| {
        let Some(stack) = matrix(g) else { return };
        stack.m = m.map(|v| transform(&stack.m, v))
    })
}
#[unsafe(no_mangle)]
extern "C" fn glMatrixMode(m: u32) {
    with(|g| {
        if (0x1700..=0x1702).contains(&m) {
            g.matrix = (m - 0x1700) as usize
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glLoadIdentity() {
    with(|g| {
        if let Some(m) = matrix(g) {
            m.m = ID
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glLoadMatrixf(p: *const Mat) {
    with(|g| {
        if !p.is_null() {
            if let Some(m) = matrix(g) {
                m.m = unsafe { p.read_unaligned() }
            }
        } else {
            g.fail(VALUE)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glPushMatrix() {
    with(|g| {
        let Some(m) = matrix(g) else { return };
        if m.len == m.saved.len() {
            return g.fail(0x503);
        }
        m.saved[m.len] = m.m;
        m.len += 1
    })
}
#[unsafe(no_mangle)]
extern "C" fn glPopMatrix() {
    with(|g| {
        let Some(m) = matrix(g) else { return };
        if m.len == 0 {
            return g.fail(0x504);
        }
        m.len -= 1;
        m.m = m.saved[m.len]
    })
}
#[unsafe(no_mangle)]
extern "C" fn glTranslatef(x: f32, y: f32, z: f32) {
    let mut m = ID;
    m[3] = [x, y, z, 1.];
    multiply(m)
}
#[unsafe(no_mangle)]
extern "C" fn glOrtho(l: f64, r: f64, b: f64, t: f64, n: f64, f: f64) {
    if r == l || t == b || n == f {
        return with(|g| g.fail(VALUE));
    }
    let mut m = ID;
    for (i, (lo, hi)) in [(l, r), (b, t), (n, f)].into_iter().enumerate() {
        m[i][i] = (2. / (hi - lo)) as f32;
        m[3][i] = (-(hi + lo) / (hi - lo)) as f32;
    }
    m[2][2] *= -1.;
    multiply(m)
}
#[unsafe(no_mangle)]
extern "C" fn glClipPlane(plane: u32, p: *const [f64; 4]) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if p.is_null() {
            return g.fail(VALUE);
        }
        let index = plane.wrapping_sub(0x3000) as usize;
        if index >= PLANES {
            return g.fail(ENUM);
        }
        // Solve transpose(modelview) * eye_plane = supplied_plane.
        let mut a = g.matrices[0].m;
        let mut d = unsafe { p.read_unaligned() }.map(|x| x as f32);
        for i in 0..4 {
            let mut pivot = i;
            for j in i + 1..4 {
                if a[j][i].abs() > a[pivot][i].abs() {
                    pivot = j
                }
            }
            if a[pivot][i] == 0. {
                return g.fail(INVALID);
            }
            a.swap(i, pivot);
            d.swap(i, pivot);
            let scale = a[i][i];
            d[i] /= scale;
            for k in i..4 {
                a[i][k] /= scale
            }
            for j in 0..4 {
                if j != i {
                    let s = a[j][i];
                    d[j] -= s * d[i];
                    for k in i..4 {
                        a[j][k] -= s * a[i][k]
                    }
                }
            }
        }
        g.planes[index] = d;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetClipPlane(plane: u32, out: *mut [f64; 4]) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if out.is_null() {
            return g.fail(VALUE);
        }
        let Some(eq) = g.planes.get(plane.wrapping_sub(0x3000) as usize) else {
            return g.fail(ENUM);
        };
        unsafe { out.write_unaligned(eq.map(f64::from)) }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDepthRangef(a: f32, b: f32) {
    glDepthRange(a.into(), b.into())
}
#[unsafe(no_mangle)]
extern "C" fn glDepthRange(a: f64, b: f64) {
    with(|g| g.range = [a, b].map(|v| v.clamp(0., 1.) as f32))
}
#[unsafe(no_mangle)]
extern "C" fn glDepthFunc(f: u32) {
    with(|g| {
        if valid(f) {
            g.depth_func = f
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glAlphaFunc(f: u32, r: f32) {
    with(|g| {
        if valid(f) {
            g.alpha_func = f;
            g.alpha_ref = r.clamp(0., 1.)
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glStencilFunc(f: u32, r: i32, m: u32) {
    with(|g| {
        if valid(f) {
            g.stencil_func = f;
            g.reference = r.clamp(0, 255) as u8;
            g.read_mask = m as u8
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glStencilOp(a: u32, b: u32, c: u32) {
    with(|g| {
        if [a, b, c]
            .iter()
            .all(|&op| matches!(op, 0 | 0x1e00..=0x1e03 | 0x150a))
        {
            g.ops = [a, b, c]
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBlendFunc(a: u32, b: u32) {
    glBlendFuncSeparate(a, b, a, b)
}
#[unsafe(no_mangle)]
extern "C" fn glBlendEquation(mode: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if matches!(mode, 0x8006..=0x8008 | 0x800a | 0x800b) {
            g.equation = mode;
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBlendFuncSeparate(a: u32, b: u32, c: u32, d: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if [a, b, c, d]
            .iter()
            .all(|&x| matches!(x, 0 | 1 | 0x300..=0x308))
        {
            g.blend = [a, b, c, d]
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glCullFace(m: u32) {
    with(|g| {
        if matches!(m, 0x404 | 0x405 | 0x408) {
            g.cull = m
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glPolygonOffset(f: f32, u: f32) {
    with(|g| g.offset = [f, u])
}
#[unsafe(no_mangle)]
extern "C" fn glPolygonMode(face: u32, m: u32) {
    with(|g| {
        if face == 0x408 && matches!(m, 0x1b01 | 0x1b02) {
            g.wire = m == 0x1b01
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glShadeModel(m: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if matches!(m, 0x1d00 | 0x1d01) {
            g.flat = m == 0x1d00
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glLineWidth(w: f32) {
    with(|g| {
        if w > 0. {
            g.line = w.min(16.)
        } else {
            g.fail(VALUE)
        }
    })
}
fn valid(f: u32) -> bool {
    (0x200..=0x207).contains(&f)
}
pub(super) fn test(f: u32, x: f32, y: f32) -> bool {
    match f {
        0x200 => false,
        0x201 => x < y,
        0x202 => x == y,
        0x203 => x <= y,
        0x204 => x > y,
        0x205 => x != y,
        0x206 => x >= y,
        _ => true,
    }
}
fn blend(func: [u32; 4], equation: u32, s: V, d: V) -> V {
    core::array::from_fn(|i| {
        let k = |f| match f {
            0 => 0.,
            1 => 1.,
            0x300 => s[i],
            0x301 => 1. - s[i],
            0x302 => s[3],
            0x303 => 1. - s[3],
            0x304 => d[3],
            0x305 => 1. - d[3],
            0x306 => d[i],
            0x307 => 1. - d[i],
            _ if i == 3 => 1.,
            _ => s[3].min(1. - d[3]),
        };
        let j = if i == 3 { 2 } else { 0 };
        let a = s[i] * k(func[j]);
        let b = d[i] * k(func[j + 1]);
        match equation {
            0x8007 => s[i].min(d[i]),
            0x8008 => s[i].max(d[i]),
            0x800a => a - b,
            0x800b => b - a,
            _ => a + b,
        }
    })
}

impl Context {
    // All callers restrict x/y to the intersection of the surface and scissor.
    fn fragment(&mut self, x: i32, y: i32, z: f32, mut c: V, uv: V, levels: [usize; 2]) {
        let i = self.index(x as usize, y as usize);
        let z = z.clamp(0., 1.);
        let depth = self.depth.wrapping_add(i);
        let pass = self.depth.is_null()
            || self.flags & DEPTH == 0
            || test(self.depth_func, z, unsafe { *depth });
        // A failed depth test can still change the stencil.
        if !pass && self.flags & STENCIL == 0 {
            return;
        }
        if self.operation != 0 {
            c = shader::combine(self.operation, c, uv);
        }
        for u in 0..2 {
            if (self.operation == 0 || shader::textured(self.operation)) && self.units[u].enabled {
                if u == 1 && matches!(self.operation, shader::GLOW | shader::MIX) {
                    let sample = self.units[u].apply([1.; 4], [uv[2], uv[3]], levels[u]);
                    c = core::array::from_fn(|i| {
                        if self.operation == shader::GLOW {
                            c[i] + sample[i]
                        } else {
                            c[i] + sample[3] * (sample[i] - c[i])
                        }
                    });
                    continue;
                }
                if self.operation == shader::LIGHTMAP {
                    let light = self.units[1].apply([1.; 4], [uv[2], uv[3]], levels[1]);
                    for i in 0..3 {
                        c[i] += light[i] * self.diffuse[i];
                    }
                    c = self.units[0].apply(c, [uv[0], uv[1]], levels[0]);
                    break;
                }
                if matches!(self.operation, shader::SHADOW | shader::PCF) {
                    let visibility = self.units[0].visibility(uv);
                    c = c.map(|x| x * visibility);
                    break;
                }
                if matches!(self.operation, shader::ADD_SAT | shader::TINT) {
                    let base = self.units[0].apply([1.; 4], [uv[0], uv[1]], levels[0]);
                    c = if self.operation == shader::TINT {
                        core::array::from_fn(|i| base[i] + c[3] * (c[i] - base[i]))
                    } else {
                        let other = self.units[1].apply([1.; 4], [uv[2], uv[3]], levels[1]);
                        core::array::from_fn(|i| base[i] + (other[i] - c[i]).clamp(0., 1.))
                    };
                    break;
                }
                let alpha = c[3];
                c = self.units[u].apply(c, [uv[2 * u], uv[2 * u + 1]], levels[u]);
                if self.operation == shader::SAMPLE_RGB {
                    c[3] = alpha
                }
            }
        }
        if self.flags & ALPHA != 0 && !test(self.alpha_func, c[3], self.alpha_ref) {
            return;
        }
        unsafe {
            if !self.stencil.is_null() && self.flags & STENCIL != 0 {
                let ptr = self.stencil.add(i);
                let old = *ptr;
                let ok = test(
                    self.stencil_func,
                    (self.reference & self.read_mask) as f32,
                    (old & self.read_mask) as f32,
                );
                let op = self.ops[if !ok {
                    0
                } else if !pass {
                    1
                } else {
                    2
                }];
                let v = match op {
                    0 => 0,
                    0x1e01 => self.reference,
                    0x1e02 => old.saturating_add(1),
                    0x1e03 => old.saturating_sub(1),
                    0x150a => !old,
                    _ => old,
                };
                *ptr = (old & !self.write_mask) | (v & self.write_mask);
                if !ok {
                    return;
                }
            }
            if !pass {
                return;
            }
            if self.active_query != 0 {
                self.samples = self.samples.saturating_add(1);
            }
            if !self.depth.is_null() && self.flags & DEPTH != 0 && self.write_depth {
                *depth = z
            }
            for (output, dst) in self.outputs().into_iter().enumerate() {
                if dst.is_null() || output == 1 && self.operation != shader::PAIR {
                    continue;
                }
                let dst = dst.add(i);
                let mut value = if output == 0 { c } else { uv };
                if self.flags & BLEND != 0 {
                    value = blend(self.blend, self.equation, value, unpack(*dst))
                }
                *dst = (*dst & !self.mask) | (pack(value) & self.mask);
            }
        }
    }
    fn screen(&self, mut v: Vertex) -> Vertex {
        let p = &mut v.pos;
        p[3] = 1. / p[3];
        for i in 0..2 {
            p[i] = self.view[i] as f32 + (p[i] * p[3] + 1.) * 0.5 * self.view[i + 2] as f32
        }
        p[2] = self.range[0] + (p[2] * p[3] + 1.) * 0.5 * (self.range[1] - self.range[0]);
        v
    }
    fn line(&mut self, a: Vertex, b: Vertex) {
        let [x0, y0, x1, y1] = self.bounds();
        let dx = b.pos[0] - a.pos[0];
        let dy = b.pos[1] - a.pos[1];
        let n = (dx.abs().max(dy.abs()) as i32).clamp(1, 16384);
        let width = self.line as i32;
        for j in 0..n {
            let v = a.mix(b, j as f32 / n as f32);
            for k in 0..width.max(1) {
                let shift = k - width / 2;
                let x =
                    (v.pos[0] as i32).saturating_add(if dx.abs() < dy.abs() { shift } else { 0 });
                let y =
                    (v.pos[1] as i32).saturating_add(if dx.abs() >= dy.abs() { shift } else { 0 });
                if x >= x0 && x < x1 && y >= y0 && y < y1 {
                    self.fragment(x, y, v.pos[2], v.color, v.uv, [0; 2])
                }
            }
        }
    }
    fn raster(&mut self, a: Vertex, mut b: Vertex, mut c: Vertex) {
        let area = edge(a.pos, b.pos, c.pos[0], c.pos[1]);
        if area == 0. || !area.is_finite() {
            return;
        }
        if self.flags & CULL != 0
            && (self.cull == 0x408 || self.cull == if area > 0. { 0x404 } else { 0x405 })
        {
            return;
        }
        if self.wire {
            self.line(a, b);
            self.line(b, c);
            self.line(c, a);
            return;
        }
        if area < 0. {
            core::mem::swap(&mut b, &mut c)
        }
        let area = area.abs();
        let [mut x0, mut y0, mut x1, mut y1] = self.bounds();
        x0 = x0.max(a.pos[0].min(b.pos[0]).min(c.pos[0]) as i32);
        y0 = y0.max(a.pos[1].min(b.pos[1]).min(c.pos[1]) as i32);
        x1 = x1.min(libm::ceilf(a.pos[0].max(b.pos[0]).max(c.pos[0])) as i32);
        y1 = y1.min(libm::ceilf(a.pos[1].max(b.pos[1]).max(c.pos[1])) as i32);
        let gradient = |i: usize, j: usize| {
            ((b.uv[i] - a.uv[i]) * (c.pos[j] - a.pos[j])
                - (c.uv[i] - a.uv[i]) * (b.pos[j] - a.pos[j]))
                / area
        };
        let levels = core::array::from_fn(|i| {
            self.units[i].level(
                [gradient(i * 2, 1), gradient(i * 2 + 1, 1)],
                [gradient(i * 2, 0), gradient(i * 2 + 1, 0)],
            )
        });
        let mut bias = 0.;
        if self.flags & OFFSET != 0 {
            let slope = |j: usize| {
                ((b.pos[2] - a.pos[2]) * (c.pos[j] - a.pos[j])
                    - (c.pos[2] - a.pos[2]) * (b.pos[j] - a.pos[j]))
                    .abs()
                    / area
            };
            bias = self.offset[0] * slope(0).max(slope(1)) + self.offset[1] / 16777216.;
        }
        // Include only one orientation of a shared edge so blended quads have no seam.
        let accept = |v: f32, p: V, q: V| {
            v > 0. || (v == 0. && (p[1] < q[1] || (p[1] == q[1] && p[0] > q[0])))
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let u = edge(b.pos, c.pos, px, py);
                let v = edge(c.pos, a.pos, px, py);
                let w = edge(a.pos, b.pos, px, py);
                if !accept(u, b.pos, c.pos) || !accept(v, c.pos, a.pos) || !accept(w, a.pos, b.pos)
                {
                    continue;
                }
                let z = (u * a.pos[2] + v * b.pos[2] + w * c.pos[2]) / area + bias;
                let (u, v, w) = (u * a.pos[3], v * b.pos[3], w * c.pos[3]);
                let scale = 1. / (u + v + w);
                let interp = |p: V, q: V, r: V| {
                    core::array::from_fn(|i| (p[i] * u + q[i] * v + r[i] * w) * scale)
                };
                self.fragment(
                    x,
                    y,
                    z,
                    interp(a.color, b.color, c.color),
                    interp(a.uv, b.uv, c.uv),
                    levels,
                );
            }
        }
    }
    fn polygon(&mut self, mut a: Vertex, mut b: Vertex, c: Vertex) {
        if self.flat {
            a.color = c.color;
            b.color = c.color
        }
        let mut src = [a; 3 + 6 + PLANES];
        src[1] = b;
        src[2] = c;
        let mut dst = [a; 3 + 6 + PLANES];
        let mut n = 3;
        for plane in self.planes() {
            let mut m = 0;
            let mut prev = src[n - 1];
            for &v in &src[..n] {
                let d = prev.distance(self, plane);
                let e = v.distance(self, plane);
                if (d < 0. && e > 0.) || (d > 0. && e < 0.) {
                    if m == dst.len() {
                        return;
                    }
                    dst[m] = prev.mix(v, d / (d - e));
                    m += 1
                }
                if e >= 0. {
                    if m == dst.len() {
                        return;
                    }
                    dst[m] = v;
                    m += 1
                }
                prev = v;
            }
            if m < 3 {
                return;
            }
            core::mem::swap(&mut src, &mut dst);
            n = m;
        }
        for i in 2..n {
            if self.gpu {
                for v in [src[0], src[i - 1], src[i]] {
                    v.emit()
                }
            } else {
                self.raster(
                    self.screen(src[0]),
                    self.screen(src[i - 1]),
                    self.screen(src[i]),
                )
            }
        }
    }
    // The GPU already clips against the six sides of the view volume.
    fn planes(&self) -> impl Iterator<Item = usize> + use<> {
        let mask = self.flags;
        (if self.gpu { 6 } else { 0 }..6 + PLANES)
            .filter(move |&i| i < 6 || mask & (1 << (i + 2)) != 0)
    }
    fn segment(&mut self, mut a: Vertex, mut b: Vertex) {
        if self.flat {
            a.color = b.color
        }
        for j in self.planes() {
            let (d, e) = (a.distance(self, j), b.distance(self, j));
            if d < 0. && e < 0. {
                return;
            }
            if d < 0. {
                a = a.mix(b, d / (d - e))
            } else if e < 0. {
                b = a.mix(b, d / (d - e))
            }
        }
        if self.gpu {
            a.emit();
            b.emit()
        } else {
            self.line(self.screen(a), self.screen(b))
        }
    }
}
fn edge(a: V, b: V, x: f32, y: f32) -> f32 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}
impl Vertex {
    fn emit(self) {
        commands::vertex(self.pos, self.color, self.uv)
    }
    fn distance(self, g: &Context, i: usize) -> f32 {
        if i >= 6 {
            let p = g.planes[i - 6];
            return self.eye[0] * p[0]
                + self.eye[1] * p[1]
                + self.eye[2] * p[2]
                + self.eye[3] * p[3];
        }
        self.pos[3]
            + if i % 2 == 0 {
                self.pos[i / 2]
            } else {
                -self.pos[i / 2]
            }
    }
    fn mix(self, b: Self, t: f32) -> Self {
        let mix = |p: V, q: V| core::array::from_fn(|i| p[i] + (q[i] - p[i]) * t);
        Self {
            pos: mix(self.pos, b.pos),
            color: mix(self.color, b.color),
            uv: mix(self.uv, b.uv),
            eye: mix(self.eye, b.eye),
        }
    }
}
impl Context {
    fn direct(&self) -> bool {
        self.gpu && self.flags & CLIP == 0 && !self.flat && !matches!(self.primitive, 0 | 2 | 3 | 8)
    }
    pub(super) fn end(&mut self) {
        if self.primitive == !0 {
            return self.fail(INVALID);
        }
        if self.primitive == 2 && self.count >= 2 {
            self.segment(self.vertices[1], self.vertices[0])
        }
        if self.gpu {
            commands::send(&[3])
        }
        self.primitive = !0;
    }
    pub(super) fn begin(&mut self, m: u32) {
        if self.gpu && self.active_query != 0 {
            return self.fail(INVALID);
        }
        if self.primitive != !0 {
            return self.fail(INVALID);
        }
        if m > 9 {
            return self.fail(ENUM);
        }
        if !self.writable() {
            return;
        }
        self.primitive = m;
        if self.gpu {
            self.state(
                1,
                if self.direct() {
                    m
                } else if (1..=3).contains(&m) {
                    1
                } else {
                    4
                },
            );
        }
        self.count = 0;
    }
    fn vertex(&mut self, p: V) {
        if self.primitive == !0 {
            return self.fail(INVALID);
        }
        let eye = transform(&self.matrices[0].m, p);
        let pos = transform(&self.matrices[1].m, eye);
        let mut uv = self.coords;
        for u in 0..2 {
            let i = u * 2;
            let t = transform(&self.matrices[2 + u].m, [uv[i], uv[i + 1], 0., 1.]);
            uv[i] = t[0];
            uv[i + 1] = t[1];
        }
        self.submit(pos, eye, uv);
    }
    pub(super) fn submit(&mut self, pos: V, eye: V, uv: V) {
        if self.direct() {
            commands::vertex(pos, self.color, uv);
            return;
        }
        let v = Vertex {
            pos,
            color: self.color,
            uv,
            eye,
        };
        let i = self.count;
        self.count += 1;
        let [a, b, c, _] = self.vertices;
        match self.primitive {
            0 => {
                if self.view[2] <= 0
                    || self.view[3] <= 0
                    || self.planes().any(|i| v.distance(self, i) < 0.)
                {
                    return;
                }
                let corner = |x: f32, y: f32| {
                    let mut q = v;
                    q.pos[0] += x * self.point.clamp(1., 64.) * pos[3] / self.view[2] as f32;
                    q.pos[1] += y * self.point.clamp(1., 64.) * pos[3] / self.view[3] as f32;
                    q
                };
                let (a, b, c, d) = (
                    corner(-1., -1.),
                    corner(1., -1.),
                    corner(1., 1.),
                    corner(-1., 1.),
                );
                self.polygon(a, b, c);
                self.polygon(a, c, d);
            }
            1 => {
                if i % 2 == 0 {
                    self.vertices[0] = v
                } else {
                    self.segment(a, v)
                }
            }
            2 | 3 => {
                if i == 0 {
                    self.vertices[0] = v
                } else {
                    self.segment(b, v)
                }
                self.vertices[1] = v;
            }
            8 => {
                if i % 2 == 0 {
                    self.vertices[2] = v
                } else {
                    if i >= 3 {
                        self.quad(a, b, v, c, v.color)
                    }
                    self.vertices[0] = c;
                    self.vertices[1] = v;
                }
            }
            4 => {
                if i % 3 == 2 {
                    self.polygon(a, b, v)
                } else {
                    self.vertices[i % 3] = v
                }
            }
            5 => {
                if i >= 2 {
                    self.polygon(a, b, v)
                }
                self.vertices[i % 2] = v
            }
            6 | 9 => {
                let mut v = v;
                if self.primitive == 9 && self.flat && i != 0 {
                    v.color = a.color
                }
                if i == 0 {
                    self.vertices[0] = v
                } else {
                    if i >= 2 {
                        self.polygon(a, b, v)
                    }
                    self.vertices[1] = v
                }
            }
            7 => {
                if i % 4 == 3 {
                    self.quad(a, b, c, v, v.color)
                } else {
                    self.vertices[i % 4] = v
                }
            }
            _ => self.fail(INVALID),
        }
    }
    fn quad(&mut self, mut a: Vertex, mut b: Vertex, mut c: Vertex, mut d: Vertex, color: V) {
        if self.flat {
            a.color = color;
            b.color = color;
            c.color = color;
            d.color = color
        }
        self.polygon(a, b, c);
        self.polygon(a, c, d);
    }
    fn element(&mut self, i: usize) {
        for k in [1, 2, 3, 0] {
            let a = self.arrays[k];
            if !a.enabled {
                continue;
            }
            if a.p.is_null() {
                return self.fail(INVALID);
            }
            let Some(offset) = i.checked_mul(a.stride) else {
                return self.fail(VALUE);
            };
            let mut v = [0., 0., 0., 1.];
            for (j, x) in v[..a.n].iter_mut().enumerate() {
                unsafe {
                    let p = a.p.add(offset);
                    *x = if a.bytes {
                        *p.add(j) as f32 / 255.
                    } else {
                        p.cast::<f32>().add(j).read_unaligned()
                    };
                }
            }
            match k {
                0 => self.vertex(v),
                1 => self.color = v,
                2 => self.coords[..2].copy_from_slice(&v[..2]),
                _ => self.coords[2..].copy_from_slice(&v[..2]),
            }
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn glBegin(m: u32) {
    with(|g| g.begin(m))
}
#[unsafe(no_mangle)]
extern "C" fn glEnd() {
    with(Context::end)
}
#[unsafe(no_mangle)]
extern "C" fn glVertex2f(x: f32, y: f32) {
    glVertex3f(x, y, 0.)
}
#[unsafe(no_mangle)]
extern "C" fn glVertex3f(x: f32, y: f32, z: f32) {
    with(|g| g.vertex([x, y, z, 1.]))
}
#[unsafe(no_mangle)]
unsafe extern "C" fn glVertex3fv(p: *const [f32; 3]) {
    let [x, y, z] = unsafe { p.read_unaligned() };
    glVertex3f(x, y, z)
}
#[unsafe(no_mangle)]
extern "C" fn glColor4f(r: f32, g: f32, b: f32, a: f32) {
    with(|s| s.color = [r, g, b, a].map(|x| x.clamp(0., 1.)))
}
#[unsafe(no_mangle)]
extern "C" fn glColor3f(r: f32, g: f32, b: f32) {
    glColor4f(r, g, b, 1.)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn glColor4ubv(p: *const [u8; 4]) {
    with(|g| g.color = unsafe { p.read() }.map(|x| x as f32 / 255.))
}
#[unsafe(no_mangle)]
extern "C" fn glTexCoord2f(x: f32, y: f32) {
    glMultiTexCoord2fARB(0x84c0, x, y)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn glTexCoord2fv(p: *const [f32; 2]) {
    let [x, y] = unsafe { p.read_unaligned() };
    glTexCoord2f(x, y)
}
#[unsafe(no_mangle)]
extern "C" fn glMultiTexCoord2fARB(unit: u32, x: f32, y: f32) {
    with(|g| match unit {
        0x84c0 => g.coords[..2].copy_from_slice(&[x, y]),
        0x84c1 => g.coords[2..].copy_from_slice(&[x, y]),
        _ => g.fail(ENUM),
    })
}
fn client(cap: u32, on: bool) {
    with(|g| {
        let k = match cap {
            0x8074 => 0,
            0x8076 => 1,
            0x8078 => 2 + g.client,
            _ => return g.fail(ENUM),
        };
        g.arrays[k].enabled = on
    })
}
#[unsafe(no_mangle)]
extern "C" fn glEnableClientState(cap: u32) {
    client(cap, true)
}
#[unsafe(no_mangle)]
extern "C" fn glDisableClientState(cap: u32) {
    client(cap, false)
}
fn pointer(k: usize, n: i32, t: u32, stride: i32, p: *const u8) {
    with(|g| {
        if !(2..=4).contains(&n) || stride < 0 {
            return g.fail(VALUE);
        }
        if t != 0x1406 && !(k == 1 && t == 0x1401) {
            return g.fail(ENUM);
        }
        let k = if k == 2 { 2 + g.client } else { k };
        let bytes = t == 0x1401;
        let stride = if stride == 0 {
            n * if bytes { 1 } else { 4 }
        } else {
            stride
        };
        g.arrays[k] = Array {
            p,
            n: n as usize,
            stride: stride as usize,
            bytes,
            enabled: g.arrays[k].enabled,
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glVertexPointer(n: i32, t: u32, s: i32, p: *const u8) {
    pointer(0, n, t, s, p)
}
#[unsafe(no_mangle)]
extern "C" fn glColorPointer(n: i32, t: u32, s: i32, p: *const u8) {
    pointer(1, n, t, s, p)
}
#[unsafe(no_mangle)]
extern "C" fn glTexCoordPointer(n: i32, t: u32, s: i32, p: *const u8) {
    pointer(2, n, t, s, p)
}
#[unsafe(no_mangle)]
extern "C" fn glLockArraysEXT(first: i32, n: i32) {
    with(|g| {
        if first < 0 || n <= 0 {
            g.fail(VALUE)
        } else if g.locked {
            g.fail(INVALID)
        } else {
            g.locked = true
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glUnlockArraysEXT() {
    with(|g| {
        if !g.locked {
            g.fail(INVALID)
        } else {
            g.locked = false
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glArrayElement(i: i32) {
    with(|g| {
        if i >= 0 {
            g.element(i as usize)
        } else {
            g.fail(VALUE)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDrawElements(m: u32, n: i32, t: u32, indices: *const u8) {
    with(|g| {
        if shader::draw(g, m, 0, n, Some((t, indices as usize))) {
            return;
        }
        if shader::query(0x8895) != Some(0) {
            return g.fail(INVALID);
        }
        if n < 0 || indices.is_null() && n > 0 {
            return g.fail(VALUE);
        }
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if !matches!(t, 0x1401 | 0x1403 | 0x1405) {
            return g.fail(ENUM);
        }
        g.begin(m);
        if g.primitive == !0 {
            return;
        }
        for j in 0..n as usize {
            let i = unsafe {
                match t {
                    0x1401 => *indices.add(j) as usize,
                    0x1403 => indices.cast::<u16>().add(j).read_unaligned() as usize,
                    _ => indices.cast::<u32>().add(j).read_unaligned() as usize,
                }
            };
            g.element(i);
        }
        g.end()
    })
}

#[unsafe(no_mangle)]
extern "C" fn glDrawArrays(m: u32, first: i32, n: i32) {
    with(|g| {
        if shader::draw(g, m, first, n, None) {
            return;
        }
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if first < 0 || n < 0 {
            return g.fail(VALUE);
        }
        g.begin(m);
        if g.primitive == !0 {
            return;
        }
        for i in 0..n as usize {
            g.element(first as usize + i)
        }
        g.end()
    })
}
