//! Separate rotating ranges for each application, repository traffic and DNS TCP.
use core::cell::Cell;
const FIRST: u16 = 32768;
const WIDTH: usize = 8192;
const LIVE: u8 = u8::MAX;

pub struct Ports {
    seconds: Cell<u64>,
    cursor: [Cell<usize>; 4],
    state: [Cell<u8>; WIDTH * 4],
}
impl Ports {
    pub fn new() -> Self {
        Self {
            seconds: Cell::new(0),
            cursor: [const { Cell::new(0) }; 4],
            state: [const { Cell::new(0) }; WIDTH * 4],
        }
    }
    pub fn tick(&self, ms: u64) {
        let now = ms / 1000;
        let elapsed = now.saturating_sub(self.seconds.get()).min(255) as u8;
        if elapsed == 0 {
            return;
        }
        self.seconds.set(now);
        for s in &self.state {
            if s.get() != LIVE {
                s.set(s.get().saturating_sub(elapsed))
            }
        }
    }
    pub fn take(&self, lane: usize) -> Option<u16> {
        let next = &self.cursor[lane];
        for _ in 0..WIDTH {
            let i = lane * WIDTH + next.get();
            next.set((next.get() + 1) % WIDTH);
            if self.state[i].get() == 0 {
                self.state[i].set(LIVE);
                return Some(FIRST + i as u16);
            }
        }
        None
    }
    pub fn release(&self, port: u16, transmitted: bool) {
        // Round up to keep retired ports unavailable for at least two minutes.
        if port >= FIRST {
            self.state[(port - FIRST) as usize].set(if transmitted { 121 } else { 0 })
        }
    }
}

#[test]
fn churn() {
    let p = Ports::new();
    let held = p.take(0).unwrap();
    for round in 0..8 {
        for _ in 1..WIDTH {
            let port = p.take(0).unwrap();
            assert_ne!(port, held);
            p.release(port, true);
        }
        assert_eq!(p.take(0), None);
        p.tick(round * 121000 + 120999);
        assert_eq!(p.take(0), None);
        assert!(p.take(1).is_some());
        p.tick((round + 1) * 121000);
    }
    p.release(held, true);
    p.tick(2000000);
    assert!((0..WIDTH).any(|_| p.take(0) == Some(held)));
}
