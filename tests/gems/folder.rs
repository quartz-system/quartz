#![no_main]
#![no_std]
use libquartz::{CREATE, DENIED, LIST, Launch, OPEN};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    (env.exit)(run(env).err().unwrap_or(0))
}

fn run(env: &Launch) -> Result<(), u8> {
    let root = env
        .lookup(b"root")
        .or_else(|| env.lookup(b"writer"))
        .ok_or(9u8)?
        .handle;
    let display = env.lookup(b"display").ok_or(9u8)?.handle;
    let request = env.lookup(b"request").ok_or(9u8)?.handle;
    let mut buf = [0; 997];
    let n = env.read(request, &mut buf);
    if !(1..=512).contains(&n) {
        return Err(9);
    }
    let action = buf[0];
    let path = &buf[1..n as usize];
    if env.resolve(request, OPEN, path) != DENIED
        || env.seal(root) != DENIED
        || env.write(root, b"bad") != DENIED
    {
        return Err(8);
    }
    let h = if action == libquartz::MOVE {
        let i = path.iter().position(|&b| b == 0).ok_or(1u8)?;
        env.move_entry(root, &path[..i], &path[i + 1..])
    } else if action == LIST && path.is_empty() {
        root as i32
    } else {
        env.resolve(root, action, path)
    };
    if h < 0 {
        return Err((-h) as u8);
    }
    if action != CREATE && env.lookup(b"fault").is_some() {
        unsafe { core::arch::asm!("ud2", options(noreturn)) }
    }
    if h == 0 {
        return Ok(());
    }
    let (from, to) = if action == CREATE {
        (env.lookup(b"input").ok_or(9u8)?.handle, h as u32)
    } else {
        (h as u32, display)
    };
    loop {
        let n = env.read(from, &mut buf);
        if n == 0 {
            break;
        }
        if n < 0 {
            return Err(9);
        }
        let sent = env.write(to, &buf[..n as usize]);
        if sent != n {
            return Err(5);
        }
        if action == LIST && env.write(display, b"\n") != 1 {
            return Err(8);
        }
    }
    if action == CREATE && env.seal(to) != 0 {
        return Err(5);
    }
    if env.lookup(b"fault").is_some() {
        unsafe { core::arch::asm!("ud2", options(noreturn)) }
    }
    Ok(())
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
