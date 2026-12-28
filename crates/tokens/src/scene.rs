//! The place behind the desktop, as data: a sky, ridges, mist and one light.
//! Painting it is the rasteriser's job; describing it is this file's.

use crate::color::Color;

/// One ridge, seen from the front: where its base sits, how far it rises and
/// how fast it alternates.
#[derive(Clone, Copy)]
pub struct Ridge {
    /// The screen row the ridge stands on.
    pub base: i32,
    /// How far above the base the peaks reach.
    pub amplitude: i32,
    /// Half a wavelength, in pixels.
    pub period: i32,
    /// Where in its cycle the ridge starts.
    pub phase: i32,
    pub color: Color,
    /// How much mist sits at this ridge's foot, 0-255. It is what separates
    /// one ridge from the one behind it: the ridge fades into its own mist,
    /// and the next ridge, nearer and darker, cuts through it.
    pub mist: u8,
}

impl Ridge {
    pub const NONE: Ridge = Ridge {
        base: 0,
        amplitude: 0,
        period: 1,
        phase: 0,
        color: Color::BLACK,
        mist: 0,
    };

    /// The ridge's height at a screen column.
    pub fn height_at(&self, x: i32) -> i32 {
        if self.period <= 0 {
            return self.base;
        }
        // A triangle wave: up for half a period, down for half a period.
        let mut t = (x + self.phase) % (self.period * 2);
        if t < 0 {
            t += self.period * 2;
        }
        let triangle = if t < self.period {
            t
        } else {
            self.period * 2 - t
        };
        self.base - triangle * self.amplitude / self.period
    }
}

/// The whole scene: sky, ridges, mist and one light.
#[derive(Clone, Copy)]
pub struct Scene {
    pub sky_top: Color,
    pub sky_bottom: Color,
    /// Four ridges, drawn far to near. `Ridge::NONE` means "no ridge".
    pub ridges: [Ridge; 4],
    /// The band of mist that sits on the horizon, and its colour.
    pub mist: Color,
    pub mist_height: i32,
    /// The one soft light: where it is, how wide, and how bright.
    pub light_x: i32,
    pub light_y: i32,
    /// The long tail: the wide part of the glow, which is what the blur
    /// spreads and what lifts the page if it is too strong.
    pub light_radius: i32,
    pub light: Color,
    /// The small bright core. A light with only a wide falloff has no gradient
    /// steep enough for the bevel to bend, so the core is what the refraction
    /// actually shows.
    pub light_core_radius: i32,
    pub light_core: Color,
    /// How coarse the mist is: the cell size of the noise that breaks it up,
    /// in pixels. Zero is a flat band, which is what a gradient looks like and
    /// what the panels cannot show anything through.
    pub mist_cell: i32,
    /// The film grain, in levels. The scene is the one place grain belongs: a
    /// surface with visible noise on it is a defect (section 6), but a sky with
    /// none is a gradient, and a gradient behind glass tells you nothing.
    pub grain: i32,
}

impl Scene {
    /// Neutral grey, no hue: sky, three ridges, mist, and one light above and
    /// to the left, which is where the rim highlight thinks the light is.
    /// Still, and deliberately: the glass samples this once at boot and a
    /// rebuild costs 658 ms, so nothing here may animate. Movement belongs
    /// above the glass or inside a window's canvas.
    pub const DEFAULT: Scene = Scene {
        // Dusk. Deep blue-violet at the top, warm at the horizon, and the
        // warmth is carried by the light rather than by the ramp, because the
        // horizon is low and to the left and a vertical ramp cannot say that.
        sky_top: Color::rgb(0x0e, 0x0d, 0x1c),
        sky_bottom: Color::rgb(0x2a, 0x1e, 0x16),
        // Far to near, each a clear step darker than the one behind it, and
        // each foot in its own mist, so the layers read as depth instead of one
        // silhouette. Their hue is the sky's, not the chrome's.
        ridges: [
            Ridge {
                base: 600,
                amplitude: 90,
                period: 520,
                phase: 40,
                color: Color::rgb(0x2e, 0x28, 0x38),
                mist: 150,
            },
            Ridge {
                base: 664,
                amplitude: 78,
                period: 360,
                phase: 250,
                color: Color::rgb(0x23, 0x1e, 0x2b),
                mist: 120,
            },
            Ridge {
                base: 736,
                amplitude: 60,
                period: 280,
                phase: 120,
                color: Color::rgb(0x16, 0x13, 0x1c),
                mist: 70,
            },
            Ridge::NONE,
        ],
        mist: Color::rgba(0x6a, 0x5a, 0x50, 0x70),
        mist_height: 170,
        // Low and off-centre, behind the lower left of the main panel: an edge
        // catches it on one side and falls away on the other, which is what a
        // sheet of glass over a light looks like. Centred, every edge would be
        // lit the same and none of them would read. This is also the rim's
        // light (G11), so it does not move on its own.
        light_x: 470,
        light_y: 560,
        light_radius: 620,
        light: Color::rgba(0xff, 0x96, 0x46, 0x40),
        light_core_radius: 190,
        light_core: Color::rgba(0xff, 0xbe, 0x78, 0xc0),
        mist_cell: 96,
        grain: 3,
    };
}
