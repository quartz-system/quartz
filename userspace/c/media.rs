use super::{ENV, io::binding};
use libquartz::{AUDIO, DISPLAY, INPUT, READ, WRITE};

#[unsafe(no_mangle)]
unsafe extern "C" fn quartz_present(pixels: *const u8) -> i32 {
    let Some((_, b)) = binding(b"screen", DISPLAY, WRITE) else {
        return -1;
    };
    unsafe { present(b.handle, pixels, 320, 200) }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn quartz_mode(info: *mut u8) -> i32 {
    let Some((_, b)) = binding(b"screen", DISPLAY, READ | WRITE) else {
        return -1;
    };
    if unsafe { ((*ENV).read_fn)(b.handle, info, 8) } == 8 {
        0
    } else {
        -1
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn quartz_frame(pixels: *const u8, width: u16, height: u16) -> i32 {
    let Some((_, b)) = binding(b"screen", DISPLAY, READ | WRITE) else {
        return -1;
    };
    let mut info = [0u16; 4];
    if unsafe { quartz_mode(info.as_mut_ptr().cast()) } != 0 || info[..2] != [width, height] {
        return -1;
    }
    unsafe { present(b.handle, pixels, width as usize, height as usize) }
}

unsafe fn present(handle: u32, mut pixels: *const u8, width: usize, height: usize) -> i32 {
    let stride = 4 * width;
    let total = height * stride;
    for offset in (0..total).step_by(libquartz::BLOCK) {
        let n = (total - offset).min(libquartz::BLOCK);
        unsafe {
            if ((*ENV).write_fn)(handle, pixels, n) != n as i32 {
                return -1;
            }
            pixels = pixels.add(n);
        }
    }
    0
}
#[unsafe(no_mangle)]
unsafe extern "C" fn quartz_poll(event: *mut u8) -> i32 {
    let Some((_, b)) =
        binding(b"controls", INPUT, READ).or_else(|| binding(b"controls", INPUT, READ | WRITE))
    else {
        return -1;
    };
    match unsafe { ((*ENV).read_fn)(b.handle, event, 8) } {
        8 => 1,
        0 => 0,
        _ => -1,
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn quartz_audio(samples: *const u8) -> i32 {
    let Some((_, b)) = binding(b"sound", AUDIO, WRITE) else {
        return -1;
    };
    match unsafe { ((*ENV).write_fn)(b.handle, samples, 1920) } {
        1920 => 1,
        libquartz::WOULD_BLOCK => 0,
        _ => -1,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn quartz_capture(enabled: i32) -> i32 {
    let Some((_, b)) = binding(b"controls", INPUT, READ | WRITE) else {
        return -1;
    };
    let value = u8::from(enabled != 0);
    if unsafe { ((*ENV).write_fn)(b.handle, &value, 1) } == 1 {
        0
    } else {
        -1
    }
}

#[unsafe(no_mangle)]
extern "C" fn quartz_has_audio() -> i32 {
    i32::from(binding(b"sound", AUDIO, WRITE).is_some())
}
