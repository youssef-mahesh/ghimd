# Ghimd (غِمد) — the system

Ghimd is the system: the desktop, the layers under it, and the programs that run
on it. Its kernel is **[lubb](https://github.com/youssef-mahesh/lubb)** (لُبّ),
which lives in its own repository and loads what this tree builds.

This is the half of the system that draws. It builds one thing: `build/program.elf`,
the ELF image the kernel loads into an address space of its own and enters in
ring 3. The program owns the frame loop; the kernel paints nothing.

The kernel is **[lubb](https://github.com/youssef-mahesh/lubb)**, and it is what
boots this program. Nothing here knows the kernel's source, and nothing in the
kernel knows this tree's layout: the two meet at `build/program.elf` and at the
ABI crate they both carry.

This repository is private while it is being built.

## What it depends on

- `rustup` with the nightly toolchain and the `x86_64-unknown-none` target
  (both pinned by `rust-toolchain.toml`).
- To boot what it builds: the kernel repository, `qemu-system-x86_64` and OVMF
  (`ovmf` on Debian and Ubuntu). The booting is the kernel's job; this tree has
  no kernel and produces no ISO.
- `fontdue` and `rustybuzz` at build time, to rasterise the typeface into the
  atlas. They are the only crates.io dependencies in the tree.

## How to build it

    ./build.sh        # builds the program, writes build/program.elf, prints its fnv-1a 64

Then, in the kernel repository:

    cp ../ghimd/build/program.elf build/program.elf
    ./build.sh && ./run.sh

### The hash pair

`build.sh` prints the FNV-1a 64 of `build/program.elf`. The kernel prints the
FNV-1a 64 of the bytes it embedded, on the serial line, at boot:

    desktop image: 17952890755606115588 (fnv-1a 64), 482800 bytes

Those two numbers are the proof that a frame belongs to a build. Compare them
before believing anything on the screen.

The number is not the same between two builds of the same source: rustc mangles
a handful of internal symbol names with a per-build number, so the ELF differs in
those bytes. The pair is compared within one build, never against a number
written down here.

### Host tests

The crates are `no_std`, but they test on the build machine:

    cargo test --target x86_64-unknown-linux-gnu

## What is in here

| crate | holds | depends on |
| --- | --- | --- |
| `crates/abi` | the contract with the kernel: surface, events, clock, present, ipc, space | nothing |
| `crates/elf` | reading an ELF image: the format the program arrives in | nothing |
| `crates/tokens` | colour, curve, token table, theme, scene data, type scale | abi |
| `crates/gfx` | surface drawing, blend and sRGB tables, shape field, stroke, number formatting | abi, tokens |
| `crates/motion` | springs, curves, animated values | tokens |
| `crates/glass` | refraction, blur, bevel, shadow, scene painting | tokens, gfx |
| `crates/type` | build-time atlas, atlas, text layout | tokens, gfx |
| `crates/widgets` | nine components, ten icons | tokens, gfx, motion, glass, type |
| `desktop` | the four zones | widgets and everything below |
| `kit` | the compositor and the service traits, re-exporting the crates above | all of the above |
| `crates/scene` | building the desktop's buffers on either side of the boundary | abi, desktop, glass, gfx, tokens, kit |
| `prog/desktop` | the program itself: entry point, arena, frame loop | kit, desktop, scene |
| `gallery` | renders the kit and the desktop to PNG on the build machine | kit, desktop |

Nothing below may import anything above it, and `tools/check-deps.sh` fails the
build if it does. `crates/abi` and `crates/elf` are byte for byte the same files
as in the kernel repository, because they are the boundary.

## What works today

The program builds, the kernel loads it, and it draws the desktop: four glass
zones on one grid, a blurred and refracted scene behind each panel, two windows,
a compositor-drawn pointer, and live readouts of what the machine is doing.
Measured on QEMU 6.2 with TCG, no KVM, 512 MB of RAM and a 1280x800 framebuffer:

| | |
| --- | --- |
| Program image | 482800 bytes; the fnv-1a 64 of the boot below was 17952890755606115588 |
| On screen when the frame is up | 1,023,662 px in 2 windows |
| Frame time, steady state | 16.00 ms, a 62.5 fps target |
| First frame | 6090 ms after power-on, 2889 ms of it in this program |
| Type | IBM Plex Sans and Mono, 6 styles, 105 glyphs, real kerning from the font's tables |

## What does not work yet

- **The program paints into a surface the kernel grants and asks the display to
  present.** Input and the clock come through endpoints; the panels and windows
  are built on the program's own arena.
- **No filesystem behind the panel.** The storage service reports nothing
  because there is nothing to report.
- **Latin script only.** Arabic is not shaped or rendered.
- **Not hardened, not audited, not secure.**

`SPLIT.md` records how the crates were separated and what is left, and
`docs/visual-guide.md` the design system they implement.

## Branches

`master` is this half's history, filtered from the one combined repository the
project grew in, one commit at a time, nothing squashed: every commit that
touched a file in this tree is here, with its own date and message. Commits that
only touched the kernel are in
[lubb](https://github.com/youssef-mahesh/lubb), and the combined tree both came
from is kept there as `archive/combined`.
