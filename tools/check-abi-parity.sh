#!/bin/sh
# The two security-relevant ABI files are the same bytes in both repositories.
#
# The system and the kernel each carry `crates/abi`, maintained by hand. Most of
# it has diverged on purpose (the package name, DisplayInfo::detail, the
# NetworkService trait). Two files must not: `ipc.rs` and `memory.rs` are the
# handle table and the object rights, and a program built against one definition
# of a handle and run against another is a security defect rather than a build
# defect. ADR 0003 records the decision; this is the check that enforces it.
#
# Usage, from the system's root:
#
#     ./tools/check-abi-parity.sh [lubb-checkout]
#
# The checkout defaults to `$LUBB_DIR`, then `lubb`, then `../lubb`, which is
# where CI puts it and where a developer who cloned the two side by side has it.

set -eu

lubb=${1:-${LUBB_DIR:-}}
if [ -z "$lubb" ]; then
    for candidate in lubb ../lubb; do
        if [ -d "$candidate/crates/abi/src" ]; then
            lubb=$candidate
            break
        fi
    done
fi
if [ -z "$lubb" ] || [ ! -d "$lubb/crates/abi/src" ]; then
    echo "check-abi-parity: no lubb checkout; pass one, or set LUBB_DIR" >&2
    exit 2
fi

status=0
for file in ipc.rs memory.rs; do
    ours=crates/abi/src/$file
    theirs=$lubb/crates/abi/src/$file
    if [ ! -f "$theirs" ]; then
        echo "check-abi-parity: $theirs is missing" >&2
        status=1
        continue
    fi
    if cmp -s "$ours" "$theirs"; then
        echo "check-abi-parity: $file is the same in both trees"
    else
        echo "check-abi-parity: $file DIFFERS between the two trees" >&2
        diff -u "$theirs" "$ours" >&2 || true
        echo "check-abi-parity: a change to $file is a change to both, in the same round" >&2
        status=1
    fi
done

exit $status
