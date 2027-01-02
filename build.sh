#!/usr/bin/env bash
# Builds the desktop program: the ELF image the kernel loads and runs.
#
#   ./build.sh
#
# Needs: rustup (nightly + the x86_64-unknown-none target, see README).
# Produces build/program.elf and prints its FNV-1a 64.
set -euo pipefail
cd "$(dirname "$0")"

# A cargo that fails and then succeeds with nothing changed is a real thing on
# this machine, measured on 1 Jan 2027: two "can't find crate for std" failures
# on an unchanged tree, then a clean build on the next call. A flake that turns
# into a silent success is the worst kind, so a failure is retried exactly once
# and the retry says so where the log can see it.
cargo_once() {
  local first=0
  if ! cargo "$@"; then
    first=1
  fi
  if [ "$first" = "1" ]; then
    echo "==> cargo: the first attempt failed; retrying once (a flake, not a fix)" >&2
    echo "cargo: RETRIED ONCE after a failure - this build is not a clean first try" >&2
    cargo "$@"
  fi
}

# A change to the vendored litehtml tree or to a patch is a change to every C++
# object compiled from the copy in OUT_DIR, and the freshness rules there are
# per file and per stamp. Three builds this week silently compiled yesterday's
# source because the operator had to remember an rm -rf; a build whose
# correctness depends on remembering is not a build. The caches are dropped here
# whenever the newest thing under vendor/patches or vendor/litehtml is newer than
# the marker this writes, and the build says so in one line.
CACHE_MARKER=target/.vendor-stamp
newest_vendor() {
  find vendor/patches vendor/litehtml -type f -newer "$CACHE_MARKER" -print -quit 2>/dev/null || true
}
if [ ! -f "$CACHE_MARKER" ] || [ -n "$(newest_vendor)" ]; then
  if [ -d target/cobj ] || [ -d target/x86_64-unknown-none/release/build/ghimd-prog-browser ]; then
    echo "==> vendor changed since the last build: dropping target/cobj and the browser's copy"
    rm -rf target/cobj target/x86_64-unknown-none/release/build/ghimd-prog-browser
  fi
  touch "$CACHE_MARKER"
fi

PROGRAM=target/x86_64-unknown-none/release/desktop-program

echo "==> building the desktop program"
RUSTFLAGS="-C relocation-model=static -C link-arg=-T$PWD/prog/desktop/desktop.lds \
  -C link-arg=-zmax-page-size=0x1000 -C strip=debuginfo \
  -C target-feature=-soft-float,+sse,+sse2" \
  cargo_once build --release --target x86_64-unknown-none -p ghimd-prog-desktop

# The program is a build output with one fixed name, because that is what the
# kernel embeds: lubb's build.sh copies build/program.elf into its own tree and
# the kernel boots it with no edit on either side. Nothing in this repository
# knows the kernel's source, and nothing in the kernel knows this crate's target
# directory.
mkdir -p build
cp "$PROGRAM" build/program.elf
chmod 0644 build/program.elf

# What the kernel is about to embed, printed so a boot can be checked against
# it. The kernel prints the same FNV-1a of the same bytes at startup; if the two
# numbers differ, the frame under review is not the frame this build made.
python3 - build/program.elf <<'HASHING'
import sys
hash = 0xcbf29ce484222325
for byte in open(sys.argv[1], "rb").read():
    hash = ((hash ^ byte) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
print("==> program image %d (fnv-1a 64), %d bytes" % (hash, len(open(sys.argv[1], "rb").read())))
HASHING

# The browser program: the same shape, its own image. It is built here so a
# boot can put it in the kernel's place and read what it says about a page,
# which is the only way a parser is proved on this machine.
echo "==> building the browser program"
RUSTFLAGS="-C relocation-model=static -C link-arg=-T$PWD/prog/browser/browser.lds \
  -C link-arg=-zmax-page-size=0x1000 -C strip=debuginfo \
  -C target-feature=-soft-float,+sse,+sse2" \
  cargo_once build --release --target x86_64-unknown-none -p ghimd-prog-browser
cp target/x86_64-unknown-none/release/browser-program build/browser.elf
chmod 0644 build/browser.elf
echo "==> browser image: $(wc -c < build/browser.elf) bytes"

echo "==> done: build/program.elf"
echo "    to boot it: copy it to the lubb repository's build/ and run its build.sh"
