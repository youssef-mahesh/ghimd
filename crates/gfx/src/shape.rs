//! Shapes, and the one rasteriser that draws them.
//!
//! Every surface in this system is a [`Shape`]: a rounded rectangle, a
//! squircle, a pill, a circle, or a closed path. Nothing outside this file
//! does corner maths. The rasteriser is a single function that answers, for
//! each pixel, how much of it the shape covers, and every fill, stroke, glass
//! panel and icon goes through it.
//!
//! Coverage comes from the distance field, not from blurring: a pixel whose
//! centre is more than a pixel inside the shape is full, one more than a pixel
//! outside is empty, and the pixels on the edge are tested with a 4x4 grid of
//! sample points. That is exact enough to read as smooth at 1:1 and it costs
//! sixteen tests only where the edge actually is.
//!
//! The distance field is also what the glass bevel uses: the gradient of the
//! same field is the surface normal there, so the rim highlight and the shape
//! of the rim can never disagree.
//!
//! Two rules earned the hard way, and both cost a frame when they are broken:
//! a scan that walks in from an end must be bounded by the geometry that
//! justifies it, or a row that is entirely edge walks its whole width and finds
//! nothing; and a damaged rectangle must be the size of the work rather than
//! the size of the thing it belongs to. A caret that repaints its field, a
//! span search that searches the whole row and a hairline that walks its band
//! are the same mistake in three places, and the next one will not look like
//! them.

use crate::draw::Draw;
use tokens::tokens::stroke;
use crate::blend::Color;
use crate::surface::{Rect, Surface};

/// Sample points per pixel: a 4x4 grid.
pub const SAMPLES: u32 = 16;

/// One in 16.16 fixed point. Distances are all in 16.16 pixels.
const ONE: i64 = 1 << 16;

/// A point, in whole pixels.
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

/// Shorthand for building path points.
pub const fn at(x: i32, y: i32) -> Point {
    Point { x, y }
}

