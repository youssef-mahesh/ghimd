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

So one layer is affordable and eight are not. The design rule that follows: a
layer is allocated for the smallest rectangle that contains the element's box,
never for the screen, and layers nest at most two deep. A third nested opacity
group is refused on the serial line rather than silently flattened, because a
flattened group is a picture that is nearly right.

The buffer comes from the same `ghimd_alloc` the parse uses, and is released the
moment the layer is composited: one layer alive at a time per nesting level, not
one per element.

## The compositing operation, per customer

| customer | what is in the buffer | how it lands on the screen |
| --- | --- | --- |
| opacity | the subtree, painted normally | each pixel blended at the group's alpha |
| blurred shadow | the element's silhouette | blurred, then blended under the box |
| filter | the subtree | one convolution per filter function, in order |
| text in a mask | the subtree | multiplied by the mask's coverage, then blended |

The first and the fourth are the same code with a different per-pixel factor,
which is why they are one design and not two.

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
