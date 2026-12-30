//! The tokens: every number and colour the kit is allowed to use.
//!
//! Nothing outside this file may hardcode a colour, an alpha, a spacing step,
//! a corner radius, a blur radius, a shadow, a duration or an easing curve.
//! A component that needs a value it cannot find here is missing a token, not
//! a constant of its own.
//!
//! The scale is one scale. Spacing steps are multiples of a 4 px unit, so
//! everything on screen sits on the same grid and any two gaps are related by
//! a whole number of units.


/// Colour. Dark greys and near-blacks, one accent, and semantic states.
pub mod color {
    use crate::color::Color;

    // Surfaces. Neutral greys and near-blacks, with no hue anywhere: R, G and
    // B in a colour are never more than a step or two apart, so nothing reads
    // as blue, green or warm. The background is a gradient between the two
    // inks; panels sit on top of it as glass, tinted towards the surface
    // colours below.
    pub const INK_TOP: Color = Color::rgb(0x0a, 0x0a, 0x0a);
    pub const INK_BOTTOM: Color = Color::rgb(0x11, 0x11, 0x11);

    /// What a glass panel mixes into the blurred backdrop behind it. This is
    /// deliberately low: glass over a dark scene is mostly transparent, and the
    /// content is what does the work. A heavy tint turns the panel into a grey
    /// slab, and then no light behind it can show through and the bevel has
    /// nothing to bend. If a panel needs to be darker, darken the scene.
    pub const PANEL_TINT: Color = Color::rgba(0x14, 0x14, 0x14, 0x52);
    /// The rail sits a shade darker than the main panel: it is the frame.
    pub const RAIL_TINT: Color = Color::rgba(0x10, 0x10, 0x10, 0x5e);
    /// The command bar is the lightest surface, because it is the one you
    /// type into.
    pub const BAR_TINT: Color = Color::rgba(0x14, 0x14, 0x14, 0x58);

    /// A surface lifted above a panel: a card, a field, a row.
    /// A step above the surface it sits on, in the material's own colour. A
    /// fill inside a glass surface is that surface's substance at a different
    /// lightness, not a grey rectangle laid on one: the command field measured
    /// saturation 3.9 against 22 to 24 everywhere else while it was white at
    /// eight percent. Chrome that stands on its own is still neutral - the
    /// neutral rule is narrowed, not dropped, and `crates/tokens/tests/theme.rs`
    /// checks both halves of it.
    pub const RAISED: Color = Color::rgba(0xff, 0xc4, 0x9e, 0x0a);
    /// A selected line: a small lightness step across a full-bleed band, with
    /// no radius and no rim. Twelve levels, not forty-three.
    pub const SELECTION: Color = Color::rgba(0xff, 0xc4, 0x9e, 0x08);
    pub const RAISED_HOVER: Color = Color::rgba(0xff, 0xc4, 0x9e, 0x12);
    pub const RAISED_PRESSED: Color = Color::rgba(0xff, 0xc4, 0x9e, 0x1c);
    /// The face a window paints, before its elevation. A window's canvas is
    /// opaque and it is the same material as a panel, so this is the panel
    /// band's own value: sRGB 29, which is where the face puts a panel over
    /// this backdrop. It is not a tint and it is not translucent.
    pub const WINDOW_FACE: Color = Color::rgb(0x1d, 0x1d, 0x1d);
    /// The step a window takes above the stack it sits on. In a dark interface
    /// elevation is expressed by a lighter surface: that is what makes a window
    /// read as a sheet above rather than as a hole cut into the panel it covers.
    /// The shadow underneath is what makes it a sheet rather than a brighter
    /// rectangle, and both are needed. Three, because the blend is in linear
    /// light: white at alpha 3 over sRGB 29 mixes to sRGB 43, the step a window
    /// takes over the panel band. Alpha 1 gives 34 and the window disappears
    /// into the panel; alpha 15 gives 75, a card.
    /// The lift a surface that stands above the stack carries, as a factor on
    /// its own face. Lifting a colour means more light on it, not white paint
    /// over it, and more light multiplies: a warm face stays warm as it rises.
    /// An additive white lift can only move every channel toward white, so the
    /// further it lifts the more of the hue it spends - measured, an additive
    /// lift took 71,41,34 to 98,81,79, which is a warm surface turned mauve.
    ///
    /// 1.19 puts the red channel about twenty levels above the panel's face -
    /// measured 76 against 56 - with the shadow left at forty-odd below: the
    /// ratio is what says a surface floats, not either number on its own.
    pub const SURFACE_ABOVE_LIFT: u16 = 119;
    /// How far a lifted surface mixes toward its own white point, in percent.
    /// Light landing on a translucent surface carries the white of the scene,
    /// so a bright lift is slightly desaturated: the face then reads as lit
    /// rather than as painted, and it stops being a saturated slab of the
    /// colour behind it.
    pub const SURFACE_ABOVE_WHITEN: u16 = 18;

