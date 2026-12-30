#!/usr/bin/env bash
# Renders the gallery and compares it with the hashes checked in beside it.
#
#   ./tools/check-gallery.sh           # render, then check
#   ./tools/check-gallery.sh --write   # accept what was just rendered
#
# The render is deterministic: three runs on one machine produced byte-identical
# PNGs, so this is a hash comparison rather than "the process exited 0". That is
# the difference between noticing that a colour moved and noticing that nothing
# was painted at all - and it is the only thing in CI that exercises the paint
# path outside QEMU.
#
# A deliberate change to the look changes these hashes. That is the point: the
# diff is a line somebody reviews, the same way `expected/boot.txt` works for the
# frame the kernel draws.
set -euo pipefail
cd "$(dirname "$0")/.."

REFERENCE=gallery/reference.sha256
TARGET=x86_64-unknown-linux-gnu

if [ ! -f "$REFERENCE" ]; then
    echo "check-gallery: $REFERENCE is missing; run this with --write to create it" >&2
    exit 1
fi

echo "==> rendering the gallery"
cargo run --quiet -p ghimd-gallery --bin gallery --target "$TARGET"

produced=$(ls gallery/*.png | wc -l)
named=$(wc -l < "$REFERENCE")
if [ "$produced" -ne "$named" ]; then
    echo "check-gallery: the render wrote $produced images and the reference names $named" >&2
    echo "check-gallery: if the change was intended, re-run with --write and commit the new reference" >&2
    exit 1
fi

if [ "${1:-}" = "--write" ]; then
    sha256sum gallery/*.png > "$REFERENCE"
    echo "==> wrote $REFERENCE ($produced images)"
    exit 0
fi

if sha256sum --check --quiet "$REFERENCE"; then
    echo "==> $produced images match $REFERENCE"
else
    echo "check-gallery: the render is not the reference render" >&2
    echo "check-gallery: if the change was intended, re-run with --write and commit the new reference" >&2
    exit 1
fi
