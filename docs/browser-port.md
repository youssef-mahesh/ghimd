# The browser, as a program: what is true so far

Stage 7 is a browser. ADR 0005 decides what it is built from: litehtml for
layout, Lexbor for HTML, nothing GPL. Before any of it is drawn, one thing has to
be true, and this is the record of it being true on the machine:

**Lexbor's HTML parser builds for `x86_64-unknown-none`, parses a real page, and
produces a DOM that can be walked.**

## Two allocator regions, and the arena budget they touch

Arabic needs an allocator: unicode-bidi allocates for its bidi levels, harfrust
allocates per shaped run, skrifa allocates when it parses a face. The browser had
none - the type crate's whole design is that a kernel with no allocator carries a
baked atlas instead of a rasteriser.

So `prog/browser/src/scratch.rs` adds two bump regions and a `GlobalAlloc` over
them:

- **persistent** - never reset. A face parsed once lives here.
- **frame** - reset at `frame_begin`, dead at `frame_end`. A shaped run lives here.

The caller brackets its work, and everything a library allocates inside that
bracket lands in the frame region without the library being told. That is the
whole reason there are two: one region would be safe only if nothing ever held an
allocation across a frame, and that cannot be assumed of code this tree did not
write.

Both are bounded and both fail by returning null. `alloc: persistent N bytes,
frame N bytes` prints once at startup and `alloc: peak ...` prints at the end of
the frame, so the constants can come from a measurement rather than a guess. They
are 256 KiB each today because nothing allocates through them yet, and that is a
floor, not a measurement.

One thing this cost, measured: carving 4 MiB + 1 MiB from the arena moved the
page by one level in 515706 pixels. The allocator was not the cause - the
*drawing* budget was. Every layer and shadow allocation is checked against "a
quarter of the arena", and a quarter of a smaller remainder is less headroom, so
layers that had fitted were declined. The budget is now a quarter of what is left
after the carve, and at 256 KiB each the page is byte identical to the frame
before the allocator existed. The lesson is the same one the layer ceiling taught:
a budget expressed as a fraction has to name the thing it is a fraction *of*.

## Standing constraint: no float crosses a boundary

**No `float` or `double` is passed to, returned from, or shared with any function
whose other side is compiled by a different compiler** - C or C++ into Rust,
Rust into `core`, either way. Integers and pointers only.

The reason is in `docs/build-notes.md`: this target's default ABI is soft-float,
this tree disables it to match its C++, and a build that loses that flag produces
a program whose two halves disagree about where floats live. The failure is
silent: the call arrives with shifted arguments, returns a plausible value, and
both sides report success. It cost a day on the mask.

Where a value is fractional, send it as an integer with a stated scale - the
mask sends its gradient stops as thousandths of the line, and the layer's pixel
bounds as integers - and let the Rust side convert once, in one place.

`ghimd_abi_check` at startup measures the boundary itself rather than trusting
it. If a new crossing is ever needed, that check is the model: assert the
boundary, not only what crosses it.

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

## The math library the image was not using (31 December 2026)

The page laid out 227,963,120 pixels tall, and every length on it was exactly
ten times too big. The number was not litehtml's flex arithmetic: it was
`pow`.

A parse probe inside the program - a second, tiny document with one rule per
known length, laid out in the same run - printed the size litehtml computed for
each: `12.8px` came back 920, `12px` 120, `10.5px` 600, `600px` 6000, `1.3px`
310. litehtml's `css_tokenizer::convert_string_to_number` ends with
`s * (i + f * pow(10, -d)) * pow(10, t*e)`, and every one of those five is what
that formula gives when `pow(10, y)` returns 10 for every `y`: 12.8 becomes
(12 + 8*10)*10, 10.5 becomes (10 + 5*10)*10, 1.3 becomes (1 + 3*10)*10, and a
plain integer simply gets multiplied by ten. Probed directly in the same boot:
`pow(10,-2)*1e6` printed 10,000,000 and `pow(10,2)*1e3` printed 10,000, while
`12.8*1e4` printed 128,000 - the doubles are fine, the library is not.

Why: the image's `pow` was Rust's `compiler_builtins` (`libm_math`), which is
compiled for `x86_64-unknown-none` with the target's default **soft-float**
ABI - arguments in integer registers, result in `rax`. GCC compiles this port
with the ordinary SysV ABI, where the same arguments arrive in `xmm0`/`xmm1`
and the result is read from `xmm0`. The disassembly of that `pow` has no `xmm`
instruction in its 800 bytes, so a call from C++ returned whatever the caller
had left in `xmm0`: the base. `pow(10, y)` was `10`. Rust says so itself when
the crate is built with `-C target-feature=-soft-float`: *"mixing target
features may cause an ABI mismatch"*.

So `prog/browser/port/libm.c` gives the image its own `pow` (exact for integer
exponents by squaring, which is the only case CSS needs; the fractional case
goes through `log2`/`exp2` written here), its own `fmod` (exact, by subtracting
powers of two), `sqrt` (the hardware instruction), and `round`, `floor`,
`ceil`, `trunc`, `tan`, `atan`, `atan2` - every maths function litehtml calls,
because every one of them was arriving through the same mismatched ABI.
`ceil` and `floorf` moved out of `port/shim.c` into it, so there is one home for
maths. With them in place the page lays out at **8,523 pixels** - a real page -
and `.skip-link` computes 12 px type, 36 px tall, 138 wide, which is what a
`font-size:12.8px` pill with 9.6/17.6 padding is.

### The rule this earned

Every function this image provides instead of a library one is compared against
the library on the host, over a table at least as large as the workload the page
puts on it. `tools/libm-check.c` compiles `port/libm.c` in front of the host's
libm and runs 330 cases - every `pow(10, n)` for n in -12..12, `pow(2, n)` and
quarter exponents, forty `fmod` pairs, twenty square roots, thirty-seven
tangents, seventeen `atan2` pairs, and rounding on thirteen values exactly -
reporting the worst relative error (8.25e-15) and failing on anything above
1e-12. The target prints the same table in its own boot, scaled by a million and
compared by eye, so the function the page calls is the function that was
compared.

A test smaller than the real workload is a test that agrees with you. This is
the third time a shim of ours was the fault, and the second time a host-only
test would have passed while the target was wrong.
