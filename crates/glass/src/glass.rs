//! The glass: downsample, blur, refract, and cache the result.
//!
//! Blurring a panel's backdrop at full resolution costs a lot of pixels for a
//! result that is, by definition, low frequency. So the backdrop is reduced by
//! a factor of four first, blurred small, and then sampled back up with
//! bilinear interpolation when the panel is drawn. That is roughly sixteen
//! times less work than blurring in place.
//!
//! The blur itself is a real Gaussian, not repeated box blurs: row `n` of
//! Pascal's triangle is exactly a discrete Gaussian, it has variance `n / 4`,
//! and it sums to `2^n`, so normalising is a shift and there is no
//! approximation anywhere.
//!
//! The finished panel is then *cached*: interior, bevel, highlight and all.
//! Nothing behind a panel changes in this stage, so a damaged region is a copy
//! out of the cache rather than a recomputation. `invalidate` is the hook for
//! the day something does change behind one.

use core::sync::atomic::{AtomicU8, Ordering};

use gfx::Draw;
use gfx::blend::Blend;
use gfx::blend::Color;
use crate::refraction::{self, Bevel};
use gfx::shape::Shape;
use gfx::surface::{PixelFormat, Rect, Surface};
use tokens::tokens::{glass as gt, shadow as st};

/// The binomial coefficients of row `order`, which are a discrete Gaussian.
const fn binomial_kernel(order: usize) -> [i64; 33] {
    let mut kernel = [0i64; 33];
    kernel[0] = 1;
    let mut row = 1;
    while row <= order && row < 33 {
        let mut index = row;
        while index > 0 {
            kernel[index] += kernel[index - 1];
            index -= 1;
        }
        row += 1;
    }
    kernel
}

const KERNEL: [i64; 33] = binomial_kernel(gt::BLUR_ORDER);
const TAPS: usize = gt::BLUR_ORDER + 1;
/// The two middles' kernels: row 2 and row 4 of Pascal's triangle, which at a
/// downsample of four are Gaussians of sigma 2.83 and 4.00 screen pixels.
const KERNEL_MID3: [i64; 33] = binomial_kernel(2);
const KERNEL_MID4: [i64; 33] = binomial_kernel(4);
/// The frost cloud: a second, wider blur of the already-blurred backdrop,
/// blended over it at half strength with a directional rule rather than with
/// alpha.
///
/// A single narrow blur leaves the scene's edges intact - the dune crests read
/// sharp through the rail - which is what clear glass looks like, not what
/// frosted glass does. The reference's iOS 27 material is a base blur with an
/// 8 pt cloud over it at 0.5, blended `Darken 0.90` in a dark appearance: where
/// the cloud is darker than the base it takes 90 percent of the difference,
/// and where it is lighter it leaves the base alone. That directional blend is
/// what makes a cloud deepen a dark backdrop instead of greying everything.
const CLOUD_ORDER: usize = 26;
const CLOUD_KERNEL: [i64; 33] = binomial_kernel(CLOUD_ORDER);
const CLOUD_TAPS: usize = CLOUD_ORDER + 1;
const CLOUD_WEIGHT: i64 = 9;
const CLOUD_WEIGHT_OF: i64 = 10;
/// The silhouette's blur, as a Gaussian of sigma 4.9 mask pixels - 19.6 screen
/// pixels, which is Apple's window shadow measured out of a capture.
///
/// A single Gaussian fits all three of their edges to within a level: their
/// falloff is 188 * Q(d / 19.6) with an rms of 1.0 out of 255 over twelve
/// points, and that is where this sigma and the peak in `st::ALPHA` come from.
/// Weights are in 26.6 fixed point and sum to exactly 1 << 26. The radius is 14
/// taps, which is 2.9 sigma: at 12 taps the truncation cost 1.5 percent of the
/// width, and the width is the thing being copied.
const SHADOW_KERNEL: [i64; 29] = [
    106631, 182980, 301683, 477888, 727327, 1063559, 1494245, 2017019, 2615933, 3259654,
    3902514, 4488959, 4961067, 5267843, 5374260, 5267843, 4961067, 4488959, 3902514, 3259654,
    2615933, 2017019, 1494245, 1063559, 727327, 477888, 301683, 182980, 106631,
];
const SHADOW_TAPS: usize = SHADOW_KERNEL.len();

// ---------------------------------------------------------------------------
// The material.
// ---------------------------------------------------------------------------

/// The numbers that decide how a panel behaves at its edge and through its face.
///
/// Two of them. `Current` is the material the desktop ships. `Tight` is the
/// nearest representable version of what the Apple capture measured on a 48 pt
/// control (docs/measurements/apple-glass-edge.md): a rim one point wide, a
/// frost of 0.69 pt, and a displacement inside an 18.7 pt bound.
///
/// At a framebuffer of one pixel per point, two of those three are below a
/// pixel and cannot be drawn at all, so `Tight` is the nearest thing that
/// exists rather than the number itself:
///
/// | | Apple, in points | nearest at 1x | how |
/// | --- | --- | --- | --- |
/// | rim | 1.0 | 1 px | the bevel's ramp, 4 px, becomes 1 |
/// | frost | 0.69 | 1.12 px | no Gaussian at all: the 4x4 downsample's own box |
/// | displacement at the rim | under 18.7 | 18 px | the push clamps at 18 |
///
/// The unfrosted band Apple measures at 0.7 pt has no counterpart here: a
/// panel's bevel samples the frosted copy, so the band is frosted by
/// construction and making it unfrosted is a second sample path, not a number.
/// That is stated rather than approximated.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Current,
    /// The two middles: the same material with a narrower Gaussian and no
    /// cloud, picked so they bracket the zone where letterforms die and line
    /// structure survives. Order 2 is a Gaussian of sigma 2.83 px at the
    /// screen (2.83^2 + the 4x4 box's 1.12^2 = 3.04); order 4 is 4.0 px
    /// (4.15 with the box).
    Mid3,
    Mid4,
    Tight,
}

static MATERIAL: AtomicU8 = AtomicU8::new(Material::Mid4 as u8);

/// The rim's width in pixels, as a value rather than a constant, so the same
/// frame can be rendered with a different rim and the two compared. One is what
/// the desktop ships: he looked at the 1 px frame and said the look pleases him.
/// Two and three are reachable through the gallery's `--rim=` and are kept for
/// comparison; two was never rendered.
static RIM_WIDTH: AtomicU8 = AtomicU8::new(1);

pub fn rim_width() -> i64 {
    RIM_WIDTH.load(Ordering::Relaxed) as i64
}

pub fn set_rim_width(width: i64) {
    RIM_WIDTH.store(width.clamp(1, 8) as u8, Ordering::Relaxed);
}

pub fn material() -> Material {
    match MATERIAL.load(Ordering::Relaxed) {
        1 => Material::Mid3,
        2 => Material::Mid4,
        3 => Material::Tight,
        _ => Material::Current,
    }
}

pub fn set_material(material: Material) {
    MATERIAL.store(material as u8, Ordering::Relaxed);
}

impl Material {
    /// The Gaussian the face runs at the downsampled scale, as taps and
    /// kernel. `Tight` runs none at all, which leaves the downsample's own 4x4
    /// box: a Gaussian of sigma 1.12 screen pixels and therefore the closest a
    /// 1x framebuffer gets to the 0.69 the capture measured.
    pub fn blur(self) -> Option<(usize, &'static [i64; 33])> {
        match self {
            Material::Current => Some((TAPS, &KERNEL)),
            Material::Mid3 => Some((3, &KERNEL_MID3)),
            Material::Mid4 => Some((5, &KERNEL_MID4)),
            Material::Tight => None,
        }
    }

