#![no_std]
#![no_main]

use composition::{Image, Job, Outcome, SLOTS, Scope};
use core::arch::global_asm;
use space::{CODE, STACK, STUBS};
mod network;
mod space;
mod storage;
use libquartz::Launch;

global_asm!(include_str!("../prism/boot.S"));
global_asm!(include_str!("context.S"));

unsafe extern "C" {
    fn run_user(context: *mut Context, job: *mut ()) -> u32;
    static gate: u8;
    static tick: u8;
    static device_irq: u8;
    static fault: u8;
    static fault_code: u8;
    static stubs: u8;
    static send: u8;
    static seal: u8;
    static resolve: u8;
    static finish: u8;
    static stubs_end: u8;
}

// The PS/2 device supplies raw deltas. A released pointer stops at the
// surface edges. Captured motion remains relative even at an edge.
#[derive(Default)]
struct Controls {
    device: depth::media::Input,
    position: Option<[i16; 2]>,
    captured: bool,
}
static mut BRIDGE: Option<composition::gpu::Queue> = None;
static mut DISPLAY: Option<depth::gpu::Display> = None;
static mut INPUT: Option<Controls> = None;
static mut CONSOLE: Option<depth::console::Console> = None;
fn output(bytes: &[u8]) -> i32 {
    // Only the single-core dispatcher writes to the console.
    unsafe {
        if let Some(console) = &mut *(&raw mut CONSOLE) {
            if bytes.len() > depth::console::MAX_WRITE {
                return libquartz::INVALID;
            }
            return if console.try_write(bytes) {
                bytes.len() as i32
            } else {
                libquartz::WOULD_BLOCK
            };
        }
        for &byte in bytes {
            depth::out(0xe9, byte)
        }
    }
    bytes.len() as i32
}

fn halt(status: u8) -> ! {
    unsafe {
        depth::out(0xf4, status);
        loop {
            core::arch::asm!("hlt")
        }
    }
}

// The 100 Hz timer returns to the scheduler before user execution resumes.
#[unsafe(no_mangle)]
static MILLIS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
use core::sync::atomic::Ordering::Relaxed;

