# desktop: the desktop as a program

The desktop was always a library that knew only the ABI. This crate compiles it
as an image the machine can load: its own entry point, its own address, its own
linker script, and no kernel anywhere in its dependency graph.

Build it from the repository root:

    RUSTFLAGS="-C relocation-model=static \
      -C link-arg=-T$PWD/prog/desktop/desktop.lds \
      -C link-arg=-zmax-page-size=0x1000" \
      cargo build --release --target x86_64-unknown-none -p lubb-prog-desktop

It produces `target/x86_64-unknown-none/release/desktop-program`. What the
loader loads is small - the text and read-only segments are a couple of pages,
because only what the program reaches is kept - and the file is larger than
that because of debug sections, which are not mapped.

It is a member of the workspace so that it can inherit the workspace's version
and edition, which means a host `cargo test` run must exclude it:

    cargo test --target x86_64-unknown-linux-gnu --workspace \
      --exclude lubb-kernel --exclude lubb-os --exclude lubb-prog-desktop

The kernel and the desktop program cannot be built for the host: they have no
`main` and no C runtime to start one.
