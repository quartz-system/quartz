#![no_std]
#![no_main]

use libquartz::Launch;

// 1 MiB is a supervisor page on quartz and unmapped in the Linux worker.
// If the load completes, the fault containment test must fail.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    unsafe { core::arch::asm!("mov al, byte ptr [0x100000]", out("al") _) }
    (env.exit)(7)
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
