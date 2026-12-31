# ADR 0005: the browser is built from permissive parts, and NetSurf's engine is not one of them

- **Status:** accepted
- **Date:** 31 December 2026
- **Decision owner:** Youssef Mahesh (copyright holder)
- **Applies to:** `youssef-mahesh/ghimd` (the browser program), and `youssef-mahesh/lubb`
  in the one respect that matters: nothing GPL enters either tree.
- **Supersedes:** nothing. ADR 0001 makes both repositories MIT; this records what
  the seventh stage may be built from, which ADR 0001 left open.
- **Mirrored:** this file exists, identical, in both repositories
  (`ghimd/docs/adr/0005-permissive-browser.md` and `lubb/docs/adr/0005-permissive-browser.md`).

## Context

Stage 7 is a browser: an HTML document fetched over the network, laid out, and
painted into a window on the desktop, with the platform layer underneath reading
the machine and picking its own path as it does for every other device.

The obvious way to get one is to port NetSurf. NetSurf is small, it is designed
for exactly this kind of machine, and its own libraries are MIT. Its core engine
is not: `COPYING` in the NetSurf tree is the GNU General Public License version 2
with an OpenSSL exception. Linking NetSurf's engine into Ghimd would make Ghimd a
derivative work of a GPL program, and the licence of this project would have to
change with it. That is a decision about the project's licence, so it was put to
Youssef rather than made for him, with the cost of each option in front of him.

He answered on 31 December 2026: **"شوف افضل حاجه ايه واعملها"** - look at what
is best and do it. The option that keeps the repository MIT and still gets a real
engine is the one below, and it is the one taken.

## Decision

The renderer is **litehtml**, the HTML parser is **Lexbor**, and NetSurf's
permissive libraries are used where they earn their place. Nothing GPL-licensed
is linked, vendored or copied into either repository.

What each part is, read from its own licence file on the day it was pinned, not
from a package index:

| Part | Version | Commit | Licence | Licence file read |
| --- | --- | --- | --- | --- |
| litehtml | v0.10 | `9bc84b8b8d15a4e50f18b327aa30955048b441c2` | BSD-3-Clause, Copyright (c) 2013 Yuri Kobets (tordex) | `LICENSE` |
| Lexbor | v3.0.1 | `7e278c0188489bfce6b71ced0cc900cbb31e6244` | Apache-2.0, Copyright 2018-2020 Alexander Borisov | `LICENSE`, `NOTICE` |
| NetSurf `libhubbub` | per use | per use | MIT | `COPYING` |
| NetSurf `libcss` | per use | per use | MIT | `COPYING` |
| NetSurf `libdom` | per use | per use | MIT | `COPYING` |
| NetSurf `libparserutils` | per use | per use | MIT | `COPYING` |
| NetSurf `libwapcaplet` | per use | per use | MIT | `COPYING` |

NetSurf's own `COPYING` was read to establish the negative: the browser engine
is GPL-2.0 with an OpenSSL exception, and the five libraries above carry MIT text
in their own `COPYING` files. Only the MIT ones are eligible.

### What this costs

litehtml is C++ and needs a container for the document, an allocator, and a
renderer callback; Lexbor is C and parses HTML5 and CSS. Neither is a browser:
the history, the cache, the fetch, the URL handling and the painting are ours,
and NetSurf's MIT libraries are what fill the parser and CSS gaps if litehtml's
own CSS turns out to be too thin. That is more work than porting NetSurf. It is
the price of keeping the licence, and it was chosen with the price known.

## Consequences

1. **No GPL anywhere.** This is checked, not trusted: `tools/check-licences.sh`
   fails the build when a GPL, LGPL or AGPL identifier appears in a dependency
   manifest, a vendored licence file or a copied source header. It is the same
   shape as `check-no-bypass`: the rule protects itself rather than depending on
   somebody remembering it.
2. **Attribution travels with the code.** `NOTICE` in `ghimd` carries litehtml's
   BSD copyright line and Lexbor's Apache NOTICE, and the vendored trees keep
   their own licence files untouched. ADR 0001's rule stands: no
   licence-required notice is ever removed.
