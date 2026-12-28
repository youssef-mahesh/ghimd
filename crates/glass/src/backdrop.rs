//! The backdrop: a place, not a gradient.
//!
//! A smooth gradient behind glass tells you nothing, so the glass has nothing
//! to bend. A scene with edges in it — ridges going back into mist, one soft
//! light — gives the blur something to smear and the bevel something to
//! compress, which is what makes a panel read as a sheet of glass in front of
//! a place rather than a rectangle painted on a wall.
//!
//! Everything here is data: a top and bottom ink, a light, and a few ridges
//! with their own height, period, phase and colour. The default is neutral
//! grey — no hue anywhere — and a theme file can replace any of it without a
//! line of code changing.
//!
//! There is no randomness. The ridge line is a triangle wave, so it is the same
//! scene on every boot, and a scene that can be described in a file is a scene
//! someone else can write.

use gfx::Draw;
use gfx::blend::Blend;
use gfx::blend::Color;
use gfx::surface::{Rect, Surface};

pub use tokens::scene::{Ridge, Scene};

/// Painting the scene. The data is in the tokens crate; turning it into pixels
/// needs a surface, so it lives here.
pub trait Backdrop {
    fn paint(&self, target: &Surface, area: Rect);
}

impl Backdrop for Scene {
    /// Paints the scene into `area`.
    fn paint(&self, target: &Surface, area: Rect) {
        // The sky: one ramp, darker at the top.
        let height = (area.bottom() - area.y).max(1);
        for y in area.y..area.bottom() {
            let t = ((y - area.y) * 255 / height) as u8;
            let sky = self.sky_top.lerp(self.sky_bottom, t);
            target.fill_rect(Rect::new(area.x, y, area.w, 1), sky);
        }

        // The light, behind everything: a small bright core inside a long
        // tail. One lobe cannot do both jobs. A wide even glow has no gradient
        // steep enough for the bevel to bend and it lifts the whole page; a
        // tight one has nothing for the blur to spread. The two together give
        // the refraction an edge to work on without moving the page's dark end.
        light_lobe(target, area, self.light_x, self.light_y, self.light_core_radius, self.light_core);
        light_lobe(target, area, self.light_x, self.light_y, self.light_radius, self.light);

        // Ridges far to near. Each is followed by the mist at its foot: the
        // ridge goes back into it, and the next ridge comes out in front.
        for ridge in self.ridges.iter() {
            if ridge.amplitude <= 0 {
                continue;
            }
            for x in area.x..area.right() {
                let top = ridge.height_at(x).clamp(area.y, area.bottom());
                if top >= area.bottom() {
                    continue;
                }
                target.fill_rect(Rect::new(x, top, 1, area.bottom() - top), ridge.color);
            }
            if ridge.mist == 0 || self.mist_height <= 0 {
                continue;
            }
            let base = ridge.base.min(area.bottom());
            let mist_top = (ridge.base - self.mist_height).max(area.y);
            for y in mist_top..base {
                let depth = base - y;
                let fade = 255 - (depth * 255 / self.mist_height).min(255);
                let alpha =
                    (self.mist.a as u32 * fade as u32 / 255 * ridge.mist as u32 / 255) as u8;
                if alpha == 0 {
                    continue;
                }
                target.fill_rect(Rect::new(area.x, y, area.w, 1), self.mist.with_alpha(alpha));
            }
        }
    }
}

/// One radial lobe: brightest at its centre, gone by its radius, squared so
/// the edge of the lobe has no seam.
fn light_lobe(
target: &Surface,
    area: Rect,
    centre_x: i32,
    centre_y: i32,
    radius: i32,
    colour: Color,
) {
    if colour.a == 0 || radius <= 0 {
        return;
    }
    let r2 = radius * radius;
    let top = (centre_y - radius).max(area.y);
    let bottom = (centre_y + radius).min(area.bottom());
    let left = (centre_x - radius).max(area.x);
    let right = (centre_x + radius).min(area.right());
    for y in top..bottom {
        let dy = y - centre_y;
        for x in left..right {
            let dx = x - centre_x;
            let d2 = dx * dx + dy * dy;
            if d2 >= r2 {
                continue;
            }
            let fall = 255 - (d2 * 255 / r2) as u32;
            let alpha = (colour.a as u32 * (fall * fall / 255) / 255) as u8;
            if alpha == 0 {
                continue;
            }
            target.blend(x, y, colour.with_alpha(alpha));
        }
    }
}
