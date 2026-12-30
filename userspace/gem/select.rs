//! Select only from a verified, bounded catalog supplied as a read-only document.
#![no_std]
#![no_main]
mod choice;
use libquartz::Launch;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let input = env.lookup(b"catalog").unwrap().handle;
    let output = env.lookup(b"selection").unwrap().handle;
    let Some(index) = choice::choose(|buf| env.read(input, buf).try_into().ok()) else {
        (env.exit)(10)
    };
    let n = env.write(output, &index.to_be_bytes());
    (env.exit)(if n == 4 { 0 } else { 9 })
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
