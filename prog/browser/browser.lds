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
        /* C++ statics: the constructors a translation unit registers are in
           .init_array, and the program walks that list before it uses any of
           them (see _start). Without this the list does not exist in the image
           and litehtml's static strings are never built. */
        __init_array_start = .;
        KEEP(*(SORT_BY_INIT_PRIORITY(.init_array.*)))
        KEEP(*(.init_array))
        __init_array_end = .;
    } :data

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note*)
        *(.comment*)
    }
}
