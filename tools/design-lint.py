#!/usr/bin/env python3
"""design-lint.py: the visual guide, checked instead of trusted.

Vendored from the engineering skills archive, `ghimd-design/scripts/design-lint.py`
(skills v1.2), because a lint that lives outside the repository cannot gate the
repository. The archive carries the same file: this copy is the one CI runs, so a
change here is a change there, and a divergence between the two is a fork to
close rather than a difference to live with.

The guide is binding and the tokens are the only source of a value. This tool
finds the places where the code stops following them:

  colour-literal   a colour built outside crates/tokens
  type-size        a type size that is not one of the styles the token crate declares
  spacing-literal  a bare number where a spacing token belongs
  radius-literal   a bare number where a radius token belongs
  scale-drift      docs/visual-guide.md and crates/tokens disagree about the scale
  geometry         a stroke width or a damage margin, classified rather than
                   confused with a layout gap (§2 S11 of the guide)

The allowed values are read from the tree, not written down here: the spacing
and radius vocabularies come from crates/tokens/src/tokens.rs, the type scale
from the Style enum in crates/tokens/src/text.rs. A guide that drifts from the
code then shows up as a finding rather than as a rule that quietly stops
matching.

    design-lint.py --repo /workspace/ghimd
    design-lint.py --repo /workspace/ghimd --rule colour-literal --json
    design-lint.py --repo /workspace/ghimd --strict      # exit 1 on any error

Severities: `error` is a rule broken; `review` is a number that needs a reason
written next to it. A lint that reports only errors it is sure of is worth more
than one that reports everything and is ignored.
"""

import argparse
import json
import os
import re
import sys

SKIP_DIRS = {".git", "target", "build", "node_modules", "tests"}


def rust_files(repo):
    for root, dirs, files in os.walk(repo):
        dirs[:] = [d for d in dirs if d not in SKIP_DIRS]
        for name in files:
            if name.endswith(".rs"):
                yield os.path.join(root, name)


def read(path):
    with open(path, errors="replace") as f:
        return f.read()


def vocabularies(repo):
    """The spacing, radius and type vocabularies, read from the token crate."""
    tokens = read(os.path.join(repo, "crates", "tokens", "src", "tokens.rs"))
    text = read(os.path.join(repo, "crates", "tokens", "src", "text.rs"))

    space = set()
    block = re.search(r"pub mod space \{(.*?)\n\}", tokens, re.S)
    if block:
        unit = 1
        m = re.search(r"const UNIT: i32 = (\d+)", block.group(1))
        if m:
            unit = int(m.group(1))
        for m in re.finditer(r"pub const \w+: i32 = ([^;]+);", block.group(1)):
            expr = m.group(1)
            if "UNIT" in expr:
                space.add(unit * int(expr.split("*")[1].strip()))
            elif expr.strip().isdigit():
                space.add(int(expr.strip()))

    radius = set()
    block = re.search(r"pub mod radius \{(.*?)\n\}", tokens, re.S)
    if block:
        for m in re.finditer(r"pub const \w+: i32 = (\d+);", block.group(1)):
            radius.add(int(m.group(1)))

    styles = re.findall(r"^\s{4}(Sans\d+|Mono\d+),", text, re.M)
    typography = {}
    block = re.search(r"pub mod typography \{(.*?)\n\}", tokens, re.S)
    if block:
        for m in re.finditer(r"pub const (\w+): Style = Style::(\w+);", block.group(1)):
            typography[m.group(1)] = m.group(2)

    return {"space": space, "radius": radius, "styles": set(styles), "typography": typography}


def guide_styles(repo):
    """The styles the visual guide's type table lists.

    Scoped to the type section: the guide has other tables with other uppercase
    tokens (curves, materials), and reading all of them makes the check useless.
    """
    path = os.path.join(repo, "docs", "visual-guide.md")
    if not os.path.exists(path):
        return set()
    text = read(path)
    section = re.search(r"^##\s*1\s+Type\s*$(.*?)(?=^##\s)", text, re.M | re.S)
    if not section:
        return set()
    found = set()
    for line in section.group(1).splitlines():
        if line.startswith("|"):
            first = line.split("|")[1]
            for name in re.findall(r"`([A-Z][A-Z_]+)`", first):
                found.add(name)
    return found


LITERAL = re.compile(r"^(?:0x[0-9a-fA-F]+|\d+)$")


def colour_arguments(lines, start, open_at):
    """The arguments of a call that may span lines, as written."""
    text = "\n".join(lines[start:start + 12])
    depth, args, current = 0, [], ""
    for ch in text[open_at:]:
        if ch == "(":
            depth += 1
            if depth == 1:
                continue
        elif ch == ")":
            depth -= 1
            if depth == 0:
                args.append(current.strip())
                return args
        elif ch == "," and depth == 1:
            args.append(current.strip())
            current = ""
            continue
        current += ch
    return args


