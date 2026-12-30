#!/usr/bin/env python3
"""Writes docs/netsurf-symbols.md from a NetSurf checkout.

    git clone --depth 1 https://github.com/netsurf-browser/netsurf.git netsurf
    nm -D --defined-only /lib/x86_64-linux-gnu/libc.so.6 | awk '{print $3}' \
        | sed 's/@.*//' | sort -u > /tmp/libc.syms
    nm -D --defined-only /lib/x86_64-linux-gnu/libm.so.6 | awk '{print $3}' \
        | sed 's/@.*//' | sort -u > /tmp/libm.syms
    cd netsurf && python3 ../ghimd/tools/netsurf-symbols.py

The point of generating the page rather than writing it by hand is that the list
is the measurement: it fails rather than emit a page with a measured symbol that
has no status, so the document cannot drift away from the source it describes.
"""

import re, glob, collections, os

skip = ('frontends/gtk', 'frontends/qt', 'frontends/amiga', 'frontends/atari',
        'frontends/beos', 'frontends/riscos', 'frontends/windows',
        'frontends/monkey', 'frontends/hts', 'test/', 'tools/', 'docs/')
files = [f for f in glob.glob('**/*.c', recursive=True) + glob.glob('**/*.h', recursive=True)
         if not f.startswith(skip)]
calls = collections.Counter()
for f in files:
    src = open(f, errors='ignore').read()
    for m in re.finditer(r'\b([A-Za-z_][A-Za-z0-9_]*)\s*\(', src):
        calls[m.group(1)] += 1

libc = set(open('/tmp/libc.syms').read().split())
libm = set(open('/tmp/libm.syms').read().split())

false_positive = {'advance', 'index', 'login', 'splice', 'error', 'clone', 'dup', 'basename'}
hits = set(s for s in calls if (s in libc or s in libm) and s not in false_positive)

