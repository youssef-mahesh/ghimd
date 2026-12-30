# Build coverage: every workspace member, and what builds it

Written 30 December 2026, after a workspace member stopped compiling and every
job stayed green. The rule this file exists to enforce: **a member that nothing
builds is a member that is already broken.**

Two workspaces, one in each repository. `ghimd`'s CI checks `lubb` out beside it,
so one job can cover both.

## What each member is

### ghimd, 15 members

| member | kind | built for | what builds it |
| --- | --- | --- | --- |
| `ghimd-abi` | production: the contract with the kernel | bare + host | `workspace` job, both legs |
| `ghimd-elf` | production: the image format | bare + host | `workspace` |
| `ghimd-tokens` | production: colour, type, spacing, scene data | bare + host | `workspace` |
| `ghimd-gfx` | production: surfaces, blend, shapes | bare + host | `workspace` |
| `ghimd-motion` | production: springs and curves | bare + host | `workspace` |
| `ghimd-glass` | production: refraction, blur, shadow | bare + host | `workspace` |
| `ghimd-type` | production: atlas and text layout | bare + host | `workspace` |
| `ghimd-widgets` | production: nine components, ten icons | bare + host | `workspace` |
| `ghimd-scene` | production: the buffers on either side of the boundary | bare + host | `workspace` |
| `ghimd-font` | production: reading a font file | bare + host | `workspace` |
| `ghimd-std` | production: the program's std | bare + host | `workspace` |
| `ghimd-desktop` | production: the four zones, windows, panels | bare + host | `workspace` |
| `ghimd-kit` | production: compositor and service traits | bare + host | `workspace` |
| `ghimd-gallery` | developer tool: renders the kit to PNG on the build machine | **host only** | `workspace` host leg; boot job does not touch it |
| `ghimd-prog-desktop` | production, platform-specific: the ELF the kernel loads | **bare only** | `workspace` bare leg, and `build.sh` in the boot job |

### lubb, 6 members

| member | kind | built for | what builds it |
| --- | --- | --- | --- |
| `lubb-abi` | production: the contract | bare + host | `workspace` |
| `lubb-elf` | production: the image format | bare + host | `workspace` |
| `lubb-memory` | production: frames, paging, regions, heap | bare + host | `workspace` |
| `lubb-ring` | production: xHCI event-ring rules | bare + host | `workspace` |
| `lubb-kernel` | production: the kernel | bare + host | `workspace` |
| `lubb-os` | production, platform-specific: the kernel image | **bare only** | `workspace` bare leg, and `build.sh` in the boot job |

`lubb/prog/hello` is not a workspace member: it is its own crate with its own
lockfile, built by `lubb/build.sh`, which the boot job runs. Covered, but by the
boot job rather than by the workspace job.

There are no test-only crates and no example crates in either workspace.

## The three exclusions, and why each one is a target and not a skip

| member | excluded from | reason |
| --- | --- | --- |
| `ghimd-gallery` | the bare-metal target | it renders PNGs through `std::fs`; there is no filesystem on `x86_64-unknown-none` |
| `ghimd-prog-desktop` | the host target | it is the program the kernel loads; `crates/std` gates its system heap on `target_os = "none"`, so `std::system` does not exist off the bare-metal target |
| `lubb-os` | the host target | it is a kernel image: its own entry point and linker script, which the host toolchain cannot link |

All three are named in `tools/build-workspace.sh` on the line that gives the
reason, and the script fails if an excluded name is not a member, or if a member
is excluded from both targets (which would mean it is built nowhere). The
default is "built": a new crate is covered the moment it joins the workspace, and
it takes a deliberate edit to stop being covered.

## What CI does now

| job | what it covers |
| --- | --- |
| `design` | the visual guide and `tools/design-lint.py --strict` |
| `workspace (bare)` | every member of both workspaces for `x86_64-unknown-none`, minus the two host-only tools |
| `workspace (host)` | every member of both workspaces for `x86_64-unknown-linux-gnu`, minus the two bare-only members, then `cargo test --workspace` in both |
| `boot` | `build.sh` for both halves, the ISO and the USB image, the notices inside them, the frame against `expected/boot.txt`, and the file path through a USB stick |
| `newer-qemu` | the same image on a different emulator |
| `reproduce-the-old-fault` | the historical `SYSRET` fault, when the runner has `/dev/kvm` |

The two workspace legs run in parallel and share a compiler cache keyed on the
lockfiles (`actions/cache`, not a third-party action, because the licence policy
prefers not to add one for something the runner already provides).

## What this still does not prove

- **`gallery` is compiled and its update call is tested, but it is not rendered
  in CI.** A panic that only happens during a render would still reach a person
  first. Adding a render step is a four-second job that writes 13 PNGs; it is
  worth doing when someone is next in this file.
- **`reproduce-the-old-fault` can be green without reproducing anything.** On a
  runner without `/dev/kvm` it says so and exits 0. That is honest in the log and
  dishonest in the tick; a job that cannot run its check should be skipped, not
  passed.
- **Nothing here builds for a third target.** `x86_64-unknown-none` and
  `x86_64-unknown-linux-gnu` are the only two the project has ever built for, and
  the day one of them stops being the host's native target, the cache key and the
  `--target` flags are the first things to look at.

## The regression this was written for

`ghimd-gallery` stopped compiling when `Desktop::update` gained the network
service as its fourth parameter and the gallery's call site kept the old list, so
`&mut damage` landed in the power slot. It stayed broken because the crate was
`test = false` (so `cargo test` never built it) and the boot job builds the
program rather than the gallery.

The fix was the call site plus `test = true` and a test that holds that call to
its argument list and asserts it damages something. The proof that CI now covers
it is in the commit that added this file: with the old call site restored on a
branch, `tools/build-workspace.sh --target host` fails with E0061 and E0277 and
the job goes red.
