#![no_std]
#![no_main]

use libquartz::{END, Launch};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let Some(out) = env.lookup(b"out") else {
        (env.exit)(1)
    };
    let mut buffer = [0; 1024];
    for role in [b"left".as_slice(), b"right"] {
        let Some(input) = env.lookup(role) else {
            (env.exit)(2)
        };
        loop {
            match env.read(input.handle, &mut buffer) {
                END => break,
                n @ 1..=1024 if env.write(out.handle, &buffer[..n as usize]) == n => (),
                _ => (env.exit)(3),
            }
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