groups = {
 'memory': (['malloc', 'calloc', 'realloc', 'free', 'memcpy', 'memmove', 'memset', 'memcmp'],
   'with work',
   'The engine allocates constantly. Our programs have no heap at all yet: the desktop uses a fixed arena. A program-side allocator over an mmap syscall is the first thing the port needs, and it is the one piece every other group depends on.'),
 'strings': (['strlen', 'strcmp', 'strncmp', 'strcasecmp', 'strncasecmp', 'strcpy', 'strncpy', 'strcat', 'strchr', 'strrchr', 'strchrnul', 'strstr', 'strcasestr', 'strspn', 'strcspn', 'strpbrk', 'strdup', 'strndup', 'strtok', 'strerror'],
   'now',
   'Pure code, no syscalls, no state. A day of work, and the easiest thing in the list to check: every one has a test that compares it against the host libc on the same inputs.'),
 'stdio': (['fopen', 'fclose', 'fread', 'fwrite', 'fseek', 'ftell', 'feof', 'fflush', 'fgetc', 'fgets', 'fputc', 'fputs', 'fprintf', 'vfprintf', 'vsnprintf', 'snprintf', 'sprintf', 'sscanf', 'fscanf', 'perror', 'setbuf'],
   'with work',
   'A FILE on top of a descriptor, plus the formatting core. vsnprintf is the piece with real work in it: flags, width, precision, floats. The rest is a wrapper. NetSurf writes its cache, its downloads and its cookies through this.'),
 'stdlib': (['atoi', 'atol', 'strtod', 'strtof', 'strtol', 'strtoll', 'strtoul', 'strtoull', 'qsort', 'bsearch', 'abs', 'rand', 'random', 'exit', 'abort', 'getenv', 'getopt_long'],
   'now',
   'Small and self-contained, except getenv, which needs an environment a program does not have yet: today a program starts with nothing but its own image.'),
 'ctype': (['isascii', 'tolower', 'isnan'],
   'now', 'Trivial.'),
 'time': (['time', 'clock_gettime', 'gettimeofday', 'gmtime', 'gmtime_r', 'localtime', 'localtime_r', 'mktime', 'difftime', 'strftime', 'strptime', 'asctime', 'getdate_r'],
   'with work',
   'The kernel already reads the CMOS clock and the time stamp counter. What is missing is the calendar arithmetic on the program side, which is a known, testable port rather than a design question: every value can be checked against the host for the same instant.'),
 'files': (['open', 'close', 'read', 'write', 'access', 'unlink', 'unlinkat', 'remove', 'rename', 'mkdir', 'rmdir', 'opendir', 'readdir', 'closedir', 'scandir', 'alphasort', 'stat', 'fstatat', 'dirfd', 'realpath', 'ftruncate'],
   'partly now',
   'open, close, read, write and seek are syscalls 30 to 36 already, proven from ring 3 with mtools checking the volume afterwards. Missing: mkdir, rmdir, unlink, rename, stat, the directory stream calls and a path model. The kernel has one flat root and short names; a browser writes into nested directories and uses long names, so this is where the filesystem grows next.'),
 'mapping': (['mmap', 'munmap'],
   'with work',
   'No mapping syscall exists. libnsfb maps its surface and the allocator will want it; one syscall and one kernel-side map, both of which the kernel already does internally for its own processes.'),
 'jumps': (['setjmp', '_setjmp', 'longjmp', '_longjmp', 'siglongjmp', 'signal', 'sigaction'],
   'now',
   'setjmp and longjmp are twenty instructions each and the engine uses them for its error paths. The signal calls are in the tree, but the framebuffer frontend does not need them to run.'),
 'regex': (['regcomp', 'regexec', 'regerror', 'regfree'],
   'with work',
   'NetSurf uses POSIX regex for its pattern matching. musl carries a complete implementation under the MIT licence, which fits the rule this project runs on.'),
 'iconv': (['iconv', 'iconv_open', 'iconv_close'],
   'out of reach',
   'A full iconv is a library of dozens of encodings and none of it is the interesting part. The honest plan is a stub that accepts UTF-8 and UTF-16 and refuses everything else with EINVAL: enough for the pages we will load, and a limit we can state.'),
 'network': (['socket', 'bind', 'connect', 'poll', 'inet_aton', 'inet_pton'],
   'with work',
   'The kernel has ARP, DHCP, ICMP, DNS and TCP proven against the peer, but no socket interface. These calls come from the fetcher, so the socket layer is needed before a page loads over the network; a file:// page needs none of it.'),
 'misc': (['uname', 'setlocale'],
   'partly now',
   'uname is a string. setlocale can be a stub that reports "C" and refuses to change, which is what most embedded ports do.'),
 'math': (['atan2', 'cbrt', 'ceil', 'ceilf', 'cos', 'fabs', 'fegetround', 'fesetround', 'floor', 'fmax', 'fmin', 'fmod', 'pow', 'remainder', 'round', 'significand', 'sin'],
   'now',
   'Seventeen functions, all pure computation, all with a reference implementation under a permissive licence in musl. The rounding-mode calls matter to the layout engine: they read and write the MXCSR bits, which our kernel already sets up for SSE.'),
}

assigned = set()
for name, (syms, status, why) in groups.items():
    for s in syms:
        if s in assigned:
            raise SystemExit('duplicate: ' + s)
        assigned.add(s)
missing = sorted(hits - assigned)
extra = sorted(assigned - hits)
if missing or extra:
    raise SystemExit('unclassified %s, not measured %s' % (missing, extra))

frontend = [f for f in glob.glob('frontends/framebuffer/**/*.c', recursive=True) +
            glob.glob('frontends/framebuffer/**/*.h', recursive=True)]
fcalls = collections.Counter()
for f in frontend:
    src = open(f, errors='ignore').read()
    for m in re.finditer(r'\b([A-Za-z_][A-Za-z0-9_]*)\s*\(', src):
        fcalls[m.group(1)] += 1
front_hits = sorted(s for s in fcalls if (s in libc or s in libm) and s not in false_positive)

order = ['memory', 'strings', 'stdio', 'stdlib', 'ctype', 'time', 'files', 'mapping',
         'jumps', 'regex', 'iconv', 'network', 'misc', 'math']
counts = collections.Counter()
for name, (syms, status, why) in groups.items():
    counts[status] += len(syms)

