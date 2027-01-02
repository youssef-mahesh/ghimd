# The CSS patches, in order

`vendor/litehtml` is litehtml v0.10 (`9bc84b8`) and is not edited in place: every
change to it is a numbered patch under `vendor/patches/`, applied in order by
`prog/browser/build.rs`. This table exists so the next person does not have to
read fifteen headers to find out what the engine now does and where it is only
approximating the web. The header of each patch is the record; this is the map.

Written 2 Jan 2027.

| patch | what it adds | what it approximates |
| --- | --- | --- |
| 0001 | builds without RTTI: `html_tag`'s parent test no longer asks through `dynamic_cast` | nothing - same answers, different mechanism |
| 0002 | `render_item::dump()` without `typeid` | nothing; debug-only path |
| 0003 | `box-shadow` carried to the port, which blurs and draws it | one shadow per element, no inset, blur is a box blur |
| 0004 | `clip-path` carried to the port | `inset()` and `circle()` shapes only |
| 0005 | `mask-image` carried to the port | a mask is a per-pixel multiply, no luminance mode |
| 0006 | `opacity` carried to the port, element drawn as its own group | a group, not a full stacking context |
| 0007 | `filter` carried to the port as text | `blur()` and `brightness()` only |
| 0008 | a filtered element gets its own group, like a translucent one | one group per element, no filter chains |
| 0009 | `direction` property and `dir` attribute, inherited | no `unicode-bidi: isolate` |
| 0010 | line order decided once per line, over the whole line | UBA subset: LTR/RTL runs, no bracket pairs |
| 0011 | `@layer` and `@supports`: nested blocks parse, layered rules keep their layer, `@supports` is evaluated | `@supports` answers from the engine's own property table, so it is exactly as good as that table |
| 0012 | instrument: prints the containing block every positioned box resolved against | instrument only, no behaviour change |
| 0013 | logical insets and sizes (`inset-*`, `inset-x-*`, `end-0`, `start-0`, `ms-*`, `me-*`) | `direction` decides the mapping; no writing modes |
| 0014 | `calc()` with `min()`, `max()`, `clamp()` over its operands, and `svh/dvh/lvh/svw/lvw/dvw` as `vh/vw` | a calc collapses to one unit; `calc(100% - 150px)` is refused and printed. `svh/dvh/lvh` are `vh` because there is no address bar to hide. With no JavaScript `--vhpx` is `0px`, so `max(100svh, var(--vhpx,0px))` resolves to the viewport unit every time |
| 0015 | `rem` and `vw/vh/vmin/vmax` become px at the point a token becomes a value; viewport handed in by the port via `set_unit_viewport`; a bare `clamp()`/`min()`/`max()` reaches the evaluator | `rem` is 16 px (the engine's own default root size; there is no root element to ask). `em` is deliberately not resolved: it needs the element's own font size. `calc(2.5rem,env(...))` and `calc(10*-1)` are refused and printed |

## Reading the table

The approximations are the part that matters. Each one is named in its patch
header, and the ones that can silently change a layout - the `vh` alias, `rem`
at 16 px, a calc that refuses a mixed unit - are also printed by the engine when
they decide something, so a layout that looks wrong can be traced to a decision
rather than to a mystery.