    /// One-pixel separators. There is one edge per surface; a line inside a
    /// panel only ever separates two different things.
    pub const HAIRLINE: Color = Color::rgba(0xff, 0xff, 0xff, 0x14);
    pub const HAIRLINE_STRONG: Color = Color::rgba(0xff, 0xff, 0xff, 0x24);

    // Text. Neutral greys, brightest at the top of the hierarchy.
    pub const TEXT_PRIMARY: Color = Color::rgb(0xf0, 0xf0, 0xf0);
    pub const TEXT_SECONDARY: Color = Color::rgb(0x9a, 0x9a, 0x9a);
    /// The dimmest label: a window's row names, rail captions, units.
    ///
    /// 0xAD is Apple's secondary label for a dark appearance - white at sixty
    /// percent - composited over this system's own backdrop, which is what the
    /// token has to be: the value 0x6b it used to carry was chosen against a
    /// face that was opaque, and once the face became the backdrop at twelve
    /// percent the labels were measured at 2.0 to 2.4 to 1, which is not a dim
    /// label but an unreadable one.
    pub const TEXT_TERTIARY: Color = Color::rgb(0xad, 0xad, 0xad);
    pub const TEXT_DISABLED: Color = Color::rgb(0x44, 0x44, 0x44);
    pub const TEXT_ON_ACCENT: Color = Color::rgb(0x0a, 0x0a, 0x0a);

    // The accent is white. On a dark neutral interface the thing that is
    // selected, filled or focused is the thing that is lightest; a hue here
    // would be the only colour on the screen and would read as decoration.
    pub const ACCENT: Color = Color::rgb(0xf0, 0xf0, 0xf0);
    pub const ACCENT_SOFT: Color = Color::rgba(0xff, 0xff, 0xff, 0x2e);
    pub const ACCENT_FAINT: Color = Color::rgba(0xff, 0xff, 0xff, 0x10);
    pub const FOCUS_RING: Color = Color::rgba(0xff, 0xff, 0xff, 0x99);

    /// What a hover lifts a filled control toward, before a press darkens it.
    ///
    /// A lift is light added to a colour, not a second colour. Naming the
    /// target keeps the operation out of the painter: it was a literal white
    /// there, and a literal white in a painter is a different white the first
    /// time somebody wants one.
    pub const LIFT: Color = Color::rgb(0xff, 0xff, 0xff);

    /// The layout grid, when it is turned on: a baseline every step, and the
    /// twelve columns the panels sit on.
    pub const GRID: Color = Color::rgba(0xff, 0xff, 0xff, 0x05);
    pub const GRID_STRONG: Color = Color::rgba(0xff, 0xff, 0xff, 0x0c);

    /// The cursor: white with a dark edge, so it reads on any surface.
    pub const CURSOR_FILL: Color = Color::rgb(0xf7, 0xf7, 0xf7);
    pub const CURSOR_EDGE: Color = Color::rgba(0x05, 0x05, 0x05, 0xc0);

    /// Shadow ink, drawn under a panel from the blurred silhouette.
    pub const SHADOW: Color = Color::rgba(0x00, 0x00, 0x00, 0xff);

    /// No colour at all, for a parameter that must be given one.
    ///
    /// A bevel with no highlight still has to be handed a colour, and a
    /// transparent one is how the code says "none": `Shape::edge` and the
    /// refraction both test alpha before they draw, so the sentinel is
    /// understood by the code that reads it rather than being a magic zero.
    pub const NONE: Color = Color::rgba(0x00, 0x00, 0x00, 0x00);
}

