// Graphics subset for the x86-64 C ABI. One current context.
// Client pointers are consumed during the draw, including for queued rendering.
#![allow(non_snake_case)]
use super::{
    heap::{calloc, free},
    media::{quartz_frame, quartz_mode},
};
use core::ptr::null_mut;
mod commands;
mod provider;
#[path = "draw.rs"]
mod draw;
mod shader;
#[path = "texture.rs"]
mod texture;
use draw::{Array, Vertex};
use texture::Unit;

type V = [f32; 4];
type Mat = [V; 4];
const TEXTURE_SLOTS: usize = 32;
const ID: Mat = [
    [1., 0., 0., 0.],
    [0., 1., 0., 0.],
    [0., 0., 1., 0.],
    [0., 0., 0., 1.],
];
const ENUM: u32 = 0x500;
const VALUE: u32 = 0x501;
const INVALID: u32 = 0x502;
const OUT: u32 = 0x505;
const DEPTH: u32 = 1;
const STENCIL: u32 = 2;
const BLEND: u32 = 4;
const ALPHA: u32 = 8;
const CULL: u32 = 16;
const SCISSOR: u32 = 32;
const PLANES: usize = 6;
const CLIP: u32 = ((1 << PLANES) - 1) << 8;
const OFFSET: u32 = 128;
#[derive(Clone, Copy)]
struct Stack {
    m: Mat,
    saved: [Mat; 8],
    len: usize,
}
const STACK: Stack = Stack {
    m: ID,
    saved: [ID; 8],
    len: 0,
};

struct Context {
    queries: [Query; 256],
    active_query: usize,
    samples: u32,
    targets: texture::Targets,
    gpu: bool,
    direct: bool,
    operation: u32,
    diffuse: V,
    pack_alignment: usize,
    unpack_alignment: usize,
    width: usize,
    height: usize,
    pixels: *mut u32,
    depth: *mut f32,
    stencil: *mut u8,
    output: *mut u32,
    gamma: [[u8; 256]; 3],
    error: u32,
    flags: u32,
    view: [i32; 4],
    scissor: [i32; 4],
    clear: u32,
    clear_depth: f32,
    clear_stencil: u8,
    mask: u32,
    write_depth: bool,
    range: [f32; 2],
    depth_func: u32,
    alpha_func: u32,
    alpha_ref: f32,
    stencil_func: u32,
    reference: u8,
    read_mask: u8,
    write_mask: u8,
    ops: [u32; 3],
    blend: [u32; 4],
    equation: u32,
    cull: u32,
    flat: bool,
    wire: bool,
    line: f32,
    point: f32,
    hints: [u32; 3],
    coverage: (f32, bool),
    offset: [f32; 2],
    planes: [V; PLANES],
    matrices: [Stack; 4],
    matrix: usize,
    units: [Unit; TEXTURE_SLOTS],
    active: usize,
    client: usize,
    textures: *mut texture::Texture,
    next: u32,
    color: V,
    coords: V,
    arrays: [Array; 4],
    primitive: u32,
    count: usize,
    vertices: [Vertex; 4],
    locked: bool,
}
static mut CURRENT: Option<Context> = None;

