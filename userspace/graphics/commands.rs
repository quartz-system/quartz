// Graphics draws. Only values cross the display boundary, never client pointers.
use super::*;
use crate::{ENV, io::binding};
use libquartz::{DISPLAY, READ, WRITE};

struct Batch {
    words: [u32; 1024],
    used: usize,
    failed: bool,
}
static mut QUEUE: Batch = Batch {
    words: [0; 1024],
    used: 0,
    failed: false,
};
impl Batch {
    fn flush(&mut self) {
        if self.used == 0 {
            return;
        }
        let n = self.used * 4;
        self.used = 0;
        let Some((_, b)) = binding(b"screen", DISPLAY, READ | WRITE) else {
            self.failed = true;
            return;
        };
        if unsafe { ((*ENV).write_fn)(b.handle, self.words.as_ptr().cast(), n) } != n as i32 {
            self.failed = true
        }
    }
}
pub(super) fn open() -> bool {
    let Some((_, b)) = binding(b"screen", DISPLAY, READ | WRITE) else {
        return false;
    };
    unsafe { ((*ENV).write_fn)(b.handle, b"QG1".as_ptr(), 3) == 3 }
}
pub(super) fn send(data: &[u32]) {
    let q = unsafe { &mut *(&raw mut QUEUE) };
    if q.used + data.len() > 1024 {
        q.flush()
    }
    q.words[q.used..q.used + data.len()].copy_from_slice(data);
    q.used += data.len();
}
pub(super) fn upload(data: &[u32]) {
    let q = unsafe { &mut *(&raw mut QUEUE) };
    if q.used + data.len() + 2 > 1024 {
        q.flush()
    }
    send(&[6, data.len() as u32]);
    send(data);
}
pub(super) fn present() -> i32 {
    unsafe { (*(&raw mut QUEUE)).flush() }
    send(&[0]);
    let q = unsafe { &mut *(&raw mut QUEUE) };
    q.flush();
    if q.failed { -1 } else { 0 }
}
pub(super) fn vertex(p: V, c: V, t: V) {
    let mut cmd = [2; 13];
    for (i, f) in p.into_iter().chain(c).chain(t).enumerate() {
        cmd[i + 1] = f.to_bits()
    }
    send(&cmd)
}
impl Context {
    // VirGL's whole-surface clear ignores write masks and scissoring.
    // A constant triangle applies those operations through normal draw state.
    pub(super) fn clear_buffers(&self, mut bits: u32) {
        if !self.write_depth {
            bits &= !0x100
        }
        if self.write_mask == 0 {
            bits &= !0x400
        }
        if self.mask == 0 {
            bits &= !0x4000
        }
        let [x, y, w, h] = self.bounds();
        if bits == 0 || x >= w || y >= h {
            return;
        }
        if [x, y, w, h] == [0, 0, self.width as i32, self.height as i32]
            && (bits & 0x4000 == 0 || self.mask == u32::MAX)
            && (bits & 0x400 == 0 || self.write_mask == 255)
        {
            self.state(4, bits);
            return;
        }
        let mut s = [0u32; 45];
        s[0] = 1;
        s[1] = 4;
        s[2] = SCISSOR;
        if bits & 0x4000 != 0 {
            s[3] = self.mask
        }
        if bits & 0x100 != 0 {
            s[2] |= DEPTH;
            s[4] = 1
        }
        if bits & 0x400 != 0 {
            s[2] |= STENCIL
        }
        s[5] = 0x207;
        s[6] = 0x207;
        s[10] = 0x405;
        s[15] = 1f32.to_bits();
        s[18..24].copy_from_slice(&[
            0x207,
            self.clear_stencil as u32,
            255,
            self.write_mask as u32,
            0x1e01,
            0x1e01,
        ]);
        s[26..32].copy_from_slice(&[
            self.width as u32,
            self.height as u32,
            x as u32,
            y as u32,
            (w - x) as u32,
            (h - y) as u32,
        ]);
        s[42] = 0x1e01;
        s[43] = 1f32.to_bits();
        send(&s);
        let [a, r, g, b] = self.clear.to_be_bytes().map(|v| v as f32 / 255.);
        for (x, y) in [(-1., -1.), (3., -1.), (-1., 3.)] {
            vertex(
                [x, y, self.clear_depth * 2. - 1., 1.],
                [r, g, b, a],
                [0.; 4],
            );
        }
        send(&[3]);
    }

    pub(super) fn state(&self, op: u32, arg: u32) {
        let mut s = [0; 45];
        s[42] = self.ops[1];
        s[43] = self.line.to_bits();
        s[44] = self.flat as u32 + 2 * self.wire as u32 + 4 * self.operation;
        s[..24].copy_from_slice(&[
            op,
            arg,
            self.flags,
            self.mask,
            self.write_depth as u32,
            self.depth_func,
            self.alpha_func,
            self.alpha_ref.to_bits(),
            // Low 16 bits retain the original factors. Zero high fields mean
            // shared factors and additive blending for older clients.
            self.blend[0] | (self.blend[2] + 1) << 16 | (self.equation - 0x8006) << 28,
            self.blend[1] | (self.blend[3] + 1) << 16,
            self.cull,
            self.clear,
            self.clear_depth.to_bits(),
            self.clear_stencil as u32,
            self.range[0].to_bits(),
            self.range[1].to_bits(),
            self.offset[0].to_bits(),
            self.offset[1].to_bits(),
            self.stencil_func,
            self.reference as u32,
            self.read_mask as u32,
            self.write_mask as u32,
            self.ops[0],
            self.ops[2],
        ]);
        // Draws have no clear values. A lightmapped draw uses those three words for RGB.
        if op == 1 && self.operation == shader::LIGHTMAP {
            s[11..14].copy_from_slice(&self.diffuse.map(f32::to_bits)[..3]);
        }
        s[24..28].copy_from_slice(&self.view.map(|x| x as u32));
        s[28..32].copy_from_slice(&self.scissor.map(|x| x as u32));
        for (u, d) in self.units.iter().zip(s[32..42].chunks_mut(5)) {
            if (self.operation == 0 || shader::textured(self.operation))
                && u.enabled
                && let Some(t) = unsafe { u.texture.as_ref() }
            {
                d.copy_from_slice(&[
                    t.id,
                    u.mode,
                    if self.operation == shader::PCF {
                        0x2600
                    } else {
                        t.min
                    },
                    if self.operation == shader::PCF {
                        0x2600
                    } else {
                        t.mag
                    },
                    (t.wrap[0] == 0x2901) as u32 + 2 * (t.wrap[1] == 0x2901) as u32,
                ]);
            }
        }
        send(&s);
    }
}

// A standalone QG1 request snapshots one attachment before display gamma.
// Further spans reuse that snapshot until a draw or presentation.
pub(super) fn pixels(id: u32, offset: usize, out: &mut [u32]) -> bool {
    let Some((_, b)) = binding(b"screen", DISPLAY, READ | WRITE) else {
        return false;
    };
    let n = out.len() * 4;
    let request = [9, id, offset as u32, n as u32];
    unsafe {
        let q = &mut *(&raw mut QUEUE);
        q.flush();
        !q.failed
            && ((*ENV).write_fn)(b.handle, request.as_ptr().cast(), 16) == 16
            && ((*ENV).read_fn)(b.handle, out.as_mut_ptr().cast(), n) == n as i32
    }
}
pub(super) fn flush() -> bool {
    let q = unsafe { &mut *(&raw mut QUEUE) };
    q.flush();
    !q.failed
}