/// Everything the kit can draw. A shape knows its bounds, whether a point is
/// inside it, and how far a point is from its edge.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    /// A rectangle with circular corners.
    RoundedRect { rect: Rect, radius: i32 },
    /// A rectangle whose corners follow `|x/r|^n + |y/r|^n = 1`: continuous
    /// curvature, which is what makes an icon or a card corner read as a
    /// squircle rather than as a circle stuck onto a rectangle.
    Squircle { rect: Rect, radius: i32, exponent: i32 },
    /// A capsule: a rounded rectangle with the largest radius it can take.
    Pill { rect: Rect },
    Circle { center_x: i32, center_y: i32, radius: i32 },
    /// A closed polygon, filled even-odd.
    Path(&'a [Point]),
    /// An open run of segments. Nothing is closed off, so a stroke follows
    /// the line and stops at its ends: this is what an icon's arc or a chart's
    /// trace is, and closing it would draw a chord nobody asked for.
    Polyline(&'a [Point]),
}

impl<'a> Shape<'a> {
    pub const fn rounded(rect: Rect, radius: i32) -> Self {
        Shape::RoundedRect { rect, radius }
    }

    pub const fn squircle(rect: Rect, radius: i32) -> Self {
        Shape::Squircle {
            rect,
            radius,
            exponent: 4,
        }
    }

    pub const fn pill(rect: Rect) -> Self {
        Shape::Pill { rect }
    }

    pub fn bounds(&self) -> Rect {
        match *self {
            Shape::RoundedRect { rect, .. }
            | Shape::Squircle { rect, .. }
            | Shape::Pill { rect } => rect,
            Shape::Circle {
                center_x,
                center_y,
                radius,
            } => Rect::new(
                center_x - radius,
                center_y - radius,
                radius * 2,
                radius * 2,
            ),
            Shape::Polyline(points) | Shape::Path(points) => {
                let mut min_x = i32::MAX;
                let mut min_y = i32::MAX;
                let mut max_x = i32::MIN;
                let mut max_y = i32::MIN;
                for point in points {
                    min_x = min_x.min(point.x);
                    min_y = min_y.min(point.y);
                    max_x = max_x.max(point.x);
                    max_y = max_y.max(point.y);
                }
                if min_x > max_x {
                    Rect::NOTHING
                } else {
                    Rect::new(min_x, min_y, max_x - min_x + 1, max_y - min_y + 1)
                }
            }
        }
    }

    /// Signed distance from a point to the edge, in 16.16 pixels: negative
    /// inside, positive outside.
    pub fn distance(&self, x: i64, y: i64) -> i64 {
        match *self {
            Shape::RoundedRect { rect, radius } => {
                rounded_distance(x, y, rect, radius.clamp(0, rect.w.min(rect.h) / 2), 2)
            }
            Shape::Squircle {
                rect,
                radius,
                exponent,
            } => rounded_distance(
                x,
                y,
                rect,
                radius.clamp(0, rect.w.min(rect.h) / 2),
                exponent.max(2),
            ),
            Shape::Pill { rect } => rounded_distance(
                x,
                y,
                rect,
                (rect.w.min(rect.h) / 2).max(0),
                2,
            ),
            Shape::Circle {
                center_x,
                center_y,
                radius,
            } => {
                let dx = x - ((center_x as i64) << 16);
                let dy = y - ((center_y as i64) << 16);
                isqrt(dx * dx + dy * dy) - ((radius as i64) << 16)
            }
            Shape::Path(points) => path_distance(x, y, points),
            Shape::Polyline(points) => polyline_distance(x, y, points),
        }
    }

    /// Whether a 16.16 point is inside.
    pub fn contains(&self, x: i64, y: i64) -> bool {
        self.distance(x, y) <= 0
    }

    /// How much of pixel (`x`, `y`) the shape covers, out of [`SAMPLES`].
    pub fn coverage(&self, x: i32, y: i32) -> u32 {
        let center_x = ((x as i64) << 16) + ONE / 2;
        let center_y = ((y as i64) << 16) + ONE / 2;
        let distance = self.distance(center_x, center_y);
        // The whole pixel is inside, or the whole pixel is outside.
        if distance <= -ONE {
            return SAMPLES;
        }
        if distance >= ONE {
            return 0;
        }

        let step = ONE / 4;
        let mut inside = 0;
        for row in 0..4 {
            let sample_y = ((y as i64) << 16) + step * (2 * row + 1);
            for column in 0..4 {
                let sample_x = ((x as i64) << 16) + step * (2 * column + 1);
                if self.distance(sample_x, sample_y) <= 0 {
                    inside += 1;
                }
            }
        }
        inside
    }

    /// Visits every pixel of the shape inside `clip`, with its coverage.
    pub fn walk(&self, clip: Rect, mut visit: impl FnMut(i32, i32, u32)) {
        let area = self.bounds().intersect(clip);
        if area.is_empty() {
            return;
        }
        // The edge is the expensive part: a distance field costs about a
        // thousand cycles a pixel, and the pixels that are wholly inside do not
        // need it at all. So each row is walked in from both ends until the
        // first pixel that is certainly inside, and the run between those two
        // points is painted flat. A rectangle would be wrong here: on a pill 40
        // pixels tall with a radius of 12, the largest rectangle the shape
        // certainly contains is 12 rows of 40, so a rectangular interior leaves
        // 70 percent of the shape on the expensive path.
        for y in area.y..area.bottom() {
            let (solid_start, solid_end) = self.solid_span(y, area.x, area.right()).unwrap_or((0, 0));
            for x in area.x..area.right() {
                if x >= solid_start && x < solid_end {
                    visit(x, y, SAMPLES);
                    continue;
                }
                let coverage = self.coverage(x, y);
                if coverage > 0 {
                    visit(x, y, coverage);
                }
            }
        }
    }

    /// The run of pixels in row `y` that are wholly inside the shape, found by
    /// walking in from both ends of the row. `None` when the shape makes no
    /// such promise: a path can leave a hole in the middle of a row, so paths
    /// keep the per-pixel walk across the whole row.
    fn solid_span(&self, y: i32, left: i32, right: i32) -> Option<(i32, i32)> {
        if matches!(*self, Shape::Path(_) | Shape::Polyline(_)) {
            return None;
        }
        let center_y = ((y as i64) << 16) + ONE / 2;
        let mut start = left;
        while start < right {
            let center_x = ((start as i64) << 16) + ONE / 2;
            if self.distance(center_x, center_y) <= -ONE {
                break;
            }
            start += 1;
        }
        let mut end = right;
        while end > start {
            let center_x = (((end - 1) as i64) << 16) + ONE / 2;
            if self.distance(center_x, center_y) <= -ONE {
                break;
            }
            end -= 1;
        }
        if end > start {
            Some((start, end))
        } else {
            None
        }
    }

    /// A rectangle the shape certainly contains whole, so its pixels can be
    /// painted without asking the distance field. Empty when the shape has no
    /// such rectangle (a thin stroke, a path).
    pub fn core(&self) -> Rect {
        let bounds = self.bounds();
        let inset = match *self {
            Shape::RoundedRect { rect, radius } => radius.min(rect.w.min(rect.h) / 2).max(0) + 2,
            Shape::Squircle { rect, radius, .. } => {
                radius.min(rect.w.min(rect.h) / 2).max(0) + 2
            }
            Shape::Pill { rect } => rect.h / 2 + 2,
            Shape::Circle { radius, .. } => radius * 707 / 1000 - 2,
            Shape::Path(_) | Shape::Polyline(_) => return Rect::EMPTY,
        };
        if inset <= 0 {
            return Rect::EMPTY;
        }
        bounds.inset(inset)
    }

    /// Fills the shape, clipped to `clip`.
    ///
    /// The interior of a row arrives at the surface as one run, because it is
    /// flat and a run costs a loop that knows its colour instead of a loop that
    /// asks each pixel how much of it is covered. Only the edge is walked pixel
    /// by pixel, which is the only place the answer differs.
    pub fn fill(&self, target: &Surface, color: Color, clip: Rect) {
        if color.a == 0 {
            return;
        }
        let area = self.bounds().intersect(clip);
        if area.is_empty() {
            return;
        }
        for y in area.y..area.bottom() {
            let (from, to) = self
                .solid_span(y, area.x, area.right())
                .unwrap_or((area.x, area.x));
            if to > from {
                target.fill_span(y, from, to, color);
            }
            for x in area.x..from {
                self.paint_edge(target, x, y, color);
            }
            for x in to..area.right() {
                self.paint_edge(target, x, y, color);
            }
        }
    }

    /// One pixel of the edge, where the coverage has to be asked for.
    fn paint_edge(&self, target: &Surface, x: i32, y: i32, color: Color) {
        let coverage = self.coverage(x, y);
        if coverage > 0 {
            target.blend(x, y, color.scaled_alpha(coverage, SAMPLES));
        }
    }

    /// Fills the shape with a caller-supplied paint, which gets the coverage
    /// so it can decide what to do per pixel. This is how the glass fills a
    /// panel: same shape, same coverage, different paint.
    pub fn fill_with(&self, clip: Rect, mut paint: impl FnMut(i32, i32, u32)) {
        self.walk(clip, |x, y, coverage| paint(x, y, coverage));
    }

    /// Draws an outline of a given weight in quarters of a pixel, centred on
    /// the edge. Icons use this: a 1.5 px stroke at 1x is six quarters, and the
    /// distance field gives it round ends and round joins for free.
    pub fn stroke_weight(&self, target: &Surface, quarters: i32, color: Color, clip: Rect) {
        if color.a == 0 || quarters <= 0 {
            return;
        }
        let half = ((quarters as i64) << 16) / 8;
        // How far the stroke can reach, in pixels: the band is this wide on
        // each side of the edge, and nothing outside it can be covered.
        let reach_px = quarters / 4 + 2;
        let area = self.bounds().inset(-reach_px).intersect(clip);
        let inner = self.core().inset(-reach_px);
        for y in area.y..area.bottom() {
            let inside_row = !inner.is_empty() && y >= inner.y && y < inner.bottom();
            for x in area.x..area.right() {
                if inside_row && x >= inner.x && x < inner.right() {
                    continue;
                }
                let center_x = ((x as i64) << 16) + ONE / 2;
                let center_y = ((y as i64) << 16) + ONE / 2;
                let distance = self.distance(center_x, center_y).abs();
                let coverage = (half + ONE / 2 - distance).clamp(0, ONE);
                if coverage == 0 {
                    continue;
                }
                let alpha = (coverage * SAMPLES as i64 / ONE) as u32;
                target.blend(x, y, color.scaled_alpha(alpha, SAMPLES));
            }
        }
    }

    /// A one-pixel rim on the outline whose brightness follows the surface's
    /// own normal at that point and a direction to the light.
    ///
    /// A stroke has one brightness and reads as a border. An edge has a
    /// direction: it catches the light on the side that faces it and falls away
    /// on the other. The normal comes from the same distance field that decides
    /// inside from outside, so the rim cannot drift off the silhouette, and
    /// because it is per point rather than per edge the corners take care of
    /// themselves - there is no seam where two edges meet, because there are no
    /// edges here, only one outline.
    ///
    /// `light` is the direction to the light, in thousandths: the scene's own
    /// light, so the rim follows it if the scene moves.
    /// How far the rim stands above the bevel on the lit side, and below it on
    /// How far inside the edge the rim reaches, in pixels, and how far it moves
    /// the surface's own value at full strength on each side.
    ///
    /// Levels, not a percentage. A percentage of the surface's own value is a
    /// different edge on every surface: the window's face is bright, so a
    /// percentage of it is a rim you can follow with your eye, and a panel's
    /// face is dark, so the same percentage is nothing at all - which is why
    /// the panels had no rim while the window had one. Seventeen levels on
    /// every face is the same edge whatever the face is worth.
    pub const RIM_WIDTH: i64 = 3;
    /// How far inside the edge the rim reads the face it belongs to: past the
    /// bevel band, where the surface has settled to its own value.
    pub const RIM_FACE_DEPTH: i64 = 40;
    pub const RIM_LIFT: f32 = 21.0;
    pub const RIM_SHADE: f32 = 9.0;

    /// The rim: a ramp over the first [`Shape::RIM_WIDTH`] pixels of the signed
    /// distance, coloured from the surface's own pixel and the light at that
    /// point, and multiplied by the shape's own coverage.
    ///
    /// It is a ramp in the distance field rather than a walk along the outline,
    /// so the straight runs and the arcs are one expression and a corner cannot
    /// break. It is multiplied by coverage for the same reason the fill is: on
    /// an arc every pixel is partial, and a rim at full strength on a partial
    /// pixel is a hard square of colour - a staircase, which is what a walk
    /// along the outline produces at every corner.
    ///
    /// The colour is the surface's own: brightened where the outward normal
    /// faces the light, below the fill where it faces away. A rim is an edge
    /// catching light, not a line drawn on an edge, so on a warm surface it is
    /// warm.
    ///
    /// The width is the caller's: a surface's rim is as wide as the material
    /// says, and the material is a value. `RIM_WIDTH` is the width the shipped
    /// material uses and the default a caller passes.
    pub fn rim(&self, target: &Surface, light: (f32, f32), lift: f32, width: i64, clip: Rect) {
        let area = self.bounds().intersect(clip);
        if area.is_empty() {
            return;
        }
        let one = 1i64 << 16;
        let half = one / 2;
        let center = |x: i32, y: i32| {
            self.distance((x as i64) * one + half, (y as i64) * one + half)
        };
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                let coverage = self.coverage(x, y);
                if coverage == 0 {
                    continue;
                }
                let inside = -center(x, y);
                if inside < 0 || inside >= width.max(1) * one {
                    continue;
                }
                let depth = inside as f32 / 65536.0;
                let ramp = (1.0 - depth / width.max(1) as f32).clamp(0.0, 1.0);
                let gx = center(x + 1, y) - center(x - 1, y);
                let gy = center(x, y + 1) - center(x, y - 1);
                let length = isqrt(gx * gx + gy * gy).max(1);
                let (nx, ny) = (gx as f32 / length as f32, gy as f32 / length as f32);
                // The light is a direction, and its longer component is one:
                // an edge square to the light takes the full amount, an edge
                // across it a fraction. Normalising by that component is what
                // makes the left edge of every surface equally lit instead of
                // each surface lit by how far its own centre happens to sit
                // from the light.
                let longest = light.0.abs().max(light.1.abs()).max(1e-3);
                let lambert = (nx * light.0 + ny * light.1) / longest;
                // The rim takes the face's own colour, read from where the
                // face has settled - a little way in, past the bevel band -
                // and not from the pixel the rim sits on. That pixel is the
                // bevel's, and the bevel's value at the very edge is the
                // backdrop refracted: dark, and different on every surface.
                // Lifting that is why a percentage gain gave the window a rim
                // and the panels none, and why the window's own rim moved when
                // its bevel did.
                let depth = Shape::RIM_FACE_DEPTH as f32;
                let fx = (x as f32 - nx * depth) as i32;
                let fy = (y as f32 - ny * depth) as i32;
                let face = target.read(fx, fy);
                let face_max = face.r.max(face.g).max(face.b) as f32;
                // A fixed number of levels, on the face's colour: the whole
                // colour is scaled so its brightest channel moves by that many
                // levels, which keeps the hue and makes the edge the same
                // strength on a dark face as on a bright one.
                let level = if lambert > 0.0 {
                    lift * ramp * lambert
                } else {
                    -Shape::RIM_SHADE * ramp * -lambert
                };
                let scale = ((face_max + level) / face_max.max(1.0)).max(0.0);
                let scaled = |v: u8| (v as f32 * scale).clamp(0.0, 255.0) as u8;
                let rimmed = Color::rgba(scaled(face.r), scaled(face.g), scaled(face.b), face.a);
                let alpha = (coverage * 255 / SAMPLES) as u8;
                target.blend(x, y, Color::rgba(rimmed.r, rimmed.g, rimmed.b, alpha));
            }
        }
    }

    /// A one-pixel line just inside the silhouette, taken from the fill's own
    /// coverage: a pixel is on the line when it is covered and a neighbour is
    /// not.
    ///
    /// This is the hairline for a surface. `stroke` draws a distance field of
    /// its own, and a field that is not the fill's field drifts off the fill
    /// where the fill curves: at a corner radius the arc came out with no line
    /// on it at all, so a window's border broke at every corner. The coverage
    /// below is the same coverage the fill uses, so the line cannot leave the
    /// silhouette, and an arc is followed one pixel at a time.
    pub fn edge(&self, target: &Surface, color: Color, clip: Rect) {
        const WIDTH: usize = 512;
        if color.a == 0 {
            return;
        }
        let area = self.bounds().inset(-stroke::HAIRLINE).intersect(clip);
        if area.is_empty() || area.w as usize > WIDTH {
            // Wider than the row buffers: the old field, rather than nothing.
            self.stroke(target, 1, color, clip);
            return;
        }
        let width = area.w as usize;
        let mut previous = [false; WIDTH];
        let mut current = [false; WIDTH];
        for y in area.y..area.bottom() {
            for x in 0..width {
                current[x] = self.coverage(area.x + x as i32, y) > 0;
            }
            for x in 0..width {
                let here = current[x];
                let left = x > 0 && current[x - 1];
                let right = x + 1 < width && current[x + 1];
                let up = previous[x];
                let up_left = x > 0 && previous[x - 1];
                let up_right = x + 1 < width && previous[x + 1];
                // A covered pixel with an uncovered neighbour, diagonals
                // included: an arc at forty-five degrees crosses a pixel
                // corner to corner, so with the four straight neighbours only
                // there is no uncovered neighbour to find and the line stops
                // dead where the straight edge becomes the curve.
                if here && !(left && right && up && up_left && up_right) {
                    target.blend(area.x + x as i32, y, color);
                }
                // And the bottom edge, seen from the row below: a covered
                // pixel whose neighbour under it is not.
                if up && !(here && left && right) {
                    target.blend(area.x + x as i32, y - 1, color);
                }
            }
            previous = current;
        }
    }

    /// Draws a `thickness`-pixel outline centred on the edge.
    pub fn stroke(&self, target: &Surface, thickness: i32, color: Color, clip: Rect) {
        if color.a == 0 || thickness <= 0 {
            return;
        }
        let half = ((thickness as i64) << 16) / 2;
        let area = self.bounds().inset(-thickness).intersect(clip);
        let inner = self.core().inset(-(thickness + 2));
        for y in area.y..area.bottom() {
            let inside_row = !inner.is_empty() && y >= inner.y && y < inner.bottom();
            for x in area.x..area.right() {
                if inside_row && x >= inner.x && x < inner.right() {
                    continue;
                }
                let center_x = ((x as i64) << 16) + ONE / 2;
                let center_y = ((y as i64) << 16) + ONE / 2;
                let distance = self.distance(center_x, center_y).abs();
                let coverage = (half + ONE / 2 - distance).clamp(0, ONE);
                if coverage == 0 {
                    continue;
                }
                let alpha = (coverage * SAMPLES as i64 / ONE) as u32;
                target.blend(x, y, color.scaled_alpha(alpha, SAMPLES));
            }
        }
    }
}

