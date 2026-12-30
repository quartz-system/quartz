#[path = "../sha.rs"]
mod sha;
pub fn digest(data: &[u8]) -> String {
    let mut hash = sha::Hash::new();
    hash.update(data);
    let h = hash.finish();
    use std::fmt::Write;
    let mut text = String::with_capacity(64);
    for word in h {
        write!(text, "{word:02x}").unwrap();
    }
    text
}

#[test]
fn sha_vectors() {
    assert_eq!(
        digest(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

#[test]
fn split_digest_matches_whole_input() {
    let bytes = [85; 513];
    for length in [0, 1, 55, 56, 63, 64, 65, 127, 512, 513] {
        let mut full = sha::Hash::new();
        full.update(&bytes[..length]);
        let expected = full.finish();
        for size in 1..=65 {
            let mut parts = sha::Hash::new();
            for part in bytes[..length].chunks(size) {
                parts.update(part)
            }
            assert_eq!(parts.finish(), expected);
        }
    }
}
