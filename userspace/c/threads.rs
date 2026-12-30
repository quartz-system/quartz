// Cooperative threads in one guest. No Rust reference to shared state may
// survive a switch. Only the running thread edits the circular task list.
use super::heap::{free, malloc};
use core::ptr::{null, null_mut};
type Start = unsafe extern "C" fn(*mut u8) -> i32;
#[path = "../posix/pthread.rs"]
mod pthread;

#[derive(Clone, Copy)]
enum Entry {
    C11(Start),
    Pointer(unsafe extern "C" fn(*mut u8) -> *mut u8),
}
const STACK: usize = 64 * 1024;
const ERROR: i32 = 1;
const BUSY: i32 = 2;
const NOMEM: i32 = 3;

struct Task {
    errno: i32,
    next: *mut Task,
    id: usize,
    sp: *mut usize,
    entry: Option<Entry>,
    arg: *mut u8,
    waiting: *const u8,
    joined: bool,
    detached: bool,
    result: Option<usize>,
}
const EMPTY: Task = Task {
    errno: 0,
    next: null_mut(),
    id: 1,
    sp: null_mut(),
    entry: None,
    arg: null_mut(),
    waiting: null(),
    joined: false,
    detached: false,
    result: None,
};
static mut MAIN: Task = EMPTY;
static mut CURRENT: *mut Task = &raw mut MAIN;
static mut LAST: usize = 1;
static mut RETIRED: *mut Task = null_mut();

// x86-64 SysV callee-saved registers and floating-point control state.
// A new stack has the same frame with its return address set to begin.
#[unsafe(naked)]
unsafe extern "C" fn switch(save: *mut *mut usize, next: *mut usize) {
    core::arch::naked_asm!(
        "push rbp",
        "push rbx",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "sub rsp,8",
        "stmxcsr [rsp]",
        "fnstcw [rsp+4]",
        "mov [rdi],rsp",
        "mov rsp,rsi",
        "ldmxcsr [rsp]",
        "fldcw [rsp+4]",
        "add rsp,8",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rbx",
        "pop rbp",
        "ret"
    )
}

unsafe fn unlink(task: *mut Task) {
    unsafe {
        let mut prev = CURRENT;
        while (*prev).next != task {
            prev = (*prev).next
        }
        (*prev).next = (*task).next;
        if task != &raw mut MAIN {
            free(task.cast())
        }
    }
}

// A detached task cannot free the stack it is still executing on.
unsafe fn reap() {
    unsafe {
        if !RETIRED.is_null() {
            unlink(RETIRED);
            RETIRED = null_mut()
        }
    }
}
unsafe extern "C" fn begin() -> ! {
    unsafe {
        reap();
        let t = CURRENT;
        let result = match (*t).entry.unwrap() {
            Entry::C11(run) => run((*t).arg) as usize,
            Entry::Pointer(run) => run((*t).arg) as usize,
        };
        finish(result)
    }
}

unsafe fn schedule() {
    unsafe {
        let old = CURRENT;
        if (*old).next.is_null() {
            (*old).next = old
        }
        let mut next = old;
        let mut blocked = false;
        loop {
            next = (*next).next;
            if (*next).result.is_none() {
                if (*next).waiting.is_null() {
                    break;
                }
                blocked = true;
            }
            if next == old {
                ((*super::ENV).exit)(if blocked { 24 } else { 0 })
            }
        }
        if next != old {
            CURRENT = next;
            switch(&raw mut (*old).sp, (*next).sp);
            reap();
        }
    }
}

