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

use gfx::blend::Color;
use gfx::surface::{Rect, Surface};

use core::sync::atomic::{AtomicU8, Ordering};

pub use tokens::scene::{Band, Ridge, Scene};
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
/// Which backdrop the desktop is drawn over. The dunes are the settled look;
/// the other two are variants beside them, never replacements.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Backdrop {
    Dunes,
    Detail,
    Horizon,
}

/// The chosen backdrop, as a value rather than a build-time constant, so two
/// scenes can be rendered from one binary and compared on the same machine.
/// The dunes are what it starts as, and nothing switches it at boot.
static BACKDROP: AtomicU8 = AtomicU8::new(Backdrop::Dunes as u8);

pub fn backdrop() -> Backdrop {
    match BACKDROP.load(Ordering::Relaxed) {
        1 => Backdrop::Detail,
        2 => Backdrop::Horizon,
        _ => Backdrop::Dunes,
    }
}

pub fn set_backdrop(backdrop: Backdrop) {
    BACKDROP.store(backdrop as u8, Ordering::Relaxed);
}

pub fn paint_scene(target: &Surface, area: Rect) {
    match backdrop() {
        Backdrop::Dunes => paint_dusk(target, area),
        Backdrop::Detail => paint_detail(target, area),
        Backdrop::Horizon => paint_horizon(target, area),
    }
}

pub fn paint_dusk(target: &Surface, area: Rect) {
    paint_with(target, area, false)
}

/// The same sun, the same mood, and stone where the dunes were: ridges whose
/// crests are crisp, faces broken into blocks with their own chroma - cool
/// slate against warm ochre - and a grain at the pixel. The point is a backdrop
/// whose chroma is not a monotone ramp, so the glass's refraction and its
/// dispersion have something to separate.
pub fn paint_detail(target: &Surface, area: Rect) {
    paint_with(target, area, true)
}

