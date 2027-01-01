# The offscreen layer

What it is for, what it costs, and the four things queued behind it. Written
before the code, because the four customers have to share one design and three of
them would otherwise be built three different ways.

## What the layer is

Everything this browser paints today goes straight onto the screen, one
primitive at a time: a rectangle, a run of pixels for a gradient, a glyph, an
image pixel. That is why the port can draw a box-shadow as a set of rings and a
clip-path as runs of x per row - each primitive is decided on its own and lands
where it lands.

Three of the CSS features on the list cannot be decided primitive by primitive,
because their effect depends on what the whole subtree drew:

- **opacity** is group compositing. `opacity: 0.5` on a container means the
  container's contents are composited together first and the result is drawn at
  half strength. Applied per primitive it is a different picture: two overlapping
  half-transparent children of a half-transparent parent show the seam where
  they overlap.
- **a blurred shadow** is a blur of the element's own silhouette. Drawn as rings
  it is an approximation whose error was measured at 40 levels against a Gaussian
  (docs/browser-probe notes, box-shadow-probe.html).
- **a filter** is a convolution over the result, and convolution cannot be
  applied to primitives that have not been drawn yet.
- **text inside a mask** is the same problem as opacity: the mask multiplies
  whatever the subtree drew, and the subtree here is text, which this port draws
  as glyphs, not as a shape it can multiply.

So the layer is one thing: a buffer the same size as the region being painted,
which the same paint calls draw into, and which is then composited onto the
screen exactly once with one per-pixel operation.

## What it costs

Measured on this machine, from the boot's own serial line:

- the arena the loader hands a program is 32768 pages of 4 KB, 128 MiB
- the browser has used 2298614 bytes of it (2.2 MiB) before it parses the page
- a full-screen layer at 1280x800 in RGBA is 4096000 bytes, 3.2% of the arena

So one layer is affordable and eight are not.

**The budget, decided before any code, is two limits rather than one number:**

1. **no single layer larger than 8 MiB** - two full-screen layers at 1280x800;
2. **no allocation that would take the browser past a quarter of the arena it
   was actually granted**, measured at the moment of allocation rather than
   assumed from the build machine.

The fraction is the one that makes the code right on hardware it was not
measured on: the same browser on a 128 MiB arena and on a 32 MiB one declines in
the same documented way, and the number comes from what the loader handed over,
not from this machine. A quarter is chosen because a page already uses a few MiB
for its DOM and its images, the layer is the largest thing the browser allocates
on a page's behalf, and three quarters of the arena left free is what keeps the
next allocation from failing somewhere less visible than here. Raising it is a
decision with a measurement behind it, not a nudge: change this paragraph, say
what the page was and what the arena was, and take the number again.

A layer is allocated for the smallest rectangle that contains the element's box,
never for the screen, so the ordinary case is a few hundred kilobytes; the
ceilings are what a pathological page is allowed to reach, not the expected use.
Layers nest at most two deep. A request past either limit is declined: the
effect is not drawn, the element is drawn unlayered, and the serial line names
the element, the reason, and the size it asked for - the same shape as the mask
fold's "declined" line, because an effect that silently does nothing is the
failure this tree keeps removing.

The buffer comes from the same `ghimd_alloc` the parse uses, and is released the
moment the layer is composited: one layer alive at a time per nesting level, not
one per element. The arena this machine gives a program is measured at 128 MiB
(32768 pages of 4 KB), and the browser has used 2.2 MiB of it before the page is
parsed, so 8 MiB is 6% of the arena. If a machine ever presents 16 MB of free
memory instead, the budget has to come down with it - it is a budget for this
machine as measured, and the first number to re-take on different hardware.

## How it is built, concretely

Checked against the tree before writing this, so the next run does not rediscover
it:

- `abi::Surface::from_buffer(ptr, w, h, format)` already exists and the desktop
  uses it for its own off-screen work, so a layer needs no new surface type.
