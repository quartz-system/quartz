#![no_std]
#![no_main]

use libquartz::{BLOCK, DENIED, FULL, GONE, Launch};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let (Some(source), Some(target)) = (env.lookup(b"source"), env.lookup(b"target")) else {
        (env.exit)(1)
    };
    let mut action = [0];
    if let Some(mode) = env.lookup(b"mode") {
        if env.read(mode.handle, &mut action) != 1 {
            (env.exit)(2)
        }
    }
    let mut bytes = [0; BLOCK];
    let out = target.handle;
    if env.seal(source.handle) != DENIED
        || env.read(out, &mut bytes) != DENIED
        || env.write(source.handle, b"x") != DENIED
    {
        (env.exit)(3)
    }
    loop {
        let n = env.read(source.handle, &mut bytes);
        if n < 0 {
            (env.exit)(4)
        }
        if n == 0 {
            break;
        }
        let sent = env.write(out, &bytes[..n as usize]);
        if sent == FULL && env.seal(out) == FULL {
            (env.exit)(0)
        }
        if sent != n {
            (env.exit)(5)
        }
        if action[0] == b'p' {
            fault()
        }
    }
    if action[0] == b'a' {
        (env.exit)(0)
    }
    if env.seal(out) != 0 || env.seal(out) != GONE || env.write(out, b"x") != GONE {
        (env.exit)(6)
    }
    match action[0] {
        b'f' => fault(),
        b't' => loop {
            core::hint::spin_loop()
        },
        b'e' => (env.exit)(7),
        _ => (env.exit)(0),
    }
}

fn fault() -> ! {
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