/// A horizon with hard edges: a bright band where the sky meets the ground, a
/// ridge cut out of it, and a scatter of distant lights below.
///
/// The dunes are smooth everywhere, which is why the glass's displacement cannot
/// be measured on them: a bend of any size lands on nearly the same colour. This
/// scene is the opposite of that. It has three hard edges - the ridge's
/// staircase crest, the bright band under it, and the ground's own line - and a
/// chroma that spans about a hundred and seventy levels of red minus blue
/// against the dunes' fifty-seven, so the refraction has an edge to break and
/// the dispersion has a hue to separate. It is a variant beside the dunes, never
/// a replacement.
pub fn paint_horizon(target: &Surface, area: Rect) {
    let width = area.w.max(1) as f32;
    let height = area.h.max(1) as f32;
    /// Where the ground line sits, as a fraction of the frame's height.
    const HORIZON: f32 = 0.62;

    for x in area.x..area.right() {
        let nx = (x - area.x) as f32 / width;
        let radius_x = sq((nx - 0.5) / 0.82);

        // The crest, one per column: a slow swell plus a saw seven pixels wide.
        // The saw is what makes the crest a staircase rather than a curve, and a
        // staircase is a hard edge for the glass to bend.
        let swell = 0.055 * f_sin(TAU * nx * 1.7 + 0.9) + 0.022 * f_sin(TAU * nx * 4.3 + 2.1);
        let saw = ((hash(x / 7, 11) & 0xff) as f32 / 255.0 - 0.5) * 0.026;
        let crest = HORIZON - 0.13 + swell + saw;

        for y in area.y..area.bottom() {
            let ny = (y - area.y) as f32 / height;
            let mut r;
            let mut g;
            let mut b;

            if ny < crest {
                // The sky: deep and cool at the top, pale at the horizon. It is
                // the only blue in the frame, so a channel displaced by a
                // different distance reads as a colour rather than as a level.
                // The ramp is against the horizon and not against the crest:
                // scaling it by the crest would give every seven-pixel column
                // its own ramp, which reads as vertical striping rather than as
                // sky.
                let t = clamp(ny / HORIZON, 0.0, 1.0);
                r = 4.0 + 34.0 * t * t;
                g = 8.0 + 62.0 * t * t;
                b = 28.0 + 116.0 * t;
            } else {
                // Under the crest: the lit band, nine pixels and gone, then the
                // ground. The band is the bright horizon and the ridge's
                // silhouette cutting into it is the hard line.
                let below = (ny - crest) * height;
                let band = if below < 9.0 { f_exp(-below / 2.6) } else { 0.0 };
                let ground = 1.0 - clamp(below / 90.0, 0.0, 1.0);
                r = 150.0 * band + 26.0 * ground + 3.0;
                g = 158.0 * band + 15.0 * ground + 3.0;
                b = 148.0 * band + 9.0 * ground + 5.0;

                // Distant lights: three cells in eight, on a hashed position,
                // warm or cool. They are the smallest thing in the frame and the
                // only saturated pixels the dispersion can bend.
                let cell_x = x.div_euclid(64);
                let cell_y = y.div_euclid(64);
                let h = hash(cell_x, cell_y);
                if (h & 7) < 3 {
                    let light_x = (cell_x * 64) as f32 + ((h >> 3) & 0x3f) as f32;
                    let light_y = (cell_y * 64) as f32 + ((h >> 9) & 0x3f) as f32;
                    let dx = x as f32 - light_x;
                    let dy = y as f32 - light_y;
                    let d2 = dx * dx + dy * dy;
                    if d2 < 10.0 {
                        let k = f_exp(-d2 / 2.0);
                        if (h >> 15) & 1 == 0 {
                            r += 210.0 * k;
                            g += 150.0 * k;
                            b += 84.0 * k;
                        } else {
                            r += 120.0 * k;
                            g += 180.0 * k;
                            b += 220.0 * k;
                        }
                    }
                }
            }

            // The vignette, the same one the dunes have: the frame falls away at
            // its corners and the middle stays the scene.
            let radius_squared = radius_x + sq((ny - 0.5) / 0.82);
            let fall = if radius_squared <= 0.36 * 0.36 {
                1.0
            } else {
                let over = f_sqrt(radius_squared) - 0.36;
                if over <= 0.0 {
                    1.0
                } else {
                    clamp(1.0 - 0.50 * f_pow(clamp(over, 0.0, 2.0), 1.5), 0.42, 1.0)
                }
            };
            r *= fall;
            g *= fall;
            b *= fall;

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

fn paint_with(target: &Surface, area: Rect, detail: bool) {
    let width = area.w.max(1) as f32;
    let height = area.h.max(1) as f32;
    let peak = dusk_texture_peak(width, height);

    // The sky's ramp, one power per row rather than one per pixel. A power is a
    // logarithm and an exponential, and there are 1,024,000 pixels.
    const MAX_ROWS: usize = 1024;
    let mut ramp_rows = [0.0f32; MAX_ROWS];
    // Everything about a row that does not depend on the column: the row's own
    // height fraction, the sun's distance from it, and the vignette's. Each was
    // a division inside the pixel loop - `(y - area.y) / height`,
    // `(ny - 0.74) / 0.18`, `(ny - 0.5) / 0.82` - and each of them is the same
    // number for all 1280 pixels of its row. Computed here and read there, from
    // the same expression, so they are the same numbers.
    let mut ny_rows = [0.0f32; MAX_ROWS];
    let mut sun_rows = [0.0f32; MAX_ROWS];
    let mut radius_rows = [0.0f32; MAX_ROWS];
    let rows = area.h.max(0) as usize;
    let mut index = 0;
    while index < rows && index < MAX_ROWS {
        let ny = index as f32 / height;
        ny_rows[index] = ny;
        sun_rows[index] = sq((ny - 0.74) / 0.18);
        radius_rows[index] = sq((ny - 0.5) / 0.82);
        ramp_rows[index] = f_pow(clamp(ny / 0.95, 0.0, 1.0), 1.6);
        index += 1;
    }

    let cells = [
        (width / DUSK_CELLS[0]).max(1.0) as i32,
        (width / DUSK_CELLS[1]).max(1.0) as i32,
        (width / DUSK_CELLS[2]).max(1.0) as i32,
    ];
    for x in area.x..area.right() {
        let nx = (x - area.x) as f32 / width;

        // Everything that depends on the column alone, once per column.
        let mut edges = [0.0f32; 4];
        let mut ridge_index = 0;
        while ridge_index < 4 {
            let ridge = &DUSK_RIDGES[ridge_index];
            edges[ridge_index] = ridge.base
                + ridge.amplitude * f_sin(TAU * nx * ridge.frequency + ridge.phase)
                + (noise5(nx) - 0.5) * if detail { 0.008 } else { 0.055 };
            ridge_index += 1;
        }
        let sun_x = sq((nx - 0.26) / 0.24);
        let radius_x = sq((nx - 0.5) / 0.82);
        let column = x - area.x;
        let mut noise_columns = [
            NoiseColumn::begin(cells[0], column, 0),
            NoiseColumn::begin(cells[1], column, 0),
            NoiseColumn::begin(cells[2], column, 0),
        ];

        for y in area.y..area.bottom() {
            let row = (y - area.y) as usize;
            let cached = row < MAX_ROWS;
            let ny = if cached {
                ny_rows[row]
            } else {
                (y - area.y) as f32 / height
            };
            let ramp = if cached {
                ramp_rows[row]
            } else {
                f_pow(clamp(ny / 0.95, 0.0, 1.0), 1.6)
            };
            let sun_row = if cached {
                sun_rows[row]
            } else {
                sq((ny - 0.74) / 0.18)
            };
            let radius_row = if cached {
                radius_rows[row]
            } else {
                sq((ny - 0.5) / 0.82)
            };
            let mut r = 14.0 + 64.0 * ramp;
            let mut g = 12.0 + 32.0 * ramp;
            let mut b = 16.0 + 6.0 * ramp;

            // The sun, low and left of centre. Past four sigmas the lobe is
            // below a thousandth of a level, so the exponential is skipped
            // rather than evaluated and found to be nothing.
            let offset = sun_x + sun_row;
            if offset < 16.0 {
                let sun = f_exp(-offset);
                r += sun * 140.0;
                g += sun * 86.0;
                b += sun * 38.0;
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

                if detail {
                    // Stone rather than a wash: blocks forty pixels across,
                    // each either cool slate or warm ochre, and within a block
                    // a grain at the pixel that steps in hard edges instead of
                    // sliding. The chroma difference between a warm block and a
                    // cool one is the field the glass has been missing.
                    let cool = (hash(x / 40, y / 40) & 1) == 0;
                    let grain = (hash(x, y) & 0x3f) as f32 / 63.0 - 0.5;
                    let step = if grain > 0.30 {
                        11.0
                    } else if grain < -0.30 {
                        -13.0
                    } else {
                        0.0
                    };
                    let depth_fade = 1.0 - 0.45 * clamp(below * 1.6, 0.0, 1.0);
                    let (warm_r, warm_b) = if cool { (-11.0, 21.0) } else { (17.0, -12.0) };
                    r += (warm_r + step) * depth_fade;
                    g += step * 0.75 * depth_fade;
                    b += (warm_b + step) * depth_fade;
                }
            }

            // Texture. This is the layer the refraction bites on: without it
            // the face is a tint over a smooth ramp and a bend of any size
            // lands on the same value.
            // The generator addresses its noise in width-relative units on both
            // axes, so the row coordinate is the frame's row scaled by the
            // width, not the row index: `(ny * width)`, exactly as `noise` was
            // given it before.
            let sample_y = (ny * width) as i32;
            let texture = (DUSK_WEIGHTS[0] * (noise_columns[0].value(sample_y) as f32 / 255.0)
                + DUSK_WEIGHTS[1] * (noise_columns[1].value(sample_y) as f32 / 255.0)
                + DUSK_WEIGHTS[2] * (noise_columns[2].value(sample_y) as f32 / 255.0))
                / peak;
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let amplitude = 5.2 * (0.35 + 0.65 * clamp(luma * 4.0 / 255.0, 0.0, 1.0));
            let textured = (texture * 2.0 - 1.0) * amplitude;
            r += textured;
            g += textured;
            b += textured;

            // The vignette: the frame falls away at its corners, and it is flat
            // inside its own radius, where the power is skipped.
            // The vignette is flat inside its own radius, and that is most of
            // the frame. Testing the squared radius first skips a square root
            // that is twenty-four Newton steps and a power on top of it: the
            // same answer, because inside the radius the answer is one.
            let radius_squared = radius_x + radius_row;
            let fall = if radius_squared <= 0.36 * 0.36 {
                1.0
            } else {
                let radius = f_sqrt(radius_squared);
                let over = radius - 0.36;
                if over <= 0.0 {
                    1.0
                } else {
                    let over = clamp(over, 0.0, 2.0);
                    clamp(1.0 - 0.50 * (over * f_sqrt(over)), 0.42, 1.0)
                }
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

/// One cell size's noise down one column, advanced as the row advances instead
/// of recomputed for every pixel.
///
/// `noise` asks the hash four times for every pixel - the four corners of the
/// cell - and a cell is two to six pixels tall, so most of those answers are
/// the same as the pixel above's. This keeps the four corners of the current
/// cell and rolls them forward when the row changes: the same numbers, in the
/// same order, computed twice per cell instead of four times per pixel. The
/// interpolation is untouched, which is why the output is identical rather than
/// nearly identical.
/// How many rows a cell can be, for the fraction table below. A cell is the
/// width divided by two hundred to five hundred and twenty, so six rows at
/// 1280; the table is sized well past that and the division kept for any scene
/// wider than it.
const MAX_CELL: usize = 64;

struct NoiseColumn {
    cell: i32,
    cx: i32,
    fx: u32,
    cy: i32,
    /// How far into the current cell the row being asked for is: the row minus
    /// the cell's first row. Carried forward a row at a time, because the rows
    /// only ever move forward.
    into: i32,
    /// `into * 255 / cell` for every `into` a cell can have, computed once per
    /// column instead of divided out of every pixel.
    fractions: [u32; MAX_CELL],
    a: u32,
    b: u32,
    c: u32,
    d: u32,
}

impl NoiseColumn {
    fn begin(cell: i32, x: i32, first_y: i32) -> Self {
        let cell = cell.max(1);
        let cx = x.div_euclid(cell);
        let fx = (x.rem_euclid(cell) * 255 / cell) as u32;
        let cy = first_y.div_euclid(cell);
        let into = first_y.rem_euclid(cell);
        let mut fractions = [0u32; MAX_CELL];
        let mut index = 0;
        let limit = if cell as usize > MAX_CELL { 0 } else { cell as usize };
        while index < limit {
            fractions[index] = (index as i32 * 255 / cell) as u32;
            index += 1;
        }
        Self {
            cell,
            cx,
            fx,
            cy,
            into,
            fractions,
            a: hash(cx, cy) & 0xff,
            b: hash(cx + 1, cy) & 0xff,
            c: hash(cx, cy + 1) & 0xff,
            d: hash(cx + 1, cy + 1) & 0xff,
        }
    }

    fn value(&mut self, y: i32) -> u32 {
        // Where this row sits inside its cell, without asking the row number
        // and dividing it twice. `div_euclid` and `rem_euclid` were six integer
        // divisions a pixel across the three octaves, and an integer division
        // is not one instruction here: it is a helper call the emulator
        // interprets. The rows only move forward, so this is a subtraction, a
        // compare, and a table read.
        let mut into = y - self.cy * self.cell;
        while into >= self.cell {
            into -= self.cell;
            self.cy += 1;
            self.a = self.c;
            self.b = self.d;
            self.c = hash(self.cx, self.cy + 1) & 0xff;
            self.d = hash(self.cx + 1, self.cy + 1) & 0xff;
        }
        self.into = into;
        let fy = if (self.cell as usize) < MAX_CELL {
            self.fractions[into as usize]
        } else {
            (into * 255 / self.cell) as u32
        };
        let top = self.a * (255 - self.fx) + self.b * self.fx;
        let bottom = self.c * (255 - self.fx) + self.d * self.fx;
        (top * (255 - fy) + bottom * fy) / (255 * 255)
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
    #[cfg(target_arch = "x86_64")]
    {
        // One instruction, correctly rounded. The Newton loop this replaces
        // was twenty-four steps with a division in each, and the vignette
        // calls it once per pixel: it was two thirds of the whole bake.
        unsafe {
            let root = core::arch::x86_64::_mm_sqrt_ss(core::arch::x86_64::_mm_set_ss(value));
            return core::arch::x86_64::_mm_cvtss_f32(root);
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let mut guess = value;
        let mut step = 0;
        while step < 24 {
            guess = 0.5 * (guess + value / guess);
            step += 1;
        }
        guess
    }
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