// Only one CPU and one running context. Interrupts stay masked while dispatching.
#[unsafe(no_mangle)]
extern "C" fn dispatch(
    handle: u32,
    address: usize,
    len: usize,
    job: &mut Job,
    service: usize,
    context: &mut Context,
) -> i64 {
    if service == libquartz::SEAL as usize {
        return i64::from(job.scope.seal(handle));
    }
    if !space::permits(
        service,
        address,
        len,
        &job.image,
        job.scope.has_ethernet(),
        context.heap,
    ) {
        return -1;
    }
    let scope = &mut job.scope;
    if scope.ethernet(handle) {
        let result = unsafe { network::frame(service, address, len) };
        // A bridge may receive back-to-back frames without parking. Charge
        // uninterrupted CPU use, not the lifetime of the serial session.
        if scope.has_serial_input() && (result >= 14 || result == -8 || result == -11) {
            context.remaining = Context::EMPTY.remaining;
        }
        return result;
    }
    unsafe {
        if service == 0 {
            let target = core::slice::from_raw_parts_mut(address as *mut u8, len);
            if scope.graphics(handle) {
                let result = (&mut *(&raw mut DISPLAY))
                    .as_mut()
                    .and_then(|d| d.read_pixels(target))
                    .or_else(|| {
                        (&mut *(&raw mut BRIDGE))
                            .as_mut()
                            .and_then(|q| q.read_pixels(target))
                    });
                if let Some(n) = result {
                    return n as i64;
                }
            }
            if scope.input(handle) {
                let input = (*(&raw mut INPUT)).get_or_insert_default();
                let n = input.device.poll(target);
                if n == 8 && scope.capture(handle) {
                    if target[..3] == [1, 1, 1] {
                        input.captured = false
                    }
                    if target[0] == 2 && !input.captured {
                        let size = scope.mode().map(|v| v as i16);
                        let pos = input.position.get_or_insert(size.map(|v| v / 2));
                        for (i, bytes) in target[4..8].chunks_exact_mut(2).enumerate() {
                            let delta = i16::from_le_bytes([bytes[0], bytes[1]]);
                            let next = (pos[i] + delta).clamp(0, size[i] - 1);
                            bytes.copy_from_slice(&(next - pos[i]).to_le_bytes());
                            pos[i] = next;
                        }
                    }
                }
                return n as i64;
            }
            if scope.serial(handle) {
                return match depth::serial_read(target) {
                    0 if len != 0 && scope.nonblocking(handle) => libquartz::WOULD_BLOCK as i64,
                    0 if len != 0 => -9,
                    n => n as i64,
                };
            }
            let n = scope.read(
                handle,
                target,
                || MILLIS.load(Relaxed),
                || Some(context.cpu_ms),
            );
            // One bounded loading allowance per frame. More reads cannot renew it.
            const BULK: usize = 256 * 1024;
            if scope.interactive() && n > 0 && context.frame_bytes < BULK {
                context.frame_bytes += n as usize;
                if context.frame_bytes >= BULK {
                    context.remaining += 800;
                }
            }
            i64::from(n)
        } else {
            let bytes = core::slice::from_raw_parts(address as *const u8, len);
            if service == libquartz::RESOLVE as usize {
                if bytes == [libquartz::GROW] {
                    return space::grow(context.root, &mut context.heap, handle) as i64;
                }
                if matches!(
                    bytes.first(),
                    Some(&libquartz::SPAWN | &libquartz::WAIT | &libquartz::TERMINATE)
                ) {
                    if bytes.len() > 256 {
                        return libquartz::INVALID as i64;
                    }
                    context.request[..bytes.len()].copy_from_slice(bytes);
                    context.len = bytes.len();
                    context.handle = handle;
                    return libquartz::AGAIN as i64;
                }
                return i64::from(scope.resolve(handle, bytes));
            }
            if scope.capture(handle) {
                if !matches!(bytes, [0] | [1]) {
                    return -1;
                }
                (*(&raw mut INPUT)).get_or_insert_default().captured = bytes[0] != 0;
                return 1;
            }
            let mode = scope.mode();
            let bridge = &mut *(&raw mut BRIDGE);
            let display = &mut *(&raw mut DISPLAY);
            let accelerated = display.as_ref().is_some_and(|d| d.accelerated());
            if let Some(n) = scope.playback(
                accelerated || bridge.is_some(),
                handle,
                bytes,
                |pos, b, renew| {
                    let ok = if pos == usize::MAX && accelerated {
                        display.as_mut().is_some_and(|d| d.draw(mode, b))
                    } else if pos == usize::MAX {
                        bridge.as_mut().is_some_and(|q| {
                            q.push(mode, b, |pixels| depth::media::video(mode, 0, pixels))
                        })
                    } else if let Some(display) = display {
                        display.write(mode, pos, b)
                    } else {
                        depth::media::video(mode, pos, b)
                    };
                    if ok && renew {
                        // Scale the next frame budget only after a complete presentation.
                        let pixels = mode[0] as usize * mode[1] as usize;
                        context.remaining = Context::EMPTY.remaining * pixels / (320 * 200);
                        context.frame_bytes = 0;
                    }
                    ok
                },
                |b| depth::sound::play(b),
            ) {
                return n as i64;
            }
            i64::from(scope.write(handle, bytes, output))
        }
    }
}

// Use the supervisor RAM mapping even where user virtual addresses overlap.
unsafe fn module(list: *const u32, index: usize, top: usize) -> &'static [u8] {
    unsafe {
        let start = *list.add(index * 4) as usize;
        let end = *list.add(index * 4 + 1) as usize;
        assert!(start > 0 && start <= end && end <= top.min(1 << 30));
        space::reserve(end);
        core::slice::from_raw_parts((space::DIRECT + start) as *const u8, end - start)
    }
}