// No calls into client code or cooperative thread switches while borrowed.
fn with(f: impl FnOnce(&mut Context)) {
    unsafe {
        if let Some(g) = (&mut *(&raw mut CURRENT)).as_mut() {
            f(g)
        }
    }
}
fn pack(c: V) -> u32 {
    let [r, g, b, a] = c.map(|v| (v.clamp(0., 1.) * 255. + 0.5) as u32);
    a << 24 | r << 16 | g << 8 | b
}
fn unpack(x: u32) -> V {
    [16, 8, 0, 24].map(|s| ((x >> s) & 255) as f32 / 255.)
}
impl Context {
    fn fail(&mut self, e: u32) {
        if self.error == 0 {
            self.error = e
        }
    }
    fn index(&self, x: usize, y: usize) -> usize {
        (if self.targets.bound == 0 {
            self.height - 1 - y
        } else {
            y
        }) * self.width
            + x
    }
    fn bounds(&self) -> [i32; 4] {
        let w = self.width as i32;
        let h = self.height as i32;
        if self.flags & SCISSOR == 0 {
            return [0, 0, w, h];
        }
        let [x, y, a, b] = self.scissor;
        [
            x.max(0),
            y.max(0),
            x.saturating_add(a).min(w),
            y.saturating_add(b).min(h),
        ]
    }
}
#[unsafe(no_mangle)]
extern "C" fn quartz_gl_open(w: i32, h: i32) -> i32 {
    let mut info = [0u16; 4];
    if unsafe { quartz_mode(info.as_mut_ptr().cast()) } != 0
        || w != info[0] as i32
        || h != info[1] as i32
        || w <= 0
        || h <= 0
    {
        return -1;
    }
    if unsafe { (&*(&raw const CURRENT)).is_some() } {
        return -1;
    }
    let gpu = info[2] != 0 && commands::open();
    let n = if gpu { 1 } else { w as usize * h as usize };
    // Three word arrays followed by the stencil bytes.
    let mem = unsafe { calloc(n, 13) };
    if mem.is_null() {
        return -1;
    }
    unsafe {
        let depth = mem.add(n * 4).cast::<f32>();
        core::slice::from_raw_parts_mut(depth, n).fill(1.);
        shader::open();
        CURRENT = Some(Context {
            queries: [Query::Free; 256],
            active_query: 0,
            samples: 0,
            targets: Default::default(),
            operation: 0,
            diffuse: [0.; 4],
            gpu,
            direct:false,
            pack_alignment: 4,
            unpack_alignment: 4,
            width: w as usize,
            height: h as usize,
            pixels: mem.cast(),
            depth,
            output: mem.add(n * 8).cast(),
            stencil: mem.add(n * 12),
            gamma: [core::array::from_fn(|i| i as u8); 3],
            error: 0,
            flags: 0,
            view: [0, 0, w, h],
            scissor: [0, 0, w, h],
            clear: 0,
            clear_depth: 1.,
            clear_stencil: 0,
            mask: !0,
            write_depth: true,
            range: [0., 1.],
            depth_func: 0x201,
            alpha_func: 0x207,
            alpha_ref: 0.,
            stencil_func: 0x207,
            reference: 0,
            read_mask: 255,
            write_mask: 255,
            ops: [0x1e00; 3],
            blend: [1, 0, 1, 0],
            equation: 0x8006,
            cull: 0x405,
            flat: false,
            wire: false,
            line: 1.,
            point: 1.,
            hints: [0x1100; 3],
            coverage: (1., false),
            offset: [0.; 2],
            planes: [[0.; 4]; PLANES],
            matrices: [STACK; 4],
            matrix: 0,
            units: [Unit::NEW; TEXTURE_SLOTS],
            active: 0,
            client: 0,
            textures: null_mut(),
            next: 1,
            color: [1.; 4],
            coords: [0.; 4],
            arrays: [Array::default(); 4],
            primitive: !0,
            count: 0,
            vertices: [Vertex::default(); 4],
            locked: false,
        });
    }
    0
}
#[unsafe(no_mangle)]
extern "C" fn quartz_gl_close() {
    unsafe {
        if let Some(mut g) = (&mut *(&raw mut CURRENT)).take() {
            shader::close();
            if g.direct { provider::drain(); }
            provider::close();
            g.restore_screen();
            g.delete_all();
            free(g.pixels.cast())
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn quartz_gl_gamma(r: *const u8, g: *const u8, b: *const u8) {
    with(|ctx| {
        for (dst, src) in ctx.gamma.iter_mut().zip([r, g, b]) {
            if !src.is_null() {
                unsafe { core::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), 256) }
            }
        }
        if ctx.accelerated() {
            let mut table = [8u32; 257];
            for (i, x) in table[1..].iter_mut().enumerate() {
                *x = u32::from_le_bytes([ctx.gamma[0][i], ctx.gamma[1][i], ctx.gamma[2][i], 0]);
            }
            commands::send(&table);
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn quartz_gl_present() -> i32 {
    let mut result = -1;
    with(|g| unsafe {
        if g.targets.bound != 0 {
            return g.fail(INVALID);
        }
        if g.gpu {
            if g.direct && !provider::drain() { return; }
            result = commands::present();
            return;
        }
        for i in 0..g.width * g.height {
            let c = *g.pixels.add(i);
            *g.output.add(i) = (g.gamma[0][(c >> 16 & 255) as usize] as u32) << 16
                | (g.gamma[1][(c >> 8 & 255) as usize] as u32) << 8
                | g.gamma[2][(c & 255) as usize] as u32;
        }
        result = quartz_frame(g.output.cast(), g.width as u16, g.height as u16);
    });
    result
}
#[unsafe(no_mangle)]
extern "C" fn glGetError() -> u32 {
    let mut e = INVALID;
    with(|g| e = core::mem::take(&mut g.error));
    e
}
#[unsafe(no_mangle)]
extern "C" fn glGetString(name: u32) -> *const u8 {
    match name {
        0x1f00 => c"quartz",
        0x1f01 => {
            let mut gpu = false;
            with(|g| gpu = g.accelerated());
            if gpu {
                c"quartz QG1"
            } else {
                c"quartz software"
            }
        }
        0x1f02 => c"1.1 quartz subset",
        0x8b8c => c"1.50 quartz subset",
        0x1f03 => c"GL_ARB_multitexture GL_EXT_compiled_vertex_array",
        _ => {
            with(|g| g.fail(ENUM));
            return null_mut();
        }
    }
    .as_ptr()
    .cast()
}
#[unsafe(no_mangle)]
extern "C" fn glGetStringi(name: u32, index: u32) -> *const u8 {
    if name != 0x1f03 {
        with(|g| g.fail(ENUM));
        return null_mut();
    }
    match index {
        0 => c"GL_ARB_multitexture",
        1 => c"GL_EXT_compiled_vertex_array",
        _ => {
            with(|g| g.fail(VALUE));
            return null_mut();
        }
    }
    .as_ptr()
    .cast()
}
#[unsafe(no_mangle)]
extern "C" fn glGetIntegerv(p: u32, v: *mut i32) {
    with(|g| unsafe {
        if v.is_null() {
            return g.fail(VALUE);
        }
        if let Some(x) = shader::query(p) {
            *v = x;
            return;
        }
        *v = match p {
            0x8825 | 0x8826 | 0xc01 if g.targets.bound != 0 => {
                g.colors()[(p == 0x8826) as usize] as i32
            }
            0xc02 if g.targets.read != 0 => {
                if g.targets.no_read[g.targets.read] {
                    0
                } else {
                    0x8ce0 + g.targets.read_second[g.targets.read] as i32
                }
            }
            0x821b | 0x821c => 1,
            0x80a8 | 0x80a9 | 0x8d57 => 0,
            0x80ab => g.coverage.1 as i32,
            0x84ef => g.hints[0] as i32,
            0x8192 => g.hints[1] as i32,
            0x8b8b => g.hints[2] as i32,
            0x8ca7 => g.targets.render as i32,
            0x8009 | 0x883d => g.equation as i32,
            0x80c9 | 0xbe1 => g.blend[0] as i32,
            0x80c8 | 0xbe0 => g.blend[1] as i32,
            0x80cb => g.blend[2] as i32,
            0x80ca => g.blend[3] as i32,
            0x84e8 => 4096,
            0x8caa => g.targets.read as i32,
            0x8ca6 => g.targets.bound as i32,
            0x8cdf | 0x8824 => 2,
            0xd33 => 4096,
            0xd32 => PLANES as i32,
            0xd05 => g.pack_alignment as i32,
            0xcf5 => g.unpack_alignment as i32,
            0xb45 => g.cull as i32,
            0xb54 => {
                if g.flat {
                    0x1d00
                } else {
                    0x1d01
                }
            }
            0x84e0 => 0x84c0 + g.active as i32,
            0x84e1 => 0x84c0 + g.client as i32,
            0xc10 => {
                v.cast::<[i32; 4]>().write_unaligned(g.scissor);
                return;
            }

            0x821d | 0x84e2 | 0x8872 => 2,
            0x8b4d => TEXTURE_SLOTS as i32,
            0x8073 | 0x851c => 4096,
            0x8514 | 0x8068..=0x806a => g.units[g.active].binding_id(p),
            0x8b4c => 0,
            0xba2 => {
                v.cast::<[i32; 4]>().write(g.view);
                return;
            }
            _ => return g.fail(ENUM),
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glPixelStorei(p: u32, value: i32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        let target = match p {
            0xd05 => &mut g.pack_alignment,
            0xcf5 => &mut g.unpack_alignment,
            _ => return g.fail(ENUM),
        };
        if !matches!(value, 1 | 2 | 4 | 8) {
            return g.fail(VALUE);
        }
        *target = value as usize;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetBooleanv(p: u32, v: *mut u8) {
    with(|g| {
        if v.is_null() {
            return g.fail(VALUE);
        }
        if p == 0xb72 {
            unsafe { *v = g.write_depth as u8 }
        } else if capability(p) != 0 {
            unsafe { *v = (g.flags & capability(p) != 0) as u8 }
        } else if p == 0xc23 {
            unsafe {
                v.cast::<[u8; 4]>()
                    .write([16, 8, 0, 24].map(|s| ((g.mask >> s) & 1) as u8))
            }
        } else {
            g.fail(ENUM)
        }
    })
}
fn capability(cap: u32) -> u32 {
    match cap {
        0xb71 => DEPTH,
        0xb90 => STENCIL,
        0xbe2 => BLEND,
        0xbc0 => ALPHA,
        0xb44 => CULL,
        0xc11 => SCISSOR,
        0x8037 => OFFSET,
        0x3000..=0x3005 => 1 << (8 + cap - 0x3000),
        _ => 0,
    }
}
fn toggle(cap: u32, on: bool) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if cap == 0xde1 {
            g.units[g.active].enabled = on;
            return;
        }
        let bit = capability(cap);
        if bit == 0 {
            return g.fail(ENUM);
        }
        if on { g.flags |= bit } else { g.flags &= !bit }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glIsEnabled(cap: u32) -> u8 {
    let mut enabled = false;
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if cap == 0xde1 {
            enabled = g.units[g.active].enabled;
            return;
        }
        let bit = capability(cap);
        if bit == 0 {
            return g.fail(ENUM);
        }
        enabled = g.flags & bit != 0
    });
    enabled as u8
}
#[unsafe(no_mangle)]
extern "C" fn glEnable(cap: u32) {
    toggle(cap, true)
}
#[unsafe(no_mangle)]
extern "C" fn glDisable(cap: u32) {
    toggle(cap, false)
}
#[unsafe(no_mangle)]
extern "C" fn glViewport(x: i32, y: i32, w: i32, h: i32) {
    with(|g| {
        if w < 0 || h < 0 {
            g.fail(VALUE)
        } else {
            g.view = [x, y, w, h]
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glScissor(x: i32, y: i32, w: i32, h: i32) {
    with(|g| {
        if w < 0 || h < 0 {
            g.fail(VALUE)
        } else {
            g.scissor = [x, y, w, h]
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glClearColor(r: f32, g: f32, b: f32, a: f32) {
    with(|s| s.clear = pack([r, g, b, a]))
}
#[unsafe(no_mangle)]
extern "C" fn glClearDepth(d: f64) {
    with(|g| g.clear_depth = d.clamp(0., 1.) as f32)
}
#[unsafe(no_mangle)]
extern "C" fn glClearStencil(s: i32) {
    with(|g| g.clear_stencil = s as u8)
}
#[unsafe(no_mangle)]
extern "C" fn glColorMask(r: u8, g: u8, b: u8, a: u8) {
    with(|s| s.mask = pack([r, g, b, a].map(|x| x as f32)))
}
#[unsafe(no_mangle)]
extern "C" fn glDepthMask(d: u8) {
    with(|g| g.write_depth = d != 0)
}
#[unsafe(no_mangle)]
extern "C" fn glStencilMask(m: u32) {
    with(|g| g.write_mask = m as u8)
}
#[unsafe(no_mangle)]
extern "C" fn glClear(bits: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if bits & !0x4500 != 0 {
            return g.fail(VALUE);
        }
        if !g.writable() {
            return;
        }
        let mut bits = bits;
        if g.depth.is_null() {
            bits &= !0x100
        }
        if g.stencil.is_null() {
            bits &= !0x400
        }
        if g.gpu {
            g.clear_buffers(bits);
            return;
        }
        let outputs = g.outputs();
        let [x0, y0, x1, y1] = g.bounds();
        for y in y0..y1 {
            for x in x0..x1 {
                unsafe {
                    let i = g.index(x as usize, y as usize);
                    if bits & 0x4000 != 0 {
                        for dst in outputs {
                            if dst.is_null() {
                                continue;
                            }
                            let p = dst.add(i);
                            *p = (*p & !g.mask) | (g.clear & g.mask)
                        }
                    }
                    if bits & 0x100 != 0 && g.write_depth {
                        *g.depth.add(i) = g.clear_depth
                    }
                    if bits & 0x400 != 0 {
                        let p = g.stencil.add(i);
                        *p = (*p & !g.write_mask) | (g.clear_stencil & g.write_mask)
                    }
                }
            }
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, ty: u32, dst: *mut u8) {
    read_pixels([x, y, w, h], format, ty, dst, false);
}
fn read_pixels([x, y, w, h]: [i32; 4], format: u32, ty: u32, dst: *mut u8, copy: bool) -> bool {
    let mut success = false;
    with(|g| {
        if g.direct && !provider::drain() { return g.fail(INVALID); }
        g.read_target(|g| {
            if x < 0
                || y < 0
                || w < 0
                || h < 0
                || x.saturating_add(w) > g.width as i32
                || y.saturating_add(h) > g.height as i32
            {
                return g.fail(VALUE);
            }
            if g.targets.bound != 0 {
                if !g.complete() {
                    return g.fail(0x506);
                }
                if format == 0x1901 && g.stencil.is_null() || format == 0x1902 && g.depth.is_null()
                {
                    return g.fail(INVALID);
                }
            }
            let source = g.source();
            if !matches!(format, 0x1901 | 0x1902) && source.is_null() {
                return g.fail(INVALID);
            }
            let n = match (format, ty) {
                (0x1907 | 0x80e0, 0x1401) => 3,
                (0x1908 | 0x80e1, 0x1401) | (0x1902, 0x1406) => 4,
                (0x1901, 0x1401) => 1,
                _ => return g.fail(ENUM),
            };
            let stride = (w as usize * n).next_multiple_of(if copy { 1 } else { g.pack_alignment });
            if w == 0 || h == 0 {
                return;
            }
            let bytes = (h as usize - 1) * stride + w as usize * n;
            let dst = if copy {
                dst
            } else {
                match shader::pack_destination(dst, bytes) {
                    Ok(ptr) => ptr,
                    Err(e) => return g.fail(e),
                }
            };
            let attachment = if matches!(format, 0x1901 | 0x1902) {
                3
            } else {
                2
            };
            let mut buf = [0u32; 1024];
            for row in 0..h as usize {
                for first in (0..w as usize).step_by(buf.len()) {
                    let count = (w as usize - first).min(buf.len());
                    let start = g.index(x as usize + first, y as usize + row);
                    if g.gpu && !commands::pixels(attachment, start * 4, &mut buf[..count]) {
                        return g.fail(INVALID);
                    }
                    for (col, &raw) in buf[..count].iter().enumerate() {
                        unsafe {
                            let i = start + col;
                            let p = dst.add(row * stride + (first + col) * n);
                            match format {
                                0x1901 => *p = if g.gpu { raw as u8 } else { *g.stencil.add(i) },
                                0x1902 => p.cast::<f32>().write_unaligned(if g.gpu {
                                    (raw >> 8) as f32 / 16777215.
                                } else {
                                    *g.depth.add(i)
                                }),
                                _ => {
                                    let c = if g.gpu { raw } else { *source.add(i) };
                                    let mut rgba = c.to_le_bytes();
                                    if matches!(format, 0x1907 | 0x1908) {
                                        rgba.swap(0, 2)
                                    }
                                    core::ptr::copy_nonoverlapping(rgba.as_ptr(), p, n)
                                }
                            }
                        }
                    }
                }
            }
            success = true;
        })
    });
    success
}
#[unsafe(no_mangle)]
extern "C" fn glFinish() {
    glFlush()
}
#[unsafe(no_mangle)]
extern "C" fn glFlush() {
    with(|g| {
        if g.primitive != !0 || (g.accelerated() && !commands::flush()) {
            g.fail(INVALID)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDrawBuffer(mode: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if g.targets.bound != 0 {
            if matches!(mode, 0 | 0x8ce0 | 0x8ce1) {
                g.targets.outputs[g.targets.bound] = Some([mode, 0])
            } else {
                g.fail(ENUM)
            }
        } else if !matches!(mode, 0x404 | 0x405 | 0x408) {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glReadBuffer(mode: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if g.targets.read != 0 {
            if matches!(mode, 0 | 0x8ce0 | 0x8ce1) {
                g.targets.read_second[g.targets.read] = mode == 0x8ce1;
                g.targets.no_read[g.targets.read] = mode == 0
            } else {
                g.fail(ENUM)
            }
        } else if !matches!(mode, 0x404 | 0x405 | 0x408) {
            g.fail(ENUM)
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDrawBuffers(n: i32, modes: *const u32) {
    if !(0..=2).contains(&n) || n > 0 && modes.is_null() {
        with(|g| g.fail(VALUE));
        return;
    }
    if n < 2 {
        return glDrawBuffer(if n == 0 { 0 } else { unsafe { *modes } });
    }
    let pair = unsafe { [*modes, *modes.add(1)] };
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if g.targets.bound == 0 || pair[0] != 0 && pair[0] == pair[1] {
            return g.fail(INVALID);
        }
        if pair.iter().any(|&m| !matches!(m, 0 | 0x8ce0 | 0x8ce1)) {
            return g.fail(ENUM);
        }
        g.targets.outputs[g.targets.bound] = Some(pair);
    })
}

#[unsafe(no_mangle)]
extern "C" fn glPointSize(size: f32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if !size.is_finite() || size <= 0. {
            return g.fail(VALUE);
        }
        g.point = size;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glHint(target: u32, mode: u32) {
    with(|g| {
        if g.primitive != !0 {
            return g.fail(INVALID);
        }
        if !(0x1100..=0x1102).contains(&mode) {
            return g.fail(ENUM);
        }
        let i = match target {
            0x84ef => 0,
            0x8192 => 1,
            0x8b8b => 2,
            _ => return g.fail(ENUM),
        };
        g.hints[i] = mode;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glSampleCoverage(value: f32, invert: u8) {
    with(|g| g.coverage = (value.clamp(0., 1.), invert != 0))
}
fn numeric(key: u32, mut put: impl FnMut(usize, f64)) {
    let mut handled = true;
    with(|g| {
        let values: &[f32] = match key {
            0xb11 => core::slice::from_ref(&g.point),
            0xb21 => core::slice::from_ref(&g.line),
            0xb70 => &g.range,
            0xb73 => core::slice::from_ref(&g.clear_depth),
            0xc22 => &unpack(g.clear),
            0x80aa => core::slice::from_ref(&g.coverage.0),
            _ => {
                handled = false;
                return;
            }
        };
        for (i, v) in values.iter().enumerate() {
            put(i, (*v).into());
        }
    });
    if !handled {
        let mut data = [0; 4];
        glGetIntegerv(key, data.as_mut_ptr());
        let count = if matches!(key, 0xc10 | 0xba2) { 4 } else { 1 };
        for i in 0..count {
            put(i, data[i] as f64);
        }
    }
}
#[unsafe(no_mangle)]
extern "C" fn glGetFloatv(k: u32, p: *mut f32) {
    numeric(k, |i, v| unsafe { *p.add(i) = v as f32 })
}
#[unsafe(no_mangle)]
extern "C" fn glGetDoublev(k: u32, p: *mut f64) {
    numeric(k, |i, v| unsafe { *p.add(i) = v })
}

// Offscreen targets and the software screen use synchronous rasterization.
// GPU screen draws need device counters before we can accept queries there.
#[derive(Clone, Copy)]
enum Query {
    Free,
    Reserved,
    Result(u32),
}
const SAMPLES_PASSED: u32 = 0x8914;
#[unsafe(no_mangle)]
extern "C" fn glGenQueries(n: i32, out: *mut u32) {
    with(|g| {
        if n < 0 {
            return g.fail(VALUE);
        }
        if g.queries[1..]
            .iter()
            .filter(|q| matches!(q, Query::Free))
            .count()
            < n as usize
        {
            return g.fail(OUT);
        }
        let mut next = 1;
        for i in 0..n as usize {
            while !matches!(g.queries[next], Query::Free) {
                next += 1
            }
            g.queries[next] = Query::Reserved;
            unsafe { *out.add(i) = next as u32 }
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glDeleteQueries(n: i32, ids: *const u32) {
    with(|g| {
        if n < 0 {
            return g.fail(VALUE);
        }
        for i in 0..n as usize {
            let id = unsafe { *ids.add(i) } as usize;
            if id != 0 && g.active_query == id {
                return g.fail(INVALID);
            }
            if let Some(q) = g.queries.get_mut(id) {
                *q = Query::Free
            }
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glIsQuery(id: u32) -> u8 {
    let mut r = false;
    with(|g| r = matches!(g.queries.get(id as usize), Some(Query::Result(_))));
    r as u8
}
#[unsafe(no_mangle)]
extern "C" fn glBeginQuery(t: u32, id: u32) {
    with(|g| {
        if t != SAMPLES_PASSED {
            return g.fail(ENUM);
        }
        let id = id as usize;
        if g.gpu || g.active_query != 0 || matches!(g.queries.get(id), None | Some(Query::Free)) {
            return g.fail(INVALID);
        }
        g.active_query = id;
        g.queries[id] = Query::Result(0);
        g.samples = 0;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glEndQuery(t: u32) {
    with(|g| {
        if t != SAMPLES_PASSED {
            return g.fail(ENUM);
        }
        if g.active_query == 0 {
            return g.fail(INVALID);
        }
        g.queries[g.active_query] = Query::Result(g.samples);
        g.active_query = 0;
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetQueryiv(t: u32, key: u32, out: *mut i32) {
    with(|g| {
        if t != SAMPLES_PASSED {
            return g.fail(ENUM);
        }
        unsafe {
            *out = match key {
                0x8864 => {
                    if g.gpu {
                        0
                    } else {
                        32
                    }
                }
                0x8865 => g.active_query as i32,
                _ => return g.fail(ENUM),
            }
        }
    })
}
fn query_result(id: u32, key: u32, put: impl FnOnce(u32)) {
    with(|g| {
        let Some(&Query::Result(count)) = g.queries.get(id as usize) else {
            return g.fail(INVALID);
        };
        if g.active_query == id as usize {
            return g.fail(INVALID);
        }
        match key {
            0x8866 => put(count),
            0x8867 => put(1),
            _ => g.fail(ENUM),
        }
    })
}
#[unsafe(no_mangle)]
extern "C" fn glGetQueryObjectiv(id: u32, k: u32, out: *mut i32) {
    query_result(id, k, |v| unsafe { *out = v.min(i32::MAX as u32) as i32 })
}
#[unsafe(no_mangle)]
extern "C" fn glGetQueryObjectuiv(id: u32, k: u32, out: *mut u32) {
    query_result(id, k, |v| unsafe { *out = v })
}
