//! Native storage adapter. A timed-out device keeps its private DMA page.
use composition::store;
use depth::block::{Block, Op, Page};
use store::{Disk, Sector, Store};

static mut DMA: Page = Page([0; 4096]);

struct Device(Block);
impl Device {
    fn request(&mut self, op: Op, sector: u64, mut bytes: Sector) -> Option<Sector> {
        if !self.0.submit(op, sector, &bytes) {
            return None;
        }
        // Allow the device thread to finish a GL submission before serving disk I/O.
        for _ in 0..40_000_000 {
            if let Some(ok) = self.0.poll(&mut bytes) {
                return ok.then_some(bytes);
            }
            core::hint::spin_loop();
        }
        super::output(b"storage: block request timed out\n");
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
    if parts[0].starts_with(composition::ROOT) {
        let [request, plan] = parts else {
            return Some(20);
        };
        if plan.starts_with(b"QSESSION ") {
            return Some(20);
        }
        let scratch = unsafe {
            super::space::scratch(
                top,
                composition::MAX_GEM + composition::layout::DEFAULT_INDEX,
            )?
        };
        if let Some(key) = request
            .strip_prefix(composition::ROOT)?
            .strip_prefix(b"\nmount ")
        {
            let (code, headers) = scratch.split_at_mut(composition::MAX_GEM);
            let (main, range) = composition::mount_volume(
                core::str::from_utf8(key).ok()?,
                &mut device,
                code,
                headers,
            )?;
            let disk = core::cell::RefCell::new(device);
            let read = |pos: usize, dst: &mut [u8]| {
                if pos.checked_add(dst.len())? > range.len() {
                    return None;
                }
                composition::read_volume(&mut *disk.borrow_mut(), range.start + pos, dst)
            };
            let n = composition::scan::tree(range.len(), headers, &read)?;
            let assets = composition::cache::Assets {
                imports: None,
                headers: &headers[..n],
                read: &read,
            };
            let io = composition::cache::Io {
                assets: Some(&assets),
                access: &|_, _| None,
                large: false,
            };
            return Some(composition::session(
                &[b"QSESSION 1\ndirectory disk\n1 2", main, plan],
                Some(&[]),
                Some(&io),
                &mut [],
                unsafe { &mut *(&raw mut super::DRAFTS) },
                |group| super::run(group, top),
                |_| false,
            ));
        }
        let image = composition::volume(request, &mut device, scratch)?;
        let inputs = [*plan, image.main, image.asset.unwrap_or_default()];
        return Some(composition::session(
            &inputs[..2 + usize::from(image.asset.is_some())],
            None,
            None,
            &mut [],
            unsafe { &mut *(&raw mut super::DRAFTS) },
            |group| super::run(group, top),
            |_| false,
        ));
    }
    let capacity = store::capacity(&mut device)?;
    let bytes = unsafe { super::space::scratch(top, capacity)? };
    let (mut store, len) = Store::mount(
        &mut device,
        parts[0].starts_with(b"QSESSION 1\ndirectory "),
        bytes,
    )?;
    let device = core::cell::RefCell::new(composition::cache::Cache::new(device, store.checked));
    let access = |id, bytes: Option<&Sector>| {
        Some(
            device
                .borrow_mut()
                .access(id, bytes)
                .unwrap_or_else(|| super::halt(27)),
        )
    };
    let backing = composition::cache::Io {
        assets: None,
        access: &access,
        large: store.large,
    };
    let io = store.indexed().then_some(&backing);
    let scratch = if parts[0].starts_with(composition::LAUNCH)
        || parts[0].starts_with(b"QSESSION 1\ndirectory disk\nmount ")
        || parts[0].starts_with(b"QSESSION 1\ndirectory disk\nexec ")
    {
        unsafe {
            super::space::scratch(
                top,
                composition::MAX_GEM + capacity.max(composition::layout::DEFAULT_INDEX),
            )?
        }
    } else {
        &mut []
    };
    let size = if store.indexed() && !store.checked {
        capacity - 4
    } else {
        capacity
    };
    let mut drafts = unsafe {
        [
            super::space::scratch(top, size)?,
            super::space::scratch(top, size)?,
        ]
    };
    Some(composition::session(
        parts,
        Some(&bytes[..len]),
        io,
        scratch,
        &mut drafts,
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