    /// Whether the frost cloud follows the base blur. It is a second, wider
    /// blur at half strength, and it is what makes the shipped material read
    /// as frosted rather than as clear; the middles and the tight material
    /// drop it so the only variable between them is the base Gaussian.
    pub fn cloud(self) -> bool {
        self == Material::Current
    }

    /// How far the bevel's displacement reaches at the rim, in pixels, before
    /// the element's own size clamps it further.
    pub fn push(self) -> i32 {
        match self {
            Material::Tight => 18,
            _ => gt::BEVEL_SHIFT,
        }
    }

    /// The rim's ramp in pixels: four, or the one pixel the capture measured.
    pub fn ramp(self) -> i64 {
        match self {
            Material::Tight => 1,
            _ => 4,
        }
    }
}

// ---------------------------------------------------------------------------
// Sizes. A caller sizes its buffers with these, so the arithmetic that lays
// the buffers out lives here and nowhere else.
// ---------------------------------------------------------------------------

pub const fn backdrop_size(panel_width: i32, panel_height: i32) -> (usize, usize) {
    (
        (panel_width + 2 * gt::MARGIN) as usize,
        (panel_height + 2 * gt::MARGIN) as usize,
    )
}

pub const fn blur_size(panel_width: i32, panel_height: i32) -> (usize, usize) {
    let (width, height) = backdrop_size(panel_width, panel_height);
    (
        (width + gt::DOWNSAMPLE as usize - 1) / gt::DOWNSAMPLE as usize,
        (height + gt::DOWNSAMPLE as usize - 1) / gt::DOWNSAMPLE as usize,
    )
}

pub const fn layer_size(panel_width: i32, panel_height: i32) -> (usize, usize) {
    (panel_width as usize, panel_height as usize)
}

/// How far into a panel its face falls off, in pixels, and how deep the falloff
/// goes in levels at the very edge.

/// How far the backdrop is bent at a surface's very edge, in pixels.
///
/// The bend covers the whole face: near zero at the centre, growing toward the
/// edge, strongest in the band. The survey's reference bends a band of
/// `min(0.25 h, 20)` pt at an index of 1.24 and walks the sample outward; this
/// is that walk at this screen's scale, with the reference's squared ease.
pub const REFRACT_PUSH: i32 = 6;
/// How much of the base's light the frame keeps, and how much of its own
/// colour it holds, both in percent. A frame is the same colour with less
/// light in it, pinned rather than transparent.
const FRAME_SHARE: u32 = 32;
const FRAME_TINT: u32 = 85;
pub const FACE_FALLOFF: i32 = 34;
pub const FACE_FALLOFF_DEPTH: u8 = 14;

pub const fn shadow_size(panel_width: i32, panel_height: i32) -> (usize, usize) {
    let width = panel_width + 2 * st::SPREAD;
    let height = panel_height + 2 * st::SPREAD;
    (
        ((width + gt::DOWNSAMPLE - 1) / gt::DOWNSAMPLE) as usize,
        ((height + gt::DOWNSAMPLE - 1) / gt::DOWNSAMPLE) as usize,
    )
}


/// How far the mask starts before the silhouette, horizontally.
///
/// Not `SPREAD`, because the mask is sampled every `DOWNSAMPLE` pixels and a
/// silhouette whose edge falls between two samples is a profile reconstructed a
/// pixel and a half too narrow: measured, 111 where the kernel gives 127 at the
/// edge and 15 percent light across the whole falloff, which is the shape right
/// and the amplitude wrong in a way no constant can fix. Moving the box so the
/// silhouette's edges land on sample centres removes it, and it costs an origin
/// that is not exactly `SPREAD` and nothing else.
const fn spread_x() -> i32 {
    let step = gt::DOWNSAMPLE;
    st::SPREAD - (st::SPREAD - step / 2).rem_euclid(step)
}

/// The same vertically, with the shadow's downward offset in it: the mask is
/// sampled `OFFSET_Y` above the row it paints, so the grid is that much further
/// along.
const fn spread_y() -> i32 {
    let step = gt::DOWNSAMPLE;
    st::SPREAD - (st::SPREAD - step / 2 - st::OFFSET_Y).rem_euclid(step)
}

/// A blurred silhouette: the shadow a surface casts on whatever is under it.
///
/// It is its own type rather than a set of fields on the glass because a window
/// casts one too, and a window is not a glass panel. Same mask, same blur, same
/// offset - only the shape it is built from differs.
pub struct Shadow {
    mask: &'static mut [u8],
    width: usize,
    height: usize,
    origin_x: i32,
    origin_y: i32,
    /// The mask at full resolution, one byte a pixel, filled when the shadow is
    /// built. A panel's shadow is painted once into the backplate and leaves
    /// this empty; a window's is painted several times a frame, once per
    /// damaged region, and pays the bilinear sample here instead of in the
    /// paint.
    alpha: Option<&'static mut [u8]>,
}

/// What one shadow paint did, counted three ways.
///
/// `examined` is the pixels the loops walked, after the shadow's bounds cut the
/// clip down. `mask_reads` is the mask bytes read, which is one a pixel on the
/// expanded path and four on the bilinear one. `blended` is the pixels whose
/// mask was not zero, which are the only ones that touch the target. Three
/// numbers because they answer different questions: a cost that is all
/// examined and no blended is a scan, a cost that is all blended is a blend,
/// and only the split says which.
#[derive(Clone, Copy, Default)]
pub struct ShadowWork {
    pub clip: u64,
    pub examined: u64,
    pub mask_reads: u64,
    pub blended: u64,
}

impl Shadow {
    pub fn new(mask: &'static mut [u8], width: usize, height: usize, rect: Rect) -> Self {
        Self {
            mask,
            width,
            height,
            origin_x: rect.x - spread_x(),
            origin_y: rect.y - spread_y(),
            alpha: None,
        }
    }

    /// Attaches the full-resolution expansion of the mask, which `build` fills.
    /// A window's shadow is painted several times a frame, once per damaged
    /// region, so the bilinear sample is paid once when the window is placed
    /// and the paint itself is one lookup and one blend.
    pub fn with_alpha(mut self, alpha: &'static mut [u8]) -> Self {
        self.alpha = Some(alpha);
        self
    }

    /// How many bytes the full-resolution expansion needs for a shadow of this
    /// size: every pixel of the shadow's box, one byte each.
    pub fn alpha_bytes(width: usize, height: usize) -> usize {
        width * gt::DOWNSAMPLE as usize * height * gt::DOWNSAMPLE as usize
    }

    /// The box this shadow can touch: the surface's rectangle, spread by the
    /// shadow's reach and pushed down by its offset.
    pub fn bounds(&self) -> Rect {
        Rect::new(
            self.origin_x,
            self.origin_y,
            self.width as i32 * gt::DOWNSAMPLE,
            self.height as i32 * gt::DOWNSAMPLE,
        )
    }

    /// Sets every pixel's coverage to `value`.
    ///
    /// It exists so a measurement can ask what a paint costs when the mask
    /// marks nothing: the loop still runs and the lookups still happen, and not
    /// one pixel is written. Without a way to build that case, "the walk costs
    /// X" is an inference from two workloads that differ in more than the walk.
    pub fn set_alpha(&mut self, value: u8) {
        if let Some(alpha) = self.alpha.as_mut() {
            alpha.fill(value);
        }
    }