/// Spacing. One unit, and the steps that are allowed to be used.
pub mod space {
    /// The grid. Every spacing step is a whole number of these.
    pub const UNIT: i32 = 4;
    pub const XS: i32 = UNIT * 1; // 4
    pub const SM: i32 = UNIT * 2; // 8
    pub const MD: i32 = UNIT * 3; // 12
    pub const LG: i32 = UNIT * 4; // 16
    pub const XL: i32 = UNIT * 6; // 24
    pub const XXL: i32 = UNIT * 8; // 32
    pub const XXXL: i32 = UNIT * 12; // 48
    pub const HUGE: i32 = UNIT * 16; // 64
}

/// Corner radii.
pub mod radius {
    pub const XS: i32 = 6;
    pub const SM: i32 = 8;
    pub const MD: i32 = 12;
    pub const LG: i32 = 18;
    pub const XL: i32 = 26;
    /// A radius at least half the shorter side, which is a pill.
    pub const PILL: i32 = 999;
}

/// Line weights. Geometry, not spacing: a line is as wide as it is drawn.
pub mod stroke {
    pub const HAIRLINE: i32 = 1;
    pub const FOCUS: i32 = 2;
    pub const ICON: i32 = 2;
}

/// How far a damage rectangle is grown beyond the shape it covers.
///
/// Not spacing and not a line weight. A damage rectangle has to include the
/// antialiased edge of what it repaints, or the last column of a moving shape is
/// left behind; the margin that does that is coverage geometry, it is never a
/// gap or a padding, and it does not come from the spacing grid. Keeping it in
/// its own class is what stops it being "rounded to 4" by somebody tidying up.
pub mod damage {
    use super::stroke;

    /// The antialias margin for a shape with no outline of its own: a caret's
    /// damage is grown by this so its fractional edge is repainted.
    pub const EDGE: i32 = 1;

    /// The margin for an overlay that draws an outline outside its own bounds:
    /// the cursor's one-pixel edge plus the antialias margin.
    pub const OVERLAY: i32 = stroke::HAIRLINE + EDGE;
}

/// Type scale. Seven styles, and the role each one plays.
pub mod typography {
    use crate::text::Style;

    /// Micro labels: rail captions, units, keyboard hints.
    pub const MICRO: Style = Style::Mono11;
    /// Small print under a value.
    pub const CAPTION: Style = Style::Sans12;
    /// Body.
    pub const BODY: Style = Style::Sans15;
    /// Row titles and section headers.
    pub const TITLE: Style = Style::Sans17;
    /// The greeting, and panel headings.
    pub const HEADING: Style = Style::Sans22;
    /// A window's title. One step above a heading.
    pub const DISPLAY: Style = Style::Sans28;
    /// Measured numbers, which must not shift as they change.
    pub const NUMERIC: Style = Style::Mono13;
}

/// Motion. Durations in milliseconds, and the named curves.
pub mod motion {
    use crate::curve::Curve;

    pub const INSTANT_MS: u64 = 0;
    /// A state flip you should feel but not watch: hover, press.
    /// The desktop fading in from black on the first frame.
    pub const ENTRY_MS: u64 = 300;
    pub const FAST_MS: u64 = 120;
    /// The default: something appearing, a panel changing content.
    pub const BASE_MS: u64 = 200;
    /// Something moving across the screen.
    pub const SLOW_MS: u64 = 320;
    /// A deliberate arrival, used once per session.
    pub const LAZY_MS: u64 = 480;

    /// The default curve: leaves quickly, arrives gently.
    pub const CURVE_STANDARD: Curve = Curve::Decelerate;
    /// Symmetric, for something travelling between two places.
    pub const CURVE_TRAVEL: Curve = Curve::Emphasized;
    /// For something entering the screen.
    pub const CURVE_ENTER: Curve = Curve::Decelerate;
    /// For something leaving it.
    pub const CURVE_EXIT: Curve = Curve::Accelerate;

    /// The caret's blink period, in milliseconds.
    pub const CARET_BLINK_MS: u64 = 1060;
}

/// The glass. Numbers that shape how a panel reads.
pub mod glass {
    use crate::color::Color;

