#!/usr/bin/env python3
"""Where the composition sits on the screen, from the frame itself.

A frame hash and a zero canvas-versus-screen difference prove that a frame exists
and that it is self-consistent. Neither can see a band: a desktop drawn sixty
pixels too high is a frame that is internally perfect and wrong on the screen.
This reads the dumped framebuffer and measures the four bands - how many rows at
the top and the bottom, and columns at the left and the right, hold nothing at
all - which is the cheapest question that a person notices and a hash cannot.

For a composition centred on the screen the top and bottom bands must be the same
depth, and so must the left and right. A difference of more than a pixel is a
placement bug, whatever the surface arithmetic says.
"""
import argparse
import sys


def load(path):
    data = open(path, "rb").read()
    header, dims, depth, pixels = data.split(b"\n", 3)
    if header != b"P6":
        raise SystemExit("%s is not a P6 PPM" % path)
    width, height = map(int, dims.split())
    if int(depth) != 255:
        raise SystemExit("%s is not 8 bits a channel" % path)
    return width, height, pixels


def bands(path):
    width, height, pixels = load(path)

    def row_has(y):
        base = y * width * 3
        for x in range(width):
            i = base + x * 3
            if pixels[i] or pixels[i + 1] or pixels[i + 2]:
                return True
        return False

    def column_has(x):
        for y in range(height):
            i = (y * width + x) * 3
            if pixels[i] or pixels[i + 1] or pixels[i + 2]:
                return True
        return False

    top = next((y for y in range(height) if row_has(y)), height)
    bottom = next((y for y in range(height - 1, -1, -1) if row_has(y)), -1)
    left = next((x for x in range(width) if column_has(x)), width)
    right = next((x for x in range(width - 1, -1, -1) if column_has(x)), -1)
    return {
        "width": width,
        "height": height,
        "top": top,
        "bottom": height - 1 - bottom,
        "left": left,
        "right": width - 1 - right,
    }


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--ppm", required=True, help="the frame QEMU dumped")
    parser.add_argument("--tolerance", type=int, default=1,
                        help="how many pixels of asymmetry are allowed")
    args = parser.parse_args()

    found = bands(args.ppm)
    # The frame and the four counts go out first, every time, pass or fail: the
    # value of this script is not the verdict but the next person being able to
    # see what it saw. A check that prints only "failed" costs another boot to
    # find out what the number was.
    print("%s %dx%d: bands top %d, bottom %d, left %d, right %d (tolerance %d)"
          % (args.ppm, found["width"], found["height"], found["top"],
             found["bottom"], found["left"], found["right"], args.tolerance))
    ok = True
    if abs(found["top"] - found["bottom"]) > args.tolerance:
        print("the composition is not centred vertically: %d rows above it and %d below"
              % (found["top"], found["bottom"]))
        ok = False
    if abs(found["left"] - found["right"]) > args.tolerance:
        print("the composition is not centred horizontally: %d columns left of it and %d right"
              % (found["left"], found["right"]))
        ok = False
    if not ok:
        print("measured %s (%dx%d): top %d, bottom %d, left %d, right %d"
              % (args.ppm, found["width"], found["height"], found["top"],
                 found["bottom"], found["left"], found["right"]))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
