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

    # Only the length units, and only where a number is followed by one. The
    # small/dynamic/large viewport variants are the same length for a viewport
    # that never changes size, which is what this page is drawn into.
    text = re.sub(r"(?<![\w.-])-?[0-9.]+(?:rem|vw|vh)\b", do_length, text)
    def do_viewport_variant(match):
        number = float(re.match(r"-?[0-9.]+", match.group(0)).group(0))
        horizontal = match.group(0).endswith("w")
        return "%.2fpx" % (number * (vw if horizontal else vh))

    text = re.sub(r"(?<![\w.-])-?[0-9.]+(?:svh|dvh|lvh|svw|dvw|lvw)\b", do_viewport_variant, text)

    # calc(): Tailwind v4 writes every spacing utility as
    # `calc(var(--spacing)*-8)`, so a stylesheet with a var() in it is a
    # stylesheet whose insets and paddings do not exist. The spacing variable is
    # resolved first, then the arithmetic is evaluated to a number of pixels.
    spacing = re.search(r"--spacing:\s*([0-9.]+)px", text)
    spacing_px = float(spacing.group(1)) if spacing else 4.0
    if spacing:
        text = re.sub(r"var\(--spacing\)", "%.2fpx" % spacing_px, text)

    calc_done = [0]

    def calc_value(expression):
        position = [0]

        def skip():
            while position[0] < len(expression) and expression[position[0]].isspace():
                position[0] += 1

        def number():
            skip()
            match = re.match(r"[0-9]*\.?[0-9]+", expression[position[0]:])
            if not match:
                raise ValueError(expression)
            value = float(match.group(0))
            position[0] += len(match.group(0))
            unit = re.match(r"(px|rem|em|vw|vh)", expression[position[0]:])
            if unit:
                position[0] += len(unit.group(1))
                kind = unit.group(1)
                if kind == "px":
                    return value
                if kind in ("rem", "em"):
                    return value * args.root
                if kind == "vw":
                    return value * vw
                return value * vh
            return value

        def factor():
            skip()
            if position[0] < len(expression) and expression[position[0]] == "(":
                position[0] += 1
                value = additive()
                skip()
                if position[0] >= len(expression) or expression[position[0]] != ")":
                    raise ValueError(expression)
                position[0] += 1
                return value
            if position[0] < len(expression) and expression[position[0]] == "-":
                position[0] += 1
                return -factor()
            return number()

        def multiplicative():
            value = factor()
            while True:
                skip()
                if position[0] < len(expression) and expression[position[0]] in "*/":
                    operator = expression[position[0]]
                    position[0] += 1
                    right = factor()
                    value = value * right if operator == "*" else value / right
                else:
                    return value

        def additive():
            value = multiplicative()
            while True:
                skip()
                if position[0] < len(expression) and expression[position[0]] in "+-":
                    operator = expression[position[0]]
                    position[0] += 1
                    right = multiplicative()
                    value = value + right if operator == "+" else value - right
                else:
                    return value

        result = additive()
        skip()
        if position[0] != len(expression):
            raise ValueError(expression)
        return result

    def do_calc(match):
        try:
            value = calc_value(match.group(1))
        except (ValueError, ZeroDivisionError):
            return match.group(0)
        calc_done[0] += 1
        return "%.2fpx" % value

    text = re.sub(r"calc\(([^()]*)\)", do_calc, text)

    # inset and its logical spellings: litehtml v0.10's property table has
    # offsets and no inset, so `inset:0` is dropped on the floor and an
    # absolutely positioned box with no offsets is 0x0 - which is what a correct
    # engine does with no offsets, and not what the page meant.
    def expand_inset(match):
        value = match.group(2).strip()
        property_name = match.group(1)
        if property_name == "inset":
            sides = ["top", "right", "bottom", "left"]
        elif property_name == "inset-inline":
            sides = ["left", "right"]
        elif property_name == "inset-block":
            sides = ["top", "bottom"]
        elif property_name == "inset-inline-start":
            sides = ["left"]
        elif property_name == "inset-inline-end":
            sides = ["right"]
        elif property_name == "inset-block-start":
            sides = ["top"]
        else:
            sides = ["bottom"]
        expanded[0] += 1
        return ";".join("%s:%s" % (side, value) for side in sides)

    expanded = [0]
    text = re.sub(r"(?<![a-z-])(inset|inset-inline|inset-block|inset-inline-start|"
                  r"inset-inline-end|inset-block-start|inset-block-end)\s*:\s*([^;{}]+)",
                  expand_inset, text)

    # Declarations the engine cannot evaluate are dropped, not left in place: a
    # property it fails to parse still wins the cascade against the declaration
    # above it, which is how his hero lost its 800 px min-height to
    # `min-height:max(100svh, var(--vhpx,0px))`. Removing the declaration leaves
    # the resolvable one in front of the engine instead.
    dropped = [0]

    def drop_unevaluable(match):
        dropped[0] += 1
        return ""

    text = re.sub(r"[a-zA-Z-]+\s*:\s*[^;{}]*(?:var|max|min|calc|env)\s*\([^;{}]*?(?=[;}])", drop_unevaluable, text)

    # @layer: Tailwind v4 wraps every utility in `@layer utilities{...}`, and
    # litehtml v0.10 does not know the at-rule, so it drops the whole block -
    # which is why `hidden` and `absolute` did nothing and the page painted its
    # desktop and mobile stages on top of each other. The cascade order the
    # layers encode is already the order the blocks appear in, so unwrapping
    # them keeps the result the browser would have produced for this one
    # stylesheet.
    layers = [0]

    def unwrap_layers(css):
        while True:
            css = re.sub(r"@layer[^;{}]*;", "", css)
            match = re.search(r"@layer[\s\w,-]*\{", css)
            if match is None:
                break
            start = match.end() - 1
            depth = 0
            end = None
            for index in range(start, len(css)):
                if css[index] == "{":
                    depth += 1
                elif css[index] == "}":
                    depth -= 1
                    if depth == 0:
                        end = index
                        break
            if end is None:
                break
            layers[0] += 1
            css = css[:match.start()] + css[start + 1:end] + css[end + 1:]
        # `@layer theme, base, components, utilities;` declares order only.
        return re.sub(r"@layer[^;{}]*;", "", css)

    text = unwrap_layers(text)

    # Media queries in the range syntax: `(width>=1024px)`, which litehtml's
    # parser does not read. Rewritten to the min/max form it does.
    def do_range(match):
        name, operator, value = match.group(1), match.group(2), float(match.group(3))
        if operator in (">=", "=>"):
            return "(%s:%gpx)" % ("min-" + name, value)
        if operator in ("<=", "=<"):
            return "(%s:%gpx)" % ("max-" + name, value)
        if operator == ">":
            return "(%s:%.2fpx)" % ("min-" + name, value + 0.02)
        return "(%s:%.2fpx)" % ("max-" + name, value - 0.02)

    text = re.sub(r"\(\s*(width|height)\s*(>=|<=|=>|=<|>|<)\s*([0-9.]+)px\s*\)", do_range, text)

    out = args.out or args.page
    open(out, "w", encoding="utf-8").write(text)
    print("resolved %d clamp(), %d calc(), %d inset shorthands, unwrapped %d @layer blocks, "
          "dropped %d unevaluable declarations, and wrote %s for %gx%g at root %g" %
          (resolved[0], calc_done[0], expanded[0], layers[0], dropped[0], out,
           args.width, args.height, args.root))


if __name__ == "__main__":
    main()
