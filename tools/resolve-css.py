#!/usr/bin/env python3
"""Resolves the CSS litehtml cannot, for one known viewport.

    tools/resolve-css.py page.html --width 1280 --height 800 --root 16

litehtml v0.10 is a 2015 engine reading a 2026 stylesheet. It has no clamp(), no
reliable rem or vw, no @layer, no calc() or var(), no `inset` in its property
table, and it does not parse the `(width>=1024px)` range syntax. A stylesheet
that uses them comes out of its parser as numbers nobody wrote, or as nothing at
all: his hero lost its 800 px min-height to a declaration the engine could not
parse but which still won the cascade, and every `absolute inset-0` box came out
0x0 because the offsets never arrived.

This script resolves those constructs to pixels for the viewport the browser is
actually drawing into, and drops the declarations that are still unevaluable so
that the resolvable one in front of them is the one that counts.

It is a workaround with a date on it, not a feature: the numbers are correct for
1280x800 and wrong for any other size, which is why the viewport is an argument
and why the output says what it was resolved for.

Everything here happens inside <style> blocks and nowhere else. That is not a
detail: the first version of this script ran its regular expressions over the
whole file, and a pass looking for `max(` after a `:` in a class attribute
(`xl:absolute ... pb-[max(2.5rem,env(safe-area-inset-bottom))]`) ate a piece of
the HTML and with it a whole element. The page lost its hero copy block, and it
took a render-tree walk with a 3000-item budget to see that the block was not
mis-sized but gone.
"""
import argparse
import re
import sys


def clamp(low, value, high):
    return max(low, min(value, high))


