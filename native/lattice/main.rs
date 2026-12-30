#![no_std]
#![no_main]

use composition::{Image, Scope};
use core::arch::{asm, global_asm};
use libquartz::Launch;

global_asm!(include_str!("../prism/boot.S"));
global_asm!(include_str!("context.S"));

unsafe extern "C" {
    fn run_user(pc: usize, sp: usize, env: *mut Launch, scope: *mut ()) -> u32;
    static gate: u8;
    static tick: u8;
    static fault: u8;
    static fault_code: u8;
    static stubs: u8;
    static send: u8;
    static finish: u8;
    static stubs_end: u8;
}

const CODE: usize = 0x800000;
const TRAMPOLINE: usize = CODE + 0x100000;
const STACK: usize = 0xc00000;

fn output(bytes: &[u8]) -> bool {
    for &byte in bytes {
        unsafe { depth::out(0xe9, byte) }
    }
    true
}

fn halt(status: u8) -> ! {
    unsafe {
        depth::out(0xf4, status);
        loop {
            asm!("hlt")
        }
    }
}

// Only one CPU and one running context. Interrupts stay masked while dispatching.
#[unsafe(no_mangle)]
extern "C" fn dispatch(
    handle: u32,
    address: usize,
    len: usize,
    scope: &mut Scope,
    service: usize,
) -> i64 {
    // The two user pages are contiguous. Only the stack page is writable.
    let start = match service {
        0 => 0xa00000,
        2 => CODE,
        _ => return -1,
    };
    if len > libquartz::BLOCK || address < start || address > STACK - len {
        return -1;
    }
    unsafe {
        if service == 0 {
            let target = core::slice::from_raw_parts_mut(address as *mut u8, len);
            i64::from(scope.read(handle, target))
        } else {
            let bytes = core::slice::from_raw_parts(address as *const u8, len);
            i64::from(scope.write(handle, bytes, output))
        }
    }
}

// Bootloader-provided modules are trusted inputs and must precede user memory.
unsafe fn module(list: *const u32, index: usize) -> &'static [u8] {
    unsafe {
        let start = *list.add(index * 4) as usize;
        let end = *list.add(index * 4 + 1) as usize;
        assert!(start > 0 && start <= end && end <= CODE);
        core::slice::from_raw_parts(start as *const u8, end - start)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn kernel(info: *const u32) -> ! {
    unsafe {
        assert!(*info & 8 != 0);
        let count = *info.add(5);
        let list = *info.add(6) as *const u32;
        if !(2..=32).contains(&count) {
            halt(20);
        }
        depth::install_gates(
            &raw const gate as usize,
            &raw const fault as usize,
            &raw const fault_code as usize,
            &raw const tick as usize,
        );
        depth::start_ticks();
        let mut parts: [&[u8]; 32] = [&[]; 32];
        let parts = &mut parts[..count as usize];
        for (i, part) in parts.iter_mut().enumerate() {
            *part = module(list, i);
        }
        let status = composition::session(parts, run);
        halt(status);
    }
}

fn run(image: &Image, mut scope: Scope) -> u8 {
    unsafe {
        let gem = image.code;

        // Fill both user pages before dropping privilege. Temporarily clear WP
        // while populating the read-only code mapping on this single CPU.
        asm!("mov rax, cr0", "btr rax, 16", "mov cr0, rax", out("rax") _);
        core::ptr::write_bytes(CODE as *mut u8, 0, STACK - CODE);
        image.load(core::slice::from_raw_parts_mut(CODE as *mut u8, gem.len()));
        let first = &raw const stubs as usize;
        let length = &raw const stubs_end as usize - first;
        core::ptr::copy_nonoverlapping(first as *const u8, TRAMPOLINE as *mut u8, length);
        asm!("mov rax, cr0", "bts rax, 16", "mov cr0, rax", out("rax") _);

        let env = ((STACK - size_of::<Launch>()) & !15) as *mut Launch;
        env.write(scope.launch(
            core::mem::transmute(TRAMPOLINE),
            core::mem::transmute(TRAMPOLINE + (&raw const send as usize - first)),
            core::mem::transmute(TRAMPOLINE + (&raw const finish as usize - first)),
        ));
        let status = run_user(CODE, env as usize - 8, env, (&raw mut scope).cast());
        match status {
            256 => 21,
            257 => 22,
            code => code as u8,
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    output(b"!");
    halt(10)
}