/// Distance to a rounded or superelliptical rectangle, in 16.16.
///
/// This is a true signed distance: negative inside, and the magnitude is the
/// distance to the edge everywhere, not just outside. That matters for two
/// callers. A stroke has to know how deep inside a pixel is, and the glass
/// bevel uses the same field to decide where the rim ends and the flat
/// interior begins. A field that was zero everywhere inside would make a
/// one-pixel outline fill its whole rectangle.
///
/// The form is the standard rounded-box distance: push the point into the
/// box's own frame, subtract the half extents, add the radius back, and what
/// is left outside the box is the distance to the corner arc.
///
/// `exponent` 2 is a circular corner; higher exponents pull it into a
/// squircle, where curvature changes continuously instead of jumping at the
/// point the arc meets the straight edge.
fn rounded_distance(x: i64, y: i64, rect: Rect, radius: i32, exponent: i32) -> i64 {
    if rect.w <= 0 || rect.h <= 0 {
        return i64::MAX / 2;
    }
    let radius = radius.max(0).min(rect.w.min(rect.h) / 2) as i64;
    let half_width = (rect.w as i64) << 15;
    let half_height = (rect.h as i64) << 15;
    let center_x = ((rect.x as i64) << 16) + half_width;
    let center_y = ((rect.y as i64) << 16) + half_height;

    let corner_x = (x - center_x).abs() - half_width + (radius << 16);
    let corner_y = (y - center_y).abs() - half_height + (radius << 16);

    let outside_x = corner_x.max(0);
    let outside_y = corner_y.max(0);

    // Inside the box, away from the corners: the nearest edge is the larger of
    // the two penetrations, and there is no root to take. This is the case for
    // almost every pixel of a filled shape, so it is worth the branch.
    if outside_x == 0 && outside_y == 0 {
        return corner_x.max(corner_y).min(0) - (radius << 16);
    }

    let outside = if exponent == 2 {
        isqrt(outside_x * outside_x + outside_y * outside_y)
    } else if outside_x == 0 && outside_y == 0 {
        0
    } else {
        // The fourth power of a 16.16 value overflows, so normalise by the
        // larger component first and scale the answer back.
        let scale = outside_x.max(outside_y).max(1);
        let unit_x = outside_x * ONE / scale;
        let unit_y = outside_y * ONE / scale;
        let square_x = unit_x * unit_x >> 16;
        let square_y = unit_y * unit_y >> 16;
        let quartic = (square_x * square_x >> 16) + (square_y * square_y >> 16);
        let root = isqrt(isqrt(quartic * ONE) * ONE);
        root * scale / ONE
    };
    // Inside the box, the nearest edge is the larger of the two penetrations.
    let inside = corner_x.max(corner_y).min(0);
    outside + inside - (radius << 16)
}

