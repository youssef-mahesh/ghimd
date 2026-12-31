# Which C library: the shim, musl, or picolibc

The browser program links against `port/shim.c`, `port/libm.c` and
`port/memory.c`, written here, and against `port/stdcxx.cpp` for the C++ runtime
operators. Four faults in one day - `pow`, `to_string`, `vsnprintf` with `%f`,
and the red-black tree under `std::map` - made it worth pricing a real libc
against keeping this one. This is that price, read from the sources rather than
from reputation.

## What each one is

| | licence, read from source | target fit |
| --- | --- | --- |
| the shim, today | ours, MIT | none: it is the port |
| musl | MIT (`COPYRIGHT`) | built on the Linux syscall ABI; a `none` target has no kernel to call |
| picolibc 1.8.x | BSD-2 and BSD-3 mix, plus older permissive texts (`COPYING.picolibc`) | has a bare-metal x86 machine directory and build options for a target with no OS |

picolibc is not purely permissive-only in the way the repository requires: three
files are not BSD-like - `test/printf-tests.c` and `test/testcases.c` are GPLv2
or later, and `scripts/GeneratePicolibcCrossFile.sh` is AGPLv3 or later. None of
the three is part of the library; the tests and the helper script are excluded
from a vendored tree and the rest of the source is BSD-like. The upstream README
says the same in its own words.

That exclusion is a rule, not a one-off decision made while vendoring, and it
belongs beside the libstdc++ rule: libstdc++ is GPLv3 with the GCC Runtime
Library Exception, so linking against it is allowed and copying its source into
this tree is not. A vendored picolibc is the same shape of trap, because the
library's licence is not the licence of everything in its repository. Whoever
vendors it deletes those three paths, and `tools/check-licences.sh` must fail if
any of them arrives - the check is what makes the rule hold after the person who
wrote this paragraph has forgotten it.

musl is a worse fit than it looks. It is MIT and it is small, but every
interface it offers is expressed in terms of Linux system calls - `syscall_arch.h`
issues the `syscall` instruction - so on a target with no kernel the first job is
to write the kernel musl expects: `mmap`, `brk`, `futex`, `clock_gettime`,
`write`. That is the same platform layer picolibc needs, plus musl's assumptions
about threads and TLS. There is no reason to choose it for this target.

## What picolibc needs from us

* A cross file for meson. The host `gcc` builds the port already, in freestanding
  mode (`-ffreestanding -mno-red-zone -mcmodel=large`), and x86_64 needs no
  separate toolchain for a bare target, so this is a cross file, not a compiler.
* meson and ninja, which the build machine does not have yet (`pip install`).
* Build options that describe this target: `-Dpicocrt=false` (we have `_start`),
  `-Dthread-local-storage=false`, `-Dsingle-thread=true`, `-Dformat-default=double`
  so `%f` exists, `-Denable-malloc=true`.
* A platform layer of our own: `sbrk` over the arena the loader grants,
  `write` to the serial port, `_exit` to a halt, and the POSIX I/O stubs picolibc
  asks for when stdio needs them.

## What it replaces

* `port/shim.c` (555 lines): `mem*`, `str*`, `vsnprintf` and the format code.
* `port/libm.c` (366 lines): `pow`, `sqrt`, `floor`, `ceil`, `fmod`, `tan` and the
  float variants.
* `port/memory.c` (121 lines): the allocator, if `enable-malloc` stays on.
* The `qsort` and `bsearch` we wrote, from `libc/search/qsort.c` and `bsearch.c`.

## What it does not cover

The C++ side, which stays ours either way: `operator new`/`delete`,
`__cxa_atexit`, `__cxa_pure_virtual`, the static constructors out of
`.init_array`, the throw helpers. `port/stdcxx.cpp` (896 lines) does not get
smaller because a C library arrived. `std::map` is libstdc++'s, so the
red-black tree stays ours too.

## Hours

| step | hours |
| --- | --- |
| meson, ninja, a cross file for the host gcc | 1-2 |
| build `libc.a` and `libm.a` with the options above | 0.5 |
| the platform layer: `sbrk`, `write`, `_exit`, I/O stubs | 2-4 |
| replace the three port files, keep `stdcxx.cpp` | 2-3 |
| link order, duplicate symbols, the ABI seams | 2-3 |
| verification: the host repro, a boot, and the four faults as tests | 2-3 |
| **total** | **9.5-15.5** |

