#![no_std]
#![no_main]

// One executable can be the producer, a forwarding stage, or the consumer.
use libquartz::{DENIED, END, GONE, Launch};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let Some(input) = env.lookup(b"file").or_else(|| env.lookup(b"in")) else {
        (env.exit)(1)
    };
    let Some(output) = env.lookup(b"out").or_else(|| env.lookup(b"display")) else {
        (env.exit)(2)
    };
    let mut buffer = [0; 997];
    if env.read(output.handle, &mut buffer) != DENIED || env.write(input.handle, b"bad") != DENIED {
        (env.exit)(3);
    }
    loop {
        let n = env.read(input.handle, &mut buffer);
        if n == END {
            (env.exit)(0);
        }
        if n < 0 {
            (env.exit)(4);
        }
        let mut rest = &buffer[..n as usize];
        while !rest.is_empty() {
            let sent = env.write(output.handle, rest);
            if sent == GONE {
                (env.exit)(5);
            }
            if sent <= 0 {
                (env.exit)(6);
            }
            rest = &rest[sent as usize..];
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
