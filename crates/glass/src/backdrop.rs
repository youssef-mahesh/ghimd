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

// ---------------------------------------------------------------------------
// The dusk.
//
// The scene the desktop stands in: a sky with a low sun behind four ridges, a
// lit crest on each, quiet texture at the scale the blur can bite on, and a
// vignette. It is a function of the pixel and nothing else, baked once at boot
// into the backplate, so it costs nothing per frame.
//
// It is not the themed `Scene` above. That one is data a theme file rewrites;
// this is one fixed composition whose numbers were chosen against three
// measurements - mean luma, peak, and the range of local means over a 20 px
// window - because a scene that is flat at that scale gives the refraction
// nothing to bend, and a bend that samples a flat field is invisible whatever
// its magnitude.

/// One ridge of the fixed composition.
struct DuskRidge {
    base: f32,
    amplitude: f32,
    frequency: f32,
    phase: f32,
    colour: (f32, f32, f32),
    rim_height: f32,
    rim_strength: f32,
}

const DUSK_RIDGES: [DuskRidge; 4] = [
    DuskRidge { base: 0.56, amplitude: 0.030, frequency: 1.1, phase: 0.4, colour: (44.0, 28.0, 20.0), rim_height: 9.0, rim_strength: 26.0 },
    DuskRidge { base: 0.66, amplitude: 0.040, frequency: 0.8, phase: 2.1, colour: (30.0, 19.0, 13.0), rim_height: 11.0, rim_strength: 30.0 },
    DuskRidge { base: 0.78, amplitude: 0.050, frequency: 1.4, phase: 4.0, colour: (19.0, 12.0, 9.0), rim_height: 13.0, rim_strength: 26.0 },
    DuskRidge { base: 0.90, amplitude: 0.035, frequency: 1.9, phase: 1.2, colour: (11.0, 7.0, 5.0), rim_height: 15.0, rim_strength: 18.0 },
];

/// The three octaves of texture, as cell counts across the width.
const DUSK_CELLS: [f32; 3] = [200.0, 320.0, 520.0];
const DUSK_WEIGHTS: [f32; 3] = [0.55, 0.30, 0.15];

