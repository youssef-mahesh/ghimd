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

## The hero chain, and what the boxes were measured against

The chain from the boot above, with the instrument in
`vendor/patches/0012-abspos-probe.patch`, which prints the containing block each
positioned box was resolved against and whether its own offsets arrived:

```
abspos: cb 1280x800 self 1264x6237 pos 3 top_pre 1 bottom_pre 1 height_pre 0 class pointer-events-none fixed inset-0 z-[9999] h-full w-full opacity-[0.16] mix-blend-overlay
abspos: cb 1264x310 self 1264x310 pos 2 top_pre 1 bottom_pre 1 height_pre 1 class hero-dissolve pointer-events-none absolute inset-0
abspos: cb 1264x0  self 1264x0  pos 2 top_pre 1 bottom_pre 1 height_pre 1 class absolute inset-0 hidden xl:block
abspos: cb 0x0      self 0x0     pos 2 top_pre 1 bottom_pre 0 height_pre 1 class hero-stage pointer-events-none absolute bottom-0 end-0 z-0 w-[62%] select-none overflow-hidden xl:w-[70%]
```

`top_pre 1` means `top` is still auto. Read it against CSS 2.1 10.6.4 case 5 -
height auto with top and bottom both set resolves to containing block height
minus both - and the fault is not in the resolution: the branch is never taken,
because the offsets never arrived. `inset-0` sets nothing while `bottom-0` sets
`bottom`. The containing block is right (1264x310 for the dissolve), and the box
is still 0 tall, so the box report's "0" was the absence of a declaration and not
a computed zero.

Why: litehtml has no `inset` property at all, and the page is a Tailwind v4 build,
which writes the logical shorthands:

```
.inset-0{inset:0}                    .inset-x-0{inset-inline:0}
.end-0{inset-inline-end:calc(var(--spacing) * 0)}    .bottom-0{bottom:0}
```

So the physical longhands work and every logical one is dropped. The next patch is
the inset family - `inset`, `inset-inline`, `inset-block` and the four logical
longhands - expanded to the physical ones at declaration time, with the
horizontal-tb LTR mapping stated as the approximation and the RTL swap named as
what it will get wrong until `direction` is consulted. `.end-0` also needs calc/var,
so that path has to land too before the hero has its width.

## The inset family, and the boxes it moved

`vendor/patches/0013-logical-insets.patch` expands the logical insets to the
physical offsets where a declaration is parsed. Same page, same boot recipe, the
instrument from 0012 on both sides:

| box | before | after |
| --- | --- | --- |
| `section.hero-min-h` | h 310 w 1264 | h 310 w 1264 |
| `div.hero-dissolve` | h 0 w 1264 | h 310 w 1264 |
| `div.absolute inset-0 hidden xl:block` | h 0 w 0 | h 310 w 1264 |
| `div.hero-stage` | h 0 w 0 at y 0 | h 0 w 884 at y 310 |

884 is 70% of 1264, so the hero's width arrives and the percentage resolves against
the right box. It is 70% and not 62% because the viewport is 1280 px wide, which is
`xl:` - the media query and the escaped class both work.

The height is still zero and that is a different fault: `.hero-stage{height:calc(100vh
* var(--stage-pct,.95))}`. Everything inside the hero now measures against 884x0.

The mapping assumes horizontal-tb and left-to-right. It is wrong for right-to-left,
where `inset-inline-start` is the right edge, and the page has an Arabic side. The
patch header says so; fixing it means resolving per element, since a style block is
parsed before any element exists.

## calc(), and the hero's height

`vendor/patches/0014-calc-min-max-viewport-units.patch` evaluates `calc()` with
`+ - * /` and `min()`/`max()`/`clamp()` into one `css_length`, and aliases the
small/large/dynamic viewport units to `vh`/`vw`/`vmin`/`vmax`. Same page, same
boot recipe, 1280x800:

| box | before | after |
| --- | --- | --- |
| `div.hero-stage` | h 0 w 884 at y 310 | **h 800 w 884 at y -489** |
| `section.hero-min-h` | h 310 w 1264 | h 310 w 1264 |
| `div.hero-dissolve` | h 310 w 1264 | h 310 w 1264 |
| the hero's copy block | h 206 w 500 | h 206 w 500 |

800 is `100svh` at that viewport times `--stage-pct`'s value of 1 on the element.
The negative y is right: the box is anchored by `bottom-0` and is taller than the
section it sits in. The height declaration was
`calc(max(100svh, var(--vhpx,0px)) * var(--stage-pct,.95))`; var() substitution
was never at fault, and `--vhpx` has no setter without JavaScript, so the `max()`
resolves to the viewport unit every time.

One unit is the limit: `calc(100% - 150px)` is refused and printed, because a
percentage resolves against a box the parser has not seen and guessing zero is the
fault this front started with.
