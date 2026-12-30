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
    .zero 16
    .quad pci + 3
    .quad ram + 3
    .zero 4056
.global ram
ram:
    .set page, 0x8000000000000083
    .rept 512
    .quad page
    .set page, page + 0x200000
    .endr
# Q35 PCI aperture, uncached and supervisor-only during system calls.
.global pci
pci:
    .set page, 0xc000009b
    .rept 512
    .quad page
    .set page, page + 0x200000
    .endr
leaves:
    # Kernel and boot modules only. Each guest gets a separate root.
    .quad 0x83, 0x200083, 0x400083, 0x600083
    .zero 4064
.section .bss,"aw",@nobits
.balign 16
    .skip 196608
stack_top:
.code64
