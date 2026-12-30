# QEMU Multiboot entry. Preserve EBX for the module list.
.section .multiboot,"a"
.long 0x1badb002, 3, -(0x1badb002 + 3)
.section .text.boot,"ax"
.code32
.global _start
_start:
    cli
    cld
    mov esp, offset stack_top
    mov eax, offset root
    jmp enter_long_mode

.section .data,"aw"
.balign 4096
root:
    .quad middle + 7
    .zero 4088
middle:
    .quad leaves + 7
    .zero 4088
leaves:
    # Kernel and boot modules, user code, then a non-executable user stack.
    .quad 0x83, 0x200083, 0x400083, 0x600083
    .quad 0x800085, 0x8000000000a00087
    .zero 4048
.section .bss,"aw",@nobits
.balign 16
    .skip 65536
stack_top:
.code64