    pub fn build(&mut self, shape: &Shape) {
        // Where the shadow starts is a property of the shape it is built from,
        // not of the rectangle it was constructed with: a window that moves
        // keeps its shadow buffer and rebuilds the mask, and a mask built from
        // the new silhouette but drawn at the old origin is a shadow left
        // standing where the window used to be.
        let bounds = shape.bounds();
        self.origin_x = bounds.x - spread_x();
        self.origin_y = bounds.y - spread_y();
        let step = gt::DOWNSAMPLE;
        let mask = &mut self.mask[..self.width * self.height];
        for row in 0..self.height {
            for column in 0..self.width {
                let x = self.origin_x + column as i32 * step + step / 2;
                // Down, not up: the light is above, so the shadow of a
                // silhouette falls below it. Sampling at y + OFFSET_Y puts the
                // shadow above the surface that casts it, which is what every
                // surface in this system was doing - the dip under a panel was
                // its own shadow seen from the wrong side.
                let y = self.origin_y + row as i32 * step + step / 2 - st::OFFSET_Y;
                // The cell is `step` pixels wide and an edge that crosses it is
                // a coverage between none and all. Sampling the cell's centre
                // point throws that away, and a blurred mask built from point
                // samples has its edge up to two pixels inside the shape:
                // measured, 117 where the curve is 127, and 15 percent light
                // across the whole falloff. The distance field already knows
                // where the edge is, so the cell's coverage is that field's own
                // ramp across one cell.
                let distance = shape.distance((x as i64) << 16, (y as i64) << 16);
                let ramp = 0.5 - (distance as f32) / (65536.0 * step as f32);
                mask[row * self.width + column] = (ramp.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }

        // Separable blur over the mask, in place with one scratch row. The
        // row is sized for the widest panel the design allows: 1232 px of
        // command bar plus the spread, at a quarter scale, is 322.
        let mut scratch = [0u8; 512];
        if self.width > scratch.len() || self.height > scratch.len() {
            return;
        }
        for row in 0..self.height {
            let start = row * self.width;
            for column in 0..self.width {
                let mut sum = 0i64;
                for tap in 0..SHADOW_TAPS {
                    let index = column as i64 + tap as i64 - SHADOW_TAPS as i64 / 2;
                    let index = index.clamp(0, self.width as i64 - 1) as usize;
                    sum += mask[start + index] as i64 * SHADOW_KERNEL[tap];
                }
                scratch[column] = (sum >> st::BLUR_ORDER) as u8;
            }
            mask[start..start + self.width]
                .copy_from_slice(&scratch[..self.width]);
        }
        for column in 0..self.width {
            for row in 0..self.height {
                let mut sum = 0i64;
                for tap in 0..SHADOW_TAPS {
                    let index = row as i64 + tap as i64 - SHADOW_TAPS as i64 / 2;
                    let index = index.clamp(0, self.height as i64 - 1) as usize;
                    sum += mask[index * self.width + column] as i64
                        * SHADOW_KERNEL[tap];
                }
                scratch[row] = (sum >> st::BLUR_ORDER) as u8;
            }
            for row in 0..self.height {
                mask[row * self.width + column] = scratch[row];
            }
        }

        self.expand();
    }

    /// Fills the full-resolution copy of the mask: the same bilinear sample
    /// `paint` would do for every pixel, done once, into a byte a pixel.
    fn expand(&mut self) {
        let Some(alpha) = self.alpha.as_mut() else {
            return;
        };
        let width = self.width as i32 * gt::DOWNSAMPLE;
        let height = self.height as i32 * gt::DOWNSAMPLE;
        if alpha.len() < (width * height) as usize {
            return;
        }
        let mask = &self.mask[..self.width * self.height];
        let step = gt::DOWNSAMPLE;
        // A mask cell's sample is its centre, so reading the mask at (x, y)
        // instead of (x - step/2, y - step/2) shifts the whole shadow half a
        // cell down and to the right. The shadow's downward offset is already
        // in the mask, where it belongs: `build` samples the silhouette
        // `OFFSET_Y` above each row it writes.
        for y in 0..height {
            let v = ((y - step / 2) as i64) << 16;
            let row = (v >> 2) >> 16;
            let weight_y = ((v >> 2) >> 8) & 0xff;
            let top = row.clamp(0, self.height as i64 - 1) as usize;
            let bottom = (row + 1).clamp(0, self.height as i64 - 1) as usize;
            for x in 0..width {
                let u = ((x - step / 2) as i64) << 16;
                let column = (u >> 2) >> 16;
                let weight_x = ((u >> 2) >> 8) & 0xff;
                let left = column.clamp(0, self.width as i64 - 1) as usize;
                let right = (column + 1).clamp(0, self.width as i64 - 1) as usize;
                let value = bilinear_u8(
                    mask[top * self.width + left],
                    mask[top * self.width + right],
                    mask[bottom * self.width + left],
                    mask[bottom * self.width + right],
                    weight_x as u32,
                    weight_y as u32,
                );
                alpha[(y * width + x) as usize] = value as u8;
            }
        }
        let _ = step;
    }

    /// Draws the shadow, clipped to `clip`. It sits under the surface that
    /// casts it, so it is drawn before that surface. The mask is a quarter
    /// scale, so it is sampled bilinearly back up: a blurred silhouette
    /// upsampled in blocks would show the blocks.
    /// Paints the shadow into `clip`, and reports what it cost: the pixels it
    /// looked at and the pixels it wrote.
    ///
    /// A shadow that scans a hundred thousand pixels to paint eight thousand of
    /// them is paying for the lookup and not for the blend, and a stopwatch on
    /// the whole call cannot say which. The two counts are what say it.
    pub fn paint(&self, target: &Surface, clip: Rect) -> ShadowWork {
        let step = gt::DOWNSAMPLE;
        let bounds = Rect::new(
            self.origin_x,
            self.origin_y,
            self.width as i32 * step,
            self.height as i32 * step,
        );
        // Intersected with the target as well as the clip: the loops below
        // address pixels without a bounds check, so the rectangle they walk
        // has to be inside the surface and not merely inside what was asked
        // for. A shadow that overhangs the screen edge lands here.
        let area = bounds.intersect(clip).intersect(target.bounds());
        let mut work = ShadowWork {
            clip: (clip.w.max(0) as u64) * (clip.h.max(0) as u64),
            ..ShadowWork::default()
        };
        if area.is_empty() {
            return work;
        }
        // Examined is the pixels inside the effective clip, after the shadow's
        // own bounds have cut it down: what the loops below walk.
        work.examined = (area.w.max(0) as u64) * (area.h.max(0) as u64);
        // The expansion, when there is one: one lookup and one blend a pixel.
        if let Some(alpha) = self.alpha.as_ref() {
            let full_width = self.width * step as usize;
            // The shadow is one colour for the whole call; only the level
            // changes. Its three linear-light channels are therefore the same
            // lookup for every pixel, and `over_prepared` takes them ready-made
            // - the same expression, in the same order, on the same table
            // entries, so the pixels come out identical.
            let shade = tokens::tokens::color::SHADOW;
            let top = [
                gfx::blend::to_linear(shade.r),
                gfx::blend::to_linear(shade.g),
                gfx::blend::to_linear(shade.b),
            ];
            for y in area.y..area.bottom() {
                let row = (y - self.origin_y) as usize * full_width;
                for x in area.x..area.right() {
                    let mask = alpha[row + (x - self.origin_x) as usize];
                    work.mask_reads += 1;
                    if mask == 0 {
                        continue;
                    }
                    let level = (mask as u32 * st::ALPHA as u32 / 255) as u8;
                    work.blended += 1;
                    // The same three arms as `Surface::blend`, in the same
                    // order, with the address worked out once for the read and
                    // the write instead of twice, and no bounds check: `area`
                    // is inside the target's own bounds by construction above.
                    if level == 0 {
                        continue;
                    }
                    let pixel = target.pointer_at(x, y);
                    if level == 255 {
                        let encoded = target.format.encode(shade);
                        // SAFETY: the pointer is inside the surface, which
                        // `area` was intersected with.
                        unsafe { pixel.write_volatile(encoded) };
                        continue;
                    }
                    // SAFETY: as above; this is the read half of the same
                    // address the write below uses.
                    let below = target.format.decode(unsafe { pixel.read_volatile() });
                    let mixed = gfx::blend::over_prepared(top, below, level);
                    let encoded = target.format.encode(mixed);
                    // SAFETY: as above.
                    unsafe { pixel.write_volatile(encoded) };
                }
            }
            return work;
        }
        let width = self.width;
        let height = self.height;
        // The mask is a quarter-scale image, so stepping from the screen to it
        // is a shift and not a division: the same two divisions per pixel per
        // axis were most of what a shadow cost.
        let shift = step.trailing_zeros();

        for y in area.y..area.bottom() {
            let v = (((y - self.origin_y) - step / 2) as i64) << 16;
            let row = (v >> shift) >> 16;
            let weight_y = ((v >> shift) >> 8) & 0xff;
            let top = row.clamp(0, height as i64 - 1) as usize;
            let bottom = (row + 1).clamp(0, height as i64 - 1) as usize;

            for x in area.x..area.right() {
                let u = (((x - self.origin_x) - step / 2) as i64) << 16;
                let column = (u >> shift) >> 16;
                let weight_x = ((u >> shift) >> 8) & 0xff;
                let left = column.clamp(0, width as i64 - 1) as usize;
                let right = (column + 1).clamp(0, width as i64 - 1) as usize;

                work.mask_reads += 4;
                let mask = bilinear_u8(
                    self.mask[top * width + left],
                    self.mask[top * width + right],
                    self.mask[bottom * width + left],
                    self.mask[bottom * width + right],
                    weight_x as u32,
                    weight_y as u32,
                );
                if mask == 0 {
                    continue;
                }
                let alpha = (mask * st::ALPHA as u32 / 255) as u8;
                target.blend(x, y, tokens::tokens::color::SHADOW.with_alpha(alpha));
                work.blended += 1;
            }
        }
        work
    }
}

/// The buffers one panel's glass needs. They are the caller's: the kernel puts
/// them in `.bss`, the gallery allocates them.
pub struct GlassBuffers {
    pub blur: &'static mut [u32],
    /// The linear-light intermediate: four u16 channels a pixel, so two words
    /// a pixel. Two of them, because a separable blur cannot read and write the
    /// same pixels.
    pub wide_a: &'static mut [u32],
    pub wide_b: &'static mut [u32],
    pub backdrop: &'static mut [u32],
    pub layer: &'static mut [u32],
    pub shadow: &'static mut [u8],
}

/// Ticks each stage of one rebuild took, read from the time stamp counter.
///
/// The counters are x86's. On any other architecture a stamp reads zero and the
/// numbers say nothing, which is better than a number that is wrong: a caller
/// that prints them prints zeroes, and zeroes are visibly not a measurement.
#[derive(Clone, Copy, Default)]
pub struct StageTicks {
    /// Capturing what is behind the panel, with the bevel's margin.
    pub backdrop: u64,
    /// Reducing it and blurring it in linear light.
    pub blur: u64,
    /// The bevel: the refracted bend, crossfading into the face.
    pub bevel: u64,
    /// The silhouette, blurred, that the panel casts on what is under it.
    pub shadow: u64,
    /// The interior: the blurred backdrop, tinted, under the panel's coverage.
    /// Not one of the four, and the largest of the six.
    pub interior: u64,
    /// The hairline on the outer edge, which follows the corners.
    pub rim: u64,
}

#[cfg(target_arch = "x86_64")]
fn stamp() -> u64 {
    let low: u32;
    let high: u32;
    // SAFETY: reading the counter has no side effects and needs no privilege.
    unsafe {
        core::arch::asm!("rdtsc", out("eax") low, out("edx") high,
            options(nomem, nostack, preserves_flags));
    }
    ((high as u64) << 32) | low as u64
}

#[cfg(not(target_arch = "x86_64"))]
fn stamp() -> u64 {
    0
}

pub struct Glass {
    format: PixelFormat,
    /// The downsampled, blurred copy of what is behind the panel.
    blur: Surface,
    /// The blur's working surfaces, in linear light at sixteen bits a channel.
    wide_a: Wide,
    wide_b: Wide,
    /// What is behind the panel at full resolution, with a margin, because the
    /// bevel's refraction samples just outside the edge.
    backdrop: Surface,
    /// The finished panel, so a damaged region is a copy.
    layer: Surface,
    /// The blurred silhouette this panel casts on what is under it.
    shadow: Shadow,
    panel: Rect,
    /// This panel's face, latched when the panel was made.
    face: Face,
    /// The silhouette the layer was built for, as its parameters. The blit
    /// needs it because the layer is a rectangle of pixels and the panel is
    /// not: a pixel outside the rounded corner has no panel to show, and
    /// copying it would paint whatever the buffer held there.
    radius: i32,
    exponent: i32,
    valid: bool,
    /// What each stage of the last rebuild cost. Measurement, not state: the
    /// caller that wants the breakdown reads it after the build.
    pub stages: StageTicks,
}

impl Glass {
    pub fn new(format: PixelFormat, buffers: GlassBuffers, panel: Rect) -> Self {
        let (backdrop_width, backdrop_height) = backdrop_size(panel.w, panel.h);
        let (blur_width, blur_height) = blur_size(panel.w, panel.h);
        let (layer_width, layer_height) = layer_size(panel.w, panel.h);
        let (shadow_width, shadow_height) = shadow_size(panel.w, panel.h);

        let backdrop = Surface::from_buffer(
            buffers.backdrop.as_mut_ptr(),
            backdrop_width,
            backdrop_height,
            format,
        )
        .with_origin(panel.x - gt::MARGIN, panel.y - gt::MARGIN);

        let blur =
            Surface::from_buffer(buffers.blur.as_mut_ptr(), blur_width, blur_height, format);
        let layer = Surface::from_buffer(
            buffers.layer.as_mut_ptr(),
            layer_width,
            layer_height,
            format,
        )
        .with_origin(panel.x, panel.y);
        let wide_a = Wide::new(buffers.wide_a, blur_width, blur_height);
        let wide_b = Wide::new(buffers.wide_b, blur_width, blur_height);

        Self {
            format,
            blur,
            wide_a,
            wide_b,
            backdrop,
            layer,
            shadow: Shadow::new(buffers.shadow, shadow_width, shadow_height, panel),
            panel,
            face: Face::for_short_side(panel.w.min(panel.h)),
            radius: 0,
            exponent: 0,
            valid: false,
            stages: StageTicks::default(),
        }
    }

    pub fn panel(&self) -> Rect {
        self.panel
    }

    /// Where this panel's buffers are. A boot log needs it: a null working
    /// buffer is a construction bug, and an address is the only way to see
    /// one before it faults.
    pub fn debug_addresses(&self) -> [usize; 5] {
        [
            self.wide_a.base as usize,
            self.wide_b.base as usize,
            self.blur.base() as usize,
            self.backdrop.base() as usize,
            self.layer.base() as usize,
        ]
    }

    /// Marks the cache stale: the pixels behind the panel changed.
    pub fn invalidate(&mut self) {
        self.valid = false;
    }

    /// Gives this surface a face of its own. The glass is built before anyone
    /// knows which surface it is, so the caller that does know says so here.
    pub fn set_face(&mut self, face: Face) {
        self.face = face;
        self.valid = false;
    }

    /// Rebuilds the whole panel: capture the backdrop, blur it, paint the
    /// interior from the blur and the bevel from the sharp backdrop, and blur
    /// the silhouette for the shadow.
    pub fn rebuild(
        &mut self,
        screen: &Surface,
        shape: &Shape,
        tint: Color,
        bevel: &Bevel,
        light: (i32, i32),
    ) {
        // 1. What is behind the panel, with a margin.
        //
        // A panel that meets a screen edge has no backdrop on the far side of
        // it, and the bend samples up to sixty pixels out there. Reading past
        // the screen is not an option - the copy would walk off the source
        // buffer - so the edge pixel is repeated, which is what a shader's
        // clamp does and for the same reason: beyond the edge there is nothing
        // to show, and a stale buffer there would be the previous frame's
        // desktop bending through the rim.
        let started = stamp();
        let backdrop_area = self.backdrop.bounds();
        let on_screen = backdrop_area.intersect(screen.bounds());
        self.backdrop.copy_rect(on_screen, screen, on_screen);
        if on_screen != backdrop_area {
            let screen_area = screen.bounds();
            for y in backdrop_area.y..backdrop_area.bottom() {
                for x in backdrop_area.x..backdrop_area.right() {
                    if on_screen.contains_point(x, y) {
                        continue;
                    }
                    let source_x = x.max(screen_area.x).min(screen_area.right() - 1);
                    let source_y = y.max(screen_area.y).min(screen_area.bottom() - 1);
                    self.backdrop.write(x, y, screen.read(source_x, source_y));
                }
            }
        }

        let backdrop_done = stamp();

        // 2. Reduce it and blur it, in linear light. A Gaussian over sRGB
        //    bytes is a Gaussian over a logarithm: the sigma would not be the
        //    sigma in the guide, and the frost would read tighter than the
        //    number says.
        downsample_linear_refracted(
            &self.backdrop,
            &mut self.wide_a,
            gt::DOWNSAMPLE,
            shape,
        );
        //
        // The tight material stops here: the 4x4 box above is already a
        // Gaussian of sigma 1.12 screen pixels, which is the nearest a 1x
        // framebuffer has to the 0.69 the capture measured, and adding a
        // kernel to it could only make the frost wider than the number says.
        if let Some((taps, kernel)) = material().blur() {
            convolve_horizontal(&self.wide_a, &mut self.wide_b, taps, kernel);
            convolve_vertical(&self.wide_b, &mut self.wide_a, taps, kernel);
            if material().cloud() {
                // The frost cloud, over the base: a wider blur of what is
                // already blurred, folded in as it is written, so it needs no
                // third buffer.
                convolve_horizontal(&self.wide_a, &mut self.wide_b, CLOUD_TAPS, &CLOUD_KERNEL);
                convolve_vertical_frost(&self.wide_b, &mut self.wide_a, CLOUD_TAPS, &CLOUD_KERNEL);
            }
        }
        to_srgb(&self.wide_a, &self.blur);
        let blur_done = stamp();

        // 3. The interior: the blurred backdrop, tinted, under the panel's
        //    coverage.
        let layer = &self.layer;
        let blur = &self.blur;
        let backdrop_x = self.panel.x - gt::MARGIN;
        let backdrop_y = self.panel.y - gt::MARGIN;
        let panel = self.panel;
        shape.fill_with(layer.bounds(), |x, y, coverage| {
            // How far this pixel is from the surface's own edge, which is what
            // the bend and the falloff are both functions of.
            let edge = (x - panel.x)
                .min(y - panel.y)
                .min(panel.right() - x)
                .min(panel.bottom() - y)
                .max(0);
            let u = (((x - backdrop_x) as i64) << 16) / gt::DOWNSAMPLE as i64;
            let v = (((y - backdrop_y) as i64) << 16) / gt::DOWNSAMPLE as i64;
            // The face, on the frosted backdrop, before the rim. The tint is
            // the fallback for a surface with nothing behind it, which the
            // resolver reports as NoBackdrop; a panel over a scene takes the
            // scene's colour instead.
            let mut color = self.face.apply(sample_bilinear(blur, u, v));
            // A pane is not one value across its face: it falls off toward its
            // own edges. That is what a real sheet of frosted glass does - the
            // light path through it lengthens at the border - and it is the
            // difference between four panels reading as one material and four
            // panels reading as four rectangles. The falloff is measured from
            // the surface's own edges, so it is right at any size.
            if edge < FACE_FALLOFF {
                let t = (FACE_FALLOFF - edge) as u32;
                // The rim's own pixels are not fallen off. The rim brightens
                // the face, and a face already darkened by its border has
                // nothing left to brighten: a percentage of a value that is
                // already fourteen levels down is what made every panel's edge
                // a dark line. The falloff comes in over the few pixels inside
                // the rim so the join is a ramp and not a step.
                let enter = (edge - rim_width() as i32 + 1).max(0) as u32;
                let amount = (t * t * FACE_FALLOFF_DEPTH as u32 * enter.min(4)
                    / (FACE_FALLOFF as u32 * FACE_FALLOFF as u32 * 4)) as u8;
                color = color.scaled_alpha(255 - amount as u32, 255);
            }
            layer.blend(x, y, color.scaled_alpha(coverage, gfx::shape::SAMPLES));
        });

        let bevel_started = stamp();

        // 4. The bevel, from the sharp backdrop, crossfading into the interior.
        // The bevel is a lip on a bend that is already in the face, not a
        // second bend of its own: it samples the refracted, blurred copy the
        // face was built from. Sampling the sharp backdrop here put a
        // sharp-sampled bend on top of a refracted one and cancelled the very
        // effect it was meant to create - measured, the whole survey shape
        // moved the frame by one level when it landed on the face alone.
        refraction::paint(
            layer,
            &self.blur,
            (self.panel.x, self.panel.y),
            gt::DOWNSAMPLE,
            shape,
            tint,
            bevel,
            layer.bounds(),
        );

        let bevel_done = stamp();

        // 5. One hairline on the outer edge, from the fill's own coverage, so
        //    it follows the corners. A glass surface is defined by its edge far
        //    more than by its fill: without it the panel's boundary against the
        //    scene is a few levels of value and it vanishes wherever the scene
        //    behind it is bright.

        // The rim: a ramp over the first three pixels of the distance field,
        // the panel's own colour brightened where its normal faces the light
        // and below the fill where it faces away, multiplied by the shape's
        // coverage so an arc is a ramp of partial pixels rather than a
        // staircase. The window's rim is the same expression, so a panel's
        // corner and a window's corner are drawn by one rule.
        //
        // The amount does not follow the surface's size or its brightness:
        // it is a fixed number of levels on the face, so the rail's edge and
        // the window's edge are the same edge.
        // One call site for every surface: a panel and a window both come
        // through here, so the material's rim width reaches both without being
        // passed down by hand.
        shape.rim(
            layer,
            (light.0 as f32 / 1000.0, light.1 as f32 / 1000.0),
            Shape::RIM_LIFT,
            rim_width(),
            layer.bounds(),
        );

        let rim_done = stamp();

        // 6. The shadow: the silhouette, pushed down, blurred.
        self.shadow.build(shape);
        let shadow_done = stamp();

        // The four stages the caller asked for, and the two between them that
        // are neither: the interior fill and the rim are part of the panel and
        // are counted in the whole, not in any of the four.
        self.stages = StageTicks {
            backdrop: backdrop_done.wrapping_sub(started),
            blur: blur_done.wrapping_sub(backdrop_done),
            bevel: bevel_done.wrapping_sub(bevel_started),
            shadow: shadow_done.wrapping_sub(rim_done),
            interior: bevel_started.wrapping_sub(blur_done),
            rim: rim_done.wrapping_sub(bevel_done),
        };
        match *shape {
            Shape::Squircle { radius, exponent, .. } => {
                self.radius = radius;
                self.exponent = exponent.max(2);
            }
            Shape::RoundedRect { radius, .. } => {
                self.radius = radius;
                self.exponent = 0;
            }
            _ => {
                self.radius = 0;
                self.exponent = 0;
            }
        }

        self.valid = true;
    }

    /// The shadow is the panel's, and painting it is the shadow's own job.
    pub fn paint_shadow(&self, target: &Surface, clip: Rect) {
        let _ = self.shadow.paint(target, clip);
    }

    pub fn blit(&self, target: &Surface, clip: Rect) {
        if !self.valid {
            return;
        }
        let area = self.panel.intersect(clip);
        if area.is_empty() {
            return;
        }
        if self.radius <= 0 {
            target.copy_rect(area, &self.layer, area);
            return;
        }
        // The layer is a rectangle; the panel is not. Outside the rounded
        // corner there is no panel, so the destination keeps what it had - the
        // scene - and the edge pixels are a mix of the two by coverage. A
        // straight copy there paints the layer's untouched buffer, which is
        // zero, which is a black wedge through every corner on the screen.
        let silhouette = if self.exponent > 1 {
            Shape::Squircle {
                rect: self.panel,
                radius: self.radius,
                exponent: self.exponent,
            }
        } else {
            Shape::RoundedRect {
                rect: self.panel,
                radius: self.radius,
            }
        };
        let radius = self.radius;
        let middle_left = (self.panel.x + radius).min(area.right());
        let middle_right = (self.panel.right() - radius).max(area.x);
        for y in area.y..area.bottom() {
            let band = y < self.panel.y + radius || y >= self.panel.bottom() - radius;
            if !band {
                let row = Rect::new(area.x, y, area.w, 1);
                target.copy_rect(row, &self.layer, row);
                continue;
            }
            for x in area.x..area.right() {
                let in_corner = x < middle_left || x >= middle_right;
                if !in_corner {
                    let color = self.layer.read(x, y);
                    target.write(x, y, color);
                    continue;
                }
                let coverage = silhouette.coverage(x, y);
                if coverage == 0 {
                    // Outside the panel: the destination stands, which is the
                    // scene showing through the corner.
                    continue;
                }
                let color = self.layer.read(x, y);
                if coverage >= gfx::shape::SAMPLES {
                    target.write(x, y, color);
                } else {
                    let alpha = (coverage * 255 / gfx::shape::SAMPLES) as u8;
                    target.blend(x, y, Color::rgba(color.r, color.g, color.b, alpha));
                }
            }
        }
    }

    /// Whether the panel's cache is current.
    pub fn is_valid(&self) -> bool {
        self.valid
    }
}

/// A quarter-scale surface in linear light: four 16-bit channels a pixel.
///
/// The blur happens here rather than on an 8-bit surface because a Gaussian
/// over sRGB bytes is a Gaussian over a logarithm. Eight bits of linear light
/// would not do instead: the whole interface lives between sRGB 12 and 70,
/// which is 0.004 to 0.06 in linear, so an 8-bit linear buffer would leave the
/// dark half of the design about four codes to be drawn in.
struct Wide {
    base: *mut u16,
    width: usize,
    height: usize,
}

impl Wide {
    fn new(words: &'static mut [u32], width: usize, height: usize) -> Self {
        Self {
            base: words.as_mut_ptr() as *mut u16,
            width,
            height,
        }
    }

    #[inline]
    fn at(&self, x: i32, y: i32) -> *mut u16 {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        let y = y.clamp(0, self.height as i32 - 1) as usize;
        // SAFETY: the clamp above keeps the index inside the buffer the caller
        // handed over, which is width * height * 4 u16 long by construction.
        unsafe { self.base.add((y * self.width + x) * 4) }
    }

    #[inline]
    fn read(&self, x: i32, y: i32) -> [i64; 4] {
        let at = self.at(x, y);
        // SAFETY: four channels of one pixel, inside the buffer.
        unsafe {
            [
                (*at) as i64,
                (*at.add(1)) as i64,
                (*at.add(2)) as i64,
                (*at.add(3)) as i64,
            ]
        }
    }

    #[inline]
    fn write(&mut self, x: i32, y: i32, value: [i64; 4]) {
        let at = self.at(x, y);
        // SAFETY: as above; each channel is clamped to sixteen bits here, so no
        // caller can write past the end of a channel.
        unsafe {
            for channel in 0..4 {
                *at.add(channel) = value[channel].clamp(0, 65535) as u16;
            }
        }
    }
}

/// Averages `step` x `step` blocks of `source` into `destination`, in linear
/// light: every sample is converted before it is summed, so the average is an
/// average of light rather than of encoded bytes.
/// How far the sample at a world point walks outward, and in which direction.
///
/// The direction is the distance field's gradient, the same way the bevel band
/// finds its normal: a box distance gives four flat pushes toward four edges
/// and nothing turning at the corners, which is a bevelled frame rather than a
/// lens. The gradient rotates smoothly around a rounded corner and is exact
/// along a straight edge.
///
/// The amount is `push` at the edge and falls to nothing at `reach` into the
/// face, with the reference's squared ease.
fn refraction_walk(shape: &Shape, push: i32, band: i32, x: i32, y: i32) -> (i32, i32) {
    const ONE: i64 = 1 << 16;
    let point_x = (x as i64) << 16;
    let point_y = (y as i64) << 16;
    let depth = -shape.distance(point_x, point_y);
    if depth <= 0 || depth >= (band as i64) << 16 {
        return (0, 0);
    }
    let gradient_x =
        shape.distance(point_x + ONE, point_y) - shape.distance(point_x - ONE, point_y);
    let gradient_y =
        shape.distance(point_x, point_y + ONE) - shape.distance(point_x, point_y - ONE);
    let length = gfx::shape::isqrt(gradient_x * gradient_x + gradient_y * gradient_y).max(1);
    let towards_edge = ((band as i64) << 16) - depth;
    let ease = towards_edge * towards_edge / ((band as i64) << 16);
    let walk = push as i64 * ease / (band as i64);
    // Both factors are 16.16, so the product is 32.32: divide the unit out to
    // land back in pixels, which is what the caller adds to a pixel coordinate.
    let walk_x = gradient_x * walk / (length * ONE);
    let walk_y = gradient_y * walk / (length * ONE);
    (walk_x as i32, walk_y as i32)
}

/// The same reduction, but each cell is read through the bend rather than
/// straight, so what gets blurred is the refracted backdrop.
///
/// This is the order the reference uses and the order the eye expects: the
/// surface is seen through the bend, so the bend is in the image before the
/// frost is. Blurring first and bending afterwards leaves the face a frosted
/// pane with a lens glued to its border, and no amount of rim tuning hides it.
/// The bend's own shear near the edge smears the blur there, which is where the
/// reference's thick edge comes from.
fn downsample_linear_refracted(
    source: &Surface,
    destination: &mut Wide,
    step: i32,
    shape: &Shape,
) {
    let width = destination.width as i32;
    let height = destination.height as i32;
    let origin_x = source.origin_x;
    let origin_y = source.origin_y;
    let samples = (step * step) as i64;
    let bounds = shape.bounds();
    // The survey's ios27 geometry: a band of `min(0.25 h, 20)` pt with a
    // displacement of `min(0.50 h, 60)` pt at the rim, falling to nothing at
    // the band's inner end. It is the reference implementation's measured
    // shape, not Apple's - Apple's own profile could not be measured out of the
    // capture we have - and it replaces a quadratic over half the surface that
    // was ten times too weak at the rim and seventeen times too wide.
    let band = (bounds.h / 4).min(20).max(1);
    let push = (bounds.h / 2).min(material().push());

    for y in 0..height {
        for x in 0..width {
            // One walk for the cell, at its centre: the cell is four pixels
            // across, so the field does not change inside it.
            let (walk_x, walk_y) =
                refraction_walk(shape, push, band, origin_x + x * step + step / 2, origin_y + y * step + step / 2);

            // Dispersion, before the frost rather than after it. The three
            // channels are displaced by different amounts, so each one reads
            // its own place in the room; then the cell is averaged and the
            // blur follows, which is the order the light takes. Doing this on
            // the blurred copy instead separates an image the blur has already
            // averaged back together, and it shows almost nothing: measured,
            // three levels against the fifty a hard edge gives here.
            // The spread is a fraction of the walk, so it is largest at the rim
            // and nothing where the walk is nothing - the flat face never sees
            // it - and it adds no colour of its own.
            let spread_x = walk_x * refraction::DISPERSION as i32 / 1000;
            let spread_y = walk_y * refraction::DISPERSION as i32 / 1000;
            let mut sum = [0i64; 4];
            for dy in 0..step {
                for dx in 0..step {
                    let left = origin_x + x * step + dx + walk_x;
                    let top = origin_y + y * step + dy + walk_y;
                    if spread_x == 0 && spread_y == 0 {
                        // No bend here, so nothing to separate: one read, the
                        // cost this pass had before the dispersion existed.
                        let color = source.read(left, top);
                        sum[0] += gfx::blend::to_linear(color.r) as i64;
                        sum[1] += gfx::blend::to_linear(color.g) as i64;
                        sum[2] += gfx::blend::to_linear(color.b) as i64;
                        sum[3] += color.a as i64;
                        continue;
                    }
                    let red = source.read(left - spread_x, top - spread_y);
                    let green = source.read(left, top);
                    let blue = source.read(left + spread_x, top + spread_y);
                    sum[0] += gfx::blend::to_linear(red.r) as i64;
                    sum[1] += gfx::blend::to_linear(green.g) as i64;
                    sum[2] += gfx::blend::to_linear(blue.b) as i64;
                    sum[3] += green.a as i64;
                }
            }
            destination.write(
                x,
                y,
                [
                    sum[0] / samples,
                    sum[1] / samples,
                    sum[2] / samples,
                    sum[3] / samples,
                ],
            );
        }
    }
}

fn downsample_linear(source: &Surface, destination: &mut Wide, step: i32) {
    let width = destination.width as i32;
    let height = destination.height as i32;
    let origin_x = source.origin_x;
    let origin_y = source.origin_y;
    let samples = (step * step) as i64;

    for y in 0..height {
        for x in 0..width {
            let mut sum = [0i64; 4];
            for dy in 0..step {
                for dx in 0..step {
                    let color = source.read(origin_x + x * step + dx, origin_y + y * step + dy);
                    sum[0] += gfx::blend::to_linear(color.r) as i64;
                    sum[1] += gfx::blend::to_linear(color.g) as i64;
                    sum[2] += gfx::blend::to_linear(color.b) as i64;
                    sum[3] += color.a as i64;
                }
            }
            destination.write(
                x,
                y,
                [
                    sum[0] / samples,
                    sum[1] / samples,
                    sum[2] / samples,
                    sum[3] / samples,
                ],
            );
        }
    }
}

/// One separable Gaussian pass over a wide surface, left to right.
fn convolve_horizontal(source: &Wide, destination: &mut Wide, taps: usize, kernel: &[i64]) {
    let width = source.width as i32;
    let height = source.height as i32;
    let half = taps as i32 / 2;
    let normaliser = 1i64 << (taps - 1);

    for y in 0..height {
        for x in 0..width {
            let mut sum = [0i64; 4];
            for tap in 0..taps as i32 {
                let color = source.read(x + tap - half, y);
                let weight = kernel[tap as usize];
                for channel in 0..4 {
                    sum[channel] += color[channel] * weight;
                }
            }
            destination.write(
                x,
                y,
                [
                    sum[0] / normaliser,
                    sum[1] / normaliser,
                    sum[2] / normaliser,
                    sum[3] / normaliser,
                ],
            );
        }
    }
}

/// One separable Gaussian pass over a wide surface, top to bottom.
fn convolve_vertical(source: &Wide, destination: &mut Wide, taps: usize, kernel: &[i64]) {
    let width = source.width as i32;
    let height = source.height as i32;
    let half = taps as i32 / 2;
    let normaliser = 1i64 << (taps - 1);

    for y in 0..height {
        for x in 0..width {
            let mut sum = [0i64; 4];
            for tap in 0..taps as i32 {
                let color = source.read(x, y + tap - half);
                let weight = kernel[tap as usize];
                for channel in 0..4 {
                    sum[channel] += color[channel] * weight;
                }
            }
            destination.write(
                x,
                y,
                [
                    sum[0] / normaliser,
                    sum[1] / normaliser,
                    sum[2] / normaliser,
                    sum[3] / normaliser,
                ],
            );
        }
    }
}

/// The vertical half of the frost cloud, folded into the base as it lands.
///
/// `destination` already holds the base blur, and is written with the base and
/// the cloud combined: in a dark appearance the cloud may only darken, and it
/// takes 90 percent of however much darker it is. Reading the source and
/// writing the destination are different buffers, so the base is still there to
/// blend with.
fn convolve_vertical_frost(source: &Wide, destination: &mut Wide, taps: usize, kernel: &[i64]) {
    let width = source.width as i32;
    let height = source.height as i32;
    let half = taps as i32 / 2;
    let normaliser = 1i64 << (taps - 1);

    for y in 0..height {
        for x in 0..width {
            let mut sum = [0i64; 4];
            for tap in 0..taps as i32 {
                let color = source.read(x, y + tap - half);
                let weight = kernel[tap as usize];
                for channel in 0..4 {
                    sum[channel] += color[channel] * weight;
                }
            }
            let base = destination.read(x, y);
            let mut blended = [0i64; 4];
            for channel in 0..4 {
                let cloud = sum[channel] / normaliser;
                let darker = if cloud < base[channel] { cloud } else { base[channel] };
                blended[channel] =
                    base[channel] + (darker - base[channel]) * CLOUD_WEIGHT / CLOUD_WEIGHT_OF;
            }
            destination.write(x, y, blended);
        }
    }
}

/// The face: what a panel does to the light that comes through it.
///
/// A panel is not a grey rectangle with a tint on it. It takes the colour of
/// what is behind it, compresses that colour's luminance into a narrow band and
/// carries its chroma through, amplified. The band is why a panel is never a
/// dark hole (its floor is 0.107, not 0) and never blows out (the taper, capped
/// by the un-fitted max_luma); the chroma multiplier is why a yellow cover
/// behind a bar makes the bar amber instead of grey.
///
/// The dark row is measured, not fitted. Off the platform's own over-dark
/// reference the disc interior reads p5/p50/p95 = 27.3 / 28.7 / 30.3 over a
/// backdrop ring spanning 1.0 to 48.5, which is a floor of 0.107 and a slope of
/// 0.063 in encoded sRGB. A backdrop at sRGB 20 through this transform gives
/// sRGB 29.
///
/// Every number here is encoded sRGB, the space the backdrop is stored in. The
/// face is a tone curve and lives in that space end to end; only the blur
/// converts to linear. There is exactly one conversion boundary in the pipeline
/// and it is at the blur (G3b). Reading the black and white pair as a range to
/// normalise 0.125 onto 1.125 is the misreading that turns a backdrop of sRGB
/// 20 into sRGB 100 (G3c).
/// The material's one base colour. Every surface in the system is this
/// substance: the backdrop changes how much light is in it, never what colour
/// it is. Five surfaces that each derived their hue from the backdrop came out
/// as five substances - warm on the left, cool on the right, dark at the bottom
/// - and no amount of matching rims and corners makes five substances read as
/// one material.
///
/// The value is the window's own warmth, measured off the running build and
/// taken back through its elevation: a warm dark umber.
pub const BASE: Color = Color::rgb(0x3a, 0x2c, 0x24);

/// The backdrop luminance at which the base comes out at its own value. Above
/// it the surface brightens, below it darkens, and the hue does not move.
pub const REFERENCE_LUMA: f32 = 45.0;

/// What the face's response used to be: a multiply clamped to this range. Kept
/// because the comparison in `FACE_BLACK` is against these numbers.
pub const GAIN_MIN: f32 = 0.50;
pub const GAIN_MAX: f32 = 1.35;

/// The reference law's shape, taken relative to the luminance our base was
/// tuned against.
///
/// The survey's law is a display-referred remap written for a bright
/// photographic wallpaper: it sets the face's luminance into
/// `[faceBlack, faceWhite]`. Applied as absolute luminances to a dark scene and
/// a warm base it imports their scene along with their curve - the rail went 36
/// to 72 and the panel top 29 to 56, and the five surfaces collapsed into one
/// warm haze. What transfers is the shape: how fast the face brightens as the
/// backdrop brightens, and where it saturates. So the curve is evaluated twice,
/// at the backdrop and at `REFERENCE_LUMA`, and the face takes the ratio. At the
/// reference luminance the gain is exactly 1.0 by construction, so the base
/// keeps the tone it was tuned to and only its response to the scene is new.
///
/// Over this scene, whose backdrop runs from sRGB 10 to 90, that is a gain of
/// 0.58 to 1.41 against the old clamp's 0.50 to 1.35: a little wider at both
/// ends and centred on the base instead of on an arbitrary midpoint.
pub const FACE_BLACK: f32 = 0.125;
pub const FACE_WHITE: f32 = 1.125;
/// The ceiling, as a fraction of the range, for a surface this large. The
/// reference pulls it down for large surfaces and lets a small control keep
/// more: `max(0.35, 0.6 * (1 - large))`.
pub const FACE_MAX_LUMA_LARGE: f32 = 0.35;

/// The reference law at one backdrop level, 0 to 1.
fn face_target(level: f32) -> f32 {
    let taper = 1.0 + (FACE_MAX_LUMA_LARGE - 1.0) * level;
    FACE_BLACK + (FACE_WHITE - FACE_BLACK) * level * taper
}

/// The face: what a surface does to the light that comes through it.
///
/// One base colour, modulated in luminance by the backdrop. The scene still
/// shows through - as light and shade rather than as five colours.
#[derive(Clone, Copy)]
pub struct Face {
    /// The tint the surface carries. The material does not vary with size,
    /// because one material does not; it varies with *job*, and there are two
    /// jobs - a surface you see through and the frame that holds them.
    pub base: Color,
    /// How much of the surface is the tint rather than the backdrop, in
    /// percent. Twelve for glass; more for a frame, because a frame is not a
    /// window and must not transmit what is behind it.
    pub tint: u32,
}

impl Face {
    pub const DARK: Face = Face { base: BASE, tint: 12 };

    /// The frame's face.
    ///
    /// The rail is the one surface whose whole job is to be a boundary, and at
    /// twelve percent it fails at it: its tint is brighter than the scene, so
    /// it always sits a few levels above its own surroundings and reads as a
    /// card laid on the picture rather than as the frame around it. A frame
    /// therefore takes the same colour at less light and holds much more of it:
    /// the rail stops transmitting, and the scene stops showing through the
    /// thing that is supposed to bound it.
    pub const FRAME: Face = Face {
        base: Color::rgb(
            (BASE.r as u32 * FRAME_SHARE / 100) as u8,
            (BASE.g as u32 * FRAME_SHARE / 100) as u8,
            (BASE.b as u32 * FRAME_SHARE / 100) as u8,
        ),
        tint: FRAME_TINT,
    };

    /// The share of the surface that is tint rather than backdrop, in percent.
    ///
    /// Apple's `glassColor` for ios27Dark is `0x1FFFFFFF` - white at twelve
    /// percent - and for ios27Light `0x87F8F8F8`, fifty-three. The hue here is
    /// ours; the alpha is theirs, because the alpha is what decides whether a
    /// surface reads as a colour laid on a picture or as a sheet of glass with
    /// the picture inside it.


    /// The face: the backdrop seen through the tint.
    ///
    /// At twelve percent the surface is mostly what is behind it, which is
    /// what Apple's dark glass is. It only works over a backdrop with
    /// structure - over a flat ramp this is a rectangle of nothing - and the
    /// scene now has structure, which is why this can be a value rather than a
    /// taste.
    pub fn apply(&self, sample: Color) -> Color {
        let mix = |backdrop: u8, tint: u8| {
            ((backdrop as u32 * (100 - self.tint) + tint as u32 * self.tint) / 100) as u8
        };
        Color::rgba(
            mix(sample.r, self.base.r),
            mix(sample.g, self.base.g),
            mix(sample.b, self.base.b),
            sample.a,
        )
    }

    pub fn for_short_side(_short: i32) -> Face {
        Face::DARK
    }

}

/// The finished blur, back to the sRGB bytes the rest of the renderer samples.
fn to_srgb(source: &Wide, destination: &Surface) {
    let width = destination.width as i32;
    let height = destination.height as i32;
    for y in 0..height {
        for x in 0..width {
            let color = source.read(x, y);
            destination.write(
                x,
                y,
                Color::rgba(
                    gfx::blend::to_srgb(color[0] as u32),
                    gfx::blend::to_srgb(color[1] as u32),
                    gfx::blend::to_srgb(color[2] as u32),
                    color[3].clamp(0, 255) as u8,
                ),
            );
        }
    }
}

/// Bilinear interpolation of four mask samples, weights out of 255.
fn bilinear_u8(top_left: u8, top_right: u8, bottom_left: u8, bottom_right: u8, fx: u32, fy: u32) -> u32 {
    let top = top_left as u32 * (255 - fx) + top_right as u32 * fx;
    let bottom = bottom_left as u32 * (255 - fx) + bottom_right as u32 * fx;
    // Divided by 255 twice with a multiply and a shift rather than by 65,025
    // once: a division is the most expensive instruction in this loop, and this
    // loop runs over every pixel of every shadow on the screen. The identity is
    // x / 255 == (x * 257 + 257) >> 16 for every x below 65,536, so the two
    // divisions are two multiplies and two shifts and the result is the same.
    let total = top as u64 * (255 - fy) as u64 + bottom as u64 * fy as u64;
    let once = ((total * 257 + 257) >> 16) as u32;
    (once * 257 + 257) >> 16
}

/// Bilinear sample at a 16.16 coordinate in the surface's own pixels.
fn sample_bilinear(surface: &Surface, u: i64, v: i64) -> Color {
    let left = (u >> 16) as i32;
    let top = (v >> 16) as i32;
    let fx = ((u >> 8) & 0xff) as u8;
    let fy = ((v >> 8) & 0xff) as u8;
    let width = surface.width as i32;
    let height = surface.height as i32;

    let left_index = left.clamp(0, width - 1);
    let right_index = (left + 1).clamp(0, width - 1);
    let top_index = top.clamp(0, height - 1);
    let bottom_index = (top + 1).clamp(0, height - 1);

    let top_left = surface.read(left_index, top_index);
    let top_right = surface.read(right_index, top_index);
    let bottom_left = surface.read(left_index, bottom_index);
    let bottom_right = surface.read(right_index, bottom_index);

    top_left
        .lerp(top_right, fx)
        .lerp(bottom_left.lerp(bottom_right, fx), fy)
}
