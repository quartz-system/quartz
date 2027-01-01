// Private QGL1 wire numbers. Append only. Keep pointer, pixel layout and
// client array state out of this list. The helper must validate those separately.
scalars! {
    64 glBindFramebuffer(a: u32, b: u32);
    65 glBindRenderbuffer(a: u32, b: u32);
    66 glBlitFramebuffer(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32, h: i32, i: u32, j: u32);
    67 glFramebufferRenderbuffer(a: u32, b: u32, c: u32, d: u32);
    68 glFramebufferTexture1D(a: u32, b: u32, c: u32, d: u32, e: i32);
    69 glFramebufferTexture2D(a: u32, b: u32, c: u32, d: u32, e: i32);
    70 glFramebufferTexture3D(a: u32, b: u32, c: u32, d: u32, e: i32, f: i32);
    71 glFramebufferTextureLayer(a: u32, b: u32, c: u32, d: i32, e: i32);
    72 glGenerateMipmap(a: u32);
    73 glRenderbufferStorage(a: u32, b: u32, c: i32, d: i32);
    74 glRenderbufferStorageMultisample(a: u32, b: i32, c: u32, d: i32, e: i32);
    75 glActiveTexture(a: u32);
    76 glAttachShader(a: u32, b: u32);
    77 glBeginQuery(a: u32, b: u32);
    78 glBindTexture(a: u32, b: u32);
    79 glBindVertexArray(a: u32);
    80 glBlendEquation(a: u32);
    81 glBlendFunc(a: u32, b: u32);
    82 glBlendFuncSeparate(a: u32, b: u32, c: u32, d: u32);
    83 glClear(a: u32);
    84 glClearColor(a: f32, b: f32, c: f32, d: f32);
    85 glClearDepth(a: f64);
    86 glClearStencil(a: i32);
    87 glColorMask(a: u8, b: u8, c: u8, d: u8);
    88 glCompileShader(a: u32);
    89 glCopyTexImage2D(a: u32, b: i32, c: u32, d: i32, e: i32, f: i32, g: i32, h: i32);
    90 glCopyTexSubImage2D(a: u32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32, h: i32);
    91 glCopyTexSubImage3D(a: u32, b: i32, c: i32, d: i32, e: i32, f: i32, g: i32, h: i32, i: i32);
    92 glCullFace(a: u32);
    93 glDeleteProgram(a: u32);
    94 glDeleteShader(a: u32);
    95 glDepthFunc(a: u32);
    96 glDepthMask(a: u8);
    97 glDepthRange(a: f64, b: f64);
    98 glDepthRangef(a: f32, b: f32);
    99 glDetachShader(a: u32, b: u32);
    100 glDisable(a: u32);
    101 glDisableVertexAttribArray(a: u32);
    102 glDrawArrays(a: u32, b: i32, c: i32);
    103 glDrawBuffer(a: u32);
    104 glEnable(a: u32);
    105 glEndQuery(a: u32);
    106 glFinish();
    107 glFlush();
    108 glHint(a: u32, b: u32);
    109 glLinkProgram(a: u32);
    110 glPointSize(a: f32);
    111 glPolygonMode(a: u32, b: u32);
    112 glPolygonOffset(a: f32, b: f32);
    113 glReadBuffer(a: u32);
    114 glSampleCoverage(a: f32, b: u8);
    115 glScissor(a: i32, b: i32, c: i32, d: i32);
    116 glStencilFunc(a: u32, b: i32, c: u32);
    117 glStencilMask(a: u32);
    118 glStencilOp(a: u32, b: u32, c: u32);
    119 glTexParameterf(a: u32, b: u32, c: f32);
    120 glTexParameteri(a: u32, b: u32, c: i32);
    121 glUniform1f(a: i32, b: f32);
    122 glUniform1i(a: i32, b: i32);
    123 glUniform2f(a: i32, b: f32, c: f32);
    124 glUniform2i(a: i32, b: i32, c: i32);
    125 glUniform3f(a: i32, b: f32, c: f32, d: f32);
    126 glUniform3i(a: i32, b: i32, c: i32, d: i32);
    127 glUniform4f(a: i32, b: f32, c: f32, d: f32, e: f32);
    128 glUniform4i(a: i32, b: i32, c: i32, d: i32, e: i32);
    129 glUniformBlockBinding(a: u32, b: u32, c: u32);
    130 glUseProgram(a: u32);
    131 glValidateProgram(a: u32);
    132 glVertexAttrib1d(a: u32, b: f64);
    133 glVertexAttrib1f(a: u32, b: f32);
    134 glVertexAttrib1s(a: u32, b: i16);
    135 glVertexAttrib2d(a: u32, b: f64, c: f64);
    136 glVertexAttrib2f(a: u32, b: f32, c: f32);
    137 glVertexAttrib2s(a: u32, b: i16, c: i16);
    138 glVertexAttrib3d(a: u32, b: f64, c: f64, d: f64);
    139 glVertexAttrib3f(a: u32, b: f32, c: f32, d: f32);
    140 glVertexAttrib3s(a: u32, b: i16, c: i16, d: i16);
    141 glVertexAttrib4Nub(a: u32, b: u8, c: u8, d: u8, e: u8);
    142 glVertexAttrib4d(a: u32, b: f64, c: f64, d: f64, e: f64);
    143 glVertexAttrib4f(a: u32, b: f32, c: f32, d: f32, e: f32);
    144 glVertexAttrib4s(a: u32, b: i16, c: i16, d: i16, e: i16);
    145 glViewport(a: i32, b: i32, c: i32, d: i32);
}

