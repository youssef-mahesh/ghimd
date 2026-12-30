# Why the shadow change moved the whole frame

A change to one loop took a QEMU frame from 142 ms to 64 ms, and the stages
whose source did not change fell with it. This is what the difference is, what
of it survives on real hardware, and what is left unexplained. Written 30 Dec
2026, against `815a75c`.

## The change

`Shadow::paint` used to call `Surface::blend` once for every pixel it blended.
It now does that work inline: the shadow's own channels are linearised once per
call instead of once per pixel, the address is worked out once for the read and
the write, and the three arms of `blend` are written out in the loop.

The pixels are identical. `crates/glass/tests/shadow_reference.rs` renders one
shadow over a gradient and compares every pixel against a hash recorded before
the change: `0xd69aedec3088150c`, unchanged.

## What the generated code does differently

Both versions built by the same compiler with the same flags (a worktree of
`815a75c^` with its own target directory), then `nm --print-size` and
`objdump -d`:

| | size | instructions | branches | calls |
| --- | --- | --- | --- | --- |
| old `Shadow::paint` | 0x63c | 377 | 26 | 9 |
| new `Shadow::paint` | 0x9e8 | 591 | 30 | 8 |

The new function is 59% larger - it inlines three arms where the old one had
one - so this is not a smaller loop. What changed is where the calls are. The
old build has `Surface::blend` called from inside both pixel loops: at
`0x41e542` in the 25-instruction loop that walks the expanded mask, and at
`0x41e7d2` in the 83-instruction bilinear loop. The new build has one call site
left, `0x41eb58`, in the bilinear loop only; the expanded path, which every
window shadow on screen uses, has no call in its loop at all.

## The controlled variants

Same image, same resolution, same demo script, same host, minutes apart. Guest
figures are stage medians per frame from the status line, in milliseconds; host
figures are the median of 200 rounds of the shadow-cost experiment.

| build | host ns/blend | idle shadow | idle backplate | idle layers | idle total |
| --- | --- | --- | --- | --- | --- |
| old: call to `Surface::blend` per pixel | 9.92 | 45.32 | 28.95 | 24.97 | 142.17 |
| call per pixel, same work out of line | 6.36 | 34.18 | 28.95 | 24.94 | 126.21 |
| inlined (committed) | 3.60 | 11.18 | 11.21 | 11.99 | 63.83 |
| inlined, TB chaining off (`-d nochain`) | - | 3.47 | 46.34 | 49.79 | 177.83 |
| old, translation cache 4x (`tb-size=1024`) | - | 45.22 | 28.91 | 24.78 | 142.22 |

Drag figures for the same builds: old 45.39 shadow / 144.72 total; out-of-line
23.00 / 94.66; inlined 11.89 / 64.77; nochain 20.12 / 364.07; 4x cache 45.92 /
144.56.

Three things follow.

**The callee's work is not what slows the other stages.** The out-of-line
variant does the same arithmetic as the committed one, only out of line: it is
40% cheaper per blended pixel on the host than the old path (6.36 against 9.92)
and 24% cheaper in the guest (34.18 against 45.32). The backplate copy and the
glass layers do not move at all: 28.95 / 24.94, against the old build's 28.95 /
24.97. Their code is identical in both builds.

**Removing the call is what moves them.** The only difference between the
out-of-line variant and the committed one is whether that function is inlined,
and the backplate copy falls from 28.95 to 11.21 ms - on code that is byte for
byte the same in both builds.

**A pure emulator setting does the same thing in reverse.** With translation
block chaining disabled, the committed build's backplate copy rises from 11.21
to 46.34 ms and the content paint from 20.08 to 73.00, while the shadow itself
stays cheap at 3.47 ms. No guest code changed; only how QEMU dispatches between
translation blocks.

## The root cause, and its bounds

The frame-wide cost tracks the number of translation blocks the guest dispatches
per frame, not the work each stage does. A call per pixel splits one hot loop
into a call block, a callee block and a return block, with no chaining across
them, so a loop that blends 300,000 pixels a frame dispatches on the order of a
million times instead of a few hundred.

It is not translation cache capacity: quadrupling it (`tb-size=1024`) changed
the old build by 0.05 ms on the shadow and 0.16 ms on the total.