def check_colour(repo, path, lines):
    """A literal colour belongs in crates/tokens.

    A colour derived from another colour is not a literal, and glass is built
    from exactly those: the face comes from the backdrop per pixel. So the rule
    is about numbers typed in, not about every Color value that exists.
    """
    out = []
    if os.path.join("crates", "tokens", "src") in path:
        return out
    if os.path.join("crates", "abi", "src", "color.rs") in path:
        return out
    for number, line in enumerate(lines):
        m = re.search(r"Color::r?gba?\s*\(", line)
        if not m:
            continue
        args = colour_arguments(lines, number, m.end() - 1)
        if args and all(LITERAL.match(a.replace("_", "")) for a in args if a):
            out.append((number + 1, "a literal colour (%s) belongs in crates/tokens" % ", ".join(args),
                        line.strip()))
    return out


def check_type(repo, path, lines, vocab):
    out = []
    for number, line in enumerate(lines, 1):
        for name in re.findall(r"\b(Sans\d+|Mono\d+)\b", line):
            if name not in vocab["styles"] and not os.path.join("crates", "tokens", "src") in path:
                out.append((number, "type size %s is not in the scale" % name, line.strip()))
        m = re.search(r"\b(?:size|px)\s*[:=]\s*(\d+)\b", line)
        if m and os.path.join("crates", "tokens", "src") not in path:
            out.append((number, "a literal type size (%s) where a Style belongs" % m.group(1), line.strip()))
    return out


SPACING_CALLS = re.compile(r"\b(inset|padding|gap|margin|offset|space)\s*\(\s*(-?\d+)\s*[,)]")
RADIUS_CALLS = re.compile(r"\b(?:radius|squircle)\s*\(\s*(?:[^,()]+,\s*)?(-?\d+)\s*[,)]")


def check_spacing(repo, path, lines, vocab):
    out = []
    if os.path.join("crates", "tokens", "src") in path:
        return out
    for number, line in enumerate(lines, 1):
        for m in SPACING_CALLS.finditer(line):
            value = int(m.group(2))
            if abs(value) in vocab["space"]:
                continue
            out.append((number, "%s(%d) is off the spacing grid (%s)" % (
                m.group(1), value, ", ".join(str(v) for v in sorted(vocab["space"]))), line.strip()))
        for m in RADIUS_CALLS.finditer(line):
            value = int(m.group(1))
            if value in vocab["radius"] or value == 999:
                continue
            out.append((number, "radius %d is not in the vocabulary (%s)" % (
                value, ", ".join(str(v) for v in sorted(vocab["radius"]))), line.strip()))
    return out


GEOMETRY_CALL = re.compile(r"\b(inset|offset|padding|gap|margin)\s*\(\s*(-?)\s*(\w+)::(\w+)\s*[,)]")
GEOMETRY_MODULES = {"stroke", "damage"}


def module_aliases(text):
    """The names a file gives the token modules, so `damage as damage_margin`
    is still recognised as the damage class at the call site.

    Both forms are read, and the braced one may span lines: a file whose imports
    are wrapped is the normal case here, and a one-line pattern missed exactly
    the file that aliased the module to avoid a name clash.
    """
    aliases = {}
    for m in re.finditer(r"use\s+[\w:]*tokens[\w:]*::\{([^}]*)\};", text, re.S):
        for part in m.group(1).split(","):
            part = part.strip()
            if not part:
                continue
            bits = re.match(r"(\w+)(?:\s+as\s+(\w+))?$", part)
            if bits:
                aliases[bits.group(2) or bits.group(1)] = bits.group(1)
    for m in re.finditer(r"use\s+[\w:]*tokens[\w:]*::(\w+)(?:\s+as\s+(\w+))?;", text):
        aliases[m.group(2) or m.group(1)] = m.group(1)
    return aliases


def check_geometry(path, text):
    """A stroke or a damage margin is geometry, and it is not a gap.

    Reported so the classification is visible: the guide has three classes of
    number (§2 S11) and a reader of the lint output should be able to see which
    class a call site belongs to without opening the token crate. A geometry
    token in a padding or a gap is the mistake the classes exist to prevent, and
    that one is a review finding rather than a note.
    """
    out = []
    if os.path.join("crates", "tokens", "src") in path:
        return out
    aliases = module_aliases(text)
    for number, line in enumerate(text.splitlines(), 1):
        for m in GEOMETRY_CALL.finditer(line):
            call, sign, module, name = m.groups()
            canonical = aliases.get(module, module)
            klass = canonical if canonical in GEOMETRY_MODULES else (
                "layout" if canonical == "space" else "other")
            where = "%s(%s%s::%s)" % (call, sign, module, name)
            if klass in GEOMETRY_MODULES and call in ("padding", "gap", "margin"):
                out.append((number, "review",
                            "%s puts %s geometry in a layout position (§2 S12)" % (where, klass),
                            line.strip()))
            elif klass in GEOMETRY_MODULES:
                out.append((number, "info", "%s is %s geometry" % (where, klass), line.strip()))
    return out


