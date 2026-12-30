//! Signed catalog order determines the newest release. Require continuity on sync.
pub fn choose(mut read: impl FnMut(&mut [u8]) -> Option<usize>) -> Option<u32> {
    let mut input = [0; 4096];
    let mut row = [0; 330];
    let mut query = [0; 330];
    let mut prefix = 0;
    let mut installed = 0;
    let mut recognized = false;
    let mut latest = None;
    let mut used = 0;
    let mut index = 0;
    loop {
        let n = read(&mut input)?;
        if n == 0 {
            break;
        }
        for &b in &input[..n] {
            if b != b'\n' {
                *row.get_mut(used)? = b;
                used += 1;
                continue;
            }
            let line = core::str::from_utf8(&row[..used]).ok()?;
            if prefix != 0 {
                if let Some(release) = line.as_bytes().strip_prefix(&query[..prefix]) {
                    recognized |= release == &query[prefix + 1..installed];
                    latest = Some(index);
                }
                index += 1;
            } else {
                query[..used].copy_from_slice(&row[..used]);
                let (key, old) = core::str::from_utf8(&query[..used]).ok()?.split_once('|')?;
                prefix = key.len();
                installed = used;
                recognized = old.is_empty();
            }
            used = 0;
        }
    }
    latest.filter(|_| recognized && used == 0)
}

#[test]
fn split_rows_require_exact_continuity() {
    let query = b"dev q app |1 abc\ndev q app 1 abc\ndev q app 2 def\ndev q app2 3 ghi\n";
    for size in 1..=query.len() {
        let mut data = query.as_slice();
        assert_eq!(
            choose(|buf| {
                let n = size.min(data.len());
                buf[..n].copy_from_slice(&data[..n]);
                data = &data[n..];
                Some(n)
            }),
            Some(1)
        );
    }
    let mut mismatch = b"dev q app |1 xyz\ndev q app 1 abc\ndev q app 2 def\n".as_slice();
    assert_eq!(
        choose(|buf| std::io::Read::read(&mut mismatch, buf).ok()),
        None
    );
}
