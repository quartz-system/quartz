//! The prefix is in flight. The suffix has been accepted but not sent.
pub const MSS: usize = 1460;
pub struct Transmit {
    pub bytes: [u8; 2 * MSS],
    pub len: usize,
    flight: usize,
    window: usize,
}
impl Transmit {
    pub fn new() -> Self {
        Self {
            bytes: [0; 2 * MSS],
            len: 0,
            flight: 0,
            window: 0,
        }
    }
    pub fn spare(&mut self) -> &mut [u8] {
        &mut self.bytes[self.len..]
    }
    // next is the sequence number immediately after the in-flight prefix.
    pub fn acknowledge(&mut self, next: u32, ack: u32, window: u16) -> bool {
        let remaining = next.wrapping_sub(ack) as usize;
        if remaining > self.flight {
            return false;
        }
        let n = self.flight - remaining;
        if n != 0 {
            self.bytes.copy_within(n..self.len, 0);
            self.len -= n;
            self.flight = remaining;
        }
        self.window = window as usize;
        true
    }
    // Only the first zero-window probe occupies new sequence space.
    pub fn retry(&mut self, next: &mut u32) -> (u32, &[u8]) {
        let seq = next.wrapping_sub(self.flight as u32);
        if self.flight == 0 {
            self.flight = 1;
            *next = next.wrapping_add(1);
        }
        let n = self.flight.min(MSS).min(self.window.max(1));
        (seq, &self.bytes[..n])
    }
    pub fn segment(&mut self, next: &mut u32) -> Option<(u32, &[u8])> {
        let n = self.unsent();
        if n == 0 {
            return None;
        }
        let seq = *next;
        let start = self.flight;
        self.flight += n;
        *next = next.wrapping_add(n as u32);
        Some((seq, &self.bytes[start..self.flight]))
    }
    fn unsent(&self) -> usize {
        self.len
            .min(self.window)
            .saturating_sub(self.flight)
            .min(MSS)
    }
}

#[test]
fn partial_and_wrapped_ack() {
    let mut tx = Transmit::new();
    tx.spare()[..6].copy_from_slice(b"abcdef");
    tx.len = 6;
    assert_eq!(tx.unsent(), 0);
    assert!(tx.acknowledge(u32::MAX - 1, u32::MAX - 1, 4));
    assert_eq!(tx.unsent(), 4);
    tx.flight = 4;
    assert!(!tx.acknowledge(2, 3, 99));
    assert!(!tx.acknowledge(2, u32::MAX - 2, 99));
    assert!(tx.acknowledge(2, 0, 0));
    assert_eq!(&tx.bytes[..tx.len], b"cdef");
    assert_eq!(tx.flight, 2);
    assert_eq!(tx.unsent(), 0);
    assert!(tx.acknowledge(2, 0, 4));
    assert_eq!(tx.unsent(), 2);
    assert!(tx.acknowledge(2, 2, 4));
    assert_eq!(&tx.bytes[..tx.len], b"ef");
}

#[test]
fn probe_retransmit_and_drain() {
    let mut tx = Transmit::new();
    let mut next = u32::MAX;
    tx.spare()[..MSS].fill(1);
    tx.spare()[MSS..].fill(2);
    tx.len = 2 * MSS;
    assert!(tx.spare().is_empty());
    assert!(tx.segment(&mut next).is_none());
    for _ in 0..2 {
        assert_eq!(tx.retry(&mut next), (u32::MAX, &[1][..]));
        assert_eq!(next, 0);
    }
    assert!(tx.acknowledge(next, 0, 4096));
    assert_eq!(tx.segment(&mut next).unwrap().1.len(), MSS);
    assert_eq!(tx.segment(&mut next).unwrap().1, &[2; MSS - 1]);
    assert!(tx.segment(&mut next).is_none());
    assert!(tx.acknowledge(next, 1000, 4096));
    let (seq, bytes) = tx.retry(&mut next);
    assert_eq!(seq, 1000);
    assert_eq!(&bytes[..459], &[1; 459]);
    assert_eq!(&bytes[459..], &[2; 1001]);
    assert!(tx.acknowledge(next, next, 4096));
    assert_eq!(tx.spare().len(), 2 * MSS);
}
