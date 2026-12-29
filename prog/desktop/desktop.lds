/* Layout of the desktop's image. Same shape as any program's: text that runs,
   read-only after it, data that can be written. The address is the one the
   loader maps at, and the stack lives far above it. */

OUTPUT_FORMAT(elf64-x86-64)
ENTRY(_start)

PHDRS
{
    text   PT_LOAD FLAGS(0x05);
    rodata PT_LOAD FLAGS(0x04);
    data   PT_LOAD FLAGS(0x06);
}

SECTIONS
{
    . = 0x400000;

    .text : {
        *(.text.entry)
        *(.text*)
    } :text

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .rodata : {
        *(.rodata*)
    } :rodata

    . = ALIGN(CONSTANT(MAXPAGESIZE));

    .data : {
        *(.data*)
        *(.bss*)
        *(COMMON)
    } :data

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note*)
        *(.comment*)
    }
}