It is not the interrupt rate: both builds take 0.97 interrupts a millisecond
(74,512 in 76,831 ms against 80,848 in 83,240 ms).

**What is still unexplained, and I will not paper over it:** why a dispatch-heavy
loop makes a *different* loop slower. The plausible mechanism is that QEMU's
translation-block lookup is shared, hot and hash-based, and a loop dispatching
per pixel keeps that machinery and its cache lines busy enough to evict what the
memcpy loops' generated code needs. That is a hypothesis. Proving it needs
host-side counters on the QEMU process - cache misses and instructions retired -
and this machine has no `perf` and no `/dev/kvm`, so it has not been proved.

## What survives on real hardware

The per-pixel call is a real defect, not an emulation artefact: on the host, the
same shadow over the same surface went from 9.92 to 3.60 ns a pixel blended,
2.75x, and a shadow's blend now costs 0.13 ns a pixel more than a plain write of
the same pixel instead of 6.44.

The frame-wide 2.2x is an emulation artefact. On hardware the shadow's own cost
should fall by roughly what the host experiment shows and the rest of the frame
should not move at all. **No claim is made here about a real machine's numbers:
this host is not the target, KVM is not available to compare against, and the
only hardware measurement that will settle it is a boot on the real machine.**

## What this means for the architecture

- Per-pixel calls in a rasteriser inner loop are worth removing on their own
  merits, and this is the second time the same shape of defect has appeared.
- Large pixel loops should be specialised per material (opaque write, shadow
  blend, glass blend) rather than sharing one general path through a trait call.
- Nothing here justifies a rewrite, a GPU backend, or SIMD: those are separate
  questions that need their own measurement, and on this evidence the software
  path is not the thing standing in the way.

## Against pixman, built and run

Pixman 0.42.2, MIT, built here from source (`meson setup build
--buildtype=release -Dgtk=disabled -Dlibpng=disabled -Dtests=disabled`, nine
seconds) and benchmarked with a 30-line C program: a solid translucent source
composited `PIXMAN_OP_OVER` onto an 800x800 rgb24 surface, a 400x300 rectangle,
200 rounds, median. The same shape as the shadow experiment.

| | ns a pixel | what it does |
| --- | --- | --- |
| pixman `OVER` | 2.52 | translucent source over the destination |
| pixman `SRC` | 1.52 | the same rectangle written through |
| Ghimd shadow blend, inlined | 3.60 | translucent shadow over the destination, **in linear light** |
| Ghimd plain write | 2.93 | the write baseline, through a volatile store |

**This is not a like-for-like comparison and the difference matters.** Pixman's
default blend mixes sRGB bytes directly, which is what makes an interface look
muddy where a colour fades out; Ghimd decodes to linear light, mixes, and
re-encodes, which is six table lookups a pixel that pixman does not do. On that
evidence the 1.4x gap to pixman is mostly the colour space, and the rest is the
volatile store and the general path - and the colour space is a decision, not a
regression.

What is worth taking from pixman is the structure, not the arithmetic: it
dispatches once per call to a kernel written for the exact source and
destination formats, so the inner loop has no format test, no branch on
opacity, and no call. Ghimd's loop now has no call either; it still decodes the
format per pixel and still takes the volatile path for memory that is not a
device.

## Not done

- KVM: not available on this machine (no `/dev/kvm`), so TCG against KVM is
  missing rather than omitted.
- Host-side counters for the QEMU process: no `perf`.
- The rest of the open-source references - Cairo, Skia's software paths,
  wlroots, Smithay - are not inspected or built yet. Pixman is the one that
  speaks to this question directly; the others are the next task's work, with
  the licence recorded before any code is read for reuse.

## Reproducing

    # the two builds
    git -C /tmp/g3 worktree add /tmp/oldtree 815a75c^
    CARGO_TARGET_DIR=/tmp/told ./build.sh          # in /tmp/oldtree

    # the host comparison
    cargo test --release --target x86_64-unknown-linux-gnu -p ghimd-glass \
        --test shadow_cost -- --nocapture

    # the guest comparison
    python3 /tmp/ci-demo2.py                        # serial lands in /tmp/sdemo.log

    # the emulator variants
    #   -accel tcg,tb-size=1024      four times the translation cache
    #   -accel tcg -d nochain        chaining off, logged to a file
