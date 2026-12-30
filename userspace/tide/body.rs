//! Decode one length-delimited or chunked HTTP response without buffering its body.
#[derive(Clone, Copy)]
enum State {
    Headers,
    Fixed(usize),
    Size,
    Chunk(usize),
    EndChunk,
    EndBody,
    Complete,
}
use State::*;

pub struct Body {
    buf: [u8; 4096],
    used: usize,
    state: State,
    pub reusable: bool,
}

fn headers(bytes: &[u8], limit: usize, reusable: &mut bool) -> Result<State, u8> {
    let text = core::str::from_utf8(bytes).map_err(|_| 37u8)?;
    let mut lines = text.split("\r\n");
    let status = lines.next().unwrap_or("");
    if let Some(code) = status
        .strip_prefix("HTTP/1.1 ")
        .or_else(|| status.strip_prefix("HTTP/1.0 "))
        .and_then(|s| s.split_once(' ').map(|p| p.0))
        && matches!(code, "301" | "302" | "303" | "307" | "308")
    {
        return Err(47);
    }
    if !status.starts_with("HTTP/1.1 200 ") && !status.starts_with("HTTP/1.0 200 ") {
        return Err(38);
    }
    let mut framing = None;
    let mut connection = None;
    for line in lines.filter(|line| !line.is_empty()) {
        let (key, value) = line.split_once(':').ok_or(37u8)?;
        if key.is_empty() || key.bytes().any(|b| !b.is_ascii_graphic()) {
            return Err(37);
        }
        let value = value.trim_matches([' ', '\t']);
        if key.eq_ignore_ascii_case("connection") {
            connection = Some(connection.is_none() && value.eq_ignore_ascii_case("keep-alive"));
        }
        if key.eq_ignore_ascii_case("transfer-encoding") {
            if framing.is_some() || !value.eq_ignore_ascii_case("chunked") {
                return Err(37);
            }
            framing = Some(Size);
        }
        if key.eq_ignore_ascii_case("content-length") {
            if !value.bytes().all(|b| b.is_ascii_digit()) || matches!(framing, Some(Size)) {
                return Err(37);
            }
            let n = value.parse::<usize>().map_err(|_| 37u8)?;
            if framing.is_some() || n > limit {
                return Err(39);
            }
            framing = Some(if n == 0 { Complete } else { Fixed(n) });
        }
    }
    *reusable = status.starts_with("HTTP/1.1 ") && connection == Some(true);
    framing.ok_or(37)
}

impl Body {
    pub fn new() -> Self {
        Self {
            state: Headers,
            reusable: false,
            used: 0,
            buf: [0; 4096],
        }
    }
    pub fn location(&self) -> Option<&[u8]> {
        let end = self.buf.windows(4).position(|w| w == b"\r\n\r\n")?;
        let mut location = None;
        for line in core::str::from_utf8(&self.buf[..end])
            .ok()?
            .split("\r\n")
            .skip(1)
        {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("location") {
                if location.is_some() {
                    return None;
                }
                location = Some(value.trim_matches([' ', '\t']).as_bytes());
            }
        }
        location.filter(|v| !v.is_empty() && v.len() <= 1300 && v.iter().all(u8::is_ascii_graphic))
    }
    pub fn untouched(&self) -> bool {
        matches!(self.state, Headers) && self.used == 0
    }
    pub fn complete(&self) -> bool {
        matches!(self.state, Complete)
    }
    // Compact payload over consumed framing. Full body blocks stay in place.
    pub fn decode(&mut self, data: &mut [u8], limit: &mut usize) -> Result<usize, u8> {
        let mut at = 0;
        let mut written = 0;
        while at < data.len() {
            match self.state {
                Complete => return Err(39),
                Fixed(left) | Chunk(left) => {
                    let n = left.min(data.len() - at);
                    if written != at {
                        data.copy_within(at..at + n, written);
                    }
                    at += n;
                    written += n;
                    *limit -= n;
                    self.state = match (self.state, left - n) {
                        (Fixed(_), 0) => Complete,
                        (Fixed(_), n) => Fixed(n),
                        (_, 0) => EndChunk,
                        (_, n) => Chunk(n),
                    };
                }
                state => {
                    *self.buf.get_mut(self.used).ok_or(37u8)? = data[at];
                    self.used += 1;
                    at += 1;
                    let text = &self.buf[..self.used];
                    let delimiter: &[u8] = if matches!(state, Headers) {
                        b"\r\n\r\n"
                    } else {
                        b"\r\n"
                    };
                    if !text.ends_with(delimiter) {
                        continue;
                    }
                    self.used = 0;
                    self.state = match state {
                        Headers => headers(text, *limit, &mut self.reusable)?,
                        Size => {
                            let hex = &text[..text.len() - 2];
                            if hex.is_empty() || !hex.iter().all(u8::is_ascii_hexdigit) {
                                return Err(37);
                            }
                            let n = usize::from_str_radix(core::str::from_utf8(hex).unwrap(), 16)
                                .map_err(|_| 39u8)?;
                            if n > *limit {
                                return Err(39);
                            }
                            if n == 0 { EndBody } else { Chunk(n) }
                        }
                        EndChunk if text.len() == 2 => Size,
                        EndBody if text.len() == 2 => Complete,
                        _ => return Err(37),
                    };
                }
            }
        }
        Ok(written)
    }
}

