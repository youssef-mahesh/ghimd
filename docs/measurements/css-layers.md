# The 464 rules the engine never received

His page laid out with the right text and none of its own styling. The
stylesheet arrived, its 54948 bytes were counted, and the box report showed a
hero 1264 px wide where the page asks for 62%. This is what the stylesheet
contained, what the engine did with it, and the patch that closed the gap.
Written 2 Jan 2027, against `fdb1886` (kernel) and `016ff83` (this tree).

## What the page asks for

`https://youssef-mahesh.pages.dev/assets/index-tsXfQB1G.css`, fetched 2 Jan 2027:
54948 bytes, 670 rules. A Tailwind v4 build, so it is written in cascade layers:

| block | offset | bytes |
| --- | --- | --- |
| `@layer properties{` | 66..1831 | 1765 |
| `@layer theme{` | 1832..3204 | 1372 |
| `@layer base{` | 3205..7495 | 4290 |
| `@layer components;` | 7496 | statement |
| `@layer utilities{` | 7514..36323 | 28809 |

464 of the 670 rules sit inside those blocks. `.w-\[62\%\]{width:62%}` is at
offset 10942, inside `utilities`. `.hero-stage{height:calc(100vh *
var(--stage-pct,.95)); ...}` is at 39466, outside every layer, which is why its
height is a separate fault from this one.

## What the engine did with it

`vendor/litehtml/src/stylesheet.cpp` handled `@media` and `@import` and nothing
else; every other at-rule reached `css_parse_error("unrecognized rule @...")` and
its entire block was discarded. The file said so in a comment: "`layer` and
`supports` are not supported". So the engine received a stylesheet whose rules it
had all thrown away, and the page laid out as if no stylesheet had arrived.

The selector matcher was suspected first and cleared. A boot printing each
selector's parsed parts beside the element's own interned class ids:

```
selector: .w-\[62\%\] parsed 1 tag 310 attrs 1 type 0 name id 383 name [w-[62%]] media 1 matched 1
selector: .xl\:w-\[70\%\] parsed 1 tag 310 attrs 1 type 0 name id 385 name [xl:w-[70%]] media 1 matched 1
selector: .hero-stage parsed 1 tag 310 attrs 1 type 0 name id 379 name [hero-stage] media 1 matched 2
element: class [hero-stage pointer-events-none absolute bottom-0 end-0 z-0 w-[62%] select-none overflow-hidden xl:w-[70%]]
element: token ids  379 322 334 380 381 382 383 384 338 385
```

383 is in the element's token list and is the id the selector holds. Both sides
agree and the element is found, so no patch to the matcher was warranted.

## The patch, and what it bought

`vendor/patches/0011-layer-and-supports.patch` parses `@layer` blocks (before the
sheet's unlayered rules, so unlayered rules still win the tie), answers
`@supports` by testing each declaration against litehtml's own style block, and
counts all of it. Before and after, same page, same boot recipe, `no-selftests`:

| | before | after |
| --- | --- | --- |
| rules inside layers parsed | 0 | 417 |
| rules parsed in the sheet | 682 minus the layer rules | 682 |
| rules dropped for an invalid selector | not counted | 45 |
| `@supports` answered true / false | 0 / 0 | 1 / 3 |
| document height | 8371 px | 6274 px |

417, not 464: the 464 is a count of `{...}` blocks in the text, which includes
at-rule blocks and rules whose selector this engine rejects. The three
`@supports` answered false are recorded with their text, so the answer can be
argued with:

```
at-rules: answered false [ (((-webkit-hyphens:none)) and (not (margin-trim:block))) or ((-moz-orient:inline) and (not (color:rgb(from red r g b))))]
at-rules: answered false [ (color:color-mix(in lab, red, red))]
at-rules: answered false [ (color:color-mix(in lab, red, red))]
```

## What is still wrong, measured

The hero is not 62% wide yet, and the reason is no longer the stylesheet. Its
computed width is 70% - `xl:w-[70%]` wins, so the media query and the escape both
work - and its box is 0 px wide because every box between it and the section
resolves to 0. The chain, from the same boot:

```
section.hero-min-h relative flex w-full flex-col justify-end overflow-h  h 310 w 1264
  div.hero-dissolve pointer-events-none absolute inset-0                  h 0   w 1264
    div.absolute inset-0 hidden xl:block                                  h 0   w 0
      div.hero-stage pointer-events-none absolute bottom-0 end-0 z-0 w-[62%]  h 0 w 0
```

`hero-dissolve` takes its width from the insets (1264 = the section's width) and
not its height (0 where `inset-0` asks for 310), and `div.absolute inset-0
hidden xl:block` gets neither. So the next fault is in absolute positioning's
offsets, not in the cascade: a box with `top` and `bottom` set resolves its width
from the insets and its height to zero.
