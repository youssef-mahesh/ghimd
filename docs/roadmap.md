# The roadmap, and how far away the end of it is

The destination the user named: a browser that runs everything, the way Brave
does. This file writes the ladder down so that the next step is never mistaken
for the whole thing, and so that the distance is written down honestly at the
same time.

## The ladder

1. **A page rendered correctly.** Where we are. As of 31 December 2026 his own
   site lays out and paints on the machine: 7,503 px tall, his photograph
   decoded from the WebP his site serves, the heading at its real size, the nav
   where his nav is. What is left on this rung is detail: the full-bleed
   background, flex gaps, transforms.
2. **JavaScript.** The piece that turns "renders" into "works". QuickJS is MIT,
   small, and freestanding-friendly; the licence and the target are to be
   checked from its own source before anything is vendored, the way litehtml,
   Lexbor and libwebp were.
3. **TLS**, so that HTTPS pages open at all. Today the page is fetched by hand
   and travels with the program; a browser without TLS is a browser for
   nothing but plain HTTP.
4. **Images and video.** WebP is done (libwebp, decoder side). The rest of what
   pages serve, and then moving pictures.
5. **Content blocking**, which is Brave's actual feature and the easiest item on
   this list: a filter list and a URL matcher, no rendering involved.

## How far away it is, in plain words

Brave is Chromium. Blink is twenty years old and has thousands of contributors
and a compliance test suite that no small engine passes in full. Ladybird has a
funded team and is still alpha. An independent engine that runs everything - the
whole web, not one site - is a project measured in years, not in stages. The
honest statement is that rungs 1 and 2 are reachable in this project's current
shape, rung 3 is a library choice and a socket, rungs 4 and 5 are each a
season's work, and "runs everything" is the direction, not a date.

That is not a reason not to build it. It is the reason the ladder is written
down: so that the page that renders today is understood as the first rung and
not as the building.

## The engine question, answered

The question was whether litehtml stays for the long run, or whether it keeps
parsing and painting while a purpose-built layout engine does layout.

What the last two days measured, on his page, in litehtml v0.10:

| gap | cost on his page |
| --- | --- |
| no `@layer` | the entire Tailwind utility set silently dropped |
| no `calc()`, no `var()`, no `max()`/`min()` | the hero lost its height; every spacing utility vanished |
| no `inset` in the property table | every `absolute inset-0` box was 0x0 |
| no logical properties (`padding-inline`, `ms-auto`) | the header ran flush to both edges |
| no `gap` | the nav's links have no spacing |
| no transforms | the skip link sat on top of the nav |
| absolute boxes sized after their children | `100%` heights inside them are 0, and a flex column with `justify-end` stacks from the top |

Read the three engines, as the user's rule says, and the shape is clear:

- **Blitz** does not write layout. It takes Stylo for CSS, Taffy for layout and
  Vello for paint, and its own code is the wiring between them.
- **Taffy** is a tested flexbox and grid implementation in Rust, MIT, and it is
  what Servo, Bevy, Zed, Slint and Blitz lay out with.
- **Soie** is the proof that a small C engine can do this: WHATWG HTML parsing
  passing html5lib's tree-construction tests, CSS parsing and cascade passing
  css-parsing-tests including Color 4, block/inline/tables/flexbox/grid layout.
  It is read for approach only - its licence is not ours to take.

So the answer is yes, and it is a stage of its own rather than a patch: litehtml
keeps parsing, style and painting, and layout moves to Taffy, which means
building a Taffy tree from the computed styles, running it, and mapping the
results back onto litehtml's render items. That is days to weeks, not an
afternoon, and it needs its own ADR before any of it is written.

It is not today's work, and the reason is measured rather than sentimental: the
page paints now, and what separates it from his site is a handful of
preprocessor lines (a gap fallback, the full-bleed layer), not a layout engine.
The swap is scheduled for after stage 7 closes, with the gap list above as its
justification.
