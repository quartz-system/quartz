#![no_std]
#![no_main]

use composition::{Image, Job, Outcome, Scope, WIDTH};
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
    if !space::permits(service, address, len, &job.image, job.scope.has_ethernet()) {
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
            if scope.serial(handle) {
                return match depth::serial_read(target) {
                    0 if len != 0 && scope.nonblocking(handle) => libquartz::WOULD_BLOCK as i64,
                    0 if len != 0 => -9,
                    n => n as i64,
                };
            }
            i64::from(scope.read(handle, target, || MILLIS.load(Relaxed)))
        } else {
            let bytes = core::slice::from_raw_parts(address as *const u8, len);
            if service == libquartz::RESOLVE as usize {
                if matches!(bytes.first(), Some(&libquartz::SPAWN | &libquartz::WAIT)) {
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
            i64::from(scope.write(handle, bytes, output))
        }
    }
}

// Bootloader-provided modules are trusted inputs and must precede user memory.
unsafe fn module(list: *const u32, index: usize) -> &'static [u8] {
    unsafe {
        let start = *list.add(index * 4) as usize;
        let end = *list.add(index * 4 + 1) as usize;
        assert!(start > 0 && start <= end && end <= CODE);
        core::slice::from_raw_parts(start as *const u8, end - start)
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
            *part = module(list, i);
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
    parked_until: u64,
    serial: bool,
    request: [u8; 256],
    len: usize,
    handle: u32,
    generation: u32,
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
        parked_until: 0,
        serial: false,
        request: [0; 256],
        len: 0,
        handle: 0,
        generation: 0,
    };
}

fn run(group: &mut composition::Group, top: usize) {
    let mut physical = CODE;
    let needed: usize = group
        .iter()
        .flatten()
        .map(|job| space::footprint(job.image.size(), job.scope.has_ethernet()))
        .sum();
    if needed > top.saturating_sub(physical) {
        for job in group.iter_mut().flatten() {
            job.finish(Outcome::NoMemory);
        }
        return;
    }
    let mut contexts = [const { Context::EMPTY }; WIDTH * 2];
    for (slot, job) in group.iter().enumerate() {
        if let Some(job) = job {
            unsafe { load(slot, physical, &job.image, &job.scope, &mut contexts[slot]) }
            physical += space::footprint(job.image.size(), job.scope.has_ethernet());
        }
    }
    let mut children: composition::Group = [const { None }; WIDTH];
    let stride = space::footprint(1024 * 1024, false);
    loop {
        // Resolve process requests under the kernel page table. A parent owns
        // its child's slot until wait consumes the outcome or the row ends.
        for (slot, child) in children.iter_mut().enumerate() {
            let (parents, workers) = contexts.split_at_mut(WIDTH);
            let ctx = &mut parents[slot];
            if ctx.len == 0 {
                continue;
            }
            let id = ctx.handle;
            let status = match ctx.request[0] {
                libquartz::WAIT if ctx.len != 1 => libquartz::INVALID,
                libquartz::WAIT if id != ctx.generation || child.is_none() => libquartz::GONE,
                libquartz::WAIT => {
                    let Some(outcome) = child.as_ref().unwrap().outcome() else {
                        continue;
                    };
                    *child = None;
                    outcome.code() as i32
                }
                _ if child.is_some() || ctx.generation == i32::MAX as u32 => libquartz::FULL,
                _ => match group[slot]
                    .as_mut()
                    .unwrap()
                    .scope
                    .child(id, &ctx.request[1..ctx.len])
                {
                    Err(error) => error,
                    Ok(job) => {
                        let base = physical + slot * stride;
                        if space::footprint(job.image.size(), false) > top.saturating_sub(base) {
                            ctx.len = 0;
                            ctx.registers[14] = libquartz::FULL as usize;
                            continue;
                        }
                        workers[slot] = Context::EMPTY;
                        unsafe {
                            load(
                                WIDTH + slot,
                                base,
                                &job.image,
                                &job.scope,
                                &mut workers[slot],
                            )
                        }
                        *child = Some(job);
                        ctx.generation += 1;
                        ctx.generation as i32
                    }
                },
            };
            ctx.registers[14] = status as usize; // saved rax
            ctx.len = 0;
        }
        let mut progressed = false;
        let mut frames = false;
        let mut serial = false;
        for (slot, job) in group.iter_mut().chain(&mut children).enumerate() {
            let Some(job) = job else { continue };
            if job.finished() || !job.scope.ready() {
                continue;
            }
            let context = &mut contexts[slot];
            if context.len != 0 {
                if slot < WIDTH {
                    continue;
                }
                context.registers[14] = libquartz::DENIED as usize;
                context.len = 0;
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

unsafe fn load(slot: usize, physical: usize, image: &Image, scope: &Scope, context: &mut Context) {
    unsafe {
        context.root = space::prepare(slot, physical, image, scope.has_ethernet(), || {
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
