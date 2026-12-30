#![no_std]
#![no_main]
use libquartz::Launch;

#[path = "../../userspace/tide/client.rs"]
mod client;
use client::*;

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn start(env: &Launch) -> ! {
    let mut net = Client {
        env,
        send: env.lookup(b"send").unwrap().handle,
        receive: env.lookup(b"receive").unwrap().handle,
    };
    let now = || {
        let clock = env.lookup(b"time").unwrap().handle;
        let mut b = [0; 8];
        assert_eq!(env.read(clock, &mut b), 8);
        u64::from_le_bytes(b)
    };
    let mut call = |op, slot, payload: &[u8]| {
        let mut data = [0; 256];
        let start = now();
        while now() - start < 5000 {
            match net.request(op, slot, payload, &mut data) {
                Err(BUSY) => continue,
                result => return (result, data),
            }
        }
        (env.exit)(81)
    };
    let mut info = [0; 2];
    env.read(env.lookup(b"message").unwrap().handle, &mut info);
    let tag = [info[0]];
    if tag == *b"M" {
        assert!(env.lookup(b"repository").is_none());
        assert_eq!(call(OPEN, 0, &300u32.to_be_bytes()).0, Err(INVALID));
        let ids = [0, 255, 256, 65536, 0xabcdef01, u32::MAX];
        for id in ids {
            assert_eq!(call(OPEN, id, &299u32.to_be_bytes()).0, Ok(0));
            assert_eq!(call(WRITE, id, &[id as u8]).0, Ok(0));
        }
        for id in ids {
            let (n, data) = call(READ, id, &[]);
            assert_eq!(n, Ok(1));
            assert_eq!(data[0], id as u8);
            assert_eq!(call(WRITE, id, b"!").0, Ok(0));
            if id != 0 {
                assert_eq!(call(CLOSE, id, &[]).0, Ok(0));
            }
        }
        for round in 1..=info[1] {
            let (n, data) = call(READ, 0, &[]);
            assert_eq!((n, data[0]), (Ok(1), round));
            assert_eq!(call(WRITE, 0, &[round]).0, Ok(0));
        }
        assert_eq!(call(CLOSE, 0, &[]).0, Ok(0));
        (env.exit)(0)
    }
    let display = env.lookup(b"display").unwrap().handle;
    if matches!(tag[0], b'V' | b'W') {
        assert_eq!(call(OPEN, 0, &[]).0, Ok(0));
        for i in 0..1024usize {
            let bytes: [u8; 256] = core::array::from_fn(|j| tag[0] ^ ((i * 256 + j) % 251) as u8);
            assert_eq!(call(WRITE, 0, &bytes).0, Ok(0));
        }
        assert_eq!(call(CLOSE, 0, &[]).0, Ok(0));
        env.write(display, &tag);
        (env.exit)(0)
    }
    if matches!(tag[0], b'S' | b'U') {
        assert_eq!(call(OPEN, 0, &[]).0, Ok(0));
        assert_eq!(call(WRITE, 0, &tag).0, Ok(0));
        if tag == *b"S" {
            let start = now();
            while now() - start < 300 {
                assert_eq!(call(RESOLVE, 0, &[]).0, Ok(4));
            }
        }
        let mut at = 0;
        while at < 65536 {
            let (n, bytes) = call(READ, 0, &[]);
            let n = n.unwrap();
            assert!(n > 0);
            for &byte in &bytes[..n] {
                assert_eq!(byte, tag[0] ^ (at % 251) as u8);
                at += 1;
            }
        }
        assert_eq!(at, 65536);
        assert_eq!(call(READ, 0, &[]).0, Err(CLOSED));
        env.write(display, &tag);
        (env.exit)(0)
    }
    if tag == *b"T" {
        let ids = [0, 1, 255, 256, 65536, u32::MAX];
        for id in ids {
            assert_eq!(call(OPEN, id, &[]).0, Ok(0));
        }
        for pass in 0..2 {
            if pass == 1 {
                let start = now();
                while now() - start < u64::from(info[1]) * 1000 {
                    assert_eq!(call(RESOLVE, 0, &[]).0, Ok(4));
                }
            }
            for id in ids {
                let payload = [id as u8 ^ pass; 256];
                assert_eq!(call(WRITE, id, &payload).0, Ok(0));
                let mut received = 0;
                while received < 256 {
                    let (n, data) = call(READ, id, &[]);
                    let n = n.unwrap();
                    assert!(n > 0);
                    assert_eq!(&data[..n], &payload[received..received + n]);
                    received += n;
                }
                if pass == 1 {
                    assert_eq!(call(CLOSE, id, &[]).0, Ok(0));
                }
            }
        }
        env.write(display, &tag);
        (env.exit)(0)
    }
    if tag == *b"G" {
        assert!(env.lookup(b"grants").is_none());
        assert_eq!(call(OPEN, 0, &u32::MAX.to_be_bytes()).0, Err(INVALID));
        env.write(display, b"G");
        while call(RESOLVE, 0, &u32::MAX.to_be_bytes()).0 == Err(INVALID) {}
        assert_eq!(call(OPEN, 0, &u32::MAX.to_be_bytes()).0, Ok(0));
        assert_eq!(call(WRITE, 0, b"A").0, Ok(0));
        let (n, bytes) = call(READ, 0, &[]);
        assert_eq!(n, Ok(1));
        assert_eq!(bytes[0], b'A');
        let start = now();
        for n in 0..32u8 {
            let id = u32::MAX;
            assert_eq!(call(OPEN, id, &u32::MAX.to_be_bytes()).0, Ok(0));
            assert_eq!(call(WRITE, id, &[n]).0, Ok(0));
            let (len, data) = call(READ, id, &[]);
            assert_eq!((len, data[0]), (Ok(1), n));
            assert_eq!(call(CLOSE, id, &[]).0, Ok(0));
        }
        while now() - start < 18000 {
            assert_eq!(call(RESOLVE, 0, &u32::MAX.to_be_bytes()).0, Ok(4))
        }
        assert_eq!(call(WRITE, 0, b"B").0, Ok(0));
        let (n, bytes) = call(READ, 0, &[]);
        assert_eq!((n, bytes[0]), (Ok(1), b'B'));
        env.write(display, b"A");
        while call(RESOLVE, 0, &u32::MAX.to_be_bytes()).0 == Ok(4) {}
        assert_eq!(call(READ, 0, &[]).0, Err(CLOSED));
        assert_eq!(call(OPEN, 0, &u32::MAX.to_be_bytes()).0, Err(INVALID));
        env.write(display, b"R");
        (env.exit)(0)
    }
    let extra = [info[1]];
    assert_eq!(call(RESOLVE, 0, &[info[1] + 1]).0, Err(INVALID));
    assert_eq!(call(OPEN, 0, &[info[1] + 1]).0, Err(INVALID));
    assert_eq!(call(RESOLVE, 0, &extra).0, Ok(4));
    assert!(env.lookup(b"routes").is_none());

    let opened = call(OPEN, 0, &[]).0;
    if tag == *b"F" && opened == Err(FAILED) {
        env.write(display, &tag);
        (env.exit)(0)
    }
    assert_eq!(opened, Ok(0));
    assert_eq!(call(OPEN, 0, &[]).0, Err(INVALID));
    if tag == *b"F" {
        if call(WRITE, 0, b"secret").0 != Err(FAILED) {
            (env.exit)(82)
        }
    } else {
        assert_eq!(call(OPEN, 1, &extra).0, Ok(0));
        for (round, id) in [1, 0, 1, 0].into_iter().enumerate() {
            if round == 2 {
                assert_eq!(call(CLOSE, 1, &[]).0, Ok(0));
                assert_eq!(call(READ, 1, &[]).0, Err(CLOSED));
                assert_eq!(call(OPEN, 1, &extra).0, Ok(0));
            }
            let msg = [tag[0], b'0' + round as u8, b'\n'];
            if call(WRITE, id, &msg).0 != Ok(0) {
                (env.exit)(83)
            }
            let (status, reply) = call(READ, id, &[]);
            if status != Ok(3) || reply[..3] != msg {
                (env.exit)(84)
            }
        }
    }
    env.write(display, &tag);
    (env.exit)(0)
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}
