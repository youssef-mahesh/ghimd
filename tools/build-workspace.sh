#!/usr/bin/env bash
# Builds every workspace member for the target it is meant for.
#
#   ./tools/build-workspace.sh
#
# The workspace is split by target, and it has to be. One member is the program
# the kernel loads, and it cannot be built for the host at all: `crates/std`
# gates its system heap on `target_os = "none"`, so `std::system` does not exist
# off the bare-metal target. Another is a build-machine tool that cannot be built
# for the bare-metal target: it writes PNG files through `std::fs`.
#
# So there are two exclusions, both named below with their reason, and everything
# else is built for both targets. That is the point of this script: a member
# cannot be excluded silently. A new crate is built by default; if it cannot be,
# it has to be added to one of these lists, where the reason is in the same line
# a reviewer reads.
#
# The count is printed at the end, so a log says how many members were covered
# rather than only that the command exited 0.
set -euo pipefail
cd "$(dirname "$0")/.."

BARE=x86_64-unknown-none
HOST=x86_64-unknown-linux-gnu

# Built for the host only.
HOST_ONLY=(ghimd-gallery)        # renders PNGs: std::fs, no bare-metal target
# Built for the bare-metal target only.
BARE_ONLY=(ghimd-prog-desktop ghimd-prog-browser)
# the two programs the kernel loads: both link at 0x400000 through their own
# linker script, which this script does not pass, and both are std::system-free
# because there is no system under them

members=$(cargo metadata --no-deps --format-version 1 \
    | python3 -c 'import json,sys; print("\n".join(sorted(p["name"] for p in json.load(sys.stdin)["packages"])))')
total=$(wc -w <<< "$members")

for name in "${HOST_ONLY[@]}" "${BARE_ONLY[@]}"; do
    if ! grep -qx "$name" <<< "$members"; then
        echo "build-workspace: $name is excluded here but is not a workspace member" >&2
        exit 1
    fi
done
for name in "${HOST_ONLY[@]}"; do
    for other in "${BARE_ONLY[@]}"; do
        if [ "$name" = "$other" ]; then
            echo "build-workspace: $name is excluded from both targets, so it is built for neither" >&2
            exit 1
        fi
    done
done

bare_excludes=()
for name in "${HOST_ONLY[@]}"; do bare_excludes+=(--exclude "$name"); done
host_excludes=()
for name in "${BARE_ONLY[@]}"; do host_excludes+=(--exclude "$name"); done

echo "==> the bare-metal target ($BARE): $((total - ${#HOST_ONLY[@]})) of $total members"
cargo build --workspace --target "$BARE" "${bare_excludes[@]}"

echo "==> the host target ($HOST): $((total - ${#BARE_ONLY[@]})) of $total members"
cargo build --workspace --target "$HOST" "${host_excludes[@]}"

echo "==> $total members, each built for its target; excluded: ${HOST_ONLY[*]:-none} (host only), ${BARE_ONLY[*]:-none} (bare only)"
