# What NetSurf needs from us: the libc and OS surface of its framebuffer frontend

This is the target for the browser, written before any of the engine is in the
tree. It answers one question: which symbols does NetSurf actually call, and
which of them can this system satisfy. A port that starts by copying the engine
in and then discovers what is missing spends its time guessing; this list is the
other way round.

## How the list was measured, so it can be checked

The source is NetSurf's own tree, `frontends/framebuffer` plus the engine and
utils it links: every `.c` and `.h` except the other frontends (gtk, qt,
amiga, atari, beos, riscos, windows, monkey, hts) and the test and tool
directories, which is 364 files and 8586 distinct identifiers called.
Each of those identifiers was intersected with the symbols glibc and libm
export on this host (`nm -D --defined-only libc.so.6 libm.so.6`). 152 names
matched, and 8 of those were read at their call sites and dropped as
coincidences: `advance`, `index`, `login`, `splice`, `error`, `clone`, `dup`
and `basename` are structure members, comments or the engine's own methods,
not libc calls. That leaves **144 symbols** below, each with a status.
The generator refuses to write this file if a measured symbol is unclassified,
so nothing falls out of the list quietly.

The framebuffer frontend on its own calls only 18 of them; the rest come from
the engine and the utils it links, which is why the list is drawn over the whole
tree rather than the frontend directory.

## The count, by status

| status | symbols |
| --- | --- |
| now | 64 |
| partly now | 23 |
| with work | 54 |
| out of reach | 3 |
| **total** | **144** |

## The list

### memory: with work (8)

`calloc` `free` `malloc` `memcmp` `memcpy` `memmove` `memset` `realloc`

The engine allocates constantly. Our programs have no heap at all yet: the desktop uses a fixed arena. A program-side allocator over an mmap syscall is the first thing the port needs, and it is the one piece every other group depends on.

### strings: now (20)

`strcasecmp` `strcasestr` `strcat` `strchr` `strchrnul` `strcmp` `strcpy` `strcspn` `strdup` `strerror` `strlen` `strncasecmp` `strncmp` `strncpy` `strndup` `strpbrk` `strrchr` `strspn` `strstr` `strtok`

Pure code, no syscalls, no state. A day of work, and the easiest thing in the list to check: every one has a test that compares it against the host libc on the same inputs.

### stdio: with work (21)

`fclose` `feof` `fflush` `fgetc` `fgets` `fopen` `fprintf` `fputc` `fputs` `fread` `fscanf` `fseek` `ftell` `fwrite` `perror` `setbuf` `snprintf` `sprintf` `sscanf` `vfprintf` `vsnprintf`

A FILE on top of a descriptor, plus the formatting core. vsnprintf is the piece with real work in it: flags, width, precision, floats. The rest is a wrapper. NetSurf writes its cache, its downloads and its cookies through this.

### stdlib: now (17)

`abort` `abs` `atoi` `atol` `bsearch` `exit` `getenv` `getopt_long` `qsort` `rand` `random` `strtod` `strtof` `strtol` `strtoll` `strtoul` `strtoull`

Small and self-contained, except getenv, which needs an environment a program does not have yet: today a program starts with nothing but its own image.

### ctype: now (3)

`isascii` `isnan` `tolower`

Trivial.

### time: with work (13)

`asctime` `clock_gettime` `difftime` `getdate_r` `gettimeofday` `gmtime` `gmtime_r` `localtime` `localtime_r` `mktime` `strftime` `strptime` `time`

The kernel already reads the CMOS clock and the time stamp counter. What is missing is the calendar arithmetic on the program side, which is a known, testable port rather than a design question: every value can be checked against the host for the same instant.

### files: partly now (21)

`access` `alphasort` `close` `closedir` `dirfd` `fstatat` `ftruncate` `mkdir` `open` `opendir` `read` `readdir` `realpath` `remove` `rename` `rmdir` `scandir` `stat` `unlink` `unlinkat` `write`

