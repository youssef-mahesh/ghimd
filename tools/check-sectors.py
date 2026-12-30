#!/usr/bin/env python3
"""Check the raw sector lines in a boot log against the image itself.

    tools/check-sectors.py --log build/usb-serial.txt --image lubb/build/lubb-usb.img

The kernel reads sectors straight off the USB device - outside the filesystem, so
nothing above it can have produced them - and prints a hash of each. This hashes
the same sectors from the image on the host and compares. It also requires that
the two reads that are out of range were refused: a read of a sector that does
not exist must not come back with anything.
"""

import argparse
import re
import sys
import zlib

FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3
MASK = 0xFFFFFFFFFFFFFFFF
SECTOR = 512

ONE = re.compile(r"sector: one lba (?P<lba>\d+) read (?P<read>\d+) hash (?P<hash>0x[0-9a-f]+)")
LAST = re.compile(r"sector: last lba (?P<lba>\d+) read (?P<read>\d+) hash (?P<hash>0x[0-9a-f]+)")
CONSECUTIVE = re.compile(r"sector: consecutive lba (?P<lba>\d+) read (?P<read>\d+) hash (?P<hash>0x[0-9a-f]+)")
REFUSED = re.compile(r"sector: (?P<label>past_end|far) lba (?P<lba>\d+) read (?P<read>\d+)")


def fnv1a(data: bytes) -> int:
    value = FNV_OFFSET
    for byte in data:
        value ^= byte
        value = (value * FNV_PRIME) & MASK
    return value


GPT_HEADER = 92


def gpt_problems(image: bytes) -> list:
    """Everything wrong with the image's two GPT headers and their entry arrays."""
    problems = []
    total = len(image) // SECTOR

    def check_header(lba: int, label: str, mine: int, alternate: int) -> None:
        raw = image[lba * SECTOR:(lba + 1) * SECTOR]
        if len(raw) != SECTOR:
            problems.append("%s: lba %d is not in the image" % (label, lba))
            return
        if raw[0:8] != b"EFI PART":
            problems.append("%s: lba %d does not start with the GPT signature" % (label, lba))
            return
        size = int.from_bytes(raw[12:16], "little")
        if size < GPT_HEADER or size > SECTOR:
            problems.append("%s: the header says it is %d bytes" % (label, size))
            return
        body = bytearray(raw[0:size])
        body[16:20] = b"\0\0\0\0"
        if zlib.crc32(bytes(body)) & 0xFFFFFFFF != int.from_bytes(raw[16:20], "little"):
            problems.append("%s: the header CRC does not match" % label)
        if int.from_bytes(raw[24:32], "little") != mine:
            problems.append("%s: my_lba is not %d" % (label, mine))
        if int.from_bytes(raw[32:40], "little") != alternate:
            problems.append("%s: alternate_lba is not %d" % (label, alternate))
        entries = int.from_bytes(raw[72:80], "little")
        count = int.from_bytes(raw[80:84], "little")
        entry_size = int.from_bytes(raw[84:88], "little")
        wanted = count * entry_size
        body = image[entries * SECTOR: entries * SECTOR + wanted]
        if len(body) != wanted:
            problems.append("%s: the entry array runs past the end of the image" % label)
        elif zlib.crc32(body) & 0xFFFFFFFF != int.from_bytes(raw[88:92], "little"):
            problems.append("%s: the entry array CRC does not match" % label)

    check_header(1, "primary", 1, total - 1)
    check_header(total - 1, "backup", total - 1, 1)
    return problems


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--log", required=True)
    parser.add_argument("--image", required=True)
    args = parser.parse_args()

    with open(args.image, "rb") as handle:
        image = handle.read()
    total = len(image) // SECTOR

    def sector(lba: int) -> bytes:
        return image[lba * SECTOR:(lba + 1) * SECTOR]

    failures = gpt_problems(image)
    singles = 0
    consecutive = 0
    refused = 0
    with open(args.log, "r", errors="replace") as handle:
        for line in handle:
            match = ONE.search(line)
            if match:
                singles += 1
                lba = int(match.group("lba"))
                if lba >= total:
                    failures.append("lba %d is past the end of the image" % lba)
                    continue
                if int(match.group("read")) != 1:
                    failures.append("lba %d: the read reported failure" % lba)
                    continue
                if int(match.group("hash"), 16) != fnv1a(sector(lba)):
                    failures.append("lba %d: the bytes read are not the image's bytes" % lba)
                continue
            match = LAST.search(line)
            if match:
                singles += 1
                lba = int(match.group("lba"))
                if lba != total - 1:
                    failures.append("the last sector read was lba %d, the image's last is %d" % (lba, total - 1))
                elif int(match.group("hash"), 16) != fnv1a(sector(lba)):
                    failures.append("lba %d: the bytes read are not the image's bytes" % lba)
                continue
            match = CONSECUTIVE.search(line)
            if match:
                consecutive += 1
                first = int(match.group("lba"))
                count = int(match.group("read"))
                body = b"".join(sector(first + index) for index in range(count))
                if int(match.group("hash"), 16) != fnv1a(body):
                    failures.append("consecutive from %d: the bytes read are not the image's bytes" % first)
                continue
            match = REFUSED.search(line)
            if match:
                refused += 1
                if int(match.group("read")) != 0:
                    failures.append("%s lba %s was answered, and it does not exist"
                                    % (match.group("label"), match.group("lba")))

    if singles == 0 or consecutive == 0:
        failures.append("the raw sector cases did not run: %d single, %d consecutive" % (singles, consecutive))
    if refused != 2:
        failures.append("%d out-of-range reads were tried, expected 2" % refused)
    if failures:
        print("the raw sector reads do not match the image:")
        for failure in failures:
            print("  " + failure)
        return 1
    print("gpt: the primary and backup headers and both entry arrays are valid")
    print("raw sectors match the image: %d single reads, %d consecutive read, %d refused"
          % (singles, consecutive, refused))
    return 0


if __name__ == "__main__":
    sys.exit(main())
