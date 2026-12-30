//! Raw frames are available only through an explicit Ethernet binding.
use depth::net::{Net, Page};
static mut PAGES: [Page; 6] = [const { Page([0; 4096]) }; 6];
static mut NIC: Option<Net> = None;

pub fn ready() -> bool {
    unsafe { (&*(&raw const NIC)).as_ref().is_some_and(Net::ready) }
}

pub fn wait(frames: bool, serial: bool) {
    unsafe {
        depth::idle(
            if frames {
                (&*(&raw const NIC)).as_ref()
            } else {
                None
            },
            serial,
        )
    }
}

// The dispatcher has checked the user range and masked interrupts.
pub unsafe fn frame(service: usize, address: usize, len: usize) -> i64 {
    unsafe {
        let slot = &mut *(&raw mut NIC);
        if slot.is_none() {
            *slot = Net::open(&raw mut PAGES)
        }
        let Some(nic) = slot else {
            return libquartz::GONE as i64;
        };
        match service {
            0 if len == 6 => {
                core::ptr::copy_nonoverlapping(nic.mac.as_ptr(), address as *mut u8, 6);
                6
            }
            0 if len >= 1514 => {
                match nic.receive(core::slice::from_raw_parts_mut(address as *mut u8, len)) {
                    0 => -8, // park until a frame or timer event
                    n => n as i64,
                }
            }
            2 if (14..=1514).contains(&len) => {
                if nic.send(core::slice::from_raw_parts(address as *const u8, len)) {
                    len as i64
                } else {
                    -11 // park until DMA completion or the next tick
                }
            }
            _ => libquartz::INVALID as i64,
        }
    }
}