- `Surface::pointer_at` subtracts `origin_x`/`origin_y`, and `read`/`write`
  refuse a point outside the surface. So a layer built as
  `from_buffer(buffer, box.w, box.h, format).with_origin(box.x, box.y)` accepts
  the same absolute screen coordinates every painter already passes, and clips
  to its own box for free. That is the whole trick: the painters do not change.
- the painters reach their surface through one `static mut TARGET: Option<Surface>`
  in `prog/browser/src/main.rs`, so starting a layer is swapping that value and
  ending one is swapping it back and compositing the buffer.

What that means for the hook, and this is the one place the layer is NOT shaped
like clip-path. A clip path is pushed twice - once around the element's own
background and borders, once around its children - because clipping the two
separately is the same as clipping them together. An opacity group is not: two
push/pop pairs would multiply the group's alpha in twice, which is exactly the
per-primitive error the layer exists to avoid.

So the layer must span both, and litehtml draws the two halves in different
functions: the element's own background and borders in `html_tag::draw`, and its
children in `render_item::draw_children` - which the parent's loop calls for that
same element immediately afterwards. The pairing is therefore per element: push
at the top of `html_tag::draw`, pop at the end of that element's
`draw_children`. The port keeps the pending layer keyed by the element pointer
so a pop that arrives for a different element than the one that pushed is named
on the serial line rather than silently closing the wrong group; and a push with
no pop (an element that draws nothing) is flushed at the next push, also named.

`opacity` itself is not in litehtml's property table either, so it arrives as
patch 0006 in the same shape as 0003, 0004 and 0005 - a table entry carrying the
value - but with these two hooks rather than clip-path's.

## The compositing operation, per customer

| customer | what is in the buffer | how it lands on the screen |
| --- | --- | --- |
| opacity | the subtree, painted normally | each pixel blended at the group's alpha |
| blurred shadow | the element's silhouette | blurred, then blended under the box |
| filter | the subtree | one convolution per filter function, in order |
| text in a mask | the subtree | multiplied by the mask's coverage, then blended |

The first and the fourth are the same code with a different per-pixel factor,
which is why they are one design and not two.

## The blend

Premultiplied alpha, and the same rounding the gradients already use: a
translucent colour is mixed as `(foreground * alpha + background * (255 - alpha))
/ 255`, which is what `gfx`'s `Color::over` and the image painter already do, so
a layer cannot disagree with the primitives it holds.

The acceptance test for the blend, written before the code because it is the
first thing that must be true: **a fully opaque layer must produce a frame that
is byte identical to the same content drawn with no layer at all.** Same page,
same content, one build with the layer path taken and one without; if a single
pixel differs, the blend or the buffer's geometry is wrong, and no customer is
worth testing until it does not. That test costs one probe page and it rules out
the whole class of "composited but slightly off" faults that would otherwise be
found one customer at a time.

## Nesting, order and clipping

Three things that must compose, and the case most likely to be quietly wrong:

- **two layers inside each other**: the inner element's box is painted into its
  own buffer, composited into the outer element's buffer, and that buffer is
  composited onto the screen. The factors multiply exactly once each.
- **a layer whose content is clipped**: the clip-path runs of the ancestor apply
  to the inner buffer's composite, not to the primitives inside it, so a clipped
  group is clipped once rather than per primitive. The existing clip table is
  absolute screen coordinates, so an inner buffer's rows have to be offset by its
  own origin when it is composited - that offset is the thing to get wrong.
- **order**: a layer is composited when its element's subtree is finished, before
  the next sibling is drawn, which is the order litehtml already draws in.

## The acceptance criteria

All four of these, on one probe page rather than four, because the point of the
layer is that one mechanism serves all of them:

1. **opacity as group compositing**, over overlapping children, where a
   per-primitive alpha gives a different and visibly wrong picture. This is the
   test that cannot be faked, so it is the one that proves the layer is real.
