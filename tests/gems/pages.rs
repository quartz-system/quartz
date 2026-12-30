#![no_std]
#![no_main]

mod panic;

// Native-only checks for the fixed Q35 preview map.
use core::arch::asm;
use libquartz::{INVALID, Launch};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let Some(test) = env.lookup(b"test") else {
        (env.exit)(1)
    };
    let mut mode = [0u8; 1];
    if env.read(test.handle, &mut mode) != 1 {
        (env.exit)(2);
    }
    let low = 0x9a0000 as *mut u8;
    unsafe {
        match mode[0] {
            b'd' => asm!("mov al, byte ptr [{}]", in(reg) 0x1_0080_0000usize, out("al") _),
            b'g' => asm!("mov al, byte ptr [{}]", in(reg) low.wrapping_sub(1), out("al") _),
            b'w' => asm!("mov byte ptr [0x20000000], 0"),
            b'e' => {
                low.write_volatile(0xc3);
                asm!("call {}",in(reg) low,clobber_abi("C"));
            }
            b'c' => {
                if low.read_volatile() != 0
                    || (env.read_fn)(test.handle, 0x9fffff as *mut u8, 2) != INVALID
                    || (env.read_fn)(test.handle, 0x20000000 as *mut u8, 1) != INVALID
                {
                    (env.exit)(3);
                }
                low.write_volatile(0x55);
                (env.exit)(0)
            }
            _ => (env.exit)(4),
        }
    }
    (env.exit)(5)
}