unsafe fn find(id: usize) -> *mut Task {
    unsafe {
        let mut t = (*CURRENT).next;
        while !t.is_null() && t != CURRENT {
            if (*t).id == id {
                return t;
            }
            t = (*t).next;
        }
        null_mut()
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn thrd_current() -> usize {
    unsafe { (*CURRENT).id }
}
#[unsafe(no_mangle)]
pub extern "C" fn thrd_yield() {
    unsafe { schedule() }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_create(id: *mut usize, entry: Start, arg: *mut u8) -> i32 {
    unsafe { create(id, Entry::C11(entry), arg) }
}

unsafe fn create(id: *mut usize, entry: Entry, arg: *mut u8) -> i32 {
    unsafe {
        if LAST == usize::MAX - 1 {
            return ERROR;
        }
        let base = malloc(STACK + size_of::<Task>());
        if base.is_null() {
            return NOMEM;
        }
        let t = base.cast::<Task>();
        // Leave one return slot for the 16-byte SysV entry alignment.
        let top = base.add(STACK + size_of::<Task>()).map_addr(|a| a & !15);
        let sp = top.cast::<usize>().sub(9);
        sp.write_bytes(0, 9);
        core::arch::asm!("stmxcsr [{0}]", "fnstcw [{0}+4]", in(reg) sp, options(nostack));
        *sp.add(7) = begin as *const () as usize;
        LAST += 1;
        if (*CURRENT).next.is_null() {
            (*CURRENT).next = CURRENT
        }
        t.write(Task {
            next: (*CURRENT).next,
            id: LAST,
            sp,
            entry: Some(entry),
            arg,
            ..EMPTY
        });
        (*CURRENT).next = t;
        *id = LAST;
        0
    }
}

unsafe fn park(key: *const u8) {
    unsafe {
        (*CURRENT).waiting = key;
        schedule()
    }
}
unsafe fn wake(key: *const u8, all: bool) {
    unsafe {
        let mut t = (*CURRENT).next;
        while !t.is_null() && t != CURRENT {
            if (*t).waiting == key {
                (*t).waiting = null();
                if !all {
                    break;
                }
            }
            t = (*t).next;
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_exit(code: i32) -> ! {
    unsafe { finish(code as usize) }
}
unsafe fn finish(code: usize) -> ! {
    unsafe {
        (*CURRENT).result = Some(code);
        if (*CURRENT).detached {
            RETIRED = CURRENT
        }
        wake(CURRENT.cast(), true);
        schedule();
        core::arch::asm!("ud2", options(noreturn))
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_join(id: usize, result: *mut i32) -> i32 {
    let Some(value) = (unsafe { join(id) }) else {
        return ERROR;
    };
    if !result.is_null() {
        unsafe { *result = value as i32 }
    }
    0
}
unsafe fn join(id: usize) -> Option<usize> {
    unsafe {
        let t = find(id);
        if t.is_null() || (*t).joined || (*t).detached {
            return None;
        }
        (*t).joined = true;
        while (*t).result.is_none() {
            park(t.cast())
        }
        let value = (*t).result;
        unlink(t);
        value
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn thrd_detach(id: usize) -> i32 {
    unsafe {
        let t = if id == thrd_current() {
            CURRENT
        } else {
            find(id)
        };
        if t.is_null() || (*t).joined || (*t).detached {
            return ERROR;
        }
        (*t).detached = true;
        if (*t).result.is_some() {
            unlink(t)
        }
        0
    }
}

#[repr(C)]
pub struct Mutex {
    owner: usize,
    depth: u32,
    recursive: u32,
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_init(m: *mut Mutex, kind: u32) -> i32 {
    if kind > 1 {
        return ERROR;
    }
    unsafe {
        m.write(Mutex {
            owner: 0,
            depth: 0,
            recursive: kind,
        })
    }
    0
}
#[unsafe(no_mangle)]
pub extern "C" fn mtx_trylock(m: &mut Mutex) -> i32 {
    let id = thrd_current();
    if m.owner != 0 && (m.owner != id || m.recursive == 0) {
        return BUSY;
    }
    if m.depth == u32::MAX {
        return ERROR;
    }
    m.owner = id;
    m.depth += 1;
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mtx_lock(m: *mut Mutex) -> i32 {
    unsafe {
        loop {
            let status = mtx_trylock(&mut *m);
            if status != BUSY {
                return status;
            }
            if (*m).owner == thrd_current() {
                return ERROR;
            }
            park(m.cast());
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn mtx_unlock(m: &mut Mutex) -> i32 {
    if m.owner != thrd_current() {
        return ERROR;
    }
    m.depth -= 1;
    if m.depth == 0 {
        m.owner = 0;
        unsafe { wake((m as *mut Mutex).cast(), false) }
    }
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_wait(key: *const u8, m: *mut Mutex) -> i32 {
    unsafe {
        if (*m).depth != 1 || mtx_unlock(&mut *m) != 0 {
            return ERROR;
        }
        park(key);
        mtx_lock(m)
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_signal(key: *const u8) -> i32 {
    unsafe { wake(key, false) };
    0
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cnd_broadcast(key: *const u8) -> i32 {
    unsafe { wake(key, true) };
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn call_once(flag: *mut usize, run: unsafe extern "C" fn()) {
    unsafe {
        if *flag == 0 {
            *flag = 1;
            run();
            *flag = 2;
            wake(flag.cast(), true);
        } else {
            while flag.read_volatile() != 2 {
                park(flag.cast())
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn quartz_errno() -> *mut i32 {
    unsafe { &raw mut (*CURRENT).errno }
}