/// Even-odd crossing test, in 16.16.
fn path_inside(x: i64, y: i64, points: &[Point]) -> bool {
    let mut inside = false;
    let count = points.len();
    if count < 3 {
        return false;
    }
    let mut previous = points[count - 1];
    for current in points {
        let a_y = (previous.y as i64) << 16;
        let b_y = (current.y as i64) << 16;
        if (a_y > y) != (b_y > y) {
            let a_x = (previous.x as i64) << 16;
            let b_x = (current.x as i64) << 16;
            let denominator = b_y - a_y;
            let crossing_x = a_x + (y - a_y) * (b_x - a_x) / denominator;
            if x < crossing_x {
                inside = !inside;
            }
        }
        previous = *current;
    }
    inside
}

/// Distance to the nearest segment of an open run, always positive.
fn polyline_distance(x: i64, y: i64, points: &[Point]) -> i64 {
    if points.len() < 2 {
        return i64::MAX / 2;
    }
    let mut nearest = i64::MAX;
    for pair in points.windows(2) {
        let ax = (pair[0].x as i64) << 16;
        let ay = (pair[0].y as i64) << 16;
        let bx = (pair[1].x as i64) << 16;
        let by = (pair[1].y as i64) << 16;
        let dx = bx - ax;
        let dy = by - ay;
        let length_squared = dx * dx + dy * dy;
        let t = if length_squared == 0 {
            0
        } else {
            (((x - ax) * dx + (y - ay) * dy) * ONE / length_squared).clamp(0, ONE)
        };
        let nearest_x = ax + dx * t / ONE;
        let nearest_y = ay + dy * t / ONE;
        let distance_x = x - nearest_x;
        let distance_y = y - nearest_y;
        nearest = nearest.min(isqrt(distance_x * distance_x + distance_y * distance_y));
    }
    nearest
}

