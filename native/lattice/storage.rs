//! Native storage adapter. A timed-out device keeps its private DMA page.
use composition::{layout, store};
use depth::block::{Block, Op, Page};
use store::{Disk, Sector, Store};

static mut EXECUTABLE: [u8; layout::PAYLOAD] = [0; layout::PAYLOAD];
static mut SNAPSHOT: [u8; layout::META] = [0; layout::META];
static mut DMA: Page = Page([0; 4096]);

struct Device(Block);
impl Device {
    fn request(&mut self, op: Op, sector: u64, mut bytes: Sector) -> Option<Sector> {
        if !self.0.submit(op, sector, &bytes) {
            return None;
        }
        for _ in 0..2_000_000 {
            if let Some(ok) = self.0.poll(&mut bytes) {
                return ok.then_some(bytes);
            }
            core::hint::spin_loop();
        }
        None
    }
}
impl Disk for Device {
    fn sectors(&self) -> u64 {
        self.0.sectors()
    }
    fn read(&mut self, sector: u64) -> Option<Sector> {
        self.request(Op::Read, sector, [0; 512])
    }
    fn write(&mut self, sector: u64, data: &Sector) -> Option<()> {
        self.request(Op::Write, sector, *data)?;
        Some(())
    }
    fn flush(&mut self) -> Option<()> {
        self.request(Op::Flush, 0, [0; 512])?;
        Some(())
    }
}

/// Called once at boot with the kernel root active.
pub unsafe fn session(parts: &[&[u8]], top: usize) -> Option<u8> {
    let mut device = Device(unsafe { Block::open(&raw mut DMA) }?);
    let bytes = unsafe { &mut *(&raw mut SNAPSHOT) };
    let (mut store, len) = Store::mount(
        &mut device,
        parts[0].starts_with(b"QSESSION 1\ndirectory "),
        bytes,
    )?;
    let device = core::cell::RefCell::new(composition::cache::Cache::new(device));
    let access = |id, bytes: Option<&Sector>| {
        Some(
            device
                .borrow_mut()
                .access(id, bytes)
                .unwrap_or_else(|| super::halt(27)),
        )
    };
    let io = store
        .indexed()
        .then_some(&access as &composition::cache::Io);
    Some(composition::session(
        parts,
        Some(&bytes[..len]),
        io,
        unsafe { &mut *(&raw mut EXECUTABLE) },
        unsafe { &mut *(&raw mut super::DRAFTS) },
        |group| super::run(group, top),
        |data| {
            // After an ambiguous flush, stop until a fresh mount resolves it.
            if store.publish(&mut device.borrow_mut().disk, data).is_none() {
                super::halt(27);
            }
            true
        },
    ))
}
