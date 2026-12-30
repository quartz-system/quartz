#![no_std]
#![no_main]

mod panic;

// No calls or cooperative yields. Only a host deadline can end this launch.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(_: &libquartz::Launch) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
