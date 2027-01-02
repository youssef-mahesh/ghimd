# Patches applied to vendored code

The patches below, all against **litehtml v0.10**, commit
`9bc84b8b8d15a4e50f18b327aa30955048b441c2`. They are applied by
`prog/browser/build.rs` to a copy of the tree in the build directory, so the
vendored tree in this repository stays byte-for-byte upstream and a reader can
diff what we changed against what upstream shipped.

Why any patch at all: this target has no C++ runtime. There is no libstdc++, no
libgcc_eh and no unwinder, so RTTI (`dynamic_cast`, `typeid`) and exceptions
cannot be linked, and g++ refuses to compile a translation unit that uses either
when they are switched off.

| patch | file | what it does | can it change behaviour? |
| --- | --- | --- | --- |
| `0001-litehtml-without-rtti.patch` | `src/html_tag.cpp` | replaces the `dynamic_cast<html_tag*>` in `get_custom_property` with a tag-name test | **yes** - it is covered by a test (below) |
| `0002-litehtml-dump-without-typeid.patch` | `src/render_item.cpp` | replaces `typeid(*this).name()` in the debug-only `render_item::dump` with the literal `render_item` | no: nothing in layout or painting calls `dump` |
| `0003-box-shadow.patch` | `src/style.cpp`, `src/css_properties.cpp`, `include/litehtml/*.h`, `src/html_tag.cpp` | carries `box-shadow` through as text and calls `draw_box_shadow` before and after the background | **yes** - the port draws it; proved by `prog/browser/page/box-shadow-probe.html` |
| `0004-clip-path.patch` | `src/style.cpp`, `src/css_properties.cpp`, `include/litehtml/*.h`, `src/html_tag.cpp`, `src/render_item.cpp` | carries `clip-path` through as text and pushes it around the element's own background and borders and around its children | **yes** - the port clips to it; proved by `prog/browser/page/clip-path-probe.html` |
| `0005-mask-image.patch` | `src/style.cpp`, `src/css_properties.cpp`, `include/litehtml/*.h` | carries `mask-image` through as text so a mask written in a class rule reaches the port | **yes** - the port folds it into the image; proved by `prog/browser/page/mask-class-probe.html` |
| `0007-filter.patch` | `src/style.cpp`, `src/css_properties.cpp`, `include/litehtml/*.h` | carries `filter` through as text so `blur()` and `drop-shadow()` reach the port from a class rule | **no** - the port parses it; inert until the filter path lands, proved by `prog/browser/page/filter-probe.html` |
| `0008-filter-group.patch` | `src/html_tag.cpp`, `src/render_item.cpp`, `include/litehtml/*.h` | one predicate, `needs_layer`, so a group opens for opacity **or** a filter and closes from the same condition in all three places | **yes** - a filtered element gets a layer; proved by `prog/browser/page/filter-probe.html` |
| `0009-direction.patch` | `src/el_text.cpp`, `src/style.cpp`, `src/css_properties.cpp`, `include/litehtml/*.h` | carries `direction` and the `dir` attribute, and tells the container which direction each text run is in through `set_text_direction` | **yes** - the port needs the paragraph level for UAX#9; proved by `prog/browser/page/bidi-probe.html` |
| `0010-line-bidi.patch` | `src/line_box.cpp`, `include/litehtml/line_box.h`, `include/litehtml/document_container.h` | reorders a finished line's items through `bidi_order`, keeping each item's element, font and colour - the only place the whole line exists | **yes** - proved by `prog/browser/page/bidi-probe.html` |
| `0011-layer-and-supports.patch` | `src/stylesheet.cpp`, `include/litehtml/html.h` | parses `@layer` blocks (before the sheet's unlayered rules) and answers `@supports` by testing each declaration against litehtml's own style block, instead of discarding both at-rules with their whole block | **yes** - 417 rules of a real page arrive that used to be dropped; see `docs/measurements/css-layers.md` |
| `0012-abspos-probe.patch` | `src/render_item.cpp` | prints the containing block each positioned box was resolved against, its owner's box, and whether the box's own offsets arrived or are still auto | no: it prints, it does not decide - it found that `inset-0` sets no offsets while `bottom-0` does; see `docs/measurements/css-layers.md` |
| `0013-logical-insets.patch` | `src/style.cpp`, `include/litehtml/style.h` | expands `inset`, `inset-inline`, `inset-block` and the four logical longhands to the physical offsets at declaration time | **yes** - the hero's dissolve goes from 0 to 310 px tall and the hero itself from 0 to 884 px wide; assumes horizontal-tb and LTR, wrong for RTL until resolved per element |
| `0014-calc-min-max-viewport-units.patch` | `src/css_length.cpp` | evaluates calc() with + - * / and min()/max()/clamp() into one css_length, and aliases svh/lvh/dvh to vh (and the vw, vmin, vmax families) | **yes** - the hero's stage goes from 0 to 800 px tall, 100svh at a 1280x800 viewport; one unit only, so mixed-unit sums are refused and printed |
| `0006-opacity.patch` | `src/style.cpp`, `src/css_properties.cpp`, `include/litehtml/*.h`, `src/html_tag.cpp`, `src/render_item.cpp` | carries `opacity` through as text and opens one group before the element draws and closes it after its children have | **yes** - the port composites it in an offscreen layer; proved by `prog/browser/page/layer-probe.html` |

## The one file not compiled, and why

`src/encodings.cpp` is left out of the build. It is litehtml's charset prescan:
it detects the encoding of a byte stream, and it aborts the prescan by throwing
an exception. This program never hands litehtml a byte stream - Lexbor parses
the HTML and the document is built from Lexbor's DOM - so the prescan is dead
code here, and compiling it would mean carrying an exception mechanism this
target does not have.

`src/gumbo/` is likewise not compiled: gumbo is litehtml's own HTML parser, and
Lexbor replaces it. `src/document.cpp` still includes gumbo's header, which is
why the include path carries `src/gumbo/include`.

## The test the first patch needs

A page that sets a custom property on a grandparent and reads it on a
grandchild, asserting that the inherited value arrives. If the tag-name test is
wrong, the value does not arrive and the test fails.