/// Paints the dusk into `area`.
///
/// The composition is a function of the pixel, but most of it is not a function
/// of both coordinates: the sky ramp depends on the row, and each ridge's crest
/// - a sine plus five octaves of noise - depends on the column. Both are
/// computed once per row and once per column and read by the pixel loop, which
/// is what took the bake from 4,131 ms down. Only the texture is genuinely
/// two-dimensional.
pub fn paint_dusk(target: &Surface, area: Rect) {
    let width = area.w.max(1) as f32;
    let height = area.h.max(1) as f32;
    let peak = dusk_texture_peak(width, height);

    // The sky's ramp, one power per row rather than one per pixel. A power is a
    // logarithm and an exponential, and there are 1,024,000 pixels.
    const MAX_ROWS: usize = 1024;
    let mut ramp_rows = [0.0f32; MAX_ROWS];
    let rows = area.h.max(0) as usize;
    let mut index = 0;
    while index < rows && index < MAX_ROWS {
        let ny = index as f32 / height;
        ramp_rows[index] = f_pow(clamp(ny / 0.95, 0.0, 1.0), 1.6);
        index += 1;
    }

    for x in area.x..area.right() {
        let nx = (x - area.x) as f32 / width;

        // Everything that depends on the column alone, once per column.
        let mut edges = [0.0f32; 4];
        let mut ridge_index = 0;
        while ridge_index < 4 {
            let ridge = &DUSK_RIDGES[ridge_index];
            edges[ridge_index] = ridge.base
                + ridge.amplitude * f_sin(TAU * nx * ridge.frequency + ridge.phase)
                + (noise5(nx) - 0.5) * 0.055;
            ridge_index += 1;
        }
        let sun_x = sq((nx - 0.30) / 0.26);
        let radius_x = sq((nx - 0.5) / 0.82);

        for y in area.y..area.bottom() {
            let row = (y - area.y) as usize;
            let ny = (y - area.y) as f32 / height;
            let ramp = if row < MAX_ROWS {
                ramp_rows[row]
            } else {
                f_pow(clamp(ny / 0.95, 0.0, 1.0), 1.6)
            };
            let mut r = 14.0 + 64.0 * ramp;
            let mut g = 12.0 + 32.0 * ramp;
            let mut b = 16.0 + 6.0 * ramp;

            // The sun, low and left of centre. Past four sigmas the lobe is
            // below a thousandth of a level, so the exponential is skipped
            // rather than evaluated and found to be nothing.
            let offset = sun_x + sq((ny - 0.60) / 0.20);
            if offset < 16.0 {
                let sun = f_exp(-offset);
                r += sun * 150.0;
                g += sun * 92.0;
                b += sun * 40.0;
            }

            // The ridges, far to near: everything below the crest is the
            // ridge's colour, lit just under the crest and darker with depth.
            let mut ridge_index = 0;
            while ridge_index < 4 {
                let ridge = &DUSK_RIDGES[ridge_index];
                let edge = edges[ridge_index];
                ridge_index += 1;
                if ny <= edge {
                    continue;
                }
                let below = ny - edge;
                let darken = 1.0 - 0.35 * clamp(below * 2.2, 0.0, 1.0);
                // The lit rim dies within a few rim heights, so it is only
                // evaluated there: eight of them is below a thousandth of a
                // level, and the whole lower frame is below that.
                let lit = below * height / ridge.rim_height;
                let rim = if lit < 8.0 {
                    ridge.rim_strength * f_exp(-lit)
                } else {
                    0.0
                };
                r = ridge.colour.0 * darken + rim;
                g = ridge.colour.1 * darken + rim;
                b = ridge.colour.2 * darken + rim;
            }

            // Texture. This is the layer the refraction bites on: without it
            // the face is a tint over a smooth ramp and a bend of any size
            // lands on the same value.
            let texture = dusk_texture(nx, ny, width) / peak;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let amplitude = 5.2 * (0.35 + 0.65 * clamp(luma * 4.0 / 255.0, 0.0, 1.0));
            let textured = (texture * 2.0 - 1.0) * amplitude;
            r += textured;
            g += textured;
            b += textured;

            // The vignette: the frame falls away at its corners, and it is flat
            // inside its own radius, where the power is skipped.
            let radius = f_sqrt(radius_x + sq((ny - 0.5) / 0.82));
            let over = radius - 0.36;
            let fall = if over <= 0.0 {
                1.0
            } else {
                clamp(1.0 - 0.50 * f_pow(clamp(over, 0.0, 2.0), 1.5), 0.42, 1.0)
            };
            r *= fall;
            g *= fall;
            b *= fall;

            // One level of dither, so the ramps never band.
            let dither = (hash(x, y) & 0xff) as f32 / 255.0 - 0.5;
            target.write(
                x,
                y,
                Color::rgb(
                    (clamp(r + dither, 0.0, 255.0) + 0.5) as u8,
                    (clamp(g + dither, 0.0, 255.0) + 0.5) as u8,
                    (clamp(b + dither, 0.0, 255.0) + 0.5) as u8,
                ),
            );
        }
    }
}

/// The three octaves summed, 0 to 1 before the peak normalisation.
fn dusk_texture(nx: f32, ny: f32, width: f32) -> f32 {
    let mut total = 0.0;
    let mut index = 0;
    while index < 3 {
        let cell = (width / DUSK_CELLS[index]).max(1.0) as i32;
        let sample = noise((nx * width) as i32, (ny * width) as i32, cell) as f32 / 255.0;
        total += DUSK_WEIGHTS[index] * sample;
        index += 1;
    }
    total
}

/// The texture's own peak over the frame, so the layer is normalised rather
/// than tuned: the weights add to one, but the octaves do not reach their
/// maximum in the same place.
fn dusk_texture_peak(width: f32, height: f32) -> f32 {
    let mut peak = 0.0f32;
    let mut y = 0.0;
    while y < height {
        let mut x = 0.0;
        while x < width {
            let value = dusk_texture(x / width, y / height, width);
            if value > peak {
                peak = value;
            }
            x += 4.0;
        }
        y += 4.0;
    }
    if peak <= 0.0 {
        1.0
    } else {
        peak
    }
}

