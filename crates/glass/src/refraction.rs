//! The bevel of the glass: displacement, refraction, and the rim highlight.
//!
//! Liquid Glass is displacement first and blur second. The flat interior of a
//! panel scatters and tints what is behind it, but the thin band around its rim
//! behaves like the edge of a lens: it bends the backdrop, compressing what is
//! just outside the panel into a legible band along the edge, and the same
//! curvature drives a specular highlight.
//!
//! The maths, per pixel in the band:
//!
//! 1. The shape's signed distance field says how far the pixel is from the
//!    edge, negative inside.
//! 2. Its gradient gives the surface normal there, which is the direction the
//!    surface faces as it curves away.
//! 3. The backdrop is sampled along that normal, offset by a distance that
//!    falls off towards the inside of the band, scaled by the index of
//!    refraction. That is the refraction.
//! 4. The same normal drives the rim highlight through a Fresnel term: the
//!    bevel curves away from the viewer, so at the silhouette the surface is
//!    seen at a grazing angle and reflects much more light. Schlick's
//!    approximation of that is what makes a rim read as glass rather than as a
//!    painted outline.
//!
//! The distance field is `shape::Shape`'s, the same one that antialiases the
//! panel's edge, so the rim can never disagree with the silhouette.

use gfx::Draw;
use gfx::blend::Blend;
use gfx::blend::Color;
use gfx::shape::{isqrt, Shape};
use gfx::surface::{Rect, Surface};
use tokens::tokens::glass as glass_tokens;

/// The light direction the specular sheen comes from, as a unit vector in
/// 16.16 fixed point: down and to the left, because that is where the scene's
/// one light sits. The rim has to agree with the room it is in - a rim lit from
/// the top left over a light at the bottom left is the kind of disagreement
/// that reads as wrong without anyone being able to say why.
const LIGHT_X: i64 = -46341; // -0.7071
const LIGHT_Y: i64 = 46341; // 0.7071

/// Reflectance of glass at normal incidence, in 16.16 fixed point: 4%.
const FRESNEL_NORMAL_INCIDENCE: i64 = 2621;

const ONE: i64 = 65536;

/// The numbers that shape the rim. They come from `tokens::glass`.
#[derive(Clone, Copy)]
pub struct Bevel {
    pub width: i32,
    pub max_shift: i32,
    pub index_of_refraction: i32,
    pub highlight: Color,
    /// The rim's ramp in pixels. Four on the shipped material, which is the
    /// curve a person can see; one on the tight material, which is the width
    /// the Apple capture measured on a 48 pt control and the floor at a
    /// framebuffer of one pixel per point.
    pub ramp: i64,
}

impl Bevel {
    pub const DEFAULT: Bevel = Bevel {
        width: glass_tokens::BEVEL_WIDTH,
        max_shift: glass_tokens::BEVEL_SHIFT,
        index_of_refraction: glass_tokens::IOR,
        highlight: glass_tokens::RIM,
        ramp: BEVEL_RAMP,
    };

    /// The bevel the chosen material asks for. This is the one call a caller
    /// makes, so the material's rim width reaches every surface through one
    /// place rather than being passed down by hand.
    pub fn current() -> Bevel {
        Bevel {
            ramp: crate::glass::material().ramp(),
            ..Bevel::DEFAULT
        }
    }
}

/// Bilinear sample of a backdrop at a 16.16 screen coordinate. The surface's
/// origin is the backdrop's top-left on screen, so the coordinates here are
/// the same ones the panel is drawn in.
pub fn sample_backdrop(backdrop: &Surface, x: i64, y: i64) -> Color {
    let left = (x >> 16) as i32;
    let top = (y >> 16) as i32;
    let fx = ((x >> 8) & 0xff) as u8;
    let fy = ((y >> 8) & 0xff) as u8;

    let top_left = backdrop.read(left, top);
    let top_right = backdrop.read(left + 1, top);
    let bottom_left = backdrop.read(left, top + 1);
    let bottom_right = backdrop.read(left + 1, top + 1);

    top_left
        .lerp(top_right, fx)
        .lerp(bottom_left.lerp(bottom_right, fx), fy)
}

