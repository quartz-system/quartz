// Raw DEFLATE streams for ZIP readers. No allocation proportional to file size.
use super::heap::{free, malloc};
use miniz_oxide::{
    DataFormat, MZFlush,
    inflate::stream::{InflateState, inflate},
};

#[unsafe(no_mangle)]
pub extern "C" fn quartz_inflate_open() -> *mut InflateState {
    unsafe {
        let p = malloc(size_of::<InflateState>()).cast::<InflateState>();
        if !p.is_null() {
            p.write(InflateState::new(DataFormat::Raw));
        }
        p
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn quartz_inflate_reset(state: &mut InflateState) {
    state.reset(DataFormat::Raw);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn quartz_inflate_close(state: *mut InflateState) {
    if !state.is_null() {
        unsafe {
            state.drop_in_place();
            free(state.cast());
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn quartz_inflate(
    state: &mut InflateState,
    src: *const u8,
    available: &mut u32,
    dst: *mut u8,
    space: &mut u32,
) -> i32 {
    let input = if *available == 0 {
        &[]
    } else {
        unsafe { core::slice::from_raw_parts(src, *available as usize) }
    };
    let output = unsafe { core::slice::from_raw_parts_mut(dst, *space as usize) };
    let result = inflate(state, input, output, MZFlush::None);
    *available -= result.bytes_consumed as u32;
    *space -= result.bytes_written as u32;
    match result.status {
        Ok(status) => status as i32,
        Err(error) => error as i32,
    }
}