/// Five octaves of one-dimensional value noise, 0 to 1: the ridge crests'
/// break-up, at the scale a ridge line has rather than the scale of grain.
fn noise5(nx: f32) -> f32 {
    let mut total = 0.0;
    let mut weight = 0.0;
    let mut amplitude = 1.0;
    let mut cells = 8.0;
    let mut octave = 0;
    while octave < 5 {
        let position = nx * cells;
        let base = f_floor(position);
        let fraction = position - base;
        let smooth = fraction * fraction * (3.0 - 2.0 * fraction);
        let low = (hash(base as i32, 0) & 0xff) as f32 / 255.0;
        let high = (hash(base as i32 + 1, 0) & 0xff) as f32 / 255.0;
        total += amplitude * (low + (high - low) * smooth);
        weight += amplitude;
        amplitude *= 0.5;
        cells *= 2.0;
        octave += 1;
    }
    total / weight
}

const TAU: f32 = 6.283_185_5;

fn sq(value: f32) -> f32 {
    value * value
}

fn clamp(value: f32, low: f32, high: f32) -> f32 {
    if value < low {
        low
    } else if value > high {
        high
    } else {
        value
    }
}

/// Floor without std: `as` truncates toward zero, which is not the same thing
/// for a negative number, and the noise's lattice has to be continuous across
/// zero or the crest gets a seam at the left edge.
fn f_floor(value: f32) -> f32 {
    let truncated = value as i32 as f32;
    if value < truncated {
        truncated - 1.0
    } else {
        truncated
    }
}

/// Square root without std, by Newton's method: the vignette needs one and the
/// kernel has no libm.
fn f_sqrt(value: f32) -> f32 {
    if value <= 0.0 {
        return 0.0;
    }
    let mut guess = value;
    let mut step = 0;
    while step < 24 {
        guess = 0.5 * (guess + value / guess);
        step += 1;
    }
    guess
}

/// `e` to the power `value`, without std: `e^x = 2^k * e^r` with `r` small
/// enough that nine terms are exact to a level.
fn f_exp(value: f32) -> f32 {
    if value < -80.0 {
        return 0.0;
    }
    if value > 80.0 {
        return 3.4e38;
    }
    let k = if value >= 0.0 {
        (value * 1.442_695 + 0.5) as i32
    } else {
        (value * 1.442_695 - 0.5) as i32
    };
    let r = value - k as f32 * 0.693_147_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    let mut n = 1;
    while n < 10 {
        term *= r / n as f32;
        sum += term;
        n += 1;
    }
    let scale = f32::from_bits(((k + 127) as u32) << 23);
    sum * scale
}

/// Natural logarithm, by range reduction into [0.5, 1) and the `atanh` series.
fn f_ln(value: f32) -> f32 {
    if value <= 0.0 {
        return -88.0;
    }
    let mut mantissa = value;
    let mut exponent = 0i32;
    while mantissa >= 1.0 {
        mantissa *= 0.5;
        exponent += 1;
    }
    while mantissa < 0.5 {
        mantissa *= 2.0;
        exponent -= 1;
    }
    let z = (mantissa - 1.0) / (mantissa + 1.0);
    let z2 = z * z;
    let series = z * (1.0 + z2 * (1.0 / 3.0 + z2 * (1.0 / 5.0 + z2 * (1.0 / 7.0 + z2 / 9.0))));
    2.0 * series + exponent as f32 * 0.693_147_2
}

/// `value` to the power `power`, both positive: `e^(p ln x)`.
fn f_pow(value: f32, power: f32) -> f32 {
    if value <= 0.0 {
        0.0
    } else {
        f_exp(power * f_ln(value))
    }
}

/// Sine, by range reduction to a quarter turn and a nine-term series.
fn f_sin(value: f32) -> f32 {
    let mut x = value - TAU * f_floor(value / TAU + 0.5);
    let mut sign = 1.0;
    if x > TAU * 0.25 {
        x = TAU * 0.5 - x;
    } else if x < -TAU * 0.25 {
        x = -TAU * 0.5 - x;
    }
    if x < 0.0 {
        x = -x;
        sign = -1.0;
    }
    let x2 = x * x;
    let series = x * (1.0 - x2 / 6.0 * (1.0 - x2 / 20.0 * (1.0 - x2 / 42.0 * (1.0 - x2 / 72.0))));
    sign * series
}
