# Each Context starts with 512 bytes of FXSAVE state, then the 15 general
# registers below, followed by the five words of the hardware return frame.
.section .text,"ax"
.global run_user
run_user:
    push rbp
    push rbx
    push r12
    push r13
    push r14
    push r15
    push rsi
    push rdi
    sub rsp, 520
    fxsave64 [rsp]
    mov [rip + privilege_stack], rsp

    fxrstor64 [rdi]
    lea rsp, [rdi + 512]
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rbp
    pop rbx
    pop rdx
    pop rcx
    pop rax
    iretq

gate:
    mov r10, rsp
    mov rsp, [rip + privilege_stack]
    cmp rax, 1
    je exited
    mov r8, rax
    mov r9, rcx
    mov rcx, [rsp + 528]
    push 27
    push r10
    push 0x202
    push 35
    push r9
    mov r9, [rsp + 560]  # saved Context pointer above the five return words
    sub rsp, 520
    fxsave64 [rsp]
    fxrstor64 [rip + initial_fx]
    call dispatch
    fxrstor64 [rsp]
    add rsp, 520
    xor ecx, ecx
    xor r8d, r8d
    xor r9d, r9d
    xor r10d, r10d
    xor r11d, r11d
    cmp rax, -8
    je wait_frame
    cmp rax, -9
    je wait_serial
    cmp rax, -11
    je wait_tx
    cmp rax, -4
    je suspend
    iretq
exited:
    movzx eax, dil
    jmp restore

# A ring transition supplied the return frame on the privilege stack.
device_irq:
    push rax
    # Mask the level-triggered line until Depth reads the VirtIO ISR.
    mov al, 0xfe
    out 0x21, al
    mov al, 0xff
    out 0xa1, al
    mov al, 0x20
    out 0xa0, al
    out 0x20, al
    pop rax
    iretq
tick:
    push rax
    mov al, 0x20
    out 0x20, al
    pop rax
    lock add qword ptr [rip + MILLIS], 10
    test byte ptr [rsp + 8], 3
    jz idle_return
    mov dword ptr [rip + event], 257
    jmp save_frame
idle_return:
    iretq
wait_serial:
    mov dword ptr [rip + event], 260
    xor eax, eax
    jmp save_frame
wait_frame:
    mov dword ptr [rip + event], 259
    xor eax, eax
    jmp save_frame
wait_tx:
    mov dword ptr [rip + event], 259
    mov rax, -10
    jmp save_frame
suspend:
    mov dword ptr [rip + event], 258
save_frame:
    cld
    push rax
    push rcx
    push rdx
    push rbx
    push rbp
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    mov rdi, [rip + privilege_stack]
    mov rdi, [rdi + 520]
    fxsave64 [rdi]
    add rdi, 512
    mov rsi, rsp
    mov ecx, 20
    rep movsq
    mov eax, [rip + event]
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
    add rsp, 536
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
.global stubs, stubs_end, send, finish, resolve, seal
stubs:
    xor eax, eax
    syscall
    ret
send:
    mov eax, 2
    syscall
    ret
resolve:
    mov eax, 4
    syscall
    ret
seal:
    mov eax, 3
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
event:
    .long 0