#[test]
fn reuse_requires_explicit_keep_alive() {
    for (headers, reusable) in [
        ("", false),
        ("Connection: Keep-Alive\r\n", true),
        ("Connection: close\r\nConnection: keep-alive\r\n", false),
        ("Connection: keep-alive, close\r\n", false),
    ] {
        let mut body = Body::new();
        let mut limit = 1;
        assert!(body.untouched());
        assert_eq!(body.decode(&mut [b'H'; 1], &mut limit), Ok(0));
        assert!(!body.untouched());
        let rest = format!("TTP/1.1 200 OK\r\n{headers}Content-Length: 1\r\n\r\nx");
        let mut data = rest.into_bytes();
        assert_eq!(body.decode(&mut data, &mut limit), Ok(1));
        assert_eq!(data[0], b'x');
        assert!(body.complete());
        assert_eq!(body.reusable, reusable);
        assert!(!body.untouched());
    }
}

#[test]
fn chunk_boundaries() {
    let msg =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n2\r\nbc\r\n0\r\n\r\n";
    for split in 0..=msg.len() {
        let mut decoder = Body::new();
        let mut out = Vec::new();
        let mut limit = 3;
        for data in [&msg[..split], &msg[split..]] {
            let mut data = data.to_vec();
            let n = decoder.decode(&mut data, &mut limit).unwrap();
            out.extend_from_slice(&data[..n]);
        }
        assert!(decoder.complete());
        assert_eq!(out, b"abc");
        assert_eq!(decoder.decode(&mut [b'x'; 1], &mut limit), Err(39));
    }
    assert_eq!(Body::new().decode(&mut msg.to_vec(), &mut 2), Err(39));
}

#[test]
fn binary_payload_survives_in_place_decoding() {
    let bytes: Vec<_> = (0..4097).map(|n| n as u8).collect();
    let mut msg = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    for chunk in bytes.chunks(251) {
        msg.extend(format!("{:x}\r\n", chunk.len()).bytes());
        msg.extend(chunk);
        msg.extend(b"\r\n");
    }
    msg.extend(b"0\r\n\r\n");
    for size in [1, 3, 251, 1460, msg.len()] {
        let mut decoder = Body::new();
        let mut limit = bytes.len();
        let mut out = Vec::new();
        for frame in msg.clone().chunks_mut(size) {
            let n = decoder.decode(frame, &mut limit).unwrap();
            out.extend_from_slice(&frame[..n]);
        }
        assert!(decoder.complete());
        assert_eq!(limit, 0);
        assert_eq!(out, bytes);
    }
}

#[test]
fn redirect_never_emits_body() {
    for (extra, ok) in [("", true), ("Location: /duplicate\r\n", false)] {
        let mut decoder = Body::new();
        let response = format!("HTTP/1.1 307 Redirect\r\nLocation: /new\r\n{extra}\r\nignored");
        assert_eq!(decoder.decode(&mut response.into_bytes(), &mut 3), Err(47));
        assert_eq!(decoder.location().is_some(), ok);
    }
}
