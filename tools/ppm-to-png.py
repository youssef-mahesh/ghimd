#!/usr/bin/env python3
"""A binary PPM to a PNG, with nothing but the standard library.

The boot dump is a PPM, which is the right format for a program to write and the
wrong one for a person to open. A runner has no image library, so this is the
smallest honest converter: zlib is in the standard library, and a PNG that holds
RGB rows needs three chunks.
"""

import struct
import sys
import zlib


def read_ppm(path):
    data = open(path, "rb").read()
    if not data.startswith(b"P6"):
        raise SystemExit("%s is not a binary PPM (P6)" % path)
    fields = []
    at = 2
    while len(fields) < 3:
        while at < len(data) and data[at : at + 1].isspace():
            at += 1
        if data[at : at + 1] == b"#":
            while at < len(data) and data[at] != 0x0A:
                at += 1
            continue
        start = at
        while at < len(data) and not data[at : at + 1].isspace():
            at += 1
        fields.append(int(data[start:at]))
    at += 1  # the single whitespace byte after the maximum value
    width, height, maximum = fields
    if maximum != 255:
        raise SystemExit("%s has a maximum of %d, not 255" % (path, maximum))
    pixels = data[at : at + width * height * 3]
    if len(pixels) != width * height * 3:
        raise SystemExit("%s is short: %d bytes for %dx%d" % (path, len(pixels), width, height))
    return width, height, pixels


def write_png(path, width, height, rgb):
    raw = b"".join(
        b"\x00" + rgb[y * width * 3 : (y + 1) * width * 3] for y in range(height)
    )

    def chunk(tag, body):
        return (
            struct.pack(">I", len(body))
            + tag
            + body
            + struct.pack(">I", zlib.crc32(tag + body) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 6))
    png += chunk(b"IEND", b"")
    open(path, "wb").write(png)


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: ppm-to-png.py <in.ppm> <out.png>")
    width, height, rgb = read_ppm(sys.argv[1])
    write_png(sys.argv[2], width, height, rgb)
    print("%s -> %s, %dx%d" % (sys.argv[1], sys.argv[2], width, height))


if __name__ == "__main__":
    main()