/// Paints the bevel band of a panel: the refracted backdrop, the highlight and
/// the inner line. The flat interior is left to the caller.
/// The ramp the bevel's highlight falls over, in pixels, and its height in
/// tenths of what the profile gives.
pub const BEVEL_RAMP: i64 = 4;
pub const BEVEL_HIGHLIGHT: i64 = 2;

/// How far apart the three channels bend, in thousandths of the bend itself.
///
/// A phone's glass bar was measured across its rim: a warm fringe rising to
/// +68 in red-minus-blue inside the rim over four or five pixels, the sign
/// flipping at the rim, and a cool band reaching -45 over about four pixels
/// outside it, that outer band also being the bright specular edge. The
/// separation there is around five pixels on a bend of tens of pixels, so the
/// spread is a fraction of the bend rather than a fixed number of pixels.
///
/// Twenty thousandths, two per cent, is what real glass does: soda-lime's index
/// moves about that much across the visible band. It is not chosen to be seen.
/// On this scene it is not seen - the backdrop's red-minus-blue spans 57 levels
/// across the whole frame, so two per cent of a bend lands on nearly the same
/// colour - and it will only show where a window's edge crosses text or another
/// window, which is where the reference's own fringes live.
pub const DISPERSION: i64 = 20;

pub fn paint(
    target: &Surface,
    backdrop: &Surface,
    origin: (i32, i32),
    scale: i32,
    shape: &Shape,
    tint: Color,
    bevel: &Bevel,
    clip: Rect,
) {
    let band = (bevel.width.max(1) as i64) << 16;
    let area = shape.bounds().intersect(clip);
    if area.is_empty() {
        return;
    }

    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            let point_x = (x as i64) << 16;
            let point_y = (y as i64) << 16;
            let distance = shape.distance(point_x, point_y);
            if distance > 0 {
                continue; // outside the panel
            }
            let depth = -distance;
            if depth > band {
                continue; // the flat interior: somebody else's job
            }

            // The normal is the gradient of the distance field, found by
            // sampling it either side of the pixel.
            let gradient_x = shape.distance(point_x + ONE, point_y)
                - shape.distance(point_x - ONE, point_y);
            let gradient_y = shape.distance(point_x, point_y + ONE)
                - shape.distance(point_x, point_y - ONE);
            let length = isqrt(gradient_x * gradient_x + gradient_y * gradient_y).max(1);
            let normal_x = gradient_x * ONE / length;
            let normal_y = gradient_y * ONE / length;

            // How far into the band this pixel is: 0 at the rim, ONE at the
            // inner edge of the band.
            let depth_ratio = depth * ONE / band;
            let towards_inside = ONE - depth_ratio;
            // The bend is strongest right at the rim and fades out.
            let falloff = towards_inside * towards_inside / ONE;

            // Displace outwards, along the normal: the band then shows what
            // lies beyond the edge, compressed into it, which is what a lens
            // with thickness does and what makes the edge read as thick rather
            // than as a drawn line. Sampling inwards instead can only ever show
            // the pane's own tint, which is why the first version of this was
            // invisible: the band's own interior is nearly uniform.
            //
            // The sample may cross the edge, but the band still carries the
            // tint and the blurred backdrop on top of it, so it reads as glass
            // bending the room rather than as a hole; and the falloff keeps the
            // displacement smooth to zero at the inner edge, so there is no
            // step where the band meets the flat interior.
            let strength = falloff * (bevel.index_of_refraction - 100) as i64 / 50;
            let shift = ((bevel.max_shift as i64) << 16) * strength / ONE;
            let sample_x = point_x + normal_x * shift / ONE;
            let sample_y = point_y + normal_y * shift / ONE;

            // The tint darkens the sample rather than laying a grey over it: a
            // grey overlay neutralises the hue, which is the same "different
            // colour" defect as a face derived from its backdrop - and on the
            // command bar it made the rim read 66,62,61 while everything else
            // on the screen was umber at hue 21.
            // The band reads the surface it is given, at that surface's own
            // scale: the face's blurred, refracted copy when the bevel is a lip
            // on a bend that is already there, the sharp backdrop when it is
            // the only bend there is.
            // A surface without a margin has nothing outside itself, and the
            // bend reaches past it: the blurred copy is exactly the panel, so
            // the sample is clamped into it rather than read as zero, which is
            // a black band along every edge.
            let widest = ((backdrop.width as i64) - 1) << 16;
            let tallest = ((backdrop.height as i64) - 1) << 16;
            let local_x = ((sample_x - ((origin.0 as i64) << 16)) / scale as i64).clamp(0, widest);
            let local_y = ((sample_y - ((origin.1 as i64) << 16)) / scale as i64).clamp(0, tallest);
            let sample = sample_backdrop(backdrop, local_x, local_y);
            let keep = 1.0 - (tint.a as f32 / 255.0) * 0.55;
            let channel = |v: u8| (v as f32 * keep).min(255.0) as u8;
            let mut color = Color::rgba(
                channel(sample.r),
                channel(sample.g),
                channel(sample.b),
                sample.a,
            );

            // Fresnel. The gradient normal above is 2D: it says which way the
            // edge faces, not how far the surface tilts. The tilt comes from
            // the bevel's profile, modelled as a quarter circle: at the rim
            // the surface is edge-on to the viewer, at the inner edge of the
            // band it is flat again.
            // The bevel is the surface turning away from the eye, so its
            // profile follows that turn: brightest at the outer pixel, falling
            // away fastest at the edge. Schlick's fifth power is the physical
            // curve and it is also a one-pixel spike - measured, the rim read
            // 142 and the next pixel in read 31 - so the profile here is
            // squared over a four-pixel ramp, which is the curve a person can
            // see and the guide asks for.
            let ramp = bevel.ramp * ONE;
            let t = (ramp - depth).clamp(0, ramp);
            let falloff = t * t / (ramp * ramp / ONE);

            // A directional sheen from the light, so the rim is brighter where
            // the light is rather than uniformly bright.
            let towards_light = (normal_x * LIGHT_X + normal_y * LIGHT_Y) / ONE;
            let sheen = if towards_light > 0 {
                ONE / 4 + towards_light * towards_light / ONE * 3 / 4
            } else {
                ONE / 4
            };

            // A bevel is a suggestion, not a line. Measured before this, the
            // ramp reached 88 at the edge against a face of 49, so the panel's
            // edge was the loudest thing on the screen and quieting the rim
            // could not quiet it. The ramp keeps its shape and loses eight
            // tenths of its height: a panel is the lowest thing on the
            // elevation curve and the lowest thing should be the quietest.
            let highlight = falloff * sheen / ONE * BEVEL_HIGHLIGHT / 10;
            let alpha = highlight * bevel.highlight.a as i64 / ONE;
            if alpha > 0 {
                // The bevel brightens the surface's own colour rather than
                // painting white over it. White over an umber face is a neutral
                // grey band, which is the same "different colour" defect as a
                // face derived from its backdrop - in one element, on every
                // panel's edge.
                let gain = 1.0 + (alpha as f32 / 255.0) * 1.6;
                let channel = |v: u8| (v as f32 * gain).min(255.0) as u8;
                color = Color::rgba(
                    channel(color.r),
                    channel(color.g),
                    channel(color.b),
                    color.a,
                );
            }

            // Fade the bevel out towards the flat interior, so the refracted
            // image crossfades into the blurred one instead of meeting it at a
            // hard seam. One pixel of coverage at the outer edge keeps the
            // silhouette as smooth as the rest of the shape.
            let edge = (depth + ONE / 2).clamp(0, ONE);
            let fade = (ONE - depth_ratio).clamp(0, ONE);
            let coverage = edge * fade / ONE;
            target.blend(
                x,
                y,
                color.with_alpha((color.a as i64 * coverage / ONE) as u8),
            );

        }
    }
}
