#![no_std]
#![no_main]

mod panic;
use libquartz::{DENIED, FULL, GONE, Launch, TERMINATED};

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let spin = env.lookup(b"spin").unwrap().handle;
    let send = env.lookup(b"send").unwrap().handle;
    let Some(branch) = env.lookup(b"branch") else {
        let leaf = env.spawn(spin, "");
        if leaf <= 0 || env.terminate(1) != GONE {
            (env.exit)(51)
        }
        // Signal only once the grandchild is running. Force backpressure.
        for i in 0..12 {
            let mut data = &[i; 1024][..];
            while !data.is_empty() {
                let n = env.write(send, data);
                if n <= 0 {
                    (env.exit)(52)
                }
                data = &data[n as usize..];
            }
        }
        (env.exit)(env.wait(leaf as u32) as u8)
    };
    // Parent fixture plan assigns handles in import order.
    if env.spawn(branch.handle, "spin 2\nsend 4\noutput 4") != DENIED
        || env.spawn(3, "in 5\nout 8") != DENIED
    {
        (env.exit)(53)
    }
    let relay = env.spawn(3, "in 5\nout 6");
    let child = env.spawn(branch.handle, "spin 2\nsend 4");
    if relay <= 0 || child <= 0 || env.write(send, b"x") >= 0 || env.seal(5) != DENIED {
        (env.exit)(54)
    }
    let mut buf = [0; 601];
    let mut total = 0;
    while total < 12288 {
        let n = env.read(7, &mut buf);
        if n <= 0 {
            (env.exit)(55)
        }
        for b in &buf[..n as usize] {
            if *b != (total / 1024) as u8 {
                (env.exit)(56)
            }
            total += 1;
        }
    }
    let last = env.spawn(spin, "");
    if last <= 0 || env.spawn(spin, "") != FULL {
        (env.exit)(57)
    }
    if env.terminate(child as u32) != 0
        || env.wait(child as u32) != TERMINATED
        || env.terminate(child as u32) != GONE
    {
        (env.exit)(58)
    }
    if env.read(7, &mut buf) != 0 || env.wait(relay as u32) != 0 {
        (env.exit)(59)
    }
    if env.terminate(last as u32) != 0 || env.wait(last as u32) != TERMINATED {
        (env.exit)(60)
    }
    // Reuse every slot after reaping. relay exits 1 without an input.
    let mut ids = [0; 4];
    for id in &mut ids {
        *id = env.spawn(3, "");
        if *id <= last {
            (env.exit)(61)
        }
    }
    for id in ids.into_iter().rev() {
        if env.wait(id as u32) != 1 {
            (env.exit)(62)
        }
    }
    (env.exit)(0)
}