    /// Row of Pascal's triangle used as the blur kernel; sigma is
    /// `sqrt(order / 4)` at the downsampled scale.
    pub const BLUR_ORDER: usize = 16;
    /// The backdrop is reduced by this factor before blurring.
    pub const DOWNSAMPLE: i32 = 4;
    /// Pixels of backdrop kept around a panel for the bevel to refract.
    ///
    /// Eight, not twenty-four. The margin exists so the bevel has backdrop to
    /// sample; while the sample went outwards it had to reach past the rim by
    /// the full shift, and now it goes inwards and needs only enough to cover
    /// the blur's own reach past the edge.
    /// How far outside a panel its backdrop is kept. The bevel's refraction
    /// samples beyond the edge - a lens bends light from outside it - so the
    /// margin has to reach as far as the shift does, plus one pixel for the
    /// bilinear pair.
        /// How far outside a panel the backdrop is kept, in pixels.
    ///
    /// It has to cover the bevel's own reach: the bend samples up to
    /// `BEVEL_SHIFT` outside the edge, and a margin shorter than that turns the
    /// outer band into the edge pixel repeated, which is a smear and not a
    /// lens. 22 was enough for a shift of 20; the survey's shape shifts 60.
    pub const MARGIN: i32 = 72;
    /// The bevel band, in pixels.
    pub const BEVEL_WIDTH: i32 = 20;
    /// How far the rim displaces the backdrop at its outermost pixel.
    pub const BEVEL_SHIFT: i32 = 60;
    /// Index of refraction times 100.
    pub const IOR: i32 = 124;
    /// The material's one base colour.
    ///
    /// Every surface in the system is this substance: the backdrop changes how
    /// much light is in it, never what colour it is. Five surfaces that each
    /// derived their hue from the backdrop came out as five substances - warm
    /// on the left, cool on the right, dark at the bottom - and no amount of
    /// matching rims and corners makes five substances read as one material.
    ///
    /// The value is the window's own warmth, measured off the running build and
    /// taken back through its elevation: a warm dark umber.
    pub const BASE: Color = Color::rgb(0x3a, 0x2c, 0x24);
    /// Rim highlight, at grazing incidence.
    pub const RIM: Color = Color::rgba(0xff, 0xff, 0xff, 0x52);
}

/// The shadow: a light from above, and how far it falls.
pub mod shadow {
    /// Downwards offset of the silhouette, in pixels.
    pub const OFFSET_Y: i32 = 18;
    /// Fixed-point order of the silhouette's blur kernel.
    ///
    /// The blur itself is a Gaussian of sigma 19.5 screen pixels, which is
    /// Apple's window shadow measured out of a capture of a real Finder window:
    /// a single Gaussian fits the falloff on all three edges to within one
    /// level out of 255. It is a fixed kernel in points, not a fraction of the
    /// window, so a small window casts the same shadow as a large one.
    pub const BLUR_ORDER: usize = 26;
    /// Pixels of falloff kept around the silhouette.
    /// Pixels of falloff kept around the silhouette. Kept under the gutter,
    /// because a shadow that spreads wider than the gap between two surfaces
    /// fills that gap and the strip between them stops being the scene.
    pub const SPREAD: i32 = 51;
    /// Opacity of the darkest part: 188, the peak of the Gaussian that fits
    /// Apple's measured falloff (188 * Q(d / 19.6), rms 1.0 of 255 over twelve
    /// points from 2 to 48 px).
    ///
    /// This is not the "how dark do we want it" number it used to be. It was set
    /// by eye against the backplate's detail and came out 176, which put the
    /// whole falloff 25 percent under Apple's at every distance: the shape right
    /// and the amplitude wrong. It is now the measured peak, and the measurement
    /// that says so is the one in `crates/glass/tests/shadow.rs`.
    pub const ALPHA: u8 = 0xbc;
}

/// The layout: the four zones, on the spacing scale.
pub mod layout {
    use super::space;

    /// The screen edge to the outermost surface.
    pub const MARGIN: i32 = space::XL;
    /// Between two zones.
    pub const GUTTER: i32 = space::LG;
    /// The left rail.
    pub const RAIL_WIDTH: i32 = 72;
    /// The right panel.
    pub const RIGHT_WIDTH: i32 = 300;
    /// The command bar.
    pub const BAR_HEIGHT: i32 = 56;
    /// A rail item's square.
    pub const RAIL_ITEM: i32 = 44;
    /// The selected-item indicator.
    pub const RAIL_INDICATOR_WIDTH: i32 = 3;
    /// A window's titlebar.
    pub const TITLEBAR_HEIGHT: i32 = 44;
    /// Padding inside a panel.
    pub const PANEL_PADDING: i32 = space::XL;
    /// A list row's height.
    pub const ROW_HEIGHT: i32 = 44;
    /// The cursor's tip, in pixels from the hotspot.
    pub const CURSOR_SIZE: i32 = 20;
}