def check_scale_drift(repo, vocab):
    guide = guide_styles(repo)
    typography = set(vocab["typography"])
    if not guide or not typography:
        return []
    missing = sorted(typography - guide)
    extra = sorted(guide - typography)
    if not missing and not extra:
        return []
    detail = []
    if missing:
        detail.append("the code declares %s" % ", ".join(missing))
    if extra:
        detail.append("the guide lists %s" % ", ".join(extra))
    return [(0, "docs/visual-guide.md and crates/tokens disagree: " + "; ".join(detail),
             "type scale: %d in code, %d in the guide" % (len(typography), len(guide)))]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--repo", required=True)
    p.add_argument("--rule", default="", help="only this rule")
    p.add_argument("--json", action="store_true")
    p.add_argument("--strict", action="store_true", help="exit 1 when there is any error")
    p.add_argument("--ignore", default="", help="comma-separated rules not to report, for a rule the "
                                               "tree is not ready for yet (for example scale-drift while "
                                               "the guide is being decided)")
    args = p.parse_args()

    vocab = vocabularies(args.repo)
    findings = []
    ignored = {r.strip() for r in args.ignore.split(",") if r.strip()}

    for path in sorted(rust_files(args.repo)):
        rel = os.path.relpath(path, args.repo)
        lines = read(path).splitlines()
        for rule, fn in (
            ("colour-literal", lambda p, l: check_colour(args.repo, p, l)),
            ("type-size", lambda p, l: check_type(args.repo, p, l, vocab)),
            ("spacing-literal", lambda p, l: check_spacing(args.repo, p, l, vocab)),
        ):
            if args.rule and args.rule != rule:
                continue
            for number, message, text in fn(path, lines):
                findings.append({"rule": rule, "file": rel, "line": number, "message": message, "text": text})

    geometry = []
    if not args.rule or args.rule == "geometry":
        for path in sorted(rust_files(args.repo)):
            rel = os.path.relpath(path, args.repo)
            for number, severity, message, text in check_geometry(path, read(path)):
                geometry.append({"rule": "geometry", "severity": severity, "file": rel,
                                 "line": number, "message": message, "text": text})
        geometry = [f for f in geometry if f["rule"] not in ignored]

    if not args.rule or args.rule == "scale-drift":
        for number, message, text in check_scale_drift(args.repo, vocab):
            findings.append({"rule": "scale-drift", "file": "docs/visual-guide.md",
                             "line": number, "message": message, "text": text})

    findings = [f for f in findings if f["rule"] not in ignored]

    if args.json:
        print(json.dumps({"findings": findings, "count": len(findings), "geometry": geometry,
                          "vocabulary": {k: sorted(v) for k, v in vocab.items() if isinstance(v, set)}},
                         indent=2))
    else:
        print("vocabulary read from the tree: space %s, radius %s, styles %s" % (
            sorted(vocab["space"]), sorted(vocab["radius"]), sorted(vocab["styles"])))
        print()
        by_rule = {}
        for f in findings:
            by_rule.setdefault(f["rule"], []).append(f)
        for rule in ("scale-drift", "colour-literal", "type-size", "spacing-literal"):
            items = by_rule.get(rule, [])
            severity = "error" if rule in ("scale-drift", "colour-literal", "type-size") else "review"
            print("%s (%s): %d" % (rule, severity, len(items)))
            for f in items[:40]:
                where = "%s:%s" % (f["file"], f["line"]) if f["line"] else f["file"]
                print("  %-34s %s" % (where, f["message"]))
                if f["text"]:
                    print("      %s" % f["text"][:110])
            if len(items) > 40:
                print("  ... %d more" % (len(items) - 40))
            print()
        misused = [g for g in geometry if g["severity"] == "review"]
        classified = [g for g in geometry if g["severity"] == "info"]
        print("geometry (info): %d classified, %d misplaced" % (len(classified), len(misused)))
        for g in classified:
            print("  %-34s %s" % ("%s:%s" % (g["file"], g["line"]), g["message"]))
        for g in misused:
            print("  %-34s %s" % ("%s:%s" % (g["file"], g["line"]), g["message"]))
            print("      %s" % g["text"][:110])
        print()

        errors = sum(len(by_rule.get(r, [])) for r in ("scale-drift", "colour-literal", "type-size"))
        reviews = len(by_rule.get("spacing-literal", [])) + len(misused)
        print("%d error(s), %d to review" % (errors, reviews))

    errors = any(f["rule"] in ("scale-drift", "colour-literal", "type-size") for f in findings)
    if args.strict and errors:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
