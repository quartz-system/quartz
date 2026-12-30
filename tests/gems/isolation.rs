#![no_std]
#![no_main]

// Both instances use the same virtual stack addresses on native quartz.
// Exchange a byte through two directed links while retaining private state.
use libquartz::Launch;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let (Some(seed), Some(input), Some(output)) =
        (env.lookup(b"seed"), env.lookup(b"in"), env.lookup(b"out"))
    else {
        (env.exit)(1)
    };
    let mut private = [0u8; 1];
    if env.read(seed.handle, &mut private) != 1 {
        (env.exit)(2);
    }
    let expected = private[0];
    let mut peer = [0u8; 1];
    for _ in 0..128 {
        if env.write(output.handle, &private) != 1 || env.read(input.handle, &mut peer) != 1 {
            (env.exit)(3);
        }
        if peer[0] == expected || unsafe { private.as_ptr().read_volatile() } != expected {
            (env.exit)(4);
        }
    }
    (env.exit)(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