out = []
out.append('# What NetSurf needs from us: the libc and OS surface of its framebuffer frontend')
out.append('')
out.append('This is the target for the browser, written before any of the engine is in the')
out.append('tree. It answers one question: which symbols does NetSurf actually call, and')
out.append('which of them can this system satisfy. A port that starts by copying the engine')
out.append('in and then discovers what is missing spends its time guessing; this list is the')
out.append('other way round.')
out.append('')
out.append('## How the list was measured, so it can be checked')
out.append('')
out.append('The source is NetSurf\'s own tree, `frontends/framebuffer` plus the engine and')
out.append('utils it links: every `.c` and `.h` except the other frontends (gtk, qt,')
out.append('amiga, atari, beos, riscos, windows, monkey, hts) and the test and tool')
out.append('directories, which is %d files and %d distinct identifiers called.' % (len(files), len(calls)))
out.append('Each of those identifiers was intersected with the symbols glibc and libm')
out.append('export on this host (`nm -D --defined-only libc.so.6 libm.so.6`). %d names' % (len(hits) + len(false_positive)))
out.append('matched, and %d of those were read at their call sites and dropped as' % len(false_positive))
out.append('coincidences: `advance`, `index`, `login`, `splice`, `error`, `clone`, `dup`')
out.append('and `basename` are structure members, comments or the engine\'s own methods,')
out.append('not libc calls. That leaves **%d symbols** below, each with a status.' % len(hits))
out.append('The generator refuses to write this file if a measured symbol is unclassified,')
out.append('so nothing falls out of the list quietly.')
out.append('')
out.append('The framebuffer frontend on its own calls only %d of them; the rest come from' % len(front_hits))
out.append('the engine and the utils it links, which is why the list is drawn over the whole')
out.append('tree rather than the frontend directory.')
out.append('')
out.append('## The count, by status')
out.append('')
out.append('| status | symbols |')
out.append('| --- | --- |')
for status in ['now', 'partly now', 'with work', 'out of reach']:
    out.append('| %s | %d |' % (status, counts[status]))
out.append('| **total** | **%d** |' % len(hits))
out.append('')
out.append('## The list')
out.append('')
for name in order:
    syms, status, why = groups[name]
    out.append('### %s: %s (%d)' % (name, status, len(syms)))
    out.append('')
    out.append('`' + '` `'.join(sorted(syms)) + '`')
    out.append('')
    out.append(why)
    out.append('')

out.append('## What the frontend needs from the machine itself')
out.append('')
out.append('The list above is the C library. The framebuffer frontend also reaches the')
out.append('system directly, and this part was read from `frontends/framebuffer`:')
out.append('')
out.append('- `/dev/fb0` with `FBIOGET_VSCREENINFO` and `FBIOGET_FSCREENINFO`, then')
out.append('  `mmap` of the frame buffer. We have no frame buffer device and no mmap; our')
out.append('  screen is a capability the kernel hands the desktop, and a window is a')
out.append('  surface with a creator and a reader. The browser should draw into a window')
out.append('  rather than a `/dev/fb0`, which is a smaller port than it sounds: libnsfb\'s')
out.append('  surface interface takes a pointer and a stride.')
out.append('- `/dev/input/event*` (evdev) for keyboard and mouse, and `/dev/tty` for the')
out.append('  console. We have PS/2 and USB HID already, delivered as events, not as')
out.append('  device nodes. A frontend input shim is the port, not a driver.')
out.append('- `poll` on those descriptors, and `clock_gettime` for the schedule.')
out.append('')
out.append('## The libraries beyond the C library')
out.append('')
out.append('NetSurf is not one program. What a framebuffer build links, each its own port,')
out.append('all of them NetSurf\'s own and all under permissive licences:')
out.append('')
out.append('- `libnsfb`: the surface and the toolkit the framebuffer frontend draws with.')
out.append('- `libparserutils`, `libwapcaplet`, `libhubbub`, `libdom`, `libcss`: the parser')
out.append('  stack, HTML and CSS, down to the layout engine.')
out.append('- `libnsgif`, `libnsbmp`, `libnsutils`, `libutf8proc`: images and small helpers.')
out.append('- `libcurl` for fetching, and a TLS library under it. This is where the socket')
out.append('  calls above actually come from.')
out.append('- Optionally FreeType: the frontend has `font_freetype.c`, and it also has an')
out.append('  internal font path (`font_internal.c`), which is the one to take first.')
out.append('')
out.append('## What this means for the plan')
out.append('')
out.append('The order that follows from the list rather than from taste: the memory and')
out.append('string groups first, because everything needs them; then the syscalls the')
out.append('files and mapping groups are missing; then stdio and time; then the NetSurf')
out.append('libraries bottom up - libparserutils, libwapcaplet, libhubbub, libdom, libcss -')
out.append('then libnsfb against our windows, then the frontend. The engine goes in last,')
out.append('when the surface under it already answers.')
open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'docs/netsurf-symbols.md'), 'w').write('\n'.join(out) + '\n')
print('measured', len(hits), 'written lines', len(out))