open, close, read, write and seek are syscalls 30 to 36 already, proven from ring 3 with mtools checking the volume afterwards. Missing: mkdir, rmdir, unlink, rename, stat, the directory stream calls and a path model. The kernel has one flat root and short names; a browser writes into nested directories and uses long names, so this is where the filesystem grows next.

### mapping: with work (2)

`mmap` `munmap`

No mapping syscall exists. libnsfb maps its surface and the allocator will want it; one syscall and one kernel-side map, both of which the kernel already does internally for its own processes.

### jumps: now (7)

`_longjmp` `_setjmp` `longjmp` `setjmp` `sigaction` `siglongjmp` `signal`

setjmp and longjmp are twenty instructions each and the engine uses them for its error paths. The signal calls are in the tree, but the framebuffer frontend does not need them to run.

### regex: with work (4)

`regcomp` `regerror` `regexec` `regfree`

NetSurf uses POSIX regex for its pattern matching. musl carries a complete implementation under the MIT licence, which fits the rule this project runs on.

### iconv: out of reach (3)

`iconv` `iconv_close` `iconv_open`

A full iconv is a library of dozens of encodings and none of it is the interesting part. The honest plan is a stub that accepts UTF-8 and UTF-16 and refuses everything else with EINVAL: enough for the pages we will load, and a limit we can state.

### network: with work (6)

`bind` `connect` `inet_aton` `inet_pton` `poll` `socket`

The kernel has ARP, DHCP, ICMP, DNS and TCP proven against the peer, but no socket interface. These calls come from the fetcher, so the socket layer is needed before a page loads over the network; a file:// page needs none of it.

### misc: partly now (2)

`setlocale` `uname`

uname is a string. setlocale can be a stub that reports "C" and refuses to change, which is what most embedded ports do.

### math: now (17)

`atan2` `cbrt` `ceil` `ceilf` `cos` `fabs` `fegetround` `fesetround` `floor` `fmax` `fmin` `fmod` `pow` `remainder` `round` `significand` `sin`

Seventeen functions, all pure computation, all with a reference implementation under a permissive licence in musl. The rounding-mode calls matter to the layout engine: they read and write the MXCSR bits, which our kernel already sets up for SSE.

## What the frontend needs from the machine itself

The list above is the C library. The framebuffer frontend also reaches the
system directly, and this part was read from `frontends/framebuffer`:

- `/dev/fb0` with `FBIOGET_VSCREENINFO` and `FBIOGET_FSCREENINFO`, then
  `mmap` of the frame buffer. We have no frame buffer device and no mmap; our
  screen is a capability the kernel hands the desktop, and a window is a
  surface with a creator and a reader. The browser should draw into a window
  rather than a `/dev/fb0`, which is a smaller port than it sounds: libnsfb's
  surface interface takes a pointer and a stride.
- `/dev/input/event*` (evdev) for keyboard and mouse, and `/dev/tty` for the
  console. We have PS/2 and USB HID already, delivered as events, not as
  device nodes. A frontend input shim is the port, not a driver.
- `poll` on those descriptors, and `clock_gettime` for the schedule.

## The libraries beyond the C library

NetSurf is not one program. What a framebuffer build links, each its own port,
all of them NetSurf's own and all under permissive licences:

- `libnsfb`: the surface and the toolkit the framebuffer frontend draws with.
- `libparserutils`, `libwapcaplet`, `libhubbub`, `libdom`, `libcss`: the parser
  stack, HTML and CSS, down to the layout engine.
- `libnsgif`, `libnsbmp`, `libnsutils`, `libutf8proc`: images and small helpers.
- `libcurl` for fetching, and a TLS library under it. This is where the socket
  calls above actually come from.
- Optionally FreeType: the frontend has `font_freetype.c`, and it also has an
  internal font path (`font_internal.c`), which is the one to take first.

## What this means for the plan

The order that follows from the list rather than from taste: the memory and
string groups first, because everything needs them; then the syscalls the
files and mapping groups are missing; then stdio and time; then the NetSurf
libraries bottom up - libparserutils, libwapcaplet, libhubbub, libdom, libcss -
then libnsfb against our windows, then the frontend. The engine goes in last,
when the surface under it already answers.
