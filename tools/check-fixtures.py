#!/usr/bin/env python3
"""Check the fixture read lines in a boot log against the files themselves.

    tools/check-fixtures.py --log build/usb-serial.txt --fixtures lubb/build/fixtures

The kernel reads ranges of the fixture files through its own USB and FAT32 path
and prints, for each range, how many bytes came back and a hash of them. This
compares every one of those lines against the same range taken from the file on
the host: the count must be the count the file has at that offset, and the hash
must be the hash of those bytes. A line that is missing is a case that did not
run, which fails too - a test that silently stops running is worse than none.
"""

import argparse
import os
import re
import sys

FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3
MASK = 0xFFFFFFFFFFFFFFFF

LINE = re.compile(
    r"fixture: (?P<name>[A-Z0-9~._-]+) (?P<label>[a-z0-9_]+) offset (?P<offset>\d+) "
    r"length (?P<length>\d+) got (?P<got>\d+) hash (?P<hash>0x[0-9a-f]+)"
)

EXPECTED_CASES = ("whole", "first64", "cross_sector", "cross_cluster", "last16", "past_eof", "at_eof")


def fnv1a(data: bytes) -> int:
    value = FNV_OFFSET
    for byte in data:
        value ^= byte
        value = (value * FNV_PRIME) & MASK
    return value


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--log", required=True)
    parser.add_argument("--fixtures", required=True)
    args = parser.parse_args()

    files = {}
    for name in sorted(os.listdir(args.fixtures)):
        if name.upper().endswith(".BIN"):
            with open(os.path.join(args.fixtures, name), "rb") as handle:
                files[name] = handle.read()

    seen = []
    failures = []
    with open(args.log, "r", errors="replace") as handle:
        for line in handle:
            match = LINE.search(line)
            if not match:
                continue
            name = match.group("name")
            offset = int(match.group("offset"))
            length = int(match.group("length"))
            got = int(match.group("got"))
            hashed = int(match.group("hash"), 16)
            if name not in files:
                failures.append("%s: not a fixture in %s" % (name, args.fixtures))
                continue
            body = files[name]
            wanted = body[offset:offset + length]
            seen.append((name, match.group("label")))
            if got != len(wanted):
                failures.append("%s %s: the file has %d bytes at offset %d, the read returned %d"
                                % (name, match.group("label"), len(wanted), offset, got))
                continue
            # A read that returns nothing is printed with a zero hash: there are
            # no bytes to hash, and the offset basis of FNV is not a hash of
            # anything.
            expected_hash = fnv1a(wanted) if wanted else 0
            if hashed != expected_hash:
                failures.append("%s %s: the bytes read are not the file's bytes at offset %d (0x%016x against 0x%016x)"
                                % (name, match.group("label"), offset, hashed, expected_hash))

    # Which cases a file should have produced, by the same rule the kernel uses:
    # an empty file gets the whole-file read and nothing else, and the two
    # boundary crossings need a file long enough to reach the boundary.
    def should_run(case: str, size: int) -> bool:
        if case == "whole":
            return True
        if size == 0:
            return False
        if case == "cross_sector":
            return size > 480
        if case == "cross_cluster":
            return size > 992
        return True

    for name in files:
        labels = {label for fixture, label in seen if fixture == name}
        for case in EXPECTED_CASES:
            if case not in labels and should_run(case, len(files[name])):
                failures.append("%s: no %s case in the log" % (name, case))

    if failures:
        print("the fixture reads do not match the files:")
        for failure in failures:
            print("  " + failure)
        return 1
    print("fixture reads match the files: %d cases over %d files" % (len(seen), len(files)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