/// Distance to the nearest edge of a polygon, signed by whether the point is
/// inside it.
fn path_distance(x: i64, y: i64, points: &[Point]) -> i64 {
    let mut nearest = i64::MAX;
    let count = points.len();
    if count == 0 {
        return i64::MAX;
    }
    let mut previous = points[count - 1];
    for current in points {
        let ax = (previous.x as i64) << 16;
        let ay = (previous.y as i64) << 16;
        let bx = (current.x as i64) << 16;
        let by = (current.y as i64) << 16;
        let dx = bx - ax;
        let dy = by - ay;
        let length_squared = dx * dx + dy * dy;
        let t = if length_squared == 0 {
            0
        } else {
            (((x - ax) * dx + (y - ay) * dy) * ONE / length_squared).clamp(0, ONE)
        };
        let nearest_x = ax + dx * t / ONE;
        let nearest_y = ay + dy * t / ONE;
        let distance_x = x - nearest_x;
        let distance_y = y - nearest_y;
        nearest = nearest.min(isqrt(distance_x * distance_x + distance_y * distance_y));
        previous = *current;
    }
    if path_inside(x, y, points) {
        -nearest
    } else {
        nearest
    }
}

/// Integer square root, 16.16 in and out.
///
/// Newton's method, started from the power of two just above the root. That
/// guess is within a factor of two, so four or five steps finish it, where
/// starting from the value itself needs thirty. This function is called once
/// per pixel of every rounded shape, so the difference is the difference
/// between a desktop that composites in milliseconds and one that does not.
pub fn isqrt(value: i64) -> i64 {
    if value <= 0 {
        return 0;
    }
    let bits = 64 - value.leading_zeros() as i64;
    let mut guess = 1i64 << ((bits + 1) / 2);
    loop {
        let next = (guess + value / guess) / 2;
        if next >= guess {
            return guess;
        }
        guess = next;
    }
}

/// A circle, for callers that think in centres rather than rectangles.
pub fn fill_circle(target: &Surface, center_x: i32, center_y: i32, radius: i32, color: Color, clip: Rect) {
    Shape::Circle {
        center_x,
        center_y,
        radius,
    }
    .fill(target, color, clip);
}
