// Optional SDK codec. Return a malloc-owned buffer to the caller.
use super::heap::{free, malloc};
use core::alloc::{GlobalAlloc, Layout};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

struct Heap;
#[global_allocator]
static HEAP: Heap = Heap;
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.align() > 16 {
            return core::ptr::null_mut();
        }
        unsafe { malloc(layout.size()) }
    }
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        unsafe { free(p) }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn quartz_jpeg_bgra(
    src: *const u8,
    len: usize,
    w: &mut i32,
    h: &mut i32,
) -> *mut u8 {
    let input = unsafe { core::slice::from_raw_parts(src, len) };
    let options = DecoderOptions::default()
        .set_max_width(8192)
        .set_max_height(8192)
        .jpeg_set_out_colorspace(ColorSpace::BGRA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(input), options);
    let fail = core::ptr::null_mut();
    if decoder.decode_headers().is_err() {
        return fail;
    }
    let Some((width, height)) = decoder.dimensions() else {
        return fail;
    };
    let n = width * height * 4;
    let gray = decoder.input_colorspace() == Some(ColorSpace::Luma);
    if gray {
        decoder.set_options(options.jpeg_set_out_colorspace(ColorSpace::Luma));
    }
    let output = if gray { n / 4 } else { n };
    if decoder.output_buffer_size() != Some(output) {
        return fail;
    }
    unsafe {
        let p = super::heap::calloc(n, 1);
        if p.is_null() {
            return fail;
        }
        if decoder
            .decode_into(core::slice::from_raw_parts_mut(p, output))
            .is_err()
        {
            free(p);
            return fail;
        }
        // Expand grayscale masks backwards so the source can share the buffer.
        if gray {
            let pixels = core::slice::from_raw_parts_mut(p, n);
            for i in (0..output).rev() {
                let v = pixels[i];
                pixels[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
            }
        }
        *w = width as i32;
        *h = height as i32;
        p
    }
}
