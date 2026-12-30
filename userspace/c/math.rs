// Preserve the x86-64 C ABI for both float and double.
macro_rules! unary {
    ($($name:ident, $single:ident;)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(x:f64)->f64 {libm::$name(x)}
        #[unsafe(no_mangle)]
        pub extern "C" fn $single(x:f32)->f32 {libm::$single(x)}
    )*};
}
macro_rules! binary {
    ($($name:ident, $single:ident;)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(x:f64,y:f64)->f64 {libm::$name(x,y)}
        #[unsafe(no_mangle)]
        pub extern "C" fn $single(x:f32,y:f32)->f32 {libm::$single(x,y)}
    )*};
}
unary! {
    sqrt,sqrtf; fabs,fabsf; floor,floorf; ceil,ceilf; round,roundf; rint,rintf; trunc,truncf;
    sin,sinf; cos,cosf; tan,tanf; asin,asinf; acos,acosf; atan,atanf;
    exp,expf; log,logf; log10,log10f; log2,log2f;
}
binary! {
    atan2,atan2f; pow,powf; fmod,fmodf; hypot,hypotf;
    fmin,fminf; fmax,fmaxf; copysign,copysignf;
}

#[unsafe(no_mangle)]
pub extern "C" fn lrintf(x: f32) -> i64 {
    let result: i64;
    unsafe {
        core::arch::asm!("cvtss2si {}, {}",out(reg) result,in(xmm_reg)x,options(nomem,nostack))
    }
    result
}

#[unsafe(no_mangle)]
pub extern "C" fn ldexp(x: f64, n: i32) -> f64 {
    libm::scalbn(x, n)
}
