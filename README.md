# Ghimd (غِمد): the system

Ghimd is the half of this project that draws: the desktop, the layers under it, and the program the kernel loads. Its kernel is **[lubb](https://github.com/youssef-mahesh/lubb)** (لُبّ), which lives in its own repository.

**Status: experimental, not production ready.** It is a from-scratch system written to be read. Nothing in it has had a security review, it has never been used by anyone but its author, and it is not a base for anything you depend on. Both this repository and lubb are public.

## What it is

Ghimd builds one image, `build/program.elf`. The kernel maps it into an address space of its own, enters ring 3 and gets out of the way; the program owns the frame loop, and the kernel paints none of it. No crate here imports the kernel, and no crate in the kernel imports this tree: the two meet at `build/program.elf` and at the ABI crate they both carry. The repository does know the kernel, though: CI checks out `youssef-mahesh/lubb` beside this one, builds it, boots the image, and the tools take `lubb/build/...` paths.

## What it does today

- Builds `build/program.elf` and prints its FNV-1a 64, so a frame on the screen can be tied to the build that produced it.
- Draws a desktop: four zones on one grid, two windows, glass panels with blur and refraction, a compositor-drawn pointer, and readouts of the clock, the counters, memory and storage as the kernel publishes them.
- Paints into the screen the loader maps for it, and into a window surface the kernel grants when it asks for one. Input and the clock are read from the machine page, the page the kernel keeps and the program maps read-only; the program makes no IPC call at all.
- Shows the volume the kernel mounted and the size of the kernel file, in the desktop's Storage row.

## What it does not do

- **Latin script only.** Arabic is neither shaped nor rendered.
- **One program.** Nothing installs software, nothing starts a second program, and there is no file manager.
- **No TCP/IP.** The kernel has an ethernet driver that brings the card up, answers ARP, takes a DHCP lease and sends one ICMP echo when no lease arrives; `run.sh` in the kernel repository passes `-nic none`, so a default boot has no network at all, and the panel's Network row says so. There is no TCP, no UDP and no socket.
- **Not hardened, not audited, not secure.** There has been no security review of any kind.
- **No hardware figures.** Every timing this project has was taken in QEMU under software emulation. That describes the emulator, not a machine, and none of it is a hardware benchmark.

## What it depends on

- `rustup` with the nightly toolchain and the `x86_64-unknown-none` target, pinned by `rust-toolchain.toml`.
- `fontdue` and `rustybuzz`, at build time, to rasterise the typeface into the atlas and to shape a pair for its kerning. They are the only direct crates.io dependencies; with their own dependencies the lock file carries seventeen registry packages in total, all of them build-time, and none of them is linked into the program. `DEPENDENCIES.md` lists all seventeen with their licences.
- To boot what it builds: the kernel repository, `qemu-system-x86_64` and OVMF (`ovmf` on Debian and Ubuntu). Booting is the kernel's job; this tree has no kernel and produces no ISO. The images the kernel builds are UEFI only: there is no legacy-BIOS path (lubb's `docs/adr/0002-uefi-only.md`).

## How to build it

    ./build.sh        # builds the program, writes build/program.elf, prints its fnv-1a 64

Then, in the kernel repository:

    cp ../ghimd/build/program.elf build/program.elf
    ./build.sh && ./run.sh

### The hash pair

`build.sh` prints the FNV-1a 64 of `build/program.elf`, and the kernel prints the FNV-1a 64 of the bytes it embedded, on the serial line at boot:

    desktop image: <hash> (fnv-1a 64), <bytes> bytes

Those two numbers are the proof that a frame belongs to a build. Compare them before believing anything on the screen.

The number is not the same between two builds of the same source: rustc mangles a handful of internal symbol names with a per-build number, so the ELF differs in those bytes. The pair is compared within one build, never against a number written down here.

### Host tests

The crates are `no_std`, but they test on the build machine:

    cargo test --target x86_64-unknown-linux-gnu

## What is in here

| crate | holds | depends on |
| --- | --- | --- |
| `crates/abi` | the contract with the kernel: surface, events, clock, present, ipc, space | nothing |
| `crates/elf` | reading an ELF image: the format the program arrives in | nothing |
| `crates/font` | a font read from a file: the tables layout needs, and one rasteriser | nothing |
| `crates/tokens` | colour, curve, token table, theme, scene data, type scale | abi |
| `crates/gfx` | surface drawing, blend and sRGB tables, shape field, stroke, number formatting | abi, tokens |
| `crates/motion` | springs, curves, animated values | tokens |
| `crates/glass` | refraction, blur, bevel, shadow, scene painting | tokens, gfx |
| `crates/type` | build-time atlas, atlas, text layout | tokens, gfx, font |
| `crates/widgets` | eight components, eleven icons | tokens, gfx, motion, glass, type |
| `crates/std` | the system layer a program links: its heap, and over time its files, clock and output | nothing |
| `desktop` | the four zones | abi, tokens, gfx, glass, motion, type, widgets, kit |
| `kit` | the compositor and the service traits, re-exporting the crates above | abi, tokens, gfx, motion, glass, type, widgets |
| `crates/scene` | building the desktop's buffers on either side of the boundary | abi, desktop, glass, gfx, tokens, kit |
| `prog/desktop` | the program itself: entry point, arena, frame loop | abi, tokens, gfx, glass, motion, type, widgets, kit, desktop, scene, font, std |
| `gallery` | renders the kit and the desktop to PNG on the build machine | kit, desktop |

Nothing below may import anything above it. `tools/check-deps.sh` checks it and fails when it is broken; nothing runs it automatically, so today it is a command a reviewer runs rather than a gate in the build. `crates/abi` and `crates/elf` exist in both repositories because they are the boundary. They are maintained by hand and they have diverged: in this tree the package is `ghimd-abi` rather than `lubb-abi`, `DisplayInfo` carries a `detail` field the kernel's copy does not have, and this copy has a `NetworkService` trait the kernel's copy does not have. Nothing checks the two copies against each other yet.

## Where the measurements are

`docs/measurements/` holds the measurement notes: the shadow's cost, the material, the glass edge. `docs/visual-guide.md` is the design system this tree implements, `docs/measurement.md` in the kernel repository records the rule both halves measure by, and `SPLIT.md` records how the crates were separated and what is left.

## How the work is done

The rules both halves are built by - the contract between them and how it is checked, the six questions, verification, measurement, licences and decisions - are in the kernel repository, at [lubb/docs/engineering.md](https://github.com/youssef-mahesh/lubb/blob/master/docs/engineering.md). That is a pointer, not a copy: a rule kept in two places drifts, and this project has already paid for that once.

## Branches

`master` is this half's history, filtered from the one combined repository the project grew in, one commit at a time, nothing squashed: every commit that touched a file in this tree is here, with its own date and message. Commits that only touched the kernel are in [lubb](https://github.com/youssef-mahesh/lubb). The combined tree the two came from is not published as a branch.

## Licence

MIT. See `LICENSE`. The third-party obligations are in `DEPENDENCIES.md` and `LICENSE-POLICY.md`.

<!-- the frame capture job runs on this branch only -->