objects! {
    160 glGenTextures glDeleteTextures;
    162 glGenVertexArrays glDeleteVertexArrays;
    164 glGenFramebuffers glDeleteFramebuffers;
    166 glGenRenderbuffers glDeleteRenderbuffers;
    168 glGenQueries glDeleteQueries;
    170 glGenBuffers glDeleteBuffers;
}
queries! {
    180 glIsBuffer u8;
    181 glIsEnabled u8;
    182 glIsFramebuffer u8;
    183 glIsQuery u8;
    184 glIsRenderbuffer u8;
    185 glCheckFramebufferStatus u32;
}

vectors! {
    200 glVertexAttrib1dv f64 1;
    201 glVertexAttrib1fv f32 1;
    202 glVertexAttrib1sv i16 1;
    203 glVertexAttrib2dv f64 2;
    204 glVertexAttrib2fv f32 2;
    205 glVertexAttrib2sv i16 2;
    206 glVertexAttrib3dv f64 3;
    207 glVertexAttrib3fv f32 3;
    208 glVertexAttrib3sv i16 3;
    209 glVertexAttrib4Nbv i8 4;
    210 glVertexAttrib4Niv i32 4;
    211 glVertexAttrib4Nsv i16 4;
    212 glVertexAttrib4Nubv u8 4;
    213 glVertexAttrib4Nuiv u32 4;
    214 glVertexAttrib4Nusv u16 4;
    215 glVertexAttrib4bv i8 4;
    216 glVertexAttrib4dv f64 4;
    217 glVertexAttrib4fv f32 4;
    218 glVertexAttrib4iv i32 4;
    219 glVertexAttrib4sv i16 4;
    220 glVertexAttrib4ubv u8 4;
    221 glVertexAttrib4uiv u32 4;
    222 glVertexAttrib4usv u16 4;
}
uniforms! {
    230 glUniform1fv f32 1;
    231 glUniform1iv i32 1;
    232 glUniform2fv f32 2;
    233 glUniform2iv i32 2;
    234 glUniform3fv f32 3;
    235 glUniform3iv i32 3;
    236 glUniform4fv f32 4;
    237 glUniform4iv i32 4;
}

// Size of a tightly addressed transfer with default row length and no skips.
fn pixel_bytes(w: u32, h: u32, d: u32, format: u32, ty: u32, align: u32) -> Option<usize> {
    if w > 16384 || h > 16384 || d > 2048 || !matches!(align, 1 | 2 | 4 | 8) {
        return None;
    }
    let channels = match format {
        0x1902..=0x1906 | 0x1909 | 0x8d94 => 1,
        0x8227 | 0x190a | 0x8228 => 2,
        0x1907 | 0x80e0 | 0x8d98 => 3,
        0x1908 | 0x80e1 | 0x8d99 => 4,
        0x84f9 if ty == 0x84fa => 1,
        _ => return None,
    };
    let bytes = match ty {
        0x1400 | 0x1401 => channels,
        0x1402 | 0x1403 | 0x140b => channels * 2,
        0x1404..=0x1406 => channels * 4,
        0x8033 | 0x8034 | 0x8363..=0x8366 => 2,
        0x8035 | 0x8036 | 0x8367 | 0x8368 | 0x84fa | 0x8c3b => 4,
        _ => return None,
    };
    let row = w * bytes;
    let rows = h as usize * d as usize;
    let n = if rows == 0 {
        0
    } else {
        row.next_multiple_of(align) as usize * (rows - 1) + row as usize
    };
    (n <= 64 << 20).then_some(n)
}

// Void commands only. Exclude glFinish and glFlush.
fn batchable(op: u32) -> bool {
    matches!(op, 30 | 64..=105 | 108..=159 | 200..=237 | 245..=248 | 251..=259)
}
