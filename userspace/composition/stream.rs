// One reader and one writer per link. Only the producer advances head and
// only the consumer advances tail. Publication follows the byte stores.
use super::{Group, Provider, WIDTH};
use core::sync::atomic::{
    AtomicBool, AtomicU8, AtomicUsize,
    Ordering::{Acquire, Relaxed, Release},
};
use libquartz::{AGAIN, BLOCK, GONE, READ, WRITE};

pub(super) struct Stream {
    bytes: [AtomicU8; BLOCK],
    head: AtomicUsize,
    tail: AtomicUsize,
    writer_closed: AtomicBool,
    reader_closed: AtomicBool,
}

impl Stream {
    pub const EMPTY: Self = Self {
        bytes: [const { AtomicU8::new(0) }; BLOCK],
        head: AtomicUsize::new(0),
        tail: AtomicUsize::new(0),
        writer_closed: AtomicBool::new(false),
        reader_closed: AtomicBool::new(false),
    };

    pub fn ready(&self, right: u32) -> bool {
        let used = self
            .head
            .load(Acquire)
            .wrapping_sub(self.tail.load(Acquire));
        if right == READ {
            used != 0 || self.writer_closed.load(Acquire)
        } else {
            used < BLOCK || self.reader_closed.load(Acquire)
        }
    }

    pub fn close(&self, right: u32) {
        if right == READ {
            self.reader_closed.store(true, Release)
        } else {
            self.writer_closed.store(true, Release)
        }
    }

    pub fn read(&self, buffer: &mut [u8]) -> i32 {
        let closed = self.writer_closed.load(Acquire);
        let tail = self.tail.load(Relaxed);
        let available = self.head.load(Acquire).wrapping_sub(tail);
        if available == 0 && !closed && !buffer.is_empty() {
            return AGAIN;
        }
        let n = available.min(buffer.len());
        for (i, dest) in buffer[..n].iter_mut().enumerate() {
            *dest = self.bytes[tail.wrapping_add(i) % BLOCK].load(Relaxed);
        }
        self.tail.store(tail.wrapping_add(n), Release);
        n as i32
    }

    pub fn write(&self, bytes: &[u8]) -> i32 {
        if self.reader_closed.load(Acquire) {
            return GONE;
        }
        let head = self.head.load(Relaxed);
        let room = BLOCK - head.wrapping_sub(self.tail.load(Acquire));
        if room == 0 && !bytes.is_empty() {
            return AGAIN;
        }
        let n = room.min(bytes.len());
        for (i, src) in bytes[..n].iter().enumerate() {
            self.bytes[head.wrapping_add(i) % BLOCK].store(*src, Relaxed);
        }
        self.head.store(head.wrapping_add(n), Release);
        n as i32
    }
}

// No fan-out or self-connections. Link numbers are local to a single row.
pub(super) fn valid(group: &Group) -> bool {
    let mut owners = [[None; 2]; WIDTH];
    for (slot, job) in group.iter().flatten().enumerate() {
        for (i, provider) in job.scope.providers.iter().enumerate() {
            let Provider::Stream(index, _) = provider else {
                continue;
            };
            let direction = (job.scope.bindings[i].rights == WRITE as u8) as usize;
            if owners[*index][direction].replace(slot).is_some() {
                return false;
            }
        }
    }
    owners.iter().all(|[r, w]| match (r, w) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a != b
                || group
                    .iter()
                    .flatten()
                    .nth(*a)
                    .unwrap()
                    .scope
                    .providers
                    .iter()
                    .any(|p| matches!(p, Provider::Program(_)))
        }
        _ => false,
    })
}