// Boot owns one session. Keep large snapshots off the kernel stack.
static mut DRAFTS: [[u8; composition::layout::META]; 2] = [[0; composition::layout::META]; 2];

#[unsafe(no_mangle)]
unsafe extern "C" fn kernel(info: *const u32) -> ! {
    static mut PAGE: depth::console::Page = depth::console::Page([0; 4096]);
    unsafe {
        assert!(*info & 9 == 9);
        // Multiboot mem_upper gives contiguous KiB above the first MiB.
        let top = (*info.add(2) as usize + 1024) * 1024;
        let count = *info.add(5);
        let list = *info.add(6) as *const u32;
        if !(2..=32).contains(&count) {
            halt(20);
        }
        depth::install_gates(
            &raw const gate as usize,
            &raw const fault as usize,
            &raw const fault_code as usize,
            &raw const tick as usize,
            &raw const device_irq as usize,
        );
        depth::start_ticks();
        CONSOLE = depth::console::Console::open(&raw mut PAGE);
        let mut parts: [&[u8]; 32] = [&[]; 32];
        let parts = &mut parts[..count as usize];
        for (i, part) in parts.iter_mut().enumerate() {
            *part = module(list, i, top);
        }
        static mut CONTROL: depth::gpu::Page = depth::gpu::Page([0; 4096]);
        DISPLAY = depth::gpu::Display::open(&raw mut CONTROL, |len| {
            let buf = space::scratch(top, len)?;
            let bus = (buf.as_ptr() as usize - space::DIRECT) as u64;
            Some((buf, bus))
        });
        if (&*(&raw const DISPLAY)).is_none() {
            BRIDGE = depth::media::graphics_mailbox().map(|p| composition::gpu::Queue::new(p));
        }
        if parts[0].starts_with(b"QSESSION 1\ndocument disk\n")
            || parts[0].starts_with(b"QSESSION 1\ndirectory disk\n")
        {
            halt(storage::session(parts, top).unwrap_or(28));
        }
        let status = composition::session(
            parts,
            None,
            None,
            &mut [],
            &mut *(&raw mut DRAFTS),
            |group| run(group, top),
            |_| true,
        );
        halt(status);
    }
}

// Must match the save and restore order in context.S.
#[repr(C, align(16))]
struct Context {
    fx: [u8; 512],
    registers: [usize; 15],
    frame: [usize; 5],
    root: usize,
    remaining: usize,
    frame_bytes: usize,
    cpu_ms: u64,
    heap: usize,
    parked_until: u64,
    serial: bool,
    request: [u8; 256],
    len: usize,
    handle: u32,
}

const _: () = {
    assert!(core::mem::offset_of!(Context, registers) == 512);
    assert!(core::mem::offset_of!(Context, frame) == 632);
    assert!(core::mem::offset_of!(Context, root) == 672);
};

impl Context {
    const EMPTY: Self = Self {
        fx: [0; 512],
        registers: [0; 15],
        frame: [0; 5],
        root: 0,
        remaining: 200,
        frame_bytes: 0,
        cpu_ms: 0,
        heap: 0,
        parked_until: 0,
        serial: false,
        request: [0; 256],
        len: 0,
        handle: 0,
    };
}