3. **Pinned, not tracked.** Both are vendored at the commits above and fetched by
   a recorded command (`vendor/README.md`). A moving upstream is not a dependency;
   a commit is.
4. **Gumbo is in the tree for a proof, not for the long run.** litehtml v0.10
   has one way in from a document - `document::createFromString` - and it is
   built on gumbo, litehtml's own HTML parser, vendored inside its tree at
   `src/gumbo` (Apache-2.0, Google). Gumbo is permissive, so nothing about the
   licence changes by compiling it. It is also archived upstream: Google stopped
   work on it years ago. That is no reason to refuse it for a proof and every
   reason not to settle on it. Once a page is laid out and painted, the decision
   to revisit is a public `document::createFromDOM` that takes the root element
   built through the container, at which point Lexbor - maintained, and already
   parsing on this target with a proved DOM - becomes the parser litehtml eats
   and gumbo leaves the tree.

5. **The fallback is named.** If litehtml's C++ turns out to be unworkable on the
   target - no exceptions, no RTTI, no heap worth the name - the next option is
   NetSurf's MIT libraries only, with our own layout engine on top of them. That
   is option 3, and it is a fallback, not a preference.

## Sources

- https://github.com/litehtml/litehtml - `LICENSE` (BSD-3-Clause), tag `v0.10`.
- https://github.com/lexbor/lexbor - `LICENSE` (Apache-2.0), `NOTICE`, tag `v3.0.1`.
- https://git.netsurf-browser.org/netsurf.git - `COPYING` (GPL-2.0 with an
  OpenSSL exception) for the engine; the `COPYING` of `libhubbub`, `libcss`,
  `libdom`, `libparserutils` and `libwapcaplet` (MIT) for the libraries.

## Route 2 evidence, measured on his page (31 December 2026)

The proof of concept is litehtml v0.10 with Lexbor parsing. It lays out and
paints a real page now - 8,523 px, text at the right sizes, three WebP
photographs decoded and blitted - but the page it paints is not his page, and
every gap below is a number from a boot rather than an opinion.

What the stylesheet needed before the engine could read it at all, all fixed in
`tools/resolve-css.py` rather than in the vendored tree:

| construct | what litehtml v0.10 did | what it cost |
| --- | --- | --- |
| `@layer utilities{...}` (Tailwind v4 wraps every utility) | dropped the whole block | `hidden`, `absolute` and `w-full` did nothing; both hero stages painted, the document was 6,588 px of stacked words |
| `max(100svh, var(--vhpx,0px))` on the hero | parsed neither form; the failed declaration still won the cascade | the hero was 211 px tall instead of 800 |
| `inset:0` | `inset` is absent from the property table, so an absolutely positioned box had no offsets | every `absolute inset-0` box was 0x0 |
| `calc(var(--spacing)*-8)` | no var(), no calc() | every Tailwind spacing utility was missing |
| `@media (width>=1024px)` | the range syntax is not parsed | breakpoint rules never applied |

With those resolved, the hero is 800 px, the background layer 1280x800, the
header 64, the document 7,503.

What is still wrong is layout, and it is not a parsing problem:

- The hero's copy block (`position:absolute; inset:0` inside a
  `display:flex; flex-direction:column` section, with `flex-1` and `w-full`)
  does not appear in the render tree at all. Its siblings - the absolutely
  positioned dissolve layer - do, and measure 800x1264. So a flex child that is
  absolutely positioned is dropped, not mis-sized.
- `h-full` inside an absolutely positioned box with auto height resolves to 0,
  which is correct CSS and wrong for this page: the height has to come from the
  inset it no longer has.

That is the shape of the argument for route 2: the engine is good enough to
paint a page and not good enough to paint *this* page without a preprocessor
that rewrites a modern stylesheet into a 2015 one, and the next gap is flex
layout rather than a property table entry. It does not settle the question - the
preprocessor has got this far in an afternoon - but it is the evidence, with the
numbers, and the next step is the flex child.
