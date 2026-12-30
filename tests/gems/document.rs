#![no_std]
#![no_main]

use libquartz::{DENIED, END, GONE, Launch};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let mut buffer = [0; 1024];
    let Some(display) = env.lookup(b"display") else {
        (env.exit)(6)
    };
    let input = env.lookup(b"input").map_or(0, |entry| entry.handle);
    let print = |bytes: &[u8]| {
        if env.write(display.handle, bytes) != bytes.len() as i32 {
            (env.exit)(3);
        }
    };
    let cs: u16;
    unsafe { core::arch::asm!("mov {0:x}, cs", out(reg) cs) }
    if cs & 3 != 3
        || env.revision != libquartz::REVISION
        || env.read(3, &mut buffer) != DENIED
        || env.read(display.handle, &mut buffer) != DENIED
        || (input == 0 && env.read(1, &mut buffer) != DENIED)
        || env.write(input, b"!") != DENIED
    {
        (env.exit)(1);
    }
    let too_large = libquartz::BLOCK + 1;
    if unsafe { (env.write_fn)(display.handle, buffer.as_ptr(), too_large) } != libquartz::INVALID {
        (env.exit)(8);
    }
    print(b"write and sibling denied\n");

    // Negative control. Bypass the table and try Linux openat directly.
    let result: i64;
    unsafe {
        core::arch::asm!("syscall", inlateout("rax") 257_i64 => result,
            in("rdi") -100_i64, in("rsi") c"sibling.txt".as_ptr(), in("rdx") 0_u64,
            lateout("rcx") _, lateout("r11") _);
    }
    if result != -1 {
        (env.exit)(2);
    }
    print(b"direct open denied\n");
    loop {
        match env.read(input, &mut buffer) {
            END => break,
            DENIED if input == 0 => {
                print(b"no document");
                break;
            }
            GONE => {
                if env.read(input, &mut buffer) != GONE {
                    (env.exit)(5);
                }
                print(b"\nprovider gone");
                break;
            }
            n @ 1..=1024 => print(&buffer[..n as usize]),
            _ => (env.exit)(4),
        }
    }
    print(b"\n");
    (env.exit)(0)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
