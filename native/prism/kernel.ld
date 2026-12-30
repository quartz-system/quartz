ENTRY(_start)
SECTIONS {
  . = 0x100000;
  .multiboot : { KEEP(*(.multiboot)) }
  .text : { *(.text*) }
  .rodata : { *(.rodata*) }
  .data : { *(.data*) *(.got*) }
  .bss : { *(.bss*) }
  ASSERT(. < 0x200000, "kernel exceeds initial reservation")
  /DISCARD/ : { *(.eh_frame*) *(.note*) *(.comment*) }
}
