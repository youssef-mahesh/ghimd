# Patches applied to vendored code

Two patches, both against **litehtml v0.10**, commit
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
