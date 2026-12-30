ENTRY(start)
SECTIONS {
  . = 0;
  /* Keep image offsets identical to ELF virtual addresses. */
  .image : { KEEP(*(.entry)) *(.text*) *(.rodata*) *(.data.rel.ro*) *(.got*) }
  ASSERT(start == 0 && ADDR(.image) == 0, "gem entry must be the first instruction")
  . = ALIGN(4096);
  .state : { *(.data*) }
  .zero (NOLOAD) : { *(.bss*) *(COMMON) }
  .layout : { LONG(ADDR(.state)) LONG(ADDR(.zero) + SIZEOF(.zero) - ADDR(.state)) }
  .dynsym : { *(.dynsym) }
  .dynstr : { *(.dynstr) }
  .gnu.hash : { *(.gnu.hash) }
  .hash : { *(.hash) }
  .rela.dyn : { *(.rela.dyn) }
  /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
