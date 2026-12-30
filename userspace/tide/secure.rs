unsafe extern "C" {
    pub fn with_tls(env: *const core::ffi::c_void, count: u32) -> i32;
}
