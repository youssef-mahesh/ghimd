//! Drawing on a surface: one pixel at a time, and a rectangle of them.
//!
//! The surface itself is the ABI's, because a program needs to be handed one.
//! Mixing a colour into it is the rasteriser's, because that is where the sRGB
//! transfer lives. This trait is the seam between the two.

use crate::blend::{Blend, Color};
use abi::surface::{Rect, Surface};

pub trait Draw {
    /// `color` drawn over the pixel at (`x`, `y`).
    fn blend(&self, x: i32, y: i32, color: Color);
    /// A rectangle filled with `color`, blended if it is translucent.
    fn fill_rect(&self, rect: Rect, color: Color);
    /// One row of `color` from `from` to `to`, exclusive, clipped to the
    /// surface. This is the unit a shape's interior arrives in: it is flat, so
    /// it is handed over as a run rather than as pixels, and the encoded colour
    /// is worked out once instead of once per pixel.
    fn fill_span(&self, y: i32, from: i32, to: i32, color: Color);
}

impl Draw for Surface {
    fn blend(&self, x: i32, y: i32, color: Color) {
        match color.a {
            0 => {}
            255 => self.write(x, y, color),
            _ => {
                let below = self.read(x, y);
                self.write(x, y, color.over(below));
            }
        }
    }

    /// Fills a rectangle, blended. The rectangle is clipped to the surface.
    fn fill_rect(&self, rect: Rect, color: Color) {
        let area = rect.intersect(self.bounds());
        if area.is_empty() || color.a == 0 {
            return;
        }

        if color.a == 255 {
            // Opaque: no need to read what was there.
            let pixel = self.format.encode(color);
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    unsafe { self.pointer_at(x, y).write_volatile(pixel) };
                }
            }
        } else {
            for y in area.y..area.bottom() {
                for x in area.x..area.right() {
                    self.blend(x, y, color);
                }
            }
        }
    }

    fn fill_span(&self, y: i32, from: i32, to: i32, color: Color) {
        if color.a == 0 || y < 0 || y >= self.height as i32 {
            return;
        }
        let start = from.max(0);
        let end = to.min(self.width as i32);
        if end <= start {
            return;
        }
        if color.a == 255 {
            let pixel = self.format.encode(color);
            for x in start..end {
                // SAFETY: the row is inside the surface and the columns are
                // clipped to its width above.
                unsafe { self.pointer_at(x, y).write_volatile(pixel) };
            }
        } else {
            for x in start..end {
                self.blend(x, y, color);
            }
        }
    }
}
