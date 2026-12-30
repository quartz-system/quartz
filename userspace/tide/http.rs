//! Send GET and pass only decoded, length-checked body bytes to the caller.

pub fn request<'a>(out: &'a mut [u8], path: &[u8], host: &[u8], port: u16) -> Result<&'a [u8], u8> {
    if !path.starts_with(b"/") || !path.iter().all(u8::is_ascii_graphic) || port == 0 {
        return Err(30);
    }
    let mut digits = [0; 5];
    let mut first = 5;
    let mut n = port;
    while n != 0 {
        first -= 1;
        digits[first] = b'0' + (n % 10) as u8;
        n /= 10;
    }
    let mut used = 0;
    for part in [
        b"GET ".as_slice(),
        path,
        b" HTTP/1.1\r\nHost: ",
        host,
        b":",
        &digits[first..],
        b"\r\nConnection: keep-alive\r\n\r\n",
    ] {
        out.get_mut(used..used + part.len())
            .ok_or(30u8)?
            .copy_from_slice(part);
        used += part.len();
    }
    Ok(&out[..used])
}

pub struct Response {
    limit: usize,
    lane: u8,
    pub body: super::body::Body,
    pub digest: Option<([u8; 32], super::sha::Hash)>,
    pub sent: u32,
}
impl Response {
    pub fn new(limit: usize, lane: u8, expected: Option<[u8; 32]>) -> Self {
        Self {
            limit,
            lane,
            body: super::body::Body::new(),
            digest: expected.map(|hash| (hash, super::sha::Hash::new())),
            sent: 0,
        }
    }
    pub fn push(&mut self, frame: &mut [u8]) -> Result<usize, u8> {
        let (header, data) = frame.split_at_mut(3);
        let n = self.body.decode(data, &mut self.limit)?;
        if n == 0 {
            return Ok(0);
        }
        if let Some((_, hash)) = &mut self.digest {
            hash.update(&data[..n]);
        }
        header[0] = self.lane;
        header[1..].copy_from_slice(&(n as u16).to_be_bytes());
        self.sent += n as u32;
        Ok(3 + n)
    }
}