fn run(group: &mut composition::Group, top: usize) {
    unsafe {
        INPUT = None;
    }
    unsafe { space::begin(top) }
    let mut contexts = [const { Context::EMPTY }; SLOTS];
    for (slot, job) in group.iter().enumerate() {
        if let Some(job) = job {
            unsafe { load(slot, &job.image, &job.scope, &mut contexts[slot]) }
            if contexts[slot].root == 0 {
                for job in group.iter_mut().flatten() {
                    job.finish(Outcome::NoMemory);
                }
                return;
            }
        }
    }
    let mut processes = composition::Processes::default();
    loop {
        for (i, context) in contexts.iter_mut().enumerate() {
            if context.root != 0 && group[i].as_ref().is_none_or(Job::finished) {
                unsafe { space::release(i) }
                *context = Context::EMPTY;
            }
        }
        let mut progressed = false;
        // Process requests run under the kernel page table. A pending wait
        // keeps the saved request until its subtree finishes.
        for slot in 0..SLOTS {
            if contexts[slot].len == 0 || group[slot].as_ref().is_none_or(Job::finished) {
                continue;
            }
            let request = contexts[slot].request;
            let status = processes.request(
                group,
                slot,
                contexts[slot].handle,
                &request[..contexts[slot].len],
                |i, job| {
                    if contexts[i].root != 0 {
                        unsafe { space::release(i) }
                    }
                    contexts[i] = Context::EMPTY;
                    let Some(job) = job else { return true };
                    unsafe { load(i, &job.image, &job.scope, &mut contexts[i]) }
                    contexts[i].root != 0
                },
            );
            if status != libquartz::AGAIN {
                contexts[slot].registers[14] = status as usize;
                contexts[slot].len = 0;
                progressed = true;
            }
        }
        let mut frames = false;
        let mut serial = false;
        for (slot, job) in group.iter_mut().enumerate() {
            let Some(job) = job else { continue };
            if job.finished() || !job.scope.ready() {
                continue;
            }
            let context = &mut contexts[slot];
            if context.len != 0 {
                continue;
            }
            let now = MILLIS.load(Relaxed);
            if context.parked_until > now {
                if context.serial && !unsafe { depth::serial_ready() } {
                    serial = true;
                    continue;
                }
                if !context.serial && !network::ready() {
                    // Tide multiplexes the serial request stream with Ethernet.
                    let bridge = job.scope.has_serial_input();
                    if !bridge || !unsafe { depth::serial_ready() } {
                        serial |= bridge;
                        frames = true;
                        continue;
                    }
                }
            }
            context.parked_until = 0;
            progressed = true;
            let event = unsafe {
                let kernel_root = depth::switch_root(context.root);
                let event = run_user(context, (job as *mut Job).cast());
                depth::switch_root(kernel_root);
                event
            };
            match event {
                256 => job.finish(Outcome::Fault),
                257 => {
                    context.cpu_ms += 10;
                    context.remaining -= 1;
                    if context.remaining == 0 {
                        job.finish(Outcome::Timeout);
                    }
                }
                258 => (),
                259 | 260 => {
                    context.serial = event == 260;
                    context.parked_until = MILLIS.load(Relaxed) + 10;
                }
                code => job.finish(Outcome::Exit(code as u8)),
            }
        }
        if !progressed && (frames || serial) {
            network::wait(frames, serial);
            continue;
        }
        if !progressed {
            for job in group.iter_mut().flatten() {
                if !job.finished() {
                    job.finish(Outcome::Deadlock);
                }
            }
            break;
        }
    }
}

unsafe fn load(slot: usize, image: &Image, scope: &Scope, context: &mut Context) {
    unsafe {
        context.root = space::prepare(slot, image, scope.has_ethernet(), scope.shared(), || {
            image.load(core::slice::from_raw_parts_mut(
                CODE as *mut u8,
                image.size(),
            ));
            let first = &raw const stubs as usize;
            let length = &raw const stubs_end as usize - first;
            assert!(length <= 4096);
            core::ptr::copy_nonoverlapping(first as *const u8, STUBS as *mut u8, length);
            let env = ((STACK - size_of::<Launch>()) & !15) as *mut Launch;
            env.write(scope.launch(
                core::mem::transmute(STUBS),
                core::mem::transmute(STUBS + (&raw const send as usize - first)),
                core::mem::transmute(STUBS + (&raw const finish as usize - first)),
                core::mem::transmute(STUBS + (&raw const seal as usize - first)),
                core::mem::transmute(STUBS + (&raw const resolve as usize - first)),
            ));
            context.fx[..2].copy_from_slice(&0x037fu16.to_le_bytes());
            context.fx[24..28].copy_from_slice(&0x1f80u32.to_le_bytes());
            context.registers[8] = env as usize;
            context.frame = [CODE, 35, 0x202, env as usize - 8, 27];
        });
    }
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    output(b"!");
    halt(10)
}
