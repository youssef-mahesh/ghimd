#!/usr/bin/env bash
# Builds every workspace member for the target it is meant for, in this
# repository and, when it is checked out beside this one, in the kernel's.
#
#   ./tools/build-workspace.sh                 # both targets
#   ./tools/build-workspace.sh --target bare   # x86_64-unknown-none only
#   ./tools/build-workspace.sh --target host   # x86_64-unknown-linux-gnu only
#
# The workspace is split by target, and it has to be. Two members cannot be
# built for the target the other members are built for:
#
#   ghimd-gallery       renders PNGs through std::fs, so the bare-metal target
#                       cannot build it at all.
#   ghimd-prog-desktop  the program the kernel loads; crates/std gates its
#                       system heap on `target_os = "none"`, so `std::system`
#                       does not exist on the host.
#
# Those two are the only exclusions, each named in the line that gives the
# reason. That is the point of this script: a member cannot be excluded
# silently. A new crate is built by default, and to stop being built it has to
# be added to one of these lists, where a reviewer sees it.
#
# The coverage line at the end is the number that matters: every member of every
# workspace, accounted for, and which target built it.
set -euo pipefail
cd "$(dirname "$0")/.."

BARE=x86_64-unknown-none
HOST=x86_64-unknown-linux-gnu

# Built for the host only.
HOST_ONLY=(ghimd-gallery)        # renders PNGs: std::fs, no bare-metal target
# Built for the bare-metal target only.
BARE_ONLY=(ghimd-prog-desktop)   # the program the kernel loads: std::system is target_os = "none"

which=both
while [ $# -gt 0 ]; do
    case "$1" in
        --target) which=$2; shift 2 ;;
        *) echo "build-workspace: unknown argument $1" >&2; exit 2 ;;
    esac
done
case "$which" in
    bare|host|both) ;;
    *) echo "build-workspace: --target takes bare, host or both" >&2; exit 2 ;;
esac

members_of() {
    cargo metadata --no-deps --format-version 1 \
        | python3 -c 'import json,sys; print("\n".join(sorted(p["name"] for p in json.load(sys.stdin)["packages"])))'
}

# The guard: every excluded name is a member, and no member is excluded from
# both targets (which would mean it is built nowhere).
check_exclusions() {
    local members=$1; shift
    local -a listed=("$@")
    for name in "${listed[@]}"; do
        if ! grep -qx "$name" <<< "$members"; then
            echo "build-workspace: $name is excluded here but is not a workspace member" >&2
            exit 1
        fi
    done
    for a in "${HOST_ONLY[@]}"; do
        for b in "${BARE_ONLY[@]}"; do
            if [ "$a" = "$b" ]; then
                echo "build-workspace: $a is excluded from both targets, so it is built for neither" >&2
                exit 1
            fi
        done
    done
}

build_workspace() {
    local where=$1
    local members total bare_excludes host_excludes
    members=$(cd "$where" && members_of)
    total=$(wc -w <<< "$members")
    check_exclusions "$members"

    bare_excludes=()
    for name in "${HOST_ONLY[@]}"; do bare_excludes+=(--exclude "$name"); done
    host_excludes=()
    for name in "${BARE_ONLY[@]}"; do host_excludes+=(--exclude "$name"); done

    if [ "$which" = both ] || [ "$which" = bare ]; then
        echo "==> $where, bare-metal ($BARE): $((total - ${#HOST_ONLY[@]})) of $total members"
        (cd "$where" && cargo build --workspace --target "$BARE" "${bare_excludes[@]}")
    fi
    if [ "$which" = both ] || [ "$which" = host ]; then
        echo "==> $where, host ($HOST): $((total - ${#BARE_ONLY[@]})) of $total members"
        (cd "$where" && cargo build --workspace --target "$HOST" "${host_excludes[@]}")
    fi
    echo "    $total members in $where; host-only: ${HOST_ONLY[*]:-none}; bare-only: ${BARE_ONLY[*]:-none}"
}

# `lubb-os` embeds two build outputs with `include_bytes!`: the hello program and
# the desktop program. The real sequence makes them first - lubb/build.sh builds
# hello, ghimd's build.sh builds program.elf, and it is copied into lubb/build/ -
# so a bare leg that builds lubb-os before that sequence is testing a build order
# that never happens. It runs the sequence itself instead of excluding the
# kernel's own entry crate.
prepare_kernel_inputs() {
    if [ -f lubb/build/program.elf ] && \
       [ -f lubb/prog/hello/target/x86_64-unknown-none/release/hello ]; then
        return 0
    fi
    echo "==> the kernel's inputs are build outputs: building them the way build.sh does"
    ./build.sh
    mkdir -p lubb/build
    cp build/program.elf lubb/build/program.elf
    cp assets/fonts/IBMPlexSans-Regular.ttf lubb/build/PLEX.TTF
    ( cd lubb && ./build.sh )
}

build_workspace .

# The kernel is a separate repository with its own workspace, and CI checks it
# out here. Its members are all built for both targets: nothing in it is
# host-only or bare-only, which is why the same two lists apply and are empty.
if [ -d lubb ] && [ -f lubb/Cargo.toml ]; then
    if [ "$which" != host ]; then
        prepare_kernel_inputs
    fi
    HOST_ONLY=()
    # The kernel image: a bare-metal binary with its own entry point and linker
    # script. The host toolchain cannot link it, and should not.
    BARE_ONLY=(lubb-os)
    build_workspace lubb
fi