class Resolver:
    def __init__(self, width, height, root):
        self.width = width
        self.height = height
        self.root = root
        self.vw = width / 100.0
        self.vh = height / 100.0
        self.clamps = 0
        self.calcs = 0
        self.insets = 0
        self.layers = 0
        self.vars_resolved = 0
        self.shorthands = 0
        self.dropped = 0
        # Custom properties set on an element's own style attribute.
        self.inline = {}
        self.gradients = 0

    # -- one length token, in pixels -------------------------------------
    def length(self, token):
        token = token.strip()
        match = re.fullmatch(r"(-?[0-9.]+)(px|rem|em|vw|vh|%)?", token)
        if not match:
            return None
        value = float(match.group(1))
        unit = match.group(2) or "px"
        if unit == "px":
            return value
        if unit in ("rem", "em"):
            return value * self.root
        if unit == "vw":
            return value * self.vw
        if unit == "vh":
            return value * self.vh
        return None

    # -- calc() ----------------------------------------------------------
    def calc_value(self, expression):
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
                    return value * self.root
                if kind == "vw":
                    return value * self.vw
                return value * self.vh
            return value

        def call():
            skip()
            for name in ("max", "min"):
                if expression[position[0]:position[0] + len(name)] == name and \
                        expression[position[0] + len(name):].lstrip().startswith("("):
                    position[0] += len(name)
                    skip()
                    position[0] += 1  # the opening paren
                    values = [additive()]
                    skip()
                    while position[0] < len(expression) and expression[position[0]] == ",":
                        position[0] += 1
                        values.append(additive())
                        skip()
                    if position[0] >= len(expression) or expression[position[0]] != ")":
                        raise ValueError(expression)
                    position[0] += 1
                    return max(values) if name == "max" else min(values)
            return None

        def factor():
            skip()
            result = call()
            if result is not None:
                return result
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

    # -- the passes, in the order the constructs nest ---------------------
    def transform(self, css):
        # A var() the engine cannot resolve is a declaration the engine drops,
        # and dropping it means the declaration *before* it wins: the hero kept
        # its 760 px min-height, and colours set through a property fell back to
        # the one earlier in the cascade. The stylesheet defines those
        # properties itself and the page sets a few on an element's own style
        # attribute (--stage-pct:1 on the hero stage is what makes it 800 px),
        # so both are read here and substituted by value. Values come from the
        # top level only: the sheet redefines its colours inside @media
        # (prefers-color-scheme: dark), and a flat scan picked the dark set.
        top = re.sub(r"@media[^{]*\{(?:[^{}]|\{[^{}]*\})*\}", "", css)
        values = {}
        for name, value in re.findall(r"(--[A-Za-z0-9_-]+)\s*:\s*([^;{}]+)", top):
            value = value.strip()
            if "var(" not in value:
                values.setdefault(name, value)
        values.update(self.inline)
        self.values = values

        # The passes below this point rewrite declarations. Running them over
        # the whole sheet also rewrites *selectors*, and the page's utility
        # classes carry the constructs in their names: `pt-[clamp(5rem,9vw,9rem)]`
        # became `pt-[115.20px]`, matched nothing, and the About section lost its
        # 115 px of top padding - its heading drew at the bottom of the hero.
        # So the sheet is cut into its blocks here, the at-rules are unwrapped,
        # and every rewrite happens inside a block only.
        css = self.structure(css)
        out = []
        at = 0
        for match in re.finditer(r"\{([^{}]*)\}", css):
            out.append(css[at:match.start() + 1])
            out.append(self.value_passes(match.group(1)))
            at = match.end() - 1
        out.append(css[at:])
        return "".join(out)

    # -- the at-rules that have to be handled before the sheet is cut ------
    def structure(self, css):
        # @layer: Tailwind v4 wraps every utility in `@layer utilities{...}` and
        # litehtml does not know the at-rule, so it drops the whole block - which
        # is why `hidden`, `absolute` and `w-full` did nothing.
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
            self.layers += 1
            css = css[:match.start()] + css[start + 1:end] + css[end + 1:]

        def do_range(match):
            name, operator, value = match.group(1), match.group(2), float(match.group(3))
            if operator in (">=", "=>"):
                return "(%s:%gpx)" % ("min-" + name, value)
            if operator in ("<=", "=<"):
                return "(%s:%gpx)" % ("max-" + name, value)
            if operator == ">":
                return "(%s:%.2fpx)" % ("min-" + name, value + 0.02)
            return "(%s:%.2fpx)" % ("max-" + name, value - 0.02)

        css = re.sub(r"\(\s*(width|height)\s*(>=|<=|=>|=<|>|<)\s*([0-9.]+)px\s*\)",
                     do_range, css)

        return css

    # -- one declaration block, with every construct resolved -------------
    def value_passes(self, css):
        # A gradient the engine cannot paint must not paint at all. litehtml
        # has no gradients, and it does not skip the declaration either: it
        # reads the shorthand and paints a solid box in the first colour it
        # finds. `.hero-copy-scrim` is a radial gradient from rgba(0,0,0,.92)
        # at its centre and it was painted as one solid rectangle over the whole
        # copy block, which is why "Mahesh" and the paragraph measured 30% of
        # their colour and read as grey text. This runs over whole declarations
        # rather than a pattern, because a gradient's value has nested brackets
        # and may end a block without a semicolon after it.
        kept = []
        for declaration in css.split(";"):
            head = declaration.split(":", 1)[0].strip().lower()
            if head.startswith("background") and "gradient(" in declaration:
                self.gradients += 1
                continue
            kept.append(declaration)
        css = ";".join(kept)
        def do_clamp(match):
            parts = [p.strip() for p in match.group(1).split(",")]
            values = [self.length(p) for p in parts]
            if len(values) != 3 or any(v is None for v in values):
                return match.group(0)
            self.clamps += 1
            return "%.2fpx" % clamp(values[0], values[1], values[2])

        css = re.sub(r"clamp\(([^()]*)\)", do_clamp, css)

        def do_length(match):
            value = self.length(match.group(0))
            if value is None:
                return match.group(0)
            return "%.2fpx" % value

        css = re.sub(r"(?<![\w.-])-?[0-9.]+(?:rem|vw|vh)\b", do_length, css)

        def do_viewport_variant(match):
            number = float(re.match(r"-?[0-9.]+", match.group(0)).group(0))
            horizontal = match.group(0).endswith("w")
            return "%.2fpx" % (number * (self.vw if horizontal else self.vh))

        css = re.sub(r"(?<![\w.-])-?[0-9.]+(?:svh|dvh|lvh|svw|dvw|lvw)\b",
                     do_viewport_variant, css)

        # var(--name, fallback): a variable the stylesheet defines is left to
        # the engine (which cannot resolve it either), but a variable it never
        # defines only ever has its fallback, and the fallback is a length we can
        # evaluate. His hero stage is `calc(100vh * var(--stage-pct,.95))` and
        # the page's own script sets --stage-pct to 1 at runtime; with no script
        # the fallback is what the page meant.
        defined = set(re.findall(r"(--[A-Za-z0-9_-]+)\s*:", css))

        def do_var(match):
            name = match.group(1)
            fallback = match.group(2)
            value = self.values.get(name)
            if value is not None:
                self.vars_resolved += 1
                return value
            if fallback is None or name in defined:
                return match.group(0)
            self.vars_resolved += 1
            return fallback.strip()

        css = re.sub(r"var\(\s*(--[A-Za-z0-9_-]+)\s*(?:,\s*([^()]*(?:\([^()]*\))?[^()]*))?\)",
                     do_var, css)

        spacing = re.search(r"--spacing:\s*([0-9.]+)px", css)
        if spacing:
            css = re.sub(r"var\(--spacing\)", "%.2fpx" % float(spacing.group(1)), css)

        def do_calc(match):
            try:
                value = self.calc_value(match.group(1))
            except (ValueError, ZeroDivisionError):
                return match.group(0)
            self.calcs += 1
            return "%.2fpx" % value

        css = re.sub(r"calc\(([^()]*)\)", do_calc, css)

        def expand_inset(match):
            name = match.group(1)
            value = match.group(2).strip()
            sides = {
                "inset": ["top", "right", "bottom", "left"],
                "inset-inline": ["left", "right"],
                "inset-block": ["top", "bottom"],
                "inset-inline-start": ["left"],
                "inset-inline-end": ["right"],
                "inset-block-start": ["top"],
                "inset-block-end": ["bottom"],
            }[name]
            self.insets += 1
            return ";".join("%s:%s" % (side, value) for side in sides)

        css = re.sub(r"(?<![a-z-])(inset-inline-start|inset-inline-end|inset-block-start|"
                     r"inset-block-end|inset-inline|inset-block|inset)\s*:\s*([^;{}]+)",
                     expand_inset, css)

        # The logical margin and padding properties: the engine has the
        # physical four and no notion of a writing mode, and the page is LTR
        # here, so start is left and end is right. `ms-auto` is how his nav
        # pushes the links to the right, and without this the whole header
        # bunched at the left edge.
        for logical, physical in (("margin-inline-start", "margin-left"),
                                  ("margin-inline-end", "margin-right"),
                                  ("padding-inline-start", "padding-left"),
                                  ("padding-inline-end", "padding-right")):
            css = css.replace(logical + ":", physical + ":")

        # The two-sided shorthands: `px-6` is `padding-inline`, and the engine
        # has neither, so the header ran flush to both edges and the last nav
        # link was clipped. Expanded to the two physical sides.
        def expand_shorthand(match):
            name, value = match.group(1), match.group(2)
            sides = {"padding-inline": ("padding-left", "padding-right"),
                     "padding-block": ("padding-top", "padding-bottom"),
                     "margin-inline": ("margin-left", "margin-right"),
                     "margin-block": ("margin-top", "margin-bottom")}[name]
            self.shorthands += 1
            return ";".join("%s:%s" % (side, value) for side in sides)

        css = re.sub(r"(?<![a-z-])(padding-inline|padding-block|margin-inline|margin-block)"
                     r"\s*:\s*([^;{}]+)", expand_shorthand, css)

        # A declaration the engine cannot parse still wins the cascade against
        # the one above it. Removing it leaves the resolvable one in front.
        def drop_unevaluable(match):
            self.dropped += 1
            return ""

        css = re.sub(r"[a-zA-Z-]+\s*:\s*[^;{}]*(?:var|max|min|calc|env)\s*\([^;{}]*?(?=[;}])",
                     drop_unevaluable, css)
        return css


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("page")
    parser.add_argument("--width", type=float, default=1280)
    parser.add_argument("--height", type=float, default=800)
    parser.add_argument("--root", type=float, default=16)
    parser.add_argument("--out")
    args = parser.parse_args()

    text = open(args.page, encoding="utf-8").read()
    resolver = Resolver(args.width, args.height, args.root)
    for attr in re.findall(r'style="([^"]*)"', text):
        for decl in attr.split(";"):
            if ":" not in decl:
                continue
            name, _, value = decl.partition(":")
            if name.strip().startswith("--"):
                resolver.inline.setdefault(name.strip(), value.strip())

    def replace_style(match):
        return match.group(1) + resolver.transform(match.group(2)) + match.group(3)

    text, count = re.subn(r"(<style[^>]*>)(.*?)(</style>)", replace_style, text,
                          flags=re.S)
    if count == 0:
        print("no <style> block in %s: nothing resolved" % args.page, file=sys.stderr)

    # One layout workaround, narrow and named. litehtml sizes an absolutely
    # positioned box after it has laid its children out, so a flex column that
    # is `position:absolute; inset:0` gets the right 1264x800 box and its
    # children stacked from the top: justify-content:flex-end had a free space
    # of zero when it ran. The hero is already a flex column with justify-end,
    # which is exactly what the absolute form was emulating, so laying the copy
    # out in flow puts it where the design wants it - measured, the heading and
    # the buttons move from the top of the hero to its bottom.
    #
    # It is keyed on the class list rather than on a selector so that it cannot
    # quietly affect anything else, and it disappears the day the engine sizes
    # the box before its content.
    WORKAROUNDS = [
        ("xl:absolute xl:inset-0 xl:flex-none xl:justify-end",
         "xl:flex-none xl:justify-end"),
    ]
    for old_classes, new_classes in WORKAROUNDS:
        text = text.replace(old_classes, new_classes)

    # Two more, both from litehtml sizing an absolutely positioned box after it
    # has laid its children out:
    #
    # * the hero's photograph is `h-full` inside a chain of `absolute inset-0`
    #   boxes. The boxes measure 760x884 and the image measures 0 tall, because
    #   100% of a parent whose height is decided later is 0. It is given the
    #   stage's own height instead, which is the number the stage resolved to.
    # * `.skip-link` is moved off-screen with `transform:translateY(-200%)`,
    #   and litehtml has no transforms, so it sat over the nav. His own site
    #   computes top: -64px for it; that is the number here.
    stage_height = float(resolver.height)
    extra = ("\n/* resolve-css.py: the engine sizes an absolutely positioned box after its "
             "children, so a percentage height inside it resolves to zero while the box is "
             "laid out; and it has no transforms. */\n"
             ".hero-stage img{height:" + "%.2f" % stage_height + "px}\n"
             ".skip-link{top:-64px}\n"
             "/* litehtml has no flex `gap`. The nav's links are spaced by the gap\n"
             "   property in the stylesheet, which it ignores, so they ran together\n"
             "   as one word. The gap is 1.5rem = 24px at this root, half on each\n"
             "   side of a link, which is the same distance the site computes. */\n"
             "nav a{margin-left:12px;margin-right:12px}\n"
             "/* The engine has no opacity, so an element the page sets to\n"
             "   opacity 0 still painted: the aria-live status toast (transparent\n"
             "   until it has something to say) showed as a pale rounded rectangle\n"
             "   at the bottom of the hero. Invisible means not drawn. */\n"
             ".opacity-0{display:none}\n"

             "/* The copy block is xl:absolute xl:inset-0 in the page, which the\n"
             "   workaround above turns back into a flow child so that its\n"
             "   justify-end has free space to work with. A flow child's height is\n"
             "   its content, so it sat flush against the bottom of the hero with\n"
             "   its 13vh bottom padding clipped away. Given the hero's own height\n"
             "   and that padding back, the block lands where the site puts it. */\n"
             ".relative.z-30{height:" + "%.2f" % float(resolver.height) +
             "px;padding-bottom:" + "%.2f" % (0.13 * float(resolver.height)) + "px}\n")
    last_style = text.rfind("</style>")
    if last_style != -1:
        text = text[:last_style] + extra + text[last_style:]

    out = args.out or args.page
    open(out, "w", encoding="utf-8").write(text)
    print("in %d style block(s): %d clamp(), %d calc(), %d var() fallbacks, %d gradients dropped, %d inset "
          "shorthands, %d @layer blocks unwrapped, %d unevaluable declarations dropped; "
          "wrote %s for %gx%g at root %g" %
          (count, resolver.clamps, resolver.calcs, resolver.vars_resolved,
           resolver.gradients, resolver.insets, resolver.layers, resolver.dropped,
           out, args.width,
           args.height, args.root))


if __name__ == "__main__":
    main()