x86_64 is listed upstream as "native and Linux hosted, for testing": there is a
machine directory and a build path, but a bare-metal x86_64 build is not a
configuration upstream validates. The 9.5-15.5 hours is therefore an estimate
with a real chance of a surprise in it, and the surprise is most likely in the
two steps with the widest ranges: the cross file, where a target nobody upstream
builds may want flags the port does not currently pass, and the `sbrk` layer,
where picolibc's allocator and our arena have to agree about alignment and about
what happens when the arena runs out. Both are bounded by being written down
here rather than discovered later: if the cross file fights back, the fallback is
to build picolibc's sources with the port's existing freestanding flags and skip
meson, which costs a day of the estimate but removes the unknown.

## Faults it would have prevented

Three of the four, and not the fourth:

* `pow` - yes. picolibc carries libm.
* `vsnprintf` with `%f` - yes. Its printf handles float formats.
* `to_string` - yes, because libstdc++'s `to_string` formats through
  `vsnprintf`, which is the same fault seen from the C++ side.
* the red-black tree - no. `std::map` is libstdc++'s own code; what failed was
  the allocator and ABI boundary we supply, and picolibc would replace the
  allocator without touching the operators around it.

## Recommendation

Do not adopt it yet, and adopt it at a named trigger rather than on principle.

The shim is 34 C functions in the browser image today. Every one that has been
wrong has been found by a probe against the host, and the four faults are fixed.
Ten to sixteen hours buys a better `printf` and `qsort` than the ones already
working, which is not where the risk is.

The risk is the surface we need next. `docs/netsurf-symbols.md` counts 144 libc
and OS symbols for NetSurf's frontend alone, and the network, TLS and JavaScript
stages add more: `strtod`, the wider printf family, `setjmp`, `time`, `locale`,
`wchar`. A hand-written library is the wrong tool at that size, and picolibc is
the right one.

So: keep the shim while it is 34 functions, spend two hours adding host
comparisons for the rest of them, and start the picolibc work at the first of
these - the network stage beginning, a second program needing the same C
library, or the shim passing 60 functions. That is the point where the price
buys something, and the price is already known.

## What the host comparison found

`tools/shim-check.c` compiles `port/shim.c` in front of the host's libc and runs
the same calls twice: 20,987 comparisons over the mem and str families, `qsort`
at 2,000 elements on random, sorted and reverse-sorted inputs, and the formatter
against a matrix of formats. Build and run on the host:

    gcc -O2 -o /tmp/shim-check tools/shim-check.c && /tmp/shim-check

The mem and str families, `memmove`'s overlapping cases and `qsort` all match the
host at every one of those calls. The formatter does not, and the failures are
not edge cases:

| what | ours | host |
| --- | --- | --- |
| `%5d`, `%-5d`, `%05d`, `%+d` | width and flags ignored (`42`) | `   42`, `42   `, `00042`, `+42` |
| `%o`, `%#o` | prints decimal (`8`) | `10`, `010` |
| `%ld`, `%lu` | read as 32-bit (`-1912276171`) | `-1234567890123` |
| `%.2f`, `%.0f`, `%10.3f` | precision ignored, always six places | `3.14`, `2`, `     2.500` |
| `%e`, `%g` | print `1` or `0` | `1.234568e+04`, `0.000123456` |
| `%f` of `-0.0` | `0.000000` | `-0.000000` |
| `%f` of `1e300` | `0.000000` | the full 308 digits |
| `%.3s`, `%8s`, `%-8s` | precision and width ignored | `hel`, `      hi`, `hi      ` |

So `%f` works for the values the page asks for and nothing else does. That is
survivable while the resolver evaluates the page's numbers at build time and the
formatter only writes diagnostics, and it is not survivable the moment a page or
the desktop formats anything a person reads.

The next step on this list is a real formatter: width, flags, precision, the
length modifiers, octal, `%e` and `%g`, and the sign of zero - written against
this comparison, which already fails on all of them.
