//! Enumerate only the directory supplied by the caller.
#![no_main]
#![no_std]
pub mod name;
use libquartz::Launch;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let Some(root) = env.lookup(b"root") else {
        (env.exit)(9)
    };
    let Some(display) = env.lookup(b"display") else {
        (env.exit)(9)
    };
    let mut buf = [0; 256];
    loop {
        let n = env.read(root.handle, &mut buf);
        if n <= 0 {
            (env.exit)(if n == 0 { 0 } else { 9 })
        }
        let entry = &mut buf[..n as usize];
        if let Ok(text) = core::str::from_utf8(entry)
            && text.strip_suffix('/').is_some_and(name::candidate)
        {
            entry[n as usize - 1] = b'\n';
            if env.write(display.handle, entry) != n {
                (env.exit)(9)
            }
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
