#!/usr/bin/env python3
"""Hash bytes of a file inside a FAT32 image, so a read can be checked by content.

    tools/fat32-hash.py --image lubb-usb.img --name LIMINE~1.CON --offset 0 --length 64

The kernel prints a hash of what it read through its own disk driver. This
prints the hash of the same bytes taken from the image on the host, without
mtools and without trusting the kernel: it reads the boot sector, walks the
directory, follows the cluster chain and hashes the range asked for. Two numbers
that agree mean the driver returned the bytes that are in the file, which is a
different claim from "the read returned 64".

The hash is FNV-1a, 64-bit, the same one the kernel prints.
"""

import argparse
import struct
import sys

FNV_OFFSET = 0xCBF29CE484222325
FNV_PRIME = 0x100000001B3
MASK = 0xFFFFFFFFFFFFFFFF


def fnv1a(data: bytes) -> int:
    value = FNV_OFFSET
    for byte in data:
        value ^= byte
        value = (value * FNV_PRIME) & MASK
    return value


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", required=True)
    parser.add_argument("--name", required=True, help="8.3 name as it appears in the directory, e.g. LIMINE~1.CON")
    parser.add_argument("--offset", type=int, default=0)
    parser.add_argument("--length", type=int, default=64)
    parser.add_argument("--partition-lba", type=int, default=2048,
                        help="first sector of the FAT32 partition (the image script uses 2048)")
    args = parser.parse_args()

    with open(args.image, "rb") as handle:
        image = handle.read()
    base = args.partition_lba * 512
    sector = image[base:base + 512]
    if sector[510:512] != b"\x55\xaa":
        print("%s: no boot sector at LBA %d" % (args.image, args.partition_lba), file=sys.stderr)
        return 2
    bytes_per_sector = struct.unpack_from("<H", sector, 11)[0]
    sectors_per_cluster = sector[13]
    reserved = struct.unpack_from("<H", sector, 14)[0]
    fat_count = sector[16]
    fat_sectors = struct.unpack_from("<I", sector, 36)[0]
    root_cluster = struct.unpack_from("<I", sector, 44)[0]
    cluster_bytes = bytes_per_sector * sectors_per_cluster
    fat_start = base + reserved * bytes_per_sector
    data_start = fat_start + fat_count * fat_sectors * bytes_per_sector

    def cluster_offset(cluster: int) -> int:
        return data_start + (cluster - 2) * cluster_bytes

    def next_cluster(cluster: int) -> int:
        return struct.unpack_from("<I", image, fat_start + cluster * 4)[0] & 0x0FFFFFFF

    def read_chain(cluster: int, want: int) -> bytes:
        out = b""
        while cluster < 0x0FFFFFF8 and len(out) < want:
            start = cluster_offset(cluster)
            out += image[start:start + cluster_bytes]
            cluster = next_cluster(cluster)
        return out[:want]

    directory = read_chain(root_cluster, cluster_bytes * 8)
    # 8.3 as the directory stores it: eight bytes of name padded with spaces,
    # then three of extension. "LIMINE~1.CON" is "LIMINE~1CON" on disk.
    base_name, _, extension = args.name.upper().partition(".")
    wanted = (base_name.ljust(8)[:8] + extension.ljust(3)[:3]).encode("ascii")
    for at in range(0, len(directory), 32):
        entry = directory[at:at + 32]
        if entry[0] == 0:
            break
        if entry[0] == 0xE5 or entry[11] == 0x0F:
            continue
        if entry[0:11] == wanted:
            size = struct.unpack_from("<I", entry, 28)[0]
            cluster = (struct.unpack_from("<H", entry, 20)[0] << 16) | struct.unpack_from("<H", entry, 26)[0]
            body = read_chain(cluster, size)
            chunk = body[args.offset:args.offset + args.length]
            if len(chunk) != args.length:
                print("%s: only %d of %d bytes at offset %d" % (args.name, len(chunk), args.length, args.offset), file=sys.stderr)
                return 1
            print("0x%016x" % fnv1a(chunk))
            return 0
    print("%s: not in the root directory" % args.name, file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
