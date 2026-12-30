PHDRS { code PT_LOAD FLAGS(5); data PT_LOAD FLAGS(6); }
SECTIONS {
  . = 0;
  /* Keep image offsets identical to ELF virtual addresses. */
  .image : { KEEP(*(.entry)) *(.text*) *(.rodata*) *(.data.rel.ro*) *(.got*) } :code
  . = ALIGN(4096);
  .state : { *(.data*) } :data
  .zero (NOLOAD) : { *(.bss*) *(COMMON) }
  .layout : { LONG(ADDR(.state)) LONG(ADDR(.zero) + SIZEOF(.zero) - ADDR(.state)) }
  .dynamic : { *(.dynamic) }
  .unsupported : { *(.init_array*) *(.fini_array*) *(.tdata*) *(.tbss*) *(.plt*) }
  ASSERT(SIZEOF(.unsupported) == 0, "unsupported module sections")
  .dynsym : { *(.dynsym) }
  .dynstr : { *(.dynstr) }
  .gnu.hash : { *(.gnu.hash) }
  .hash : { *(.hash) }
  .rela.dyn : { *(.rela.dyn) }
  /DISCARD/ : { *(.eh_frame*) *(.comment*) *(.note*) }
}
