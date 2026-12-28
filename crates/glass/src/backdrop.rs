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

        // The light, behind everything: a soft radial falloff, brightest at
        // its centre and gone by its radius, so the sky above the far ridge
        // lifts and the ridges stay in silhouette.
        let radius = self.light_radius;
        if self.light.a > 0 && radius > 0 {
            let r2 = radius * radius;
            let top = (self.light_y - radius).max(area.y);
            let bottom = (self.light_y + radius).min(area.bottom());
            let left = (self.light_x - radius).max(area.x);
            let right = (self.light_x + radius).min(area.right());
            for y in top..bottom {
                let dy = y - self.light_y;
                for x in left..right {
                    let dx = x - self.light_x;
                    let d2 = dx * dx + dy * dy;
                    if d2 >= r2 {
                        continue;
                    }
                    let fall = 255 - (d2 * 255 / r2) as u32;
                    let alpha = (self.light.a as u32 * (fall * fall / 255) / 255) as u8;
                    if alpha == 0 {
                        continue;
                    }
                    target.blend(x, y, self.light.with_alpha(alpha));
                }
            }
        }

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