2. **a blurred shadow**, whose rings today are 40 levels off a Gaussian.
3. **a filter**, a convolution over the subtree's own result.
4. **text inside a mask**, the customer his page has: nine of its mask
   declarations are declined today for exactly this reason.

Each of the four is a region of the same page with its predicted pixels in the
page's header, sampled in one frame, plus the opaque-layer identity test above
as the frame's control.

## The filter, decided before the code: it needs a different layer

The three customers that are in - opacity, positioned descendants and their union
box, and a mask - all share one property: the layer is **seeded from the screen**.
That is what makes them cheap. A group composited at alpha `a` is
`layer*a + screen*(1-a)`, and a pixel the subtree never painted gives the screen
back unchanged, so no per-pixel alpha has to be tracked through the painters.

A `filter` breaks that assumption, and the break is the whole design:

- Blur is a convolution over the element's *own* rendering. If the layer starts
  as a copy of the screen, the convolution mixes the background into the result,
  and the element's edge bleeds the background outward at full strength. A blurred
  white box on a black page would come out as a soft black-to-white ramp where the
  page should show through around it.
- So the filter customer needs the layer to hold the subtree's **content**, with
  its own alpha, not a copy of what was underneath.

Decision, and what it costs:

1. The layer gains a second buffer for the filter path only: content pixels plus a
   coverage byte per pixel, both starting at zero. The existing customers keep the
   screen-seeded buffer and are not touched, so nothing already measured changes.
2. The convolution runs on **premultiplied** values. A box blur is a weighted sum,
   and summing straight-alpha colour weights an absent pixel's colour into the
   result; premultiplying first and dividing out after is the only version that is
   linear. The mask's per-pixel path already shows the composite can take an alpha
   per pixel, so the composite does not need a new shape - only a premultiplied
   source.
3. Edge handling: the buffer is padded by the blur radius with transparent pixels,
   so the edge falls off instead of being clamped, and the padded rect is what
   composites. This is the union-box lesson again: a rect that is too small does
   not show a smaller blur, it shows a cut-off one.
4. The kernel is the three-pass box already written for `box-shadow`
   (`ghimd_shadow_blur`), because three boxes approximate a Gaussian and that
   arithmetic is already measured at worst 3.9 levels against sigma 8. A second
   kernel would be a second thing to prove for no gain.
5. `drop-shadow` shares it: blur the content's coverage, offset it, colour it, and
   composite it under the content. Same convolution, different composite order.
6. No float crosses the boundary (see `docs/browser-port.md`): the radius and the
   padding go across as integers.

What this cannot do, stated now rather than found later: a filter on an element
whose descendants overflow its box still needs the union box, and the padded
union may exceed the per-layer ceiling on a large element - in which case the
filter is declined by name on the serial line, exactly as the layer declines
today, rather than approximated.

## What it does not do

- no layer for a partial rectangle: the layer is the element's border box, so an
  element that overflows its box is clipped by the layer, and that is a
  difference from a real browser that the probe for each customer has to state;
- no colour-space work: blending happens in sRGB, as it already does everywhere;
- no anti-aliasing the painters do not already do;
- no nested groups beyond two, as above.

## Order of work

1. **opacity**, because it is the cheapest: no convolution, no blur, one factor.
   Probe: two overlapping children inside a half-opaque parent, compared against
   the same markup with the children painted separately at half strength - the
   seam between them is the whole point, and it is a number.
2. **text inside a mask**, the customer his page actually has (nine of its mask
   declarations are declined today for exactly this reason).
3. **blurred shadows**, which replaces the ring approximation measured at 40
   levels off.
4. **filters**, convolution, last, because it is the only one that needs a kernel
   and a second pass over the buffer.

Each one gets its own probe page, its own header of predicted pixels, and its own
commit. A customer that is not measured stays out of the tree.
