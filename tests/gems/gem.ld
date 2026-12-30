ENTRY(start)
SECTIONS {
  . = 0;
  /* Keep image offsets identical to ELF virtual addresses. */
  .image : { KEEP(*(.entry)) *(.text*) *(.rodata*) *(.got*) }
  ASSERT(start == 0 && ADDR(.image) == 0, "gem entry must be the first instruction")
  .dynsym : { *(.dynsym) }
  .dynstr : { *(.dynstr) }
  .gnu.hash : { *(.gnu.hash) }
  .hash : { *(.hash) }
  .rela.dyn : { *(.rela.dyn) }
  .state : { *(.data*) *(.bss*) }
  ASSERT(SIZEOF(.state) == 0, "preview gem must be position independent and stateless")
  /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
