#![no_std]
#![no_main]
use libquartz::{DENIED, FULL, GONE, Launch};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let program = env.lookup(b"run").unwrap().handle;
    // Plan order gives out=2, input=3, once=5, bad=6, crash=7.
    let grants = "mode 3\nout 2";
    for invalid in [
        "",
        "mode 3",
        "mode 1\nout 2",
        "mode 2\nout 3",
        "mode 5\nout 2",
        "mode 9\nout 2",
        "mode 3\nout console",
        "mode 3\nmode 4\nout 2",
    ] {
        if env.spawn(program, invalid) != DENIED {
            (env.exit)(41)
        }
    }
    if env.spawn(3, grants) != DENIED {
        (env.exit)(42)
    }
    let first = env.spawn(program, "mode 6\nout 2");
    if first <= 0
        || env.spawn(program, grants) != FULL
        || env.wait(first as u32) != 7
        || env.wait(first as u32) != GONE
    {
        (env.exit)(43)
    }
    let second = env.spawn(program, "mode 7\nout 2");
    if second <= first || env.wait(first as u32) != GONE || env.wait(second as u32) != 21 {
        (env.exit)(44)
    }
    let last = env.spawn(program, grants);
    let mut byte = [0];
    if last <= second || env.read(3, &mut byte) != 1 || env.wait(last as u32) != 0 {
        (env.exit)(45)
    }
    if env.spawn(program, "mode 4\nout 2") <= 0 {
        (env.exit)(46)
    }
    if byte[0] == b'P' {
        unsafe { core::arch::asm!("ud2", options(noreturn)) }
    }
    (env.exit)(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
