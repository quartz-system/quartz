#![no_std]
#![no_main]

use libquartz::Launch;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let time = env.lookup(b"time").unwrap().handle;
    assert_eq!(env.read(time, &mut [0; 7]), libquartz::INVALID);
    assert_eq!(env.write(time, &[0; 8]), libquartz::DENIED);
    let now = || {
        let mut bytes = [0; 8];
        assert_eq!(env.read(time, &mut bytes), 8);
        u64::from_le_bytes(bytes)
    };
    let start = now();
    loop {
        let t = now();
        assert!(t >= start);
        if t > start {
            (env.exit)(0);
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
