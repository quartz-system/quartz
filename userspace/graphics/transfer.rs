// Variable-size calls. All pointer arguments refer to guest memory.
const LIMIT: usize = 64 << 20;
fn send(op: u32, a: u32, b: u32, p: *const u8, n: usize) -> u32 {
    if n == 0 {
        return call(op, a, b, &[]);
    }
    if p.is_null() || n > 4080 {
        return !0;
    }
    call(op, a, b, unsafe { core::slice::from_raw_parts(p, n) })
}
fn args(op: u32, a: u32, b: u32, v: &[u32]) -> u32 {
    send(op, a, b, v.as_ptr().cast(), size_of_val(v))
}
fn upload(p: *const u8, n: usize) -> bool {
    if n > LIMIT {
        return false;
    }
    if n == 0 || p.is_null() {
        return true;
    }
    for (i, part) in unsafe { core::slice::from_raw_parts(p, n) }
        .chunks(4080)
        .enumerate()
    {
        if call(30, 0, (i * 4080) as u32, part) != 0 {
            return false;
        }
    }
    true
}
fn receive(out: *mut u8, n: u32) -> bool {
    if n == 0 {
        return true;
    }
    if out.is_null() || n as usize > LIMIT {
        return false;
    }
    let Some(h) = screen() else { return false };
    let mut chunk = [0u8; 4096];
    for offset in (0..n as usize).step_by(4096) {
        let req = [33, offset as u32, 0, 0];
        unsafe {
            if ((*ENV).write_fn)(h, req.as_ptr().cast(), 16) != 16
                || ((*ENV).read_fn)(h, chunk.as_mut_ptr(), 4096) != 4096
            {
                return false;
            }
            core::ptr::copy_nonoverlapping(
                chunk.as_ptr(),
                out.add(offset),
                (n as usize - offset).min(4096),
            );
        }
    }
    true
}
struct StringEntry {
    key: [u32; 2],
    next: *mut StringEntry,
}
static mut STRINGS: *mut StringEntry = null_mut();
fn string(key: u32, index: u32) -> *const u8 {
    unsafe {
        let mut p = STRINGS;
        while !p.is_null() {
            if (*p).key == [key, index] {
                return p.add(1).cast();
            }
            p = (*p).next;
        }
        let n = call(240, key, index, &[]);
        if !(1..=65536).contains(&n) {
            return null_mut();
        }
        p = calloc(1, size_of::<StringEntry>() + n as usize).cast();
        if p.is_null() {
            return null_mut();
        }
        let s = p.add(1).cast();
        if !receive(s, n) {
            free(p.cast());
            return null_mut();
        }
        p.write(StringEntry {
            key: [key, index],
            next: STRINGS,
        });
        STRINGS = p;
        s
    }
}
pub(super) fn close() {
    unsafe {
        UNPACK = 4;
        while !STRINGS.is_null() {
            let p = STRINGS;
            STRINGS = (*p).next;
            free(p.cast())
        }
        for map in &mut *(&raw mut MAPS) {
            free(map.0);
            *map = (null_mut(), 0, 0);
        }
    }
}
extern "C" fn glGetString(key: u32) -> *const u8 {
    string(key, !0)
}
extern "C" fn glGetStringi(key: u32, index: u32) -> *const u8 {
    string(key, index)
}
extern "C" fn glBindFragDataLocation(p: u32, i: u32, name: *const i8) {
    call(
        239,
        p,
        i,
        unsafe { CStr::from_ptr(name) }.to_bytes_with_nul(),
    );
}
extern "C" fn glBindAttribLocation(p: u32, i: u32, name: *const i8) {
    call(
        241,
        p,
        i,
        unsafe { CStr::from_ptr(name) }.to_bytes_with_nul(),
    );
}
extern "C" fn glGetAttribLocation(p: u32, name: *const i8) -> i32 {
    call(
        242,
        p,
        0,
        unsafe { CStr::from_ptr(name) }.to_bytes_with_nul(),
    ) as i32
}
extern "C" fn glGetUniformBlockIndex(p: u32, name: *const i8) -> u32 {
    call(
        243,
        p,
        0,
        unsafe { CStr::from_ptr(name) }.to_bytes_with_nul(),
    )
}
extern "C" fn glGetUniformIndices(p: u32, n: i32, names: *const *const i8, out: *mut u32) {
    for i in 0..n.max(0) as usize {
        unsafe { *out.add(i) = call(244, p, 0, CStr::from_ptr(*names.add(i)).to_bytes_with_nul()) }
    }
}
extern "C" fn glBindBuffer(t: u32, id: u32) {
    call(245, t, id, &[]);
}
extern "C" fn glBindBufferBase(t: u32, i: u32, id: u32) {
    args(246, t, i, &[id]);
}
extern "C" fn glBindBufferRange(t: u32, i: u32, id: u32, o: isize, n: isize) {
    if (0..=u32::MAX as isize).contains(&o) && (0..=u32::MAX as isize).contains(&n) {
        args(247, t, i, &[id, o as u32, n as u32]);
    }
}
extern "C" fn glBufferData(t: u32, n: isize, p: *const u8, usage: u32) {
    if upload(p, n as usize) {
        args(248, t, usage, &[n as u32, p.is_null() as u32]);
    }
}
extern "C" fn glBufferSubData(t: u32, o: isize, n: isize, p: *const u8) {
    if !p.is_null() && (0..=u32::MAX as isize).contains(&o) && upload(p, n as usize) {
        args(249, t, o as u32, &[n as u32]);
    }
}
// One temporary guest copy per mapped target. Host addresses never cross the boundary.
type Mapping = (*mut u8, u32, u32);
static mut MAPS: [Mapping; 4] = [(null_mut(), 0, 0); 4];
extern "C" fn glMapBuffer(t: u32, access: u32) -> *mut u8 {
    unsafe {
        let maps = &mut *(&raw mut MAPS);
        if maps.iter().any(|m| m.1 == t) {
            return null_mut();
        }
        let Some(m) = maps.iter_mut().find(|m| m.0.is_null()) else {
            return null_mut();
        };
        let n = call(250, t, access, &[]);
        if n == 0 || n as usize > LIMIT {
            return null_mut();
        }
        let p = calloc(1, n as usize);
        if p.is_null() || access != 0x88b9 && !receive(p, n) {
            free(p);
            return null_mut();
        }
        *m = (p, t, if access == 0x88b8 { 0 } else { n });
        p
    }
}
extern "C" fn glUnmapBuffer(t: u32) -> u8 {
    unsafe {
        let Some(m) = (&mut *(&raw mut MAPS))
            .iter_mut()
            .find(|m| m.1 == t && !m.0.is_null())
        else {
            return 0;
        };
        let ok = m.2 == 0 || upload(m.0, m.2 as usize) && args(249, t, 0, &[m.2]) == 0;
        free(m.0);
        *m = (null_mut(), 0, 0);
        ok as u8
    }
}
extern "C" fn glEnableVertexAttribArray(i: u32) {
    call(251, i, 0, &[]);
}
extern "C" fn glVertexAttribPointer(i: u32, n: i32, t: u32, norm: u8, stride: i32, p: *const u8) {
    if let Ok(offset) = u32::try_from(p as usize) {
        args(252, i, t, &[n as u32, norm as u32, stride as u32, offset]);
    }
}
extern "C" fn glDrawElements(mode: u32, n: i32, t: u32, p: *const u8) {
    if let Ok(offset) = u32::try_from(p as usize) {
        args(253, mode, t, &[n as u32, offset]);
    }
}
extern "C" fn glDrawBuffers(n: i32, p: *const u32) {
    if n >= 0 {
        send(254, n as u32, 0, p.cast(), n as usize * 4);
    }
}
extern "C" fn glPixelStorei(key: u32, v: i32) {
    if key == 0xcf5 && matches!(v, 1 | 2 | 4 | 8) {
        unsafe { UNPACK = v as u32 }
    }
    call(255, key, v as u32, &[]);
}
extern "C" fn glTexParameterfv(t: u32, k: u32, p: *const f32) {
    send(
        256,
        t,
        k,
        p.cast(),
        if matches!(k, 0x1004 | 0x8e46) { 16 } else { 4 },
    );
}
macro_rules! matrix {
    ($f:ident,$op:literal,$size:literal) => {
        extern "C" fn $f(loc: i32, n: i32, transpose: u8, p: *const f32) {
            if n > 0 && !p.is_null() && upload(p.cast(), n as usize * $size * $size * 4) {
                args($op, loc as u32, n as u32, &[transpose as u32]);
            }
        }
    };
}
matrix!(glUniformMatrix2fv, 257, 2);
matrix!(glUniformMatrix3fv, 258, 3);
matrix!(glUniformMatrix4fv, 259, 4);
fn extra(name: &[u8]) -> *const c_void {
    macro_rules! resolve {($($f:ident),*)=>{$(if name==stringify!($f).as_bytes(){return $f as *const c_void})*}}
    resolve!(
        glBindAttribLocation,
        glBindFragDataLocation,
        glBindBuffer,
        glBindBufferBase,
        glBindBufferRange,
        glBufferData,
        glBufferSubData,
        glCompressedTexImage2D,
        glCompressedTexImage3D,
        glCompressedTexSubImage2D,
        glCompressedTexSubImage3D,
        glDrawBuffers,
        glDrawElements,
        glEnableVertexAttribArray,
        glGetActiveAttrib,
        glGetActiveUniform,
        glGetActiveUniformBlockName,
        glGetActiveUniformBlockiv,
        glGetActiveUniformName,
        glGetActiveUniformsiv,
        glGetAttachedShaders,
        glGetAttribLocation,
        glGetBooleanv,
        glGetCompressedTexImage,
        glGetDoublev,
        glGetFloatv,
        glGetFramebufferAttachmentParameteriv,
        glGetIntegeri_v,
        glGetIntegerv,
        glGetQueryObjectiv,
        glGetQueryObjectuiv,
        glGetQueryiv,
        glGetRenderbufferParameteriv,
        glGetShaderSource,
        glGetString,
        glGetStringi,
        glGetTexImage,
        glGetTexLevelParameterfv,
        glGetTexLevelParameteriv,
        glGetTexParameterfv,
        glGetTexParameteriv,
        glGetUniformBlockIndex,
        glGetUniformIndices,
        glGetUniformfv,
        glGetUniformiv,
        glGetVertexAttribPointerv,
        glGetVertexAttribdv,
        glGetVertexAttribfv,
        glGetVertexAttribiv,
        glMapBuffer,
        glPixelStorei,
        glTexImage3D,
        glTexParameterfv,
        glTexSubImage2D,
        glTexSubImage3D,
        glUniformMatrix2fv,
        glUniformMatrix3fv,
        glUniformMatrix4fv,
        glUnmapBuffer,
        glVertexAttribPointer
    );
    uniform(name)
}
extern "C" fn glGetBooleanv(a: u32, out: *mut u8) {
    receive(out.cast(), args(260, a, 0, &[]));
}
extern "C" fn glGetDoublev(a: u32, out: *mut f64) {
    receive(out.cast(), args(261, a, 0, &[]));
}
extern "C" fn glGetFloatv(a: u32, out: *mut f32) {
    receive(out.cast(), args(262, a, 0, &[]));
}
extern "C" fn glGetIntegerv(a: u32, out: *mut i32) {
    receive(out.cast(), args(263, a, 0, &[]));
}
extern "C" fn glGetIntegeri_v(a: u32, b: u32, out: *mut i32) {
    receive(out.cast(), args(264, a, b as u32, &[]));
}
extern "C" fn glGetQueryObjectiv(a: u32, b: u32, out: *mut i32) {
    receive(out.cast(), args(265, a, b as u32, &[]));
}
extern "C" fn glGetQueryObjectuiv(a: u32, b: u32, out: *mut u32) {
    receive(out.cast(), args(266, a, b as u32, &[]));
}
extern "C" fn glGetQueryiv(a: u32, b: u32, out: *mut i32) {
    receive(out.cast(), args(267, a, b as u32, &[]));
}
extern "C" fn glGetRenderbufferParameteriv(a: u32, b: u32, out: *mut i32) {
    receive(out.cast(), args(268, a, b as u32, &[]));
}
extern "C" fn glGetTexLevelParameterfv(a: u32, b: i32, c: u32, out: *mut f32) {
    receive(out.cast(), args(269, a, b as u32, &[c]));
}
extern "C" fn glGetTexLevelParameteriv(a: u32, b: i32, c: u32, out: *mut i32) {
    receive(out.cast(), args(270, a, b as u32, &[c]));
}
extern "C" fn glGetTexParameterfv(a: u32, b: u32, out: *mut f32) {
    receive(out.cast(), args(271, a, b as u32, &[]));
}
extern "C" fn glGetTexParameteriv(a: u32, b: u32, out: *mut i32) {
    receive(out.cast(), args(272, a, b as u32, &[]));
}
extern "C" fn glGetVertexAttribdv(a: u32, b: u32, out: *mut f64) {
    receive(out.cast(), args(273, a, b as u32, &[]));
}
extern "C" fn glGetVertexAttribfv(a: u32, b: u32, out: *mut f32) {
    receive(out.cast(), args(274, a, b as u32, &[]));
}
extern "C" fn glGetVertexAttribiv(a: u32, b: u32, out: *mut i32) {
    receive(out.cast(), args(275, a, b as u32, &[]));
}
extern "C" fn glGetVertexAttribPointerv(a: u32, b: u32, out: *mut *mut u8) {
    receive(out.cast(), args(276, a, b as u32, &[]));
}
extern "C" fn glGetFramebufferAttachmentParameteriv(a: u32, b: u32, c: u32, out: *mut i32) {
    receive(out.cast(), args(277, a, b as u32, &[c]));
}
extern "C" fn glGetUniformfv(a: u32, b: i32, out: *mut f32) {
    receive(out.cast(), args(278, a, b as u32, &[]));
}
extern "C" fn glGetUniformiv(a: u32, b: i32, out: *mut i32) {
    receive(out.cast(), args(279, a, b as u32, &[]));
}
fn text(
    op: u32,
    a: u32,
    b: u32,
    max: i32,
    len: *mut i32,
    size: *mut i32,
    ty: *mut u32,
    out: *mut u8,
) {
    let n = call(op, a, b, &[]);
    if n > 131072 {
        return;
    }
    let header = if op <= 281 { 8 } else { 0 };
    if n < header {
        return;
    }
    let cap = (n - header).min(max.saturating_sub(1).max(0) as u32);
    unsafe {
        let p = calloc(n as usize + 1, 1);
        if p.is_null() {
            return;
        }
        if receive(p, n) {
            if header != 0 {
                if !size.is_null() {
                    *size = p.cast::<i32>().read()
                }
                if !ty.is_null() {
                    *ty = p.add(4).cast::<u32>().read()
                }
            }
            if !len.is_null() {
                *len = cap as i32
            }
            if max > 0 && !out.is_null() {
                core::ptr::copy_nonoverlapping(p.add(header as usize), out, cap as usize);
                *out.add(cap as usize) = 0
            }
        }
        free(p);
    }
}
extern "C" fn glGetActiveAttrib(
    a: u32,
    b: u32,
    m: i32,
    l: *mut i32,
    s: *mut i32,
    t: *mut u32,
    p: *mut u8,
) {
    text(280, a, b, m, l, s, t, p)
}
extern "C" fn glGetActiveUniform(
    a: u32,
    b: u32,
    m: i32,
    l: *mut i32,
    s: *mut i32,
    t: *mut u32,
    p: *mut u8,
) {
    text(281, a, b, m, l, s, t, p)
}
extern "C" fn glGetActiveUniformBlockName(a: u32, b: u32, m: i32, l: *mut i32, p: *mut u8) {
    text(282, a, b, m, l, null_mut(), null_mut(), p)
}
extern "C" fn glGetActiveUniformName(a: u32, b: u32, m: i32, l: *mut i32, p: *mut u8) {
    text(283, a, b, m, l, null_mut(), null_mut(), p)
}
extern "C" fn glGetShaderSource(a: u32, m: i32, l: *mut i32, p: *mut u8) {
    text(284, a, 0, m, l, null_mut(), null_mut(), p)
}
extern "C" fn glGetAttachedShaders(a: u32, m: i32, l: *mut i32, p: *mut u32) {
    if m < 0 {
        return;
    }
    let n = call(285, a, m as u32, &[]);
    if receive(p.cast(), n) && !l.is_null() {
        unsafe { *l = (n / 4) as i32 }
    }
}
extern "C" fn glGetActiveUniformBlockiv(a: u32, b: u32, key: u32, p: *mut i32) {
    receive(p.cast(), args(286, a, b, &[key]));
}
extern "C" fn glGetActiveUniformsiv(a: u32, n: i32, ids: *const u32, key: u32, p: *mut i32) {
    if n > 0 {
        receive(p.cast(), send(287, a, key, ids.cast(), n as usize * 4));
    }
}
static mut UNPACK: u32 = 4;
fn image(
    op: u32,
    t: u32,
    l: i32,
    xyz: [i32; 3],
    whd: [i32; 3],
    internal: u32,
    f: u32,
    ty: u32,
    n: i32,
    p: *const u8,
) {
    let [w, h, d] = whd.map(|x| x as u32);
    let size = if p.is_null() {
        0
    } else if op >= 294 {
        n as usize
    } else {
        let Some(size) = pixel_bytes(w, h, d, f, ty, unsafe { UNPACK }) else {
            return;
        };
        size
    };
    if upload(p, size) {
        args(
            op,
            t,
            l as u32,
            &[
                xyz[0] as u32,
                xyz[1] as u32,
                xyz[2] as u32,
                w,
                h,
                d,
                internal,
                f,
                ty,
                size as u32,
                n as u32,
            ],
        );
    }
}
extern "C" fn glTexImage2D(
    t: u32,
    l: i32,
    i: i32,
    w: i32,
    h: i32,
    b: i32,
    f: u32,
    ty: u32,
    p: *const u8,
) {
    if b == 0 {
        image(290, t, l, [0; 3], [w, h, 1], i as u32, f, ty, 0, p)
    }
}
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
    if b == 0 {
        image(291, t, l, [0; 3], [w, h, d], i as u32, f, ty, 0, p)
    }
}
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
    image(292, t, l, [x, y, 0], [w, h, 1], 0, f, ty, 0, p)
}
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
    image(293, t, l, [x, y, z], [w, h, d], 0, f, ty, 0, p)
}
extern "C" fn glCompressedTexImage2D(
    t: u32,
    l: i32,
    i: u32,
    w: i32,
    h: i32,
    b: i32,
    n: i32,
    p: *const u8,
) {
    if b == 0 {
        image(294, t, l, [0; 3], [w, h, 1], i, 0, 0, n, p)
    }
}
extern "C" fn glCompressedTexImage3D(
    t: u32,
    l: i32,
    i: u32,
    w: i32,
    h: i32,
    d: i32,
    b: i32,
    n: i32,
    p: *const u8,
) {
    if b == 0 {
        image(295, t, l, [0; 3], [w, h, d], i, 0, 0, n, p)
    }
}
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
    image(296, t, l, [x, y, 0], [w, h, 1], f, 0, 0, n, p)
}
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
    image(297, t, l, [x, y, z], [w, h, d], f, 0, 0, n, p)
}
extern "C" fn glGetTexImage(t: u32, l: i32, f: u32, ty: u32, p: *mut u8) {
    receive(p, args(298, t, l as u32, &[f, ty]));
}
extern "C" fn glGetCompressedTexImage(t: u32, l: i32, p: *mut u8) {
    receive(p, call(299, t, l as u32, &[]));
}
