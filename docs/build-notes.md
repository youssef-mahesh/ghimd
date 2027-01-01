# Build notes: the traps that are not in the code

Written 29 Dec 2026. Things that make a correct tree fail to build or a build
report a symbol that is plainly in the file.

## Editing a file does not make cargo rebuild it

The file-writing tools used here preserve a file's modification time. Cargo
fingerprints a crate by the mtime of its sources, so an edited source can look
older than the artifact built from it, and cargo links the previous artifact
while compiling only what changed around it. The failure looks like a code
error: a symbol added to `crates/abi/src/ipc.rs` was reported as
`no 'HandleTable' in 'ipc'` by a test that imported it, twice, while the file on
disk plainly defined it.

The fix is one command after every edit:

    touch <the files you just wrote>

If a build reports a symbol, a field or a method that you can see in the source,
`touch` that source and build again before you go looking for the bug. The
second symptom is the same cause: an unchanged-looking crate that still compiles
against the old ABI.

## The rest, in the order it cost time

1. Check the suite's exit status, not the sum of printed lines.
2. Run the suite in release as well as debug: they are not the same suite.
3. This volume's git store reports transient "not a GIT packfile" errors on
   commit and is otherwise fine. Verify with `git fsck`, do not stash.
4. `du` and `find` over the whole tree are slow; scope them, and never `du -sh`
   a tree containing `target/`.
5. Two boots of the same build differ by a few hundred pixels (pointer, its
   shadow, the readouts). Mask them before diffing frames.
6. Booting the ISO needs `QEMU_MODULE_DIR` set to the qemu module directory, or
   QEMU aborts with `accel_init_ops_interfaces: assertion failed (ops != NULL)`.

## A float across a language boundary is not what it looks like

`x86_64-unknown-none` carries the `soft-float` target feature by default
(`rustc --print target-features --target x86_64-unknown-none`), which means Rust
passes floating-point arguments in the general registers. Every other x86-64
compiler, and this tree's own C and C++, passes them in xmm. The two conventions
disagree, so a float handed from C++ into Rust arrives as whatever happened to
be in the other register.

`.cargo/config.toml` turns it off for this target (`-C target-feature=-soft-float,
+sse,+sse2`), which is what makes the C++ side work. The trap: **an environment
`RUSTFLAGS` replaces a config's `rustflags` instead of adding to them.** A
hand-rolled `RUSTFLAGS=... cargo build` therefore drops `-soft-float` and builds
a program whose float ABI does not match its own C++. Nothing in the build says
so. This is exactly how the browser's first float crossing was lost: the mask
call arrived with its pointer arguments shifted, returned 0, and both sides
printed success.

Two things follow, both in the tree:

- `./build.sh` is the recipe. It carries the target flags for every program,
  including the browser. A hand-written cargo command is how the flag gets lost.
- `ghimd_abi_check(1.5f, -2.25f, 7)` is called from C++ at startup and prints one
  serial line: `abi: float boundary ok`, or a named failure. Measured both ways
  on 1280x800 - the flag dropped prints the failure and still renders the page,
  which is the shape of the fault that hid for a day.

### The warning this leaves on every crate, and why it stays

Every crate in this tree warns:

    warning: mixing target features may cause an ABI mismatch in crate `...`
      = help: the target feature soft-float is enabled in `core` but disabled in this crate

That is real and expected. The prebuilt `core` and `compiler_builtins` in the
sysroot are compiled for `x86_64-unknown-none` as it ships, with soft-float on;
this tree compiles its own crates with it off so that the C++ boundary works.
The mismatch is the price of matching the C and C++ in the same image.

It is **not** silenced with `-Cunsafe-allow-abi-mismatch=target-feature`. A
suppressed warning stops being information everywhere, and the next shifted
argument would go unnoticed. It stays visible, and this section is what a reader
meets before the noise. The rule it implies is in `docs/browser-port.md`: no
float crosses a boundary in either direction.
