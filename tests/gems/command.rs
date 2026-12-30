#![no_std]
#![no_main]

// Standalone launch harness for agate until the mica shell can invoke it.
use libquartz::Launch;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    #[cfg(cat)]
    let (input, output, run) = (b"file".as_slice(), b"out".as_slice(), agate::cat);
    #[cfg(wc)]
    let (input, output, run) = (b"in".as_slice(), b"display".as_slice(), agate::wc);
    let (Some(input), Some(output)) = (env.lookup(input), env.lookup(output)) else {
        (env.exit)(1)
    };
    let io = agate::Io {
        env,
        input: input.handle,
        output: output.handle,
    };
    (env.exit)(u8::from(run(&io).is_err()))
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
