use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn exit(status: i32) -> ! {
    unsafe { ((*super::ENV).exit)(status as u8) }
}
#[unsafe(no_mangle)]
pub extern "C" fn abs(x: i32) -> i32 {
    x.wrapping_abs()
}
#[unsafe(no_mangle)]
pub extern "C" fn labs(x: i64) -> i64 {
    x.wrapping_abs()
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atoi(s: *const u8) -> i32 {
    unsafe { strtol(s, core::ptr::null_mut(), 10) as i32 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn strtol(s: *const u8, end: *mut *const u8, base: i32) -> i64 {
    unsafe { integer(s, end, base, true) as i64 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn strtoull(s: *const u8, end: *mut *const u8, base: i32) -> u64 {
    unsafe { integer(s, end, base, false) }
}

unsafe fn integer(mut s: *const u8, end: *mut *const u8, mut base: i32, signed: bool) -> u64 {
    unsafe {
        if !end.is_null() {
            *end = s;
        }
        if base != 0 && !(2..=36).contains(&base) {
            *super::threads::quartz_errno() = 22;
            return 0;
        }
        while matches!(*s, 9..=13 | 32) {
            s = s.add(1);
        }
        let neg = *s == b'-';
        if neg || *s == b'+' {
            s = s.add(1);
        }
        if matches!(base, 0 | 16)
            && *s == b'0'
            && matches!(*s.add(1), b'x' | b'X')
            && (*s.add(2)).is_ascii_hexdigit()
        {
            s = s.add(2);
            base = 16;
        }
        if base == 0 {
            base = if *s == b'0' { 8 } else { 10 };
        }
        let first = s;
        let limit = if signed {
            i64::MAX as u64 + neg as u64
        } else {
            u64::MAX
        };
        let mut value = Some(0u64);
        while let Some(digit) = (*s as char).to_digit(base as u32) {
            value = value.and_then(|v| v.checked_mul(base as u64)?.checked_add(digit as u64));
            s = s.add(1);
        }
        if !end.is_null() && s != first {
            *end = s;
        }
        let Some(value) = value.filter(|v| *v <= limit) else {
            *super::threads::quartz_errno() = 34;
            return limit;
        };
        if neg { value.wrapping_neg() } else { value }
    }
}

// Per-process repeatable sequence for C rand(). Never use for secrets.
static SEED: AtomicU32 = AtomicU32::new(1);
#[unsafe(no_mangle)]
pub extern "C" fn srand(seed: u32) {
    SEED.store(seed, Relaxed)
}
#[unsafe(no_mangle)]
pub extern "C" fn rand() -> i32 {
    let next = SEED
        .load(Relaxed)
        .wrapping_mul(1664525)
        .wrapping_add(1013904223);
    SEED.store(next, Relaxed);
    (next >> 1) as i32
}

// In-place heapsort keeps stack and temporary space independent of input size.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qsort(
    base: *mut u8,
    n: usize,
    size: usize,
    cmp: unsafe extern "C" fn(*const u8, *const u8) -> i32,
) {
    if size == 0 || n < 2 || n > isize::MAX as usize / size {
        return;
    }
    let at = |i: usize| unsafe { base.add(i * size) };
    let swap = |a, b| unsafe { core::ptr::swap_nonoverlapping(at(a), at(b), size) };
    let sift = |mut i: usize, end: usize| unsafe {
        while i < end / 2 {
            let mut child = 2 * i + 1;
            if child + 1 < end && cmp(at(child), at(child + 1)) < 0 {
                child += 1
            }
            if cmp(at(i), at(child)) >= 0 {
                break;
            }
            swap(i, child);
            i = child;
        }
    };
    for i in (0..n / 2).rev() {
        sift(i, n)
    }
    for i in (1..n).rev() {
        swap(0, i);
        sift(0, i)
    }
}

// Only jump back into a live C frame in this thread.
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setjmp(_: *mut usize) -> i32 {
    core::arch::naked_asm!(
        "mov [rdi],rbx",
        "mov [rdi+8],rbp",
        "mov [rdi+16],r12",
        "mov [rdi+24],r13",
        "mov [rdi+32],r14",
        "mov [rdi+40],r15",
        "lea rax,[rsp+8]",
        "mov [rdi+48],rax",
        "mov rax,[rsp]",
        "mov [rdi+56],rax",
        "xor eax,eax",
        "ret"
    )
}
#[unsafe(naked)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn longjmp(_: *const usize, _: i32) -> ! {
    core::arch::naked_asm!(
        "mov rbx,[rdi]",
        "mov rbp,[rdi+8]",
        "mov r12,[rdi+16]",
        "mov r13,[rdi+24]",
        "mov r14,[rdi+32]",
        "mov r15,[rdi+40]",
        "mov rsp,[rdi+48]",
        "mov eax,1",
        "test esi,esi",
        "cmovne eax,esi",
        "jmp qword ptr [rdi+56]"
    )
}
