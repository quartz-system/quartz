#![no_std]
#![no_main]
use libquartz::Launch;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let handle = |name: &[u8]| env.lookup(name).unwrap().handle;
    let send = handle(b"send");
    let receive = handle(b"receive");
    assert!(env.lookup(b"nic").is_none());
    let mut tag = [0];
    assert_eq!(env.read(handle(b"message"), &mut tag), 1);
    assert_eq!(env.read(send, &mut tag), libquartz::DENIED);
    assert_eq!(env.write(receive, &tag), libquartz::DENIED);
    if tag == *b"E" {
        // A failed launch plan closes both client streams before any TCP request.
        let mut byte = [0];
        if env.read(receive, &mut byte) == 0 {
            (env.exit)(0)
        }
        (env.exit)(1)
    }
    for _ in 0..8 {
        assert_eq!(env.write(send, &tag), 1);
        let mut reply = [0];
        let n = env.read(receive, &mut reply);
        if tag == *b"X" {
            assert_eq!(n, 0);
            break;
        }
        assert_eq!(n, 1);
        assert_eq!(reply, tag);
    }
    if tag != *b"X" {
        let mut data = [tag[0]; 4096];
        assert_eq!(env.write(send, &data), 4096);
        let mut used = 0;
        data.fill(0);
        while used < data.len() {
            let n = env.read(receive, &mut data[used..]);
            assert!(n > 0);
            used += n as usize;
        }
        assert!(data.iter().all(|b| *b == tag[0]));
    }
    assert_eq!(env.seal(send), 0);
    assert_eq!(env.seal(send), libquartz::DENIED);
    env.write(handle(b"display"), &tag);
    (env.exit)(0)
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
