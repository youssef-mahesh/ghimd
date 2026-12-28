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

pub use tokens::scene::{Band, Ridge, Scene};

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
        // The cool side of the sky, which is what makes the warm side read as a
        // source rather than as a field.
        light_lobe(target, area, self.cool_x, self.cool_y, self.cool_radius, self.cool);

        // Cloud bands, before the ridges: they are the sky's own structure and
        // the ridges cut through them. Noise at the band's own cell size, so
        // the detail is at 30 to 80 px where the blur softens it rather than
        // erasing it.
        let height = (area.bottom() - area.y).max(1);
        for band in self.bands.iter() {
            if band.colour.a == 0 || band.height <= 0 {
                continue;
            }
            let flat_top = area.y + height * band.top as i32 / 255;
            let bottom = (flat_top + band.height).min(area.bottom());
            for y in flat_top..bottom {
                // Soft at both ends: a band with a hard edge is a rectangle.
                let from_top = y - flat_top;
                let from_bottom = bottom - 1 - y;
                let edge = from_top.min(from_bottom).min(64) as u32;
                let fade = (edge * 255 / 64).min(255);
                for x in area.x..area.right() {
                    // Two octaves: the cell gives the band's shape and the
                    // third-cell gives it an edge, so the detail is at 20 to
                    // 70 px and survives the blur.
                    let cell = band.cell.max(3);
                    let n = (noise(x, y, cell) * 2 + noise(x, y, cell / 3)) / 3;
                    // A threshold, not a wash: below 96 there is no cloud, above
                    // it the band builds to full strength. That is what gives
                    // the sky edges at 20 to 70 px instead of a slow gradient.
                    let body = ((n as i32 - 96).clamp(0, 255) * 2).min(255) as u32;
                    let alpha = (band.colour.a as u32 * fade / 255 * body / 255) as u8;
                    if alpha == 0 {
                        continue;
                    }
                    target.blend(x, y, band.colour.with_alpha(alpha));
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
                // A ridge darkens toward its base: a silhouette with one flat
                // colour is a shape, not terrain.
                let span = (area.bottom() - top).max(1);
                let mut y = top;
                while y < area.bottom() {
                    let depth = ((y - top) * 255 / span) as u32;
                    let shade = 255 - depth * 90 / 255;
                    target.blend(x, y, ridge.color.scaled_alpha(shade as u32, 255));
                    y += 1;
                }
            }
            if ridge.mist == 0 || self.mist_height <= 0 {
                continue;
            }
            let base = ridge.base.min(area.bottom());
            let mist_top = (ridge.base - self.mist_height).max(area.y);
            for y in mist_top..base {
                let depth = base - y;
                let fade = 255 - (depth * 255 / self.mist_height).min(255);
                // The mist is not a flat band: noise at `mist_cell` breaks it
                // up, so it has structure for the blur to smear and for a panel
                // to show through. Without this the band is a gradient, and a
                // gradient behind glass tells you nothing.
                let body = if self.mist_cell > 0 {
                    let n = noise(area.x, y, self.mist_cell);
                    (255 + n) / 2
                } else {
                    255
                };
                let alpha = (self.mist.a as u32 * fade as u32 / 255 * ridge.mist as u32 / 255
                    * body as u32
                    / 255) as u8;
                if alpha == 0 {
                    continue;
                }
                target.fill_rect(Rect::new(area.x, y, area.w, 1), self.mist.with_alpha(alpha));
            }
        }

        // The grain last, over everything: the scene is the one place film
        // grain belongs (section 6 forbids it on a surface). It is what stops
        // the sky being a ramp at the 2 to 30 px detail the glass needs to show
        // anything, and it is deterministic - the same hash on every boot, so
        // the scene is still.
        if self.grain > 0 {
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    let below = target.read(x, y);
                    let jitter = (hash(x, y) & 0xff) as i32 - 128;
                    let delta = jitter * self.grain / 128;
                    let shift = |channel: u8| (channel as i32 + delta).clamp(0, 255) as u8;
                    target.write(
                        x,
                        y,
                        Color::rgba(shift(below.r), shift(below.g), shift(below.b), below.a),
                    );
                }
            }
        }
    }
}

/// A deterministic hash of a pixel: no state, no table, the same number on
/// every boot. This is what makes the grain and the mist the same scene twice.
fn hash(x: i32, y: i32) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x27d4_eb2d)
        .wrapping_add((y as u32).wrapping_mul(0x1656_67b1));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2545_f491);
    h ^ (h >> 13)
}

/// Bilinear value noise in 0 to 255 on cells of `cell` pixels: the mist's
/// structure, at the scale the guide asks the scene to carry detail at.
fn noise(x: i32, y: i32, cell: i32) -> u32 {
    let cell = cell.max(1);
    let cx = x.div_euclid(cell);
    let cy = y.div_euclid(cell);
    let fx = (x.rem_euclid(cell) * 255 / cell) as u32;
    let fy = (y.rem_euclid(cell) * 255 / cell) as u32;
    let a = hash(cx, cy) & 0xff;
    let b = hash(cx + 1, cy) & 0xff;
    let c = hash(cx, cy + 1) & 0xff;
    let d = hash(cx + 1, cy + 1) & 0xff;
    let top = a * (255 - fx) + b * fx;
    let bottom = c * (255 - fx) + d * fx;
    (top * (255 - fy) + bottom * fy) / (255 * 255)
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
