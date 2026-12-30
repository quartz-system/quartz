//! Contiguous in-order TCP bytes. Only compact when an append needs the space.
const MSS: usize = 1460;
#[derive(Clone)]
pub struct Receive {
    bytes: [u8; 2 * MSS],
    start: usize,
    end: usize,
    advertised: u16,
}
impl Receive {
    pub fn new() -> Self {
        Self {
            bytes: [0; 2 * MSS],
            start: 0,
            end: 0,
            advertised: 0,
        }
    }
    pub fn data(&mut self) -> &mut [u8] {
        &mut self.bytes[self.start..self.end]
    }
    pub fn len(&self) -> usize {
        self.end - self.start
    }
    fn free(&self) -> usize {
        self.bytes.len() - self.len()
    }
    pub fn window(&mut self) -> u16 {
        self.advertised = self.free() as u16;
        self.advertised
    }
    // Return true when a stalled sender needs an explicit window update.
    pub fn consume(&mut self, n: usize) -> bool {
        assert!(n <= self.len());
        self.start += n;
        if self.start == self.end {
            self.start = 0;
            self.end = 0;
        }
        usize::from(self.advertised) < MSS && self.free() >= MSS
    }
    // Trim retransmitted prefixes and the part beyond the receive window.
    // A gap advances nothing. The caller ACKs the first missing byte.
    pub fn push(&mut self, next: &mut u32, seq: u32, bytes: &[u8], fin: bool) -> bool {
        let Some(data) = bytes.get(next.wrapping_sub(seq) as usize..) else {
            return false;
        };
        let close = fin && data.len() < self.free();
        let n = data.len().min(self.free());
        if self.end + n > self.bytes.len() {
            self.bytes.copy_within(self.start..self.end, 0);
            self.end -= self.start;
            self.start = 0;
        }
        self.bytes[self.end..self.end + n].copy_from_slice(&data[..n]);
        self.end += n;
        *next = next.wrapping_add(n as u32 + u32::from(close));
        close
    }
}

#[test]
fn backpressure() {
    let mut rx = Receive::new();
    let mut next = 0;
    assert_eq!(rx.window(), 2920);
    assert!(!rx.push(&mut next, 0, &[1; MSS], false));
    assert_eq!(rx.window(), 1460);
    assert!(!rx.push(&mut next, 1460, &[2; MSS], true));
    assert_eq!(rx.window(), 0);
    assert!(!rx.push(&mut next, 2920, &[3], false));
    assert_eq!(next, 2920);
    assert!(!rx.consume(256));
    assert!(rx.consume(MSS - 256));
    assert_eq!(rx.window(), 1460);
    assert!(!rx.push(&mut next, 2920, &[3; MSS], false));
    assert_eq!(&rx.data()[..MSS], &[2; MSS]);
    assert_eq!(&rx.data()[MSS..], &[3; MSS]);
}

#[test]
fn sequence_wrap_and_overlap() {
    let mut rx = Receive::new();
    let mut next = u32::MAX - 1;
    assert!(!rx.push(&mut next, 1, b"gap", true));
    assert!(!rx.push(&mut next, u32::MAX - 1, b"abc", false));
    assert_eq!(next, 1);
    assert!(!rx.push(&mut next, u32::MAX - 1, b"abc", false));
    assert!(rx.push(&mut next, 0, b"cde", true));
    assert_eq!(next, 4);
    assert_eq!(rx.data(), b"abcde");
}
