use super::*;

const CUBE: u32 = 0x8513;
const FACES: core::ops::RangeInclusive<u32> = 0x8515..=0x851a;
const LEVELS: usize = 13;

fn image_index(target: u32, level: i32) -> usize {
    let face = if FACES.contains(&target) {
        target - *FACES.start()
    } else {
        0
    };
    face as usize * LEVELS + level as usize
}

#[derive(Clone, Copy)]
pub(super) struct Unit {
    pub enabled: bool,
    line: *mut Texture,
    cube: *mut Texture,
    volume: *mut Texture,
    pub texture: *mut Texture,
    pub(super) mode: u32,
}
impl Unit {
    pub(super) fn binding_id(&self, key: u32) -> i32 {
        let ptr = match key {
            0x8068 => self.line,
            0x8069 => self.texture,
            0x8514 => self.cube,
            _ => self.volume,
        };
        unsafe { ptr.as_ref() }.map_or(0, |t| t.id as i32)
    }
    fn binding(&self, target: u32) -> *mut Texture {
        match target {
            0xde0 => self.line,
            0xde1 => self.texture,
            0x806f => self.volume,
            CUBE | 0x8515..=0x851a => self.cube,
            _ => null_mut(),
        }
    }
    pub const NEW: Self = Self {
        enabled: false,
        line: null_mut(),
        cube: null_mut(),
        volume: null_mut(),
        texture: null_mut(),
        mode: 0x2100,
    };
}
#[derive(Clone, Copy)]
struct Level {
    layers: i32,
    compressed: usize,
    internal: i32,
    depth: bool,
    width: i32,
    height: i32,
    data: *mut u32,
    opaque: bool,
}
const EMPTY: Level = Level {
    layers: 1,
    compressed: 0,
    internal: 0x1908,
    width: 0,
    height: 0,
    data: null_mut(),
    depth: false,
    opaque: false,
};
pub(super) struct Texture {
    target: u32,
    pub(super) id: u32,
    next: *mut Texture,
    levels: &'static mut [Level],
    wrap_r: i32,
    pub(super) wrap: [i32; 2],
    pub(super) min: u32,
    pub(super) mag: u32,
    compare: bool,
}
impl Texture {
    pub(super) fn sampleable(&self, shadow: bool) -> bool {
        self.compare == shadow
            && (!shadow
                || self.levels[0].depth
                    && self.min == self.mag
                    && matches!(self.min, 0x2600 | 0x2601))
    }
}
impl Context {
    fn find(&self, id: u32) -> *mut Texture {
        let mut p = self.textures;
        unsafe {
            while !p.is_null() && (*p).id != id {
                p = (*p).next
            }
        }
        p
    }
    fn delete(&mut self, id: u32) {
        if self.accelerated() {
            commands::send(&[7, id])
        }
        let mut link = &raw mut self.textures;
        unsafe {
            while !(*link).is_null() {
                let p = *link;
                if (*p).id == id {
                    for u in &mut self.units {
                        if u.cube == p {
                            u.cube = null_mut()
                        }
                        if u.volume == p {
                            u.volume = null_mut()
                        }
                        if u.line == p {
                            u.line = null_mut()
                        }
                        if u.texture == p {
                            u.texture = null_mut()
                        }
                    }
                    *link = (*p).next;
                    let levels = core::mem::take(&mut (*p).levels);
                    for l in levels.iter() {
                        free(l.data.cast())
                    }
                    free(levels.as_mut_ptr().cast());
                    free(p.cast());
                    return;
                }
                link = &raw mut (*p).next;
            }
        }
    }
    pub(super) fn delete_all(&mut self) {
        while !self.textures.is_null() {
            self.delete(unsafe { (*self.textures).id })
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn glGenTextures(n: i32, out: *mut u32) {
    with(|g| {
        if n < 0 || out.is_null() {
            return g.fail(VALUE);
        }
        for i in 0..n as usize {
            while !g.find(g.next).is_null() {
                g.next = g.next.wrapping_add(1).max(1)
            }
            unsafe { *out.add(i) = g.next }
            g.next = g.next.wrapping_add(1).max(1);
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteTextures(n: i32, ids: *const u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if n < 0 || ids.is_null() {
            return g.fail(VALUE);
        }
        for i in 0..n as usize {
            let id = unsafe { *ids.add(i) };
            if id != 0 {
                let bound = g.targets.bound;
                let active = g.attachment() == id || g.targets.depth_tex[bound] == id;
                if active {
                    g.restore_screen()
                }
                for slot in &mut g.targets.slots {
                    if *slot == Some(id) {
                        *slot = Some(0)
                    }
                }
                for d in &mut g.targets.depth_tex {
                    if *d == id {
                        *d = 0
                    }
                }
                for c in &mut g.targets.second {
                    if *c == id {
                        *c = 0
                    }
                }
                g.delete(id);
                if active {
                    g.target(bound)
                }
            }
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBindTexture(target: u32, id: u32) {
    with(|g| unsafe {
        let mut p = g.find(id);
        let unit = &mut g.units[g.active];
        let slot = match target {
            0xde0 => &mut unit.line,
            0xde1 => &mut unit.texture,
            0x806f => &mut unit.volume,
            CUBE => &mut unit.cube,
            _ => return g.fail(ENUM),
        };
        if id == 0 {
            *slot = null_mut();
            return;
        }
        if p.is_null() {
            p = calloc(1, size_of::<Texture>()).cast();
            if p.is_null() {
                return g.fail(OUT);
            }
            let count = if target == CUBE { 6 * LEVELS } else { LEVELS };
            let ptr = calloc(count, size_of::<Level>()).cast::<Level>();
            if ptr.is_null() {
                free(p.cast());
                return g.fail(OUT);
            }
            let levels = core::slice::from_raw_parts_mut(ptr, count);
            levels.fill(EMPTY);
            p.write(Texture {
                target,
                id,
                next: g.textures,
                levels,
                wrap_r: 0x2901,
                wrap: [0x2901; 2],
                min: 0x2702,
                mag: 0x2601,
                compare: false,
            });
            g.textures = p;
        }
        if (*p).target != target {
            return g.fail(INVALID);
        }
        *slot = p;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGenerateMipmap(target: u32) {
    with(|g| unsafe {
        if !matches!(target, 0xde1 | CUBE) {
            return g.fail(ENUM);
        }
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        let Some(t) = g.units[g.active].binding(target).as_mut() else {
            return g.fail(INVALID);
        };
        let base = t.levels[0];
        for src in t.levels.iter().step_by(LEVELS) {
            if src.width != base.width
                || src.height != base.height
                || src.internal != base.internal
                || src.compressed != 0
                || src.width == 0
                || src.height == 0
            {
                return g.fail(INVALID);
            }
        }
        for chain in t.levels.chunks_exact_mut(LEVELS) {
            let mut src = chain[0];
            for (i, dst) in chain.iter_mut().enumerate().skip(1) {
                if src.width == 1 && src.height == 1 {
                    break;
                }
                let width = (src.width / 2).max(1);
                let height = (src.height / 2).max(1);
                let data = calloc((width * height) as usize, 4).cast::<u32>();
                if data.is_null() {
                    return g.fail(OUT);
                }
                for y in 0..height {
                    for x in 0..width {
                        let uv = [
                            (x as f32 + 0.5) / width as f32,
                            (y as f32 + 0.5) / height as f32,
                        ];
                        let color = sample(src, uv, [false; 2], true);
                        *data.add((y * width + x) as usize) = if src.depth {
                            color[0].to_bits()
                        } else {
                            pack(color)
                        };
                    }
                }
                free(dst.data.cast());
                *dst = Level {
                    width,
                    height,
                    data,
                    ..src
                };
                if target == 0xde1 && g.accelerated() {
                    send_level(t.id, i as i32, dst);
                }
                src = *dst;
            }
        }
    })
}

fn texture_parameter(target: u32, key: u32) -> i32 {
    let mut value = 0;
    with(|g| {
        if !matches!(target, 0xde0 | 0xde1 | 0x806f | CUBE) {
            return g.fail(ENUM);
        }
        let Some(t) = (unsafe { g.units[g.active].binding(target).as_ref() }) else {
            return g.fail(INVALID);
        };
        value = match key {
            0x884c => {
                if t.compare {
                    0x884e
                } else {
                    0
                }
            }
            0x884d => 0x203,
            0x2800 => t.mag as i32,
            0x2801 => t.min as i32,
            0x8072 => t.wrap_r,
            0x2802 | 0x2803 => t.wrap[(key - 0x2802) as usize],
            _ => return g.fail(ENUM),
        };
    });
    value
}
#[unsafe(no_mangle)]
extern "C" fn glGetTexParameteriv(t: u32, k: u32, p: *mut i32) {
    unsafe { *p = texture_parameter(t, k) }
}
#[unsafe(no_mangle)]
extern "C" fn glGetTexParameterfv(t: u32, k: u32, p: *mut f32) {
    unsafe { *p = texture_parameter(t, k) as f32 }
}
#[unsafe(no_mangle)]
extern "C" fn glTexParameterfv(t: u32, k: u32, p: *const f32) {
    glTexParameterf(t, k, unsafe { *p })
}
fn level_info(target: u32, level: i32, key: u32) -> i32 {
    let mut value = 0;
    with(|g| {
        if !matches!(target, 0xde0 | 0xde1 | 0x806f | 0x8515..=0x851a) {
            return g.fail(ENUM);
        }
        if !(0..=12).contains(&level) {
            return g.fail(VALUE);
        }
        let l = unsafe { g.units[g.active].binding(target).as_ref() }
            .map_or(EMPTY, |t| t.levels[image_index(target, level)]);
        value = match key {
            0x8071 => l.layers,
            0x1000 => l.width,
            0x1001 => l.height,
            0x1003 => l.internal,
            0x86a1 => (l.compressed != 0) as i32,
            0x86a0 if l.compressed != 0 => l.compressed as i32,
            0x1005 => 0,
            _ => return g.fail(ENUM),
        };
    });
    value
}
#[unsafe(no_mangle)]
extern "C" fn glGetTexLevelParameteriv(t: u32, l: i32, k: u32, p: *mut i32) {
    unsafe { *p = level_info(t, l, k) }
}
#[unsafe(no_mangle)]
extern "C" fn glGetTexLevelParameterfv(t: u32, l: i32, k: u32, p: *mut f32) {
    unsafe { *p = level_info(t, l, k) as f32 }
}
#[unsafe(no_mangle)]
extern "C" fn glGetTexImage(target: u32, level: i32, format: u32, ty: u32, dst: *mut u8) {
    with(|g| {
        if !matches!(target, 0xde0 | 0xde1 | 0x806f | 0x8515..=0x851a) {
            return g.fail(ENUM);
        }
        if !(0..=12).contains(&level) {
            return g.fail(VALUE);
        }
        let Some(t) = (unsafe { g.units[g.active].binding(target).as_ref() }) else {
            return g.fail(INVALID);
        };
        let l = t.levels[image_index(target, level)];
        if l.width == 0 || l.height == 0 {
            return;
        }
        if l.depth != (format == 0x1902) {
            return g.fail(INVALID);
        }
        if !matches!((format, ty), (0x1908 | 0x80e1, 0x1401) | (0x1902, 0x1406)) {
            return g.fail(ENUM);
        }
        let row = l.width as usize * 4;
        let stride = row.next_multiple_of(g.pack_alignment);
        let size = ((l.height * l.layers) as usize - 1) * stride + row;
        let dst = match shader::pack_destination(dst, size) {
            Ok(p) => p,
            Err(e) => return g.fail(e),
        };
        for y in 0..(l.height * l.layers) as usize {
            for x in 0..l.width as usize {
                unsafe {
                    let mut bytes = (*l.data.add(y * l.width as usize + x)).to_le_bytes();
                    if format == 0x1908 {
                        bytes.swap(0, 2);
                    }
                    dst.add(y * stride + x * 4).cast::<[u8; 4]>().write(bytes);
                }
            }
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glTexParameteri(target: u32, name: u32, param: i32) {
    with(|g| {
        if !matches!(target, 0xde0 | 0xde1 | 0x806f | CUBE) {
            return g.fail(ENUM);
        }
        let Some(t) = (unsafe { g.units[g.active].binding(target).as_mut() }) else {
            return g.fail(INVALID);
        };
        match name {
            0x884c if matches!(param, 0 | 0x884e) => t.compare = param != 0,
            0x884d if param == 0x203 => (),
            0x2800 if matches!(param, 0x2600 | 0x2601) => t.mag = param as u32,
            0x2801 if matches!(param, 0x2600 | 0x2601 | 0x2700..=0x2703) => t.min = param as u32,
            0x8072 if matches!(param, 0x2900 | 0x2901 | 0x812f) => t.wrap_r = param,
            0x2802 | 0x2803 if matches!(param, 0x2900 | 0x2901 | 0x812f) => {
                t.wrap[(name - 0x2802) as usize] = param
            }
            _ => g.fail(ENUM),
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glTexParameterf(t: u32, p: u32, v: f32) {
    glTexParameteri(t, p, v as i32)
}
#[unsafe(no_mangle)]
extern "C" fn glTexEnvf(target: u32, name: u32, v: f32) {
    with(|g| {
        if target == 0x2300
            && name == 0x2200
            && matches!(v as u32, 0x2100 | 0x2101 | 0x1e01 | 0x104)
        {
            g.units[g.active].mode = v as u32
        } else {
            g.fail(ENUM)
        }
    })
}
fn upload(
    target: u32,
    level: i32,
    rect: [i32; 4],
    fmt: u32,
    ty: u32,
    src: *const u8,
    replace: Option<i32>,
    tight: bool,
    [z, d]: [i32; 2],
) {
    with(|g| unsafe {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        let depth = fmt == 0x1902;
        if !matches!(target, 0xde0 | 0xde1 | 0x806f | 0x8515..=0x851a)
            || !(depth && matches!(ty, 0x1403 | 0x1405 | 0x1406)
                || matches!(fmt, 0x1907 | 0x1908 | 0x80e0 | 0x80e1) && ty == 0x1401)
        {
            return g.fail(ENUM);
        }
        let [x, y, w, h] = rect;
        if FACES.contains(&target) && replace.is_some() && w != h
            || z < 0
            || d <= 0
            || d > 4096
            || w as i64 * h as i64 > 16777216 / d as i64
            || !(0..=12).contains(&level)
            || x < 0
            || y < 0
            || w < 0
            || h < 0
            || w > 4096 >> level
            || h > 4096 >> level
        {
            return g.fail(VALUE);
        }
        let Some(t) = g.units[g.active].binding(target).as_mut() else {
            return g.fail(INVALID);
        };
        let dst = &mut t.levels[image_index(target, level)];
        let bound = g.targets.bound;
        let active = level == 0
            && t.id != 0
            && (g.targets.slots[bound] == Some(t.id) || g.targets.depth_tex[bound] == t.id);
        if replace.is_some() && active && target != 0xde1
            || replace.is_none() && (dst.compressed != 0 || z > dst.layers - d)
        {
            return g.fail(INVALID);
        }
        if replace.is_some_and(|f| matches!(f, 0x1902 | 0x81a5..=0x81a7 | 0x8cac) != depth)
            || replace.is_none() && dst.depth != depth
        {
            return g.fail(INVALID);
        }
        if let Some(internal) = replace {
            let data = calloc((w * h * d) as usize, 4);
            if data.is_null() && w != 0 && h != 0 {
                return g.fail(OUT);
            }
            free(dst.data.cast());
            *dst = Level {
                layers: d,
                compressed: 0,
                internal,
                width: w,
                height: h,
                data: data.cast(),
                depth,
                opaque: matches!(internal, 3 | 0x1907 | 0x8050 | 0x8051),
            };
            if active {
                if g.targets.depth_tex[bound] == t.id {
                    g.depth = dst.data.cast()
                }
                if g.targets.slots[bound] == Some(t.id) {
                    g.pixels = dst.data
                }
                if g.targets.slots[bound] == Some(t.id) || g.targets.slots[bound] == Some(0) {
                    g.width = w as usize;
                    g.height = h as usize;
                }
            }
            if src.is_null() {
                if target == 0xde1 && g.accelerated() {
                    send_level(t.id, level, dst)
                }
                return;
            }
        }
        if src.is_null() || x > dst.width - w || y > dst.height - h {
            return g.fail(VALUE);
        }
        let bytes = if depth {
            if ty == 0x1403 { 2 } else { 4 }
        } else if matches!(fmt, 0x1908 | 0x80e1) {
            4
        } else {
            3
        };
        let stride =
            (w as usize * bytes).next_multiple_of(if tight { 1 } else { g.unpack_alignment });
        for row in 0..h * d {
            let j = row % h + (z + row / h) * dst.height;
            for i in 0..w {
                let p = src.add(row as usize * stride + i as usize * bytes);
                if depth {
                    let z = match ty {
                        0x1403 => p.cast::<u16>().read_unaligned() as f32 / 65535.,
                        0x1405 => p.cast::<u32>().read_unaligned() as f32 / u32::MAX as f32,
                        _ => p.cast::<f32>().read_unaligned().clamp(0., 1.),
                    };
                    *dst.data.add(((j + y) * dst.width + x + i) as usize) = z.to_bits();
                    continue;
                }
                let a = if bytes == 3 || dst.opaque {
                    255
                } else {
                    *p.add(3)
                };
                let (r, b) = if matches!(fmt, 0x80e0 | 0x80e1) {
                    (*p.add(2), *p)
                } else {
                    (*p, *p.add(2))
                };
                *dst.data.add(((j + y) * dst.width + x + i) as usize) =
                    u32::from_be_bytes([a, r, *p.add(1), b]);
            }
        }
        if target == 0xde1 && g.accelerated() {
            send_level(t.id, level, dst)
        }
    })
}
unsafe fn send_level(id: u32, level: i32, dst: &Level) {
    if dst.width <= 0 || dst.height <= 0 {
        return;
    }
    commands::send(&[5, id, dst.width as u32, dst.height as u32, level as u32]);
    for chunk in unsafe { core::slice::from_raw_parts(dst.data, (dst.width * dst.height) as usize) }
        .chunks(1000)
    {
        if dst.depth {
            let mut red = [0; 1000];
            for (out, z) in red.iter_mut().zip(chunk) {
                *out = pack([f32::from_bits(*z), 0., 0., 1.])
            }
            commands::upload(&red[..chunk.len()])
        } else {
            commands::upload(chunk)
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn glTexImage2D(
    t: u32,
    l: i32,
    internal: i32,
    w: i32,
    h: i32,
    b: i32,
    f: u32,
    ty: u32,
    p: *const u8,
) {
    if b != 0 {
        with(|g| g.fail(VALUE));
        return;
    }
    if t != 0xde1 && !FACES.contains(&t) {
        return with(|g| g.fail(ENUM));
    }
    upload(t, l, [0, 0, w, h], f, ty, p, Some(internal), false, [0, 1])
}
#[unsafe(no_mangle)]
extern "C" fn glTexSubImage2D(
    t: u32,
    l: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    f: u32,
    ty: u32,
    p: *const u8,
) {
    if t != 0xde1 && !FACES.contains(&t) {
        return with(|g| g.fail(ENUM));
    }
    upload(t, l, [x, y, w, h], f, ty, p, None, false, [0, 1])
}
#[unsafe(no_mangle)]
extern "C" fn glActiveTextureARB(u: u32) {
    with(|g| {
        if (0x84c0..0x84c0 + TEXTURE_SLOTS as u32).contains(&u) {
            g.active = (u - 0x84c0) as usize
        } else {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glClientActiveTextureARB(u: u32) {
    with(|g| {
        if (0x84c0..=0x84c1).contains(&u) {
            g.client = (u - 0x84c0) as usize
        } else {
            g.fail(ENUM)
        }
    })
}

impl Unit {
    // Estimate one mip level per primitive from the footprint in texture space.
    pub fn level(self, dx: [f32; 2], dy: [f32; 2]) -> usize {
        if !self.enabled {
            return 0;
        }
        let Some(t) = (unsafe { self.texture.as_ref() }) else {
            return 0;
        };
        let base = t.levels[0];
        let rho = (dx[0].abs().max(dy[0].abs()) * base.width as f32)
            .max(dx[1].abs().max(dy[1].abs()) * base.height as f32);
        if rho <= 1. {
            return 0;
        }
        let mut l = if t.min < 0x2700 {
            0
        } else {
            (libm::log2f(rho) + 0.5) as usize
        };
        l = l.min(12);
        while l > 0 && t.levels[l].data.is_null() {
            l -= 1
        }
        l + 1
    }
    pub fn visibility(self, uv: V) -> f32 {
        let t = unsafe { &*self.texture };
        filtered(
            t.levels[0],
            [uv[0], uv[1]],
            t.wrap.map(|x| x == 0x2901),
            t.mag == 0x2601,
            Some(uv[2]),
        )[0]
    }
    pub fn apply(self, c: V, uv: [f32; 2], level: usize) -> V {
        let Some(t) = (unsafe { self.texture.as_ref() }) else {
            return c;
        };
        let l = t.levels[level.saturating_sub(1)];
        if l.width == 0 || l.height == 0 {
            return c;
        }
        let linear = (if level == 0 { t.mag } else { t.min }) & 1 != 0;
        let a = sample(l, uv, t.wrap.map(|x| x == 0x2901), linear);
        core::array::from_fn(|i| match self.mode {
            0x1e01 => {
                if i == 3 && l.opaque {
                    c[i]
                } else {
                    a[i]
                }
            }
            0x2101 => {
                if i == 3 {
                    c[i]
                } else {
                    c[i] * (1. - a[3]) + a[i] * a[3]
                }
            }
            0x104 if i < 3 => (c[i] + a[i]).min(1.),
            _ => c[i] * a[i],
        })
    }
}

#[unsafe(no_mangle)]
extern "C" fn glActiveTexture(unit: u32) {
    glActiveTextureARB(unit)
}

// Offscreen color targets use the existing texture storage and rasterizer.
// Publish a changed level to the display GPU when switching targets.
#[derive(Default)]
pub(super) struct Targets {
    layer: [usize; 17],
    frame_live: [bool; 17],
    render_live: [bool; 17],
    pub read: usize,
    depth_tex: [u32; 17],
    second: [u32; 17],
    pub read_second: [bool; 17],
    pub outputs: [Option<[u32; 2]>; 17],

    pub no_read: [bool; 17],
    pub bound: usize,
    slots: [Option<u32>; 17],
    buffers: [Option<Renderbuffer>; 17],
    aux: [[usize; 2]; 17],
    pub render: usize,
    saved: (*mut f32, *mut u8),
    screen: Option<(usize, usize, *mut u32, bool)>,
    dirty: bool,
}
impl Context {
    pub(super) fn accelerated(&self) -> bool {
        self.targets.screen.map_or(self.gpu, |s| s.3)
    }
    pub(super) fn writable(&mut self) -> bool {
        if self.targets.bound == 0 {
            return true;
        }
        if !self.complete() {
            self.fail(0x506);
            return false;
        }
        self.targets.dirty = true;
        true
    }
    fn attachment(&self) -> u32 {
        self.targets.slots[self.targets.bound].unwrap_or(0)
    }
    pub(super) fn restore_screen(&mut self) {
        if let Some((w, h, data, gpu)) = self.targets.screen.take() {
            (self.depth, self.stencil) = self.targets.saved;
            self.width = w;
            self.height = h;
            self.pixels = data;
            self.gpu = gpu;
            if gpu && self.targets.dirty {
                for id in [
                    self.attachment(),
                    self.targets.second[self.targets.bound],
                    self.targets.depth_tex[self.targets.bound],
                ] {
                    if id == 0 {
                        continue;
                    }
                    unsafe {
                        if let Some(t) = self.find(id).as_ref()
                            && t.target == 0xde1
                        {
                            send_level(id, 0, &t.levels[0])
                        }
                    }
                }
            }
            self.targets.dirty = false;
        }
        self.targets.bound = 0;
    }
    pub(super) fn read_target(&mut self, f: impl FnOnce(&mut Self)) {
        if self.primitive != !0 {
            return self.fail(INVALID);
        }
        let draw = self.targets.bound;
        let read = self.targets.read;
        if draw != read {
            self.restore_screen();
            self.target(read)
        }
        f(self);
        if draw != read {
            self.restore_screen();
            self.target(draw)
        }
    }
    fn target(&mut self, id: usize) {
        if id == 0 {
            return;
        }
        self.targets.screen = Some((self.width, self.height, self.pixels, self.gpu));
        self.targets.saved = (self.depth, self.stencil);
        self.targets.bound = id;
        self.refresh_aux();
        let color = self.level(self.attachment());
        let level = if self.attachment() == 0 {
            self.level(self.targets.depth_tex[id])
        } else {
            color
        };
        self.gpu = false;
        self.width = level.width as usize;
        self.height = level.height as usize;
        self.pixels = color.data;
    }
}
fn framebuffer(target: u32, f: impl FnOnce(&mut Context)) {
    with(|g| {
        if !matches!(target, 0x8d40 | 0x8ca8 | 0x8ca9) {
            g.fail(ENUM)
        } else if g.primitive != !0 {
            g.fail(INVALID)
        } else if target == 0x8ca8 {
            g.read_target(f)
        } else {
            f(g)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGenFramebuffers(n: i32, ids: *mut u32) {
    framebuffer(0x8d40, |g| generate(g, n, ids, |g| &mut g.targets.slots))
}
fn generate<T: Default>(
    g: &mut Context,
    n: i32,
    ids: *mut u32,
    get: impl FnOnce(&mut Context) -> &mut [Option<T>],
) {
    if n < 0 || n > 0 && ids.is_null() {
        return g.fail(VALUE);
    }
    let slots = &mut get(g)[1..];
    if slots.iter().filter(|s| s.is_none()).count() < n as usize {
        return g.fail(OUT);
    }
    for (i, (index, slot)) in slots
        .iter_mut()
        .enumerate()
        .filter(|(_, s)| s.is_none())
        .take(n as usize)
        .enumerate()
    {
        *slot = Some(T::default());
        unsafe { *ids.add(i) = index as u32 + 1 }
    }
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteFramebuffers(n: i32, ids: *const u32) {
    framebuffer(0x8d40, |g| {
        if n < 0 || n > 0 && ids.is_null() {
            return g.fail(VALUE);
        }
        for i in 0..n as usize {
            let id = unsafe { *ids.add(i) } as usize;
            if id == g.targets.read {
                g.targets.read = 0
            }
            if id == g.targets.bound {
                g.restore_screen()
            }
            if let Some(slot) = g.targets.slots.get_mut(id) {
                *slot = None;
                g.targets.frame_live[id] = false;
                g.targets.aux[id] = [0; 2];
                g.targets.depth_tex[id] = 0;
                g.targets.outputs[id] = None;
                g.targets.second[id] = 0;
                g.targets.read_second[id] = false;
                g.targets.no_read[id] = false;
            }
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glBindFramebuffer(target: u32, id: u32) {
    framebuffer(0x8d40, |g| {
        let id = id as usize;
        if id != 0 && !g.targets.slots.get(id).is_some_and(Option::is_some) {
            return g.fail(INVALID);
        }
        if !matches!(target, 0x8ca8 | 0x8ca9 | 0x8d40) {
            return g.fail(ENUM);
        }
        g.targets.frame_live[id] = id != 0;
        match target {
            0x8ca8 => {
                g.targets.read = id;
                return;
            }
            0x8ca9 => (),
            0x8d40 => g.targets.read = id,
            _ => return g.fail(ENUM),
        }
        g.restore_screen();
        g.target(id);
    })
}
#[unsafe(no_mangle)]
extern "C" fn glFramebufferTexture2D(
    target: u32,
    attachment: u32,
    kind: u32,
    texture: u32,
    level: i32,
) {
    if kind != 0xde1 {
        return with(|g| g.fail(ENUM));
    }
    attach(target, attachment, kind, texture, level, 0)
}
fn attach(target: u32, attachment: u32, kind: u32, texture: u32, level: i32, layer: i32) {
    framebuffer(target, |g| {
        let id = g.targets.bound;
        if !matches!(attachment, 0x8ce0 | 0x8ce1 | 0x8d00) || kind != 0xde1 && attachment != 0x8ce0
        {
            return g.fail(ENUM);
        }
        if level != 0 {
            return g.fail(VALUE);
        }
        if id == 0 || texture != 0 && g.find(texture).is_null() {
            return g.fail(INVALID);
        }
        if texture != 0 {
            let t = unsafe { &*g.find(texture) };
            if t.target != kind {
                return g.fail(INVALID);
            }
            if layer < 0 || layer >= t.levels[0].layers {
                return g.fail(VALUE);
            }
        }
        g.restore_screen();
        if attachment == 0x8ce0 {
            g.targets.layer[id] = layer as usize
        }
        if attachment == 0x8d00 {
            g.targets.depth_tex[id] = texture;
            g.targets.aux[id][0] = 0
        } else {
            if attachment == 0x8ce1 {
                g.targets.second[id] = texture
            } else {
                g.targets.slots[id] = Some(texture)
            }
        }
        g.target(id);
    })
}
#[unsafe(no_mangle)]
extern "C" fn glCheckFramebufferStatus(target: u32) -> u32 {
    let mut status = 0;
    framebuffer(target, |g| {
        status = if g.targets.bound != 0
            && g.targets.second[g.targets.bound] == 0
            && g.attachment() == 0
            && g.targets.depth_tex[g.targets.bound] == 0
            && g.targets.aux[g.targets.bound] == [0; 2]
        {
            0x8cd7
        } else if !g.complete() {
            0x8cd6
        } else {
            0x8cd5
        }
    });
    status
}

#[derive(Default)]
struct Renderbuffer {
    width: usize,
    height: usize,
    format: u32,
    data: *mut u8,
}
impl Drop for Renderbuffer {
    fn drop(&mut self) {
        unsafe { free(self.data) }
    }
}
impl Context {
    fn level(&self, id: u32) -> Level {
        if id == 0 {
            return EMPTY;
        }
        unsafe {
            let Some(t) = self.find(id).as_ref() else {
                return EMPTY;
            };
            let mut l = t.levels[0];
            if t.target == 0x806f {
                let layer = self.targets.layer[self.targets.bound];
                if layer >= l.layers as usize || l.data.is_null() {
                    return EMPTY;
                }
                l.data = l.data.add(layer * (l.width * l.height) as usize);
            }
            l
        }
    }
    pub(super) fn colors(&self) -> [u32; 2] {
        self.targets.outputs[self.targets.bound].unwrap_or([0x8ce0, 0])
    }
    fn color(&self, mode: u32) -> *mut u32 {
        match mode {
            0x8ce0 => self.pixels,
            0x8ce1 => self.level(self.targets.second[self.targets.bound]).data,
            _ => null_mut(),
        }
    }
    pub(super) fn outputs(&self) -> [*mut u32; 2] {
        self.colors().map(|mode| self.color(mode))
    }
    pub(super) fn source(&self) -> *mut u32 {
        let i = self.targets.bound;
        if self.targets.no_read[i] {
            return null_mut();
        }
        self.color(if self.targets.read_second[i] {
            0x8ce1
        } else {
            0x8ce0
        })
    }
    fn refresh_aux(&mut self) {
        let i = self.targets.bound;
        if i == 0 {
            return;
        }
        let [d, s] = self.targets.aux[i];
        self.depth = self.targets.buffers[d]
            .as_ref()
            .map_or(null_mut(), |b| b.data.cast());
        if self.targets.depth_tex[i] != 0 {
            self.depth = self.level(self.targets.depth_tex[i]).data.cast()
        }
        self.stencil = self.targets.buffers[s].as_ref().map_or(null_mut(), |b| {
            b.data.wrapping_add(if b.format == 0x88f0 {
                4 * b.width * b.height
            } else {
                0
            })
        });
    }
    pub(super) fn complete(&self) -> bool {
        let i = self.targets.bound;
        if i == 0 {
            return true;
        }
        if self.width == 0 || self.height == 0 {
            return false;
        }
        if self.attachment() == 0 {
            if self.colors() != [0, 0] || !self.targets.no_read[i] || self.targets.depth_tex[i] == 0
            {
                return false;
            }
        } else if self.level(self.attachment()).depth
            || self.level(self.attachment()).compressed != 0
        {
            return false;
        }
        let second = self.targets.second[i];
        if second != 0 {
            let l = self.level(second);
            if l.depth
                || l.compressed != 0
                || l.width as usize != self.width
                || l.height as usize != self.height
                || second == self.attachment()
            {
                return false;
            }
        } else if self.colors().contains(&0x8ce1) || self.targets.read_second[i] {
            return false;
        }
        if self.targets.depth_tex[i] != 0 {
            let z = self.level(self.targets.depth_tex[i]);
            if !z.depth || z.width as usize != self.width || z.height as usize != self.height {
                return false;
            }
        }
        for (plane, id) in self.targets.aux[i].iter().copied().enumerate() {
            if id == 0 {
                continue;
            }
            let Some(b) = &self.targets.buffers[id] else {
                return false;
            };
            if b.width != self.width
                || b.height != self.height
                || b.data.is_null()
                || (plane == 0 && b.format == 0x8d48)
                || (plane == 1 && !matches!(b.format, 0x88f0 | 0x8d48))
            {
                return false;
            }
        }
        true
    }
}
#[unsafe(no_mangle)]
extern "C" fn glGenRenderbuffers(n: i32, ids: *mut u32) {
    framebuffer(0x8d40, |g| generate(g, n, ids, |g| &mut g.targets.buffers))
}
#[unsafe(no_mangle)]
extern "C" fn glBindRenderbuffer(target: u32, id: u32) {
    framebuffer(0x8d40, |g| {
        if target != 0x8d41 {
            return g.fail(ENUM);
        }
        if id != 0
            && !g
                .targets
                .buffers
                .get(id as usize)
                .is_some_and(Option::is_some)
        {
            return g.fail(INVALID);
        }
        g.targets.render = id as usize;
        g.targets.render_live[id as usize] = id != 0;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glRenderbufferStorage(target: u32, format: u32, w: i32, h: i32) {
    framebuffer(0x8d40, |g| {
        if target != 0x8d41 {
            return g.fail(ENUM);
        }
        if !(0..=4096).contains(&w) || !(0..=4096).contains(&h) {
            return g.fail(VALUE);
        }
        let bytes = match format {
            0x81a5..=0x81a7 | 0x8cac => 4,
            0x88f0 => 5,
            0x8d48 => 1,
            _ => return g.fail(ENUM),
        };
        let Some(b) = &mut g.targets.buffers[g.targets.render] else {
            return g.fail(INVALID);
        };
        let data = unsafe { calloc((w * h) as usize, bytes) };
        if data.is_null() && w * h != 0 {
            return g.fail(OUT);
        }
        *b = Renderbuffer {
            width: w as usize,
            height: h as usize,
            format,
            data,
        };
        g.refresh_aux();
    })
}
#[unsafe(no_mangle)]
extern "C" fn glFramebufferRenderbuffer(target: u32, attachment: u32, kind: u32, id: u32) {
    framebuffer(target, |g| {
        if kind != 0x8d41 {
            return g.fail(ENUM);
        }
        let i = g.targets.bound;
        let id = id as usize;
        if i == 0 || id != 0 && !g.targets.buffers.get(id).is_some_and(Option::is_some) {
            return g.fail(INVALID);
        }
        if matches!(attachment, 0x8d00 | 0x821a) {
            g.targets.depth_tex[i] = 0
        }
        let planes = &mut g.targets.aux[i];
        match attachment {
            0x8d00 => planes[0] = id,
            0x8d20 => planes[1] = id,
            0x821a => *planes = [id; 2],
            _ => return g.fail(ENUM),
        }
        g.refresh_aux();
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteRenderbuffers(n: i32, ids: *const u32) {
    framebuffer(0x8d40, |g| {
        if n < 0 || n > 0 && ids.is_null() {
            return g.fail(VALUE);
        }
        for i in 0..n as usize {
            let id = unsafe { *ids.add(i) } as usize;
            if let Some(b) = g.targets.buffers.get_mut(id) {
                *b = None;
                g.targets.render_live[id] = false;
                if g.targets.render == id {
                    g.targets.render = 0
                }
                for plane in g.targets.aux.iter_mut().flatten() {
                    if *plane == id {
                        *plane = 0
                    }
                }
            }
        }
        g.refresh_aux();
    })
}

fn sample(l: Level, uv: [f32; 2], repeat: [bool; 2], linear: bool) -> V {
    filtered(l, uv, repeat, linear, None)
}
fn filtered(l: Level, uv: [f32; 2], repeat: [bool; 2], linear: bool, reference: Option<f32>) -> V {
    let axis = |v: f32, n: i32, repeat: bool| {
        let v = if repeat {
            v - libm::floorf(v)
        } else {
            v.clamp(0., 1.)
        };
        let x = v * n as f32 - if linear { 0.5 } else { 0. };
        let i = libm::floorf(x) as i32;
        let at = |j: i32| {
            if repeat {
                // Wrapped coordinates put both samples within one texel of the image.
                if j < 0 {
                    n - 1
                } else if j >= n {
                    j - n
                } else {
                    j
                }
            } else {
                j.clamp(0, n - 1)
            }
        };
        (at(i), at(i + 1), x - i as f32)
    };
    let (x, x1, u) = axis(uv[0], l.width, repeat[0]);
    let (y, y1, v) = axis(uv[1], l.height, repeat[1]);
    let fetch = |i: i32, j: i32| {
        let v = unsafe { *l.data.add((j * l.width + i) as usize) };
        if l.depth {
            let depth = f32::from_bits(v);
            if let Some(z) = reference {
                [(z <= depth) as u8 as f32; 4]
            } else {
                [depth, 0., 0., 1.]
            }
        } else {
            unpack(v)
        }
    };
    let mut a = fetch(x, y);
    if linear {
        let b = fetch(x1, y);
        let d = fetch(x, y1);
        let e = fetch(x1, y1);
        for i in 0..4 {
            a[i] = (a[i] * (1. - u) + b[i] * u) * (1. - v) + (d[i] * (1. - u) + e[i] * u) * v
        }
    }
    a
}

// Snapshot first so overlapping copies and inverted rectangles need no special path.
#[unsafe(no_mangle)]
extern "C" fn glBlitFramebuffer(
    sx: i32,
    sy: i32,
    ex: i32,
    ey: i32,
    dx: i32,
    dy: i32,
    fx: i32,
    fy: i32,
    mask: u32,
    filter: u32,
) {
    with(|g| {
        if g.primitive != !0 || g.gpu {
            return g.fail(INVALID);
        }
        if !matches!(filter, 0x2600 | 0x2601) {
            return g.fail(ENUM);
        }
        if mask == 0 || sx == ex || sy == ey || dx == fx || dy == fy {
            return;
        }
        if mask != 0x4000 {
            return g.fail(INVALID);
        }
        if !g.writable() {
            return;
        }
        let outputs = g.outputs();
        if outputs.iter().all(|p| p.is_null()) {
            return g.fail(INVALID);
        }
        let w = sx.abs_diff(ex) as usize;
        let h = sy.abs_diff(ey) as usize;
        let mut data = null_mut::<u32>();
        g.read_target(|src| {
            if !src.complete() {
                return src.fail(0x506);
            }
            let source = src.source();
            if source.is_null() {
                return src.fail(INVALID);
            }
            if sx.min(ex) < 0
                || sy.min(ey) < 0
                || sx.max(ex) as usize > src.width
                || sy.max(ey) as usize > src.height
            {
                return src.fail(VALUE);
            }
            data = unsafe { calloc(w * h, 4).cast() };
            if data.is_null() {
                return src.fail(OUT);
            }
            for y in 0..h {
                let start = src.index(sx.min(ex) as usize, sy.min(ey) as usize + y);
                let row = unsafe { core::slice::from_raw_parts_mut(data.add(y * w), w) };
                if src.gpu {
                    for (j, chunk) in row.chunks_mut(1024).enumerate() {
                        if !commands::pixels(2, (start + j * 1024) * 4, chunk) {
                            unsafe { free(data.cast()) }
                            data = null_mut();
                            return src.fail(INVALID);
                        }
                    }
                } else {
                    unsafe {
                        core::ptr::copy_nonoverlapping(source.add(start), row.as_mut_ptr(), w)
                    }
                }
            }
        });
        if data.is_null() {
            return;
        }
        let l = Level {
            layers: 1,
            compressed: 0,
            internal: 0x1908,
            data,
            width: w as i32,
            height: h as i32,
            depth: false,
            opaque: false,
        };
        let [left, bottom, right, top] = g.bounds();
        let coord = |i: i32, a: i32, b: i32, flip: bool| {
            let t = ((i as f64 + 0.5 - a as f64) / (b as f64 - a as f64)) as f32;
            if flip { 1. - t } else { t }
        };
        for y in bottom.max(dy.min(fy))..top.min(dy.max(fy)) {
            for x in left.max(dx.min(fx))..right.min(dx.max(fx)) {
                let uv = [coord(x, dx, fx, sx > ex), coord(y, dy, fy, sy > ey)];
                let c = sample(l, uv, [false; 2], filter == 0x2601);
                for dst in outputs {
                    if !dst.is_null() {
                        unsafe { *dst.add(g.index(x as usize, y as usize)) = pack(c) }
                    }
                }
            }
        }
        g.targets.dirty = g.targets.bound != 0;
        unsafe { free(data.cast()) }
    })
}

#[unsafe(no_mangle)]
extern "C" fn glGetFramebufferAttachmentParameteriv(
    target: u32,
    attachment: u32,
    key: u32,
    out: *mut i32,
) {
    framebuffer(target, |g| {
        let i = g.targets.bound;
        if i == 0 || out.is_null() {
            return g.fail(INVALID);
        }
        let (texture, buffer) = match attachment {
            0x8ce0 => (g.attachment(), 0),
            0x8ce1 => (g.targets.second[i], 0),
            0x8d00 => (g.targets.depth_tex[i], g.targets.aux[i][0]),
            0x8d20 => (0, g.targets.aux[i][1]),
            _ => return g.fail(ENUM),
        };
        let value = match key {
            0x8cd0 => {
                if texture != 0 {
                    0x1702
                } else if buffer != 0 {
                    0x8d41
                } else {
                    0
                }
            }
            0x8cd1 => {
                if texture != 0 {
                    texture as i32
                } else {
                    buffer as i32
                }
            }
            0x8cd2 if texture != 0 => 0,
            _ => return g.fail(ENUM),
        };
        unsafe { *out = value }
    })
}

#[unsafe(no_mangle)]
extern "C" fn glIsFramebuffer(id: u32) -> u8 {
    let mut result = false;
    with(|g| result = g.targets.frame_live.get(id as usize) == Some(&true));
    result as u8
}
#[unsafe(no_mangle)]
extern "C" fn glIsRenderbuffer(id: u32) -> u8 {
    let mut result = false;
    with(|g| result = g.targets.render_live.get(id as usize) == Some(&true));
    result as u8
}
#[unsafe(no_mangle)]
extern "C" fn glGetRenderbufferParameteriv(target: u32, key: u32, out: *mut i32) {
    framebuffer(0x8d40, |g| {
        if target != 0x8d41 {
            return g.fail(ENUM);
        }
        let Some(b) = &g.targets.buffers[g.targets.render] else {
            return g.fail(INVALID);
        };
        let v = match key {
            0x8d42 => b.width as i32,
            0x8d43 => b.height as i32,
            0x8d44 => b.format as i32,
            0x8cab | 0x8d50..=0x8d53 => 0,
            0x8d54 => match b.format {
                0x81a5 => 16,
                0x81a6 | 0x88f0 => 24,
                0x81a7 | 0x8cac => 32,
                _ => 0,
            },
            0x8d55 => {
                if matches!(b.format, 0x88f0 | 0x8d48) {
                    8
                } else {
                    0
                }
            }
            _ => return g.fail(ENUM),
        };
        unsafe {
            *out = v;
        }
    })
}
// The current providers have only single-sample storage.
#[unsafe(no_mangle)]
extern "C" fn glRenderbufferStorageMultisample(t: u32, samples: i32, f: u32, w: i32, h: i32) {
    if samples != 0 {
        with(|g| g.fail(VALUE));
        return;
    }
    glRenderbufferStorage(t, f, w, h)
}

// Snapshot the source first. The destination may be attached to the same FBO.
fn copy_image(target: u32, level: i32, offset: [i32; 3], rect: [i32; 4], replace: Option<i32>) {
    let [_, _, w, h] = rect;
    if !matches!(target, 0xde1 | 0x806f) {
        return with(|g| g.fail(ENUM));
    }
    if !(0..=12).contains(&level)
        || !(0..=4096 >> level).contains(&w)
        || !(0..=4096 >> level).contains(&h)
    {
        return with(|g| g.fail(VALUE));
    }
    let mut depth = replace.is_some_and(|f| matches!(f, 0x1902 | 0x81a5..=0x81a7 | 0x8cac));
    if replace.is_none() {
        with(|g| {
            depth = unsafe { g.units[g.active].binding(target).as_ref() }
                .is_some_and(|t| t.levels[level as usize].depth)
        });
    }
    let (fmt, ty) = if depth {
        (0x1902, 0x1406)
    } else {
        (0x80e1, 0x1401)
    };
    let data = unsafe { calloc((w * h) as usize, 4) };
    if data.is_null() && w * h != 0 {
        return with(|g| g.fail(OUT));
    }
    if w * h == 0 || read_pixels(rect, fmt, ty, data, true) {
        upload(
            target,
            level,
            [offset[0], offset[1], w, h],
            fmt,
            ty,
            data,
            replace,
            true,
            [offset[2], 1],
        );
    }
    unsafe {
        free(data);
    }
}
#[unsafe(no_mangle)]
extern "C" fn glCopyTexImage2D(t: u32, l: i32, f: u32, x: i32, y: i32, w: i32, h: i32, b: i32) {
    if b != 0 {
        return with(|g| g.fail(VALUE));
    }
    if t != 0xde1 {
        return with(|g| g.fail(ENUM));
    }
    copy_image(t, l, [0, 0, 0], [x, y, w, h], Some(f as i32))
}
#[unsafe(no_mangle)]
extern "C" fn glCopyTexSubImage2D(t: u32, l: i32, a: i32, b: i32, x: i32, y: i32, w: i32, h: i32) {
    if t != 0xde1 {
        return with(|g| g.fail(ENUM));
    }
    copy_image(t, l, [a, b, 0], [x, y, w, h], None)
}

// BC1, BC2 and BC3 share the same RGB565 palette. Expand on upload so both
// renderers sample identical pixels. Keep original blocks after the pixels.
fn decode_block(fmt: u32, block: &[u8]) -> [u32; 16] {
    let color = &block[block.len() - 8..];
    let a = u16::from_le_bytes([color[0], color[1]]);
    let b = u16::from_le_bytes([color[2], color[3]]);
    let rgb = |word: u16| {
        let x = word as u32;
        let r = x >> 11;
        let g = (x >> 5) & 63;
        let b = x & 31;
        [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]
    };
    let x = rgb(a);
    let y = rgb(b);
    let mut alpha = [255u32; 8];
    let bits = u64::from_le_bytes(block[..8].try_into().unwrap());
    if fmt == 0x83f3 {
        alpha[0] = block[0] as u32;
        alpha[1] = block[1] as u32;
        let n = if alpha[0] > alpha[1] {
            7
        } else {
            alpha[6] = 0;
            5
        };
        for i in 1..n {
            alpha[i + 1] = ((n - i) as u32 * alpha[0] + i as u32 * alpha[1]) / n as u32
        }
    }
    core::array::from_fn(|i| {
        let k = (color[4 + i / 4] >> (2 * (i % 4))) & 3;
        let short = a <= b && block.len() == 8;
        let channel = |j: usize| match k {
            0 => x[j],
            1 => y[j],
            2 if short => (x[j] + y[j]) / 2,
            3 if short => 0,
            2 => (2 * x[j] + y[j]) / 3,
            _ => (x[j] + 2 * y[j]) / 3,
        };
        let opacity = match fmt {
            0x83f1 if short && k == 3 => 0,
            0x83f2 => ((bits >> (4 * i)) & 15) as u32 * 17,
            0x83f3 => alpha[((bits >> (16 + 3 * i)) & 7) as usize],
            _ => 255,
        };
        opacity << 24 | channel(0) << 16 | channel(1) << 8 | channel(2)
    })
}
fn compressed(
    t: u32,
    l: i32,
    fmt: u32,
    rect: [i32; 4],
    n: i32,
    p: *const u8,
    replace: bool,
    [z, d]: [i32; 2],
) {
    with(|g| unsafe {
        if !matches!(t, 0xde1 | 0x806f) || !(0x83f0..=0x83f3).contains(&fmt) {
            return g.fail(ENUM);
        }
        let [x, y, w, h] = rect;
        if z < 0 || d <= 0 || d > 4096 || w as i64 * h as i64 > 16777216 / d as i64 {
            return g.fail(VALUE);
        }
        if !(0..=12).contains(&l)
            || w <= 0
            || h <= 0
            || w > 4096 >> l
            || h > 4096 >> l
            || x < 0
            || y < 0
            || x % 4 != 0
            || y % 4 != 0
        {
            return g.fail(VALUE);
        }
        let bytes = if fmt <= 0x83f1 { 8 } else { 16 };
        let cols = (w as usize).div_ceil(4);
        let rows = (h as usize).div_ceil(4);
        let size = cols * rows * bytes * d as usize;
        if n as usize != size || p.is_null() {
            return g.fail(VALUE);
        }
        let Some(tex) = g.units[g.active].binding(t).as_mut() else {
            return g.fail(INVALID);
        };
        let dst = &mut tex.levels[l as usize];
        let i = g.targets.bound;
        if g.primitive != !0
            || i != 0
                && tex.id != 0
                && (g.targets.slots[i] == Some(tex.id)
                    || g.targets.second[i] == tex.id
                    || g.targets.depth_tex[i] == tex.id)
        {
            return g.fail(INVALID);
        }
        if replace {
            let data = calloc((w * h * d) as usize + size / 4, 4).cast::<u32>();
            if data.is_null() {
                return g.fail(OUT);
            }
            free(dst.data.cast());
            *dst = Level {
                layers: d,
                compressed: size,
                internal: fmt as i32,
                width: w,
                height: h,
                data,
                opaque: fmt == 0x83f0,
                depth: false,
            };
        } else if z > dst.layers - d
            || dst.compressed == 0
            || dst.internal != fmt as i32
            || x > dst.width - w
            || y > dst.height - h
            || w % 4 != 0 && x + w != dst.width
            || h % 4 != 0 && y + h != dst.height
        {
            return g.fail(INVALID);
        }
        let blocks = dst
            .data
            .add((dst.width * dst.height * dst.layers) as usize)
            .cast::<u8>();
        let stride = (dst.width as usize).div_ceil(4);
        for row in 0..rows * d as usize {
            let slice = z as usize + row / rows;
            for col in 0..cols {
                let block = core::slice::from_raw_parts(p.add((row * cols + col) * bytes), bytes);
                let left = x as usize + col * 4;
                let top = y as usize + (row % rows) * 4;
                blocks
                    .add(
                        ((slice * (dst.height as usize).div_ceil(4) + top / 4) * stride + left / 4)
                            * bytes,
                    )
                    .copy_from_nonoverlapping(block.as_ptr(), bytes);
                let pixels = decode_block(fmt, block);
                for j in 0..4.min(dst.height as usize - top) {
                    dst.data
                        .add((slice * dst.height as usize + top + j) * dst.width as usize + left)
                        .copy_from_nonoverlapping(
                            pixels.as_ptr().add(j * 4),
                            4.min(dst.width as usize - left),
                        )
                }
            }
        }
        if t == 0xde1 && g.accelerated() {
            send_level(tex.id, l, dst)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glCompressedTexImage2D(
    t: u32,
    l: i32,
    f: u32,
    w: i32,
    h: i32,
    b: i32,
    n: i32,
    p: *const u8,
) {
    if b != 0 {
        return with(|g| g.fail(VALUE));
    }
    if t != 0xde1 {
        return with(|g| g.fail(ENUM));
    }
    compressed(t, l, f, [0, 0, w, h], n, p, true, [0, 1])
}
#[unsafe(no_mangle)]
extern "C" fn glCompressedTexSubImage2D(
    t: u32,
    l: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    f: u32,
    n: i32,
    p: *const u8,
) {
    if t != 0xde1 {
        return with(|g| g.fail(ENUM));
    }
    compressed(t, l, f, [x, y, w, h], n, p, false, [0, 1])
}
#[unsafe(no_mangle)]
extern "C" fn glGetCompressedTexImage(t: u32, l: i32, p: *mut u8) {
    with(|g| unsafe {
        if !matches!(t, 0xde1 | 0x806f) {
            return g.fail(ENUM);
        }
        if !(0..=12).contains(&l) {
            return g.fail(VALUE);
        }
        let Some(tex) = g.units[g.active].binding(t).as_ref() else {
            return g.fail(INVALID);
        };
        let src = tex.levels[l as usize];
        if src.compressed == 0 {
            return g.fail(INVALID);
        }
        match shader::pack_destination(p, src.compressed) {
            Ok(dst) => dst.copy_from_nonoverlapping(
                src.data
                    .add((src.width * src.height * src.layers) as usize)
                    .cast(),
                src.compressed,
            ),
            Err(e) => g.fail(e),
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glTexImage1D(t: u32, l: i32, i: i32, w: i32, b: i32, f: u32, ty: u32, p: *const u8) {
    if t != 0xde0 {
        return with(|g| g.fail(ENUM));
    }
    if b != 0 {
        return with(|g| g.fail(VALUE));
    }
    upload(t, l, [0, 0, w, 1], f, ty, p, Some(i), false, [0, 1])
}
#[unsafe(no_mangle)]
extern "C" fn glTexImage3D(
    t: u32,
    l: i32,
    i: i32,
    w: i32,
    h: i32,
    d: i32,
    b: i32,
    f: u32,
    ty: u32,
    p: *const u8,
) {
    if t != 0x806f {
        return with(|g| g.fail(ENUM));
    }
    if b != 0 {
        return with(|g| g.fail(VALUE));
    }
    upload(t, l, [0, 0, w, h], f, ty, p, Some(i), false, [0, d])
}
#[unsafe(no_mangle)]
extern "C" fn glTexSubImage3D(
    t: u32,
    l: i32,
    x: i32,
    y: i32,
    z: i32,
    w: i32,
    h: i32,
    d: i32,
    f: u32,
    ty: u32,
    p: *const u8,
) {
    if t != 0x806f {
        return with(|g| g.fail(ENUM));
    }
    upload(t, l, [x, y, w, h], f, ty, p, None, false, [z, d])
}
#[unsafe(no_mangle)]
extern "C" fn glCopyTexSubImage3D(
    t: u32,
    l: i32,
    a: i32,
    b: i32,
    z: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    if t != 0x806f {
        return with(|g| g.fail(ENUM));
    }
    copy_image(t, l, [a, b, z], [x, y, w, h], None)
}
#[unsafe(no_mangle)]
extern "C" fn glCompressedTexImage3D(
    t: u32,
    l: i32,
    f: u32,
    w: i32,
    h: i32,
    d: i32,
    b: i32,
    n: i32,
    p: *const u8,
) {
    if t != 0x806f {
        return with(|g| g.fail(ENUM));
    }
    if b != 0 {
        return with(|g| g.fail(VALUE));
    }
    compressed(t, l, f, [0, 0, w, h], n, p, true, [0, d])
}
#[unsafe(no_mangle)]
extern "C" fn glCompressedTexSubImage3D(
    t: u32,
    l: i32,
    x: i32,
    y: i32,
    z: i32,
    w: i32,
    h: i32,
    d: i32,
    f: u32,
    n: i32,
    p: *const u8,
) {
    if t != 0x806f {
        return with(|g| g.fail(ENUM));
    }
    compressed(t, l, f, [x, y, w, h], n, p, false, [z, d])
}
#[unsafe(no_mangle)]
extern "C" fn glFramebufferTexture3D(t: u32, a: u32, k: u32, id: u32, l: i32, z: i32) {
    if k != 0x806f {
        return with(|g| g.fail(ENUM));
    }
    attach(t, a, k, id, l, z)
}
#[unsafe(no_mangle)]
extern "C" fn glFramebufferTextureLayer(t: u32, a: u32, id: u32, l: i32, z: i32) {
    attach(t, a, 0x806f, id, l, z)
}
#[unsafe(no_mangle)]
extern "C" fn glFramebufferTexture1D(t: u32, a: u32, k: u32, id: u32, l: i32) {
    if k != 0xde0 {
        return with(|g| g.fail(ENUM));
    }
    attach(t, a, k, id, l, 0)
}
