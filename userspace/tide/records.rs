//! DNS wire format shared by tide and its offline tests.
fn word(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}
pub fn query(buf: &mut [u8; 512], name: &[u8], id: u16) -> Result<usize, u8> {
    if name.len() > 253 {
        return Err(43);
    }
    buf[..2].copy_from_slice(&id.to_be_bytes());
    buf[2] = 1;
    buf[5] = 1;
    let mut at = 12;
    for label in name.split(|b| *b == b'.') {
        if !(1..=63).contains(&label.len())
            || !label
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'-')
            || label[0] == b'-'
            || label.last() == Some(&b'-')
        {
            return Err(43);
        }
        buf[at] = label.len() as u8;
        at += 1;
        buf[at..at + label.len()].copy_from_slice(label);
        at += label.len();
    }
    buf[at..at + 5].copy_from_slice(&[0, 0, 1, 0, 1]);
    Ok(at + 5)
}

// Expand a compressed name. Advance the caller only over the original encoding.
fn name(packet: &[u8], cursor: &mut usize, out: &mut [u8; 255]) -> Option<usize> {
    let mut at = *cursor;
    let mut written = 0;
    let mut jumped = false;
    for _ in 0..144 {
        let size = *packet.get(at)? as usize;
        if size >= 192 {
            let target = (size - 192) * 256 + *packet.get(at + 1)? as usize;
            if target < 12 || target >= at {
                return None;
            }
            if !jumped {
                *cursor = at + 2;
            }
            jumped = true;
            at = target;
            continue;
        }
        if size > 63 {
            return None;
        }
        let end = at + 1 + size;
        out.get_mut(written..written + 1 + size)?
            .copy_from_slice(packet.get(at..end)?);
        written += 1 + size;
        at = end;
        if size == 0 {
            if !jumped {
                *cursor = at;
            }
            return Some(written);
        }
    }
    None
}

fn matches_question(packet: &[u8], question: &[u8]) -> bool {
    question.len() >= 17
        && packet.len() >= question.len()
        && packet[..2] == question[..2]
        && word(&packet[2..]) & 0xf800 == 0x8000
        && word(&packet[4..]) == 1
        && packet[12..question.len()].eq_ignore_ascii_case(&question[12..])
}

pub fn truncated(packet: &[u8], question: &[u8]) -> bool {
    matches_question(packet, question) && packet[2] & 2 != 0
}

pub fn answer(packet: &[u8], question: &[u8]) -> Option<([u8; 4], u32)> {
    if !matches_question(packet, question) || word(&packet[2..]) & 0x020f != 0 {
        return None;
    }
    let mut wanted = [0; 255];
    let mut len = name(question, &mut 12, &mut wanted)?;
    let mut owner = [0; 255];
    let mut at = question.len();
    let mut aliases = 0;
    let mut ttl = u32::MAX;
    for _ in 0..word(&packet[6..]) {
        let n = name(packet, &mut at, &mut owner)?;
        let fields = packet.get(at..at + 10)?;
        at += 10;
        let end = at + word(&fields[8..]) as usize;
        let value = packet.get(at..end)?;
        if word(&fields[2..]) == 1 && owner[..n].eq_ignore_ascii_case(&wanted[..len]) {
            ttl = ttl.min(u32::from_be_bytes(fields[4..8].try_into().ok()?));
            match word(fields) {
                1 => return Some((value.try_into().ok()?, ttl)),
                5 => {
                    aliases += 1;
                    if aliases > 8 {
                        return None;
                    }
                    len = name(packet, &mut at, &mut wanted)?;
                    if at != end {
                        return None;
                    }
                }
                _ => {}
            }
        }
        at = end;
    }
    None
}

#[test]
fn compressed_alias() {
    let mut q = [0; 512];
    let n = query(&mut q, b"a.test", 53).unwrap();
    let mut p = q[..n].to_vec();
    p[2] = 131;
    assert!(truncated(&p, &q[..n]));
    p[1] ^= 1;
    assert!(!truncated(&p, &q[..n]));
    p[1] ^= 1;
    p[2] = 129;
    p[7] = 2;
    p.extend([192, 12, 0, 5, 0, 1, 0, 0, 0, 1, 0, 4, 1, b'b', 192, 14]);
    p.extend([
        192,
        (n + 12) as u8,
        0,
        1,
        0,
        1,
        0,
        0,
        0,
        1,
        0,
        4,
        192,
        0,
        2,
        3,
    ]);
    assert_eq!(answer(&p, &q[..n]), Some(([192, 0, 2, 3], 1)));
    p[n + 9] = 0;
    assert_eq!(answer(&p, &q[..n]), Some(([192, 0, 2, 3], 0)));
    p[n + 9] = 1;
    for i in 0..p.len() {
        assert_eq!(answer(&p[..i], &q[..n]), None)
    }
    p[n + 17] = 12;
    assert_eq!(answer(&p, &q[..n]), None);
    p[n + 1] = n as u8;
    assert_eq!(answer(&p, &q[..n]), None);
}
