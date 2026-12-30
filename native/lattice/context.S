# Keep the suspended kernel stack and the active scope together.
# Called with the entry point, initial stack, launch table and scope pointer.
.section .text,"ax"
.global run_user
run_user:
    push rbp
    push rbx
    push r12
    push r13
    push r14
    push r15
    push rcx
    sub rsp, 512
    fxsave64 [rsp]
    mov [rip + privilege_stack], rsp
    mov dword ptr [rip + ticks_left], 200

    push 27
    push rsi
    push 0x202
    push 35
    push rdi
    mov rdi, rdx
    xor eax, eax
    xor ebx, ebx
    xor ecx, ecx
    xor edx, edx
    xor esi, esi
    xor ebp, ebp
    xor r8d, r8d
    xor r9d, r9d
    xor r10d, r10d
    xor r11d, r11d
    xor r12d, r12d
    xor r13d, r13d
    xor r14d, r14d
    xor r15d, r15d
    fxrstor64 [rip + initial_fx]
    iretq

gate:
    mov r10, rsp
    mov rsp, [rip + privilege_stack]
    cmp rax, 1
    je exited
    mov r8, rax
    mov r9, rcx
    mov rcx, [rsp + 512]
    push 27
    push r10
    push 0x202
    push 35
    push r9
    sub rsp, 520
    fxsave64 [rsp]
    fxrstor64 [rip + initial_fx]
    call dispatch
    fxrstor64 [rsp]
    add rsp, 520
    iretq
exited:
    movzx eax, dil
    jmp restore

# Timer interrupts are enabled only in user mode.
tick:
    push rax
    mov al, 0x20
    out 0x20, al
    pop rax
    sub dword ptr [rip + ticks_left], 1
    jz expired
    iretq
expired:
    cld
    mov eax, 257
    jmp restore

fault_code:
    add rsp, 8
fault:
    cld
    test byte ptr [rsp + 8], 3
    jz fatal
    mov eax, 256
restore:
    mov rsp, [rip + privilege_stack]
    fxrstor64 [rsp]
    add rsp, 520
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbx
    pop rbp
    ret
fatal:
    cli
    hlt
    jmp fatal

# Position-independent call and exit stubs for the user code mapping.
stubs:
    xor eax, eax
    syscall
    ret
send:
    mov eax, 2
    syscall
    ret
finish:
    mov eax, 1
    syscall
    ud2
stubs_end:

.section .rodata,"a"
.balign 16
initial_fx:
    .short 0x37f
    .zero 22
    .long 0x1f80
    .zero 484


.section .data,"aw"
ticks_left:
    .long 0
