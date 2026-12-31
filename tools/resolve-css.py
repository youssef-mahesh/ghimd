#!/usr/bin/env python3
"""Resolves the CSS units litehtml cannot, for one known viewport.

    tools/resolve-css.py page.html --width 1280 --height 800 --root 16

litehtml v0.10 has no clamp() and no reliable rem or vw, and a stylesheet that
uses them comes out of its parser as numbers nobody wrote: his hero heading is
`font-size: clamp(3.6rem, 5.2vw, 5rem)` and the engine resolved one rule to
12800 px. This script resolves those constructs to pixels for the viewport the
browser is actually drawing into, so the page that reaches the engine is a page
the engine can lay out.

It is a workaround with a date on it, not a feature: the numbers are correct for
1280x800 and wrong for any other size, which is why the viewport is an argument
and why the output says what it was resolved for.
"""
import argparse
import re
import sys


def clamp(low, value, high):
    return max(low, min(value, high))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("page")
    parser.add_argument("--width", type=float, default=1280)
    parser.add_argument("--height", type=float, default=800)
    parser.add_argument("--root", type=float, default=16)
    parser.add_argument("--out")
    args = parser.parse_args()

    text = open(args.page, encoding="utf-8").read()
    vw = args.width / 100.0
    vh = args.height / 100.0

    def length(token):
        token = token.strip()
        match = re.fullmatch(r"(-?[0-9.]+)(px|rem|em|vw|vh|%)?", token)
        if not match:
            return None
        value = float(match.group(1))
        unit = match.group(2) or "px"
        if unit == "px":
            return value
        if unit in ("rem", "em"):
            return value * args.root
        if unit == "vw":
            return value * vw
        if unit == "vh":
            return value * vh
        return None

    resolved = [0]

    def do_clamp(match):
        parts = [p.strip() for p in match.group(1).split(",")]
        values = [length(p) for p in parts]
        if len(values) != 3 or any(v is None for v in values):
            return match.group(0)
        resolved[0] += 1
        return "%.2fpx" % clamp(values[0], values[1], values[2])

    text = re.sub(r"clamp\(([^()]*)\)", do_clamp, text)

    def do_length(match):
        value = length(match.group(0))
        if value is None:
            return match.group(0)
        return "%.2fpx" % value

    # Only the length units, and only where a number is followed by one.
    text = re.sub(r"(?<![\w.-])-?[0-9.]+(?:rem|vw|vh)\b", do_length, text)

    out = args.out or args.page
    open(out, "w", encoding="utf-8").write(text)
    print("resolved %d clamp() and wrote %s for %gx%g at root %g" %
          (resolved[0], out, args.width, args.height, args.root))


if __name__ == "__main__":
    main()
