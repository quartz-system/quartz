PHDRS { code PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); meta PT_LOAD FLAGS(4); }
ENTRY(start)
SECTIONS {
  . = 0;
  /* Keep image offsets identical to ELF virtual addresses. */
  .image : { KEEP(*(.entry)) *(.text*) *(.rodata*) *(.data.rel.ro*) *(.got*) } :code
  ASSERT(start == 0 && ADDR(.image) == 0, "gem entry must be the first instruction")
  . = ALIGN(4096);
  .state : { *(.data*) } :data
  .zero (NOLOAD) : { *(.bss*) *(COMMON) }
  /* Keep metadata in a separate segment so BSS occupies no file bytes. */
  .layout : { LONG(ADDR(.state)) LONG(ADDR(.zero) + SIZEOF(.zero) - ADDR(.state)) } :meta
  .dynsym : { *(.dynsym) }
  .dynstr : { *(.dynstr) }
  .gnu.hash : { *(.gnu.hash) }
  .hash : { *(.hash) }
  .rela.dyn : { *(.rela.dyn) }
  /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
