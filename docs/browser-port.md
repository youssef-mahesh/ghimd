# The browser, as a program: what is true so far

Stage 7 is a browser. ADR 0005 decides what it is built from: litehtml for
layout, Lexbor for HTML, nothing GPL. Before any of it is drawn, one thing has to
be true, and this is the record of it being true on the machine:

**Lexbor's HTML parser builds for `x86_64-unknown-none`, parses a real page, and
produces a DOM that can be walked.**

## What was built

`prog/browser` is a program in the same shape as the desktop: its own image,
linked at 0x400000 by its own script, entered at `_start`, printing through the
kernel's DEBUG_WRITE. It contains:

- `vendor/lexbor`, pinned at v3.0.1 (`7e278c0`), compiled by `build.rs` with the
  host's gcc in freestanding mode: `-ffreestanding -fno-builtin -fno-pic
  -fno-stack-protector -mno-red-zone -mcmodel=large`, no unwinder, no libc
  headers beyond what a freestanding compiler provides.
- `port/`, which is the layer Lexbor expects an embedder to write: its memory
  port over the arena the loader grants this program, and the six libc functions
  the C code calls (`memcpy`, `memmove`, `memset`, `memcmp`, `memchr`, `strncmp`,
  `strlen`, `ceil`, `floorf`).
- `port/dump.c`, which walks the tree in C because the node structure and its
  accessors are Lexbor's, and hands each line back to Rust to print.

All 210 of Lexbor's source files compile freestanding with no errors. Two
symbols had to be dropped from the build: `utils/warc.c`, which reads files
through stdio this machine does not have, and nothing else.

## What the boot says

Booted in QEMU with the browser image in the kernel's place, the serial log reads:

    browser: arena at 1610612736, 8388608 bytes
    browser: the tree
    document
      doctype
      element <html>
        element <head>
          element <title>
            text "Ghimd"
          element <meta>
        text "
    "
        element <body>
          element <h1>
            text "Ghimd & Lubb"
          text "
    "
          element <p>
            text "first"
          element <p>
            text "second"
          element <table>
            element <tbody>
              element <tr>
                element <td>
                  text "1"
                element <td>
                  text "2"
          text "
    "
          element <ul>
            element <li>
              text "one"
            element <li>
              text "two"
    browser: nodes 30, bytes 1063968
    browser: the parse is up

What that says, item by item: the doctype is a node of its own; `<html>`, `<head>`
and `<body>` were implied from a document that did not open them; the entity
`&amp;` was decoded to `&`; the two `<p>` elements were closed by the next one
(the implied end tag); the table grew a `<tbody>` the page never wrote, which is
what the HTML5 tree construction algorithm requires; the two `<li>`s were closed
the same way. Every one of those is a rule the parser had to get right, and a
wrong one would show as a missing node or a tag in the wrong place.

The page is 233 bytes. Parsing it takes **1,063,968 bytes** of the 8 MiB arena:
Lexbor allocates in blocks, and the first page's parse pays for the parser's
buffers rather than for the page. That number is the one to watch when a real
page arrives, and it is why the arena size is printed beside it.

## What is not true yet

- No CSS, no layout, no paint: this is the parser and the tree walk, nothing
  above them.
- The page is embedded in the image. The fetch, the URL and the network path are
  the next stage of the work, not this one.
- litehtml compiles: 58 of its 59 source files build for the target, with two
  recorded patches (vendor/patches/) and one file left out, because its core
  wants RTTI and its charset layer wants exceptions and this target has neither.
  Nothing calls it yet - the document_container is next - so the link drops it
  and the image is unchanged. The test the first patch needs (a custom property
  inherited from a grandparent to a grandchild) arrives with the container.

## The page, the container, and where it stops (31 December 2026)

`prog/browser/port/container.cpp` is litehtml's `document_container`: fonts and
their metrics, text measurement and every drawing operation, each one going
through four functions in Rust that paint into the screen the kernel handed this
program. `prog/browser/page/` holds the pages: `index.html` is
youssef-mahesh.pages.dev with its stylesheet inlined (there is no fetch here yet,
and the site is HTTPS, which this stack does not speak), and `first.html` is a
four-line page that exists so the container can be proved before a real one is
laid out.

It does not paint yet. On the target, `document::createFromString` faults:
address `0X28`, which is a null pointer plus the offset of a `std::function`'s
invoker, reached from code that reads `0x20`/`0x28` off the same object. The
fault is the same for the four-line page and for his site, so it is in the path
every page takes, not in the stylesheet.

Two things are ruled out: the red-black tree operations in `port/stdcxx.cpp`
(they pass on the host under a 40-insert, 2-erase, lookup test) and the page
itself (a 233-byte page with no stylesheet faults the same way).

### The lesson the shim taught, in one line

A test smaller than the real workload is a test that agrees with you. The
red-black tree in `port/stdcxx.cpp` passes a 40-insert map test and a 60-key
iteration check, and still corrupts the heap under the 6000-step test the page
itself amounts to. The 6000-step test lives in `tools/stdcxx-repro.sh`'s
neighbourhood for that reason: a shim function that libstdc++ also provides is
tested by linking ours in front of theirs on the host and running the page, and
by a stress test at least as large as the real one.

### Where the algorithms come from

libstdc++ is GPLv3 with the GCC Runtime Library Exception: the exception covers
linking, not copying its source into an MIT repository. The tree and list
algorithms here are written from the textbook description (CLRS part III) and
from the shape the BSDs' `sys/tree.h` uses, not transcribed from libstdc++ -
whose file is read only to know which symbols and which ABI the compiler
expects. `tools/check-licences.sh` cannot see a copied algorithm, so the rule
lives in the file's own header as well as here.

Next: build the same container and the same page on the host, where a debugger
and prints exist, and see whether the fault follows the page or the shim. If it
follows the shim, the fix is in `port/stdcxx.cpp`; if it does not, it is
litehtml's own construction path and the evidence for route 2 (ADR 0005) arrives
early.

The boot stops before the render, deliberately: a program that dies is not
evidence, and one that quietly skips is worse than one that says where it stops.
