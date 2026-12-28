//! The theme: every visual value, as data.
//!
//! `tokens.rs` holds the compiled default; this holds the same values in a
//! structure a file can replace. A program that draws with the kit takes a
//! `&Theme` and reads nothing else, so swapping the structure swaps the look —
//! no component knows which theme it is drawing.
//!
//! The format is deliberately the plainest thing that can work without an
//! allocator: one `key = value` per line, `#rrggbb` or `#rrggbbaa` for
//! colours, plain integers for everything else, `#` starting a comment. The
//! parser writes into a fixed structure and ignores keys it does not know, so
//! an older build reading a newer file still boots.
//!
//! Phase 1 has no filesystem, so the kernel cannot read a theme file yet. The
//! gallery can, and does: `cargo gallery` loads `theme/dark.theme` from the
//! host and renders the whole kit with it. That is the indirection proven, and
//! the day there is a file loader, the kernel passes `Theme::parse(...)` the
//! bytes and nothing else changes.

use crate::scene::Scene;
use crate::color::Color;
use crate::curve::Curve;
use crate::text::Style;
use crate::tokens;

/// The colours, by role.
#[derive(Clone, Copy)]
pub struct Colors {
    pub ink_top: Color,
    pub ink_bottom: Color,
    pub panel_tint: Color,
    pub rail_tint: Color,
    pub bar_tint: Color,
    pub raised: Color,
    pub raised_hover: Color,
    pub raised_pressed: Color,
    pub hairline: Color,
    pub hairline_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub text_disabled: Color,
    pub text_on_accent: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_faint: Color,
    pub focus_ring: Color,
    pub cursor_fill: Color,
    pub cursor_edge: Color,
    pub shadow: Color,
    pub grid: Color,
    pub grid_strong: Color,
}

/// The spacing scale and the radii.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub unit: i32,
    pub xs: i32,
    pub sm: i32,
    pub md: i32,
    pub lg: i32,
    pub xl: i32,
    pub xxl: i32,
    pub xxxl: i32,
    pub radius_xs: i32,
    pub radius_sm: i32,
    pub radius_md: i32,
    pub radius_lg: i32,
    pub radius_xl: i32,
    pub hairline: i32,
    pub focus_stroke: i32,
    pub margin: i32,
    pub gutter: i32,
    pub rail_width: i32,
    pub right_width: i32,
    pub bar_height: i32,
    pub rail_item: i32,
    pub panel_padding: i32,
    pub row_height: i32,
    pub titlebar_height: i32,
}

/// The glass and the shadow.
#[derive(Clone, Copy)]
pub struct Material {
    pub blur_order: usize,
    pub downsample: i32,
    pub margin: i32,
    pub bevel_width: i32,
    pub bevel_shift: i32,
    pub index_of_refraction: i32,
    pub rim: Color,
    pub shadow_offset_y: i32,
    pub shadow_order: usize,
    pub shadow_spread: i32,
    pub shadow_alpha: u8,
}

/// How things move.
#[derive(Clone, Copy)]
pub struct Timing {
    /// The desktop fading in from black, in milliseconds.
    pub entry_ms: u64,
    pub fast_ms: u64,
    pub base_ms: u64,
    pub slow_ms: u64,
    pub lazy_ms: u64,
    pub caret_blink_ms: u64,
    pub curve_standard: Curve,
    pub curve_travel: Curve,
    pub curve_enter: Curve,
    pub curve_exit: Curve,
}

/// The type scale.
#[derive(Clone, Copy)]
pub struct Type {
    pub micro: Style,
    pub caption: Style,
    pub body: Style,
    pub title: Style,
    pub heading: Style,
    pub numeric: Style,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub color: Colors,
    pub metrics: Metrics,
    pub material: Material,
    pub timing: Timing,
    pub typography: Type,
    /// The place the desktop sits in: sky, ridges, mist and one light. It is
    /// data for the same reason everything else is: putting your own
    /// background in must not need a line of code.
    pub scene: Scene,
}

impl Theme {
    /// The compiled default: dark grey and black, no hue anywhere.
    pub const DEFAULT: Theme = Theme {
        color: Colors {
            ink_top: tokens::color::INK_TOP,
            ink_bottom: tokens::color::INK_BOTTOM,
            panel_tint: tokens::color::PANEL_TINT,
            rail_tint: tokens::color::RAIL_TINT,
            bar_tint: tokens::color::BAR_TINT,
            raised: tokens::color::RAISED,
            raised_hover: tokens::color::RAISED_HOVER,
            raised_pressed: tokens::color::RAISED_PRESSED,
            hairline: tokens::color::HAIRLINE,
            hairline_strong: tokens::color::HAIRLINE_STRONG,
            text_primary: tokens::color::TEXT_PRIMARY,
            text_secondary: tokens::color::TEXT_SECONDARY,
            text_tertiary: tokens::color::TEXT_TERTIARY,
            text_disabled: tokens::color::TEXT_DISABLED,
            text_on_accent: tokens::color::TEXT_ON_ACCENT,
            accent: tokens::color::ACCENT,
            accent_soft: tokens::color::ACCENT_SOFT,
            accent_faint: tokens::color::ACCENT_FAINT,
            focus_ring: tokens::color::FOCUS_RING,
            cursor_fill: tokens::color::CURSOR_FILL,
            cursor_edge: tokens::color::CURSOR_EDGE,
            shadow: tokens::color::SHADOW,
            grid: tokens::color::GRID,
            grid_strong: tokens::color::GRID_STRONG,
        },
        metrics: Metrics {
            unit: tokens::space::UNIT,
            xs: tokens::space::XS,
            sm: tokens::space::SM,
            md: tokens::space::MD,
            lg: tokens::space::LG,
            xl: tokens::space::XL,
            xxl: tokens::space::XXL,
            xxxl: tokens::space::XXXL,
            radius_xs: tokens::radius::XS,
            radius_sm: tokens::radius::SM,
            radius_md: tokens::radius::MD,
            radius_lg: tokens::radius::LG,
            radius_xl: tokens::radius::XL,
            hairline: tokens::stroke::HAIRLINE,
            focus_stroke: tokens::stroke::FOCUS,
            margin: tokens::layout::MARGIN,
            gutter: tokens::layout::GUTTER,
            rail_width: tokens::layout::RAIL_WIDTH,
            right_width: tokens::layout::RIGHT_WIDTH,
            bar_height: tokens::layout::BAR_HEIGHT,
            rail_item: tokens::layout::RAIL_ITEM,
            panel_padding: tokens::layout::PANEL_PADDING,
            row_height: tokens::layout::ROW_HEIGHT,
            titlebar_height: tokens::layout::TITLEBAR_HEIGHT,
        },
        material: Material {
            blur_order: tokens::glass::BLUR_ORDER,
            downsample: tokens::glass::DOWNSAMPLE,
            margin: tokens::glass::MARGIN,
            bevel_width: tokens::glass::BEVEL_WIDTH,
            bevel_shift: tokens::glass::BEVEL_SHIFT,
            index_of_refraction: tokens::glass::IOR,
            rim: tokens::glass::RIM,
            shadow_offset_y: tokens::shadow::OFFSET_Y,
            shadow_order: tokens::shadow::BLUR_ORDER,
            shadow_spread: tokens::shadow::SPREAD,
            shadow_alpha: tokens::shadow::ALPHA,
        },
        timing: Timing {
            entry_ms: tokens::motion::ENTRY_MS,
            fast_ms: tokens::motion::FAST_MS,
            base_ms: tokens::motion::BASE_MS,
            slow_ms: tokens::motion::SLOW_MS,
            lazy_ms: tokens::motion::LAZY_MS,
            caret_blink_ms: tokens::motion::CARET_BLINK_MS,
            curve_standard: tokens::motion::CURVE_STANDARD,
            curve_travel: tokens::motion::CURVE_TRAVEL,
            curve_enter: tokens::motion::CURVE_ENTER,
            curve_exit: tokens::motion::CURVE_EXIT,
        },
        scene: Scene::DEFAULT,
        typography: Type {
            micro: tokens::typography::MICRO,
            caption: tokens::typography::CAPTION,
            body: tokens::typography::BODY,
            title: tokens::typography::TITLE,
            heading: tokens::typography::HEADING,
            numeric: tokens::typography::NUMERIC,
        },
    };

    /// Reads a theme file over the default. Unknown keys are ignored, so a
    /// file written for a newer build still loads; malformed values keep the
    /// default rather than failing the boot.
    pub fn parse(text: &str) -> Theme {
        let mut theme = Theme::DEFAULT;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') && !line.contains('=') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            theme.set(key, value);
        }
        theme
    }

    fn set(&mut self, key: &str, value: &str) {
        let color = |slot: &mut Color| {
            if let Some(parsed) = parse_color(value) {
                *slot = parsed;
            }
        };
        let number = |slot: &mut i32| {
            if let Ok(parsed) = value.parse::<i32>() {
                *slot = parsed;
            }
        };
        let byte = |slot: &mut u8| {
            if let Ok(parsed) = value.parse::<i32>() {
                *slot = parsed.clamp(0, 255) as u8;
            }
        };
        let millis = |slot: &mut u64| {
            if let Ok(parsed) = value.parse::<u64>() {
                *slot = parsed;
            }
        };
        let curve = |slot: &mut Curve| {
            *slot = match value {
                "linear" => Curve::Linear,
                "decelerate" => Curve::Decelerate,
                "accelerate" => Curve::Accelerate,
                "emphasized" => Curve::Emphasized,
                _ => *slot,
            };
        };

        match key {
            "ink_top" => color(&mut self.color.ink_top),
            "ink_bottom" => color(&mut self.color.ink_bottom),
            "panel_tint" => color(&mut self.color.panel_tint),
            "rail_tint" => color(&mut self.color.rail_tint),
            "bar_tint" => color(&mut self.color.bar_tint),
            "raised" => color(&mut self.color.raised),
            "raised_hover" => color(&mut self.color.raised_hover),
            "raised_pressed" => color(&mut self.color.raised_pressed),
            "hairline" => color(&mut self.color.hairline),
            "hairline_strong" => color(&mut self.color.hairline_strong),
            "text_primary" => color(&mut self.color.text_primary),
            "text_secondary" => color(&mut self.color.text_secondary),
            "text_tertiary" => color(&mut self.color.text_tertiary),
            "text_disabled" => color(&mut self.color.text_disabled),
            "text_on_accent" => color(&mut self.color.text_on_accent),
            "accent" => color(&mut self.color.accent),
            "accent_soft" => color(&mut self.color.accent_soft),
            "accent_faint" => color(&mut self.color.accent_faint),
            "focus_ring" => color(&mut self.color.focus_ring),
            "cursor_fill" => color(&mut self.color.cursor_fill),
            "cursor_edge" => color(&mut self.color.cursor_edge),
            "shadow" => color(&mut self.color.shadow),
            "grid" => color(&mut self.color.grid),
            "grid_strong" => color(&mut self.color.grid_strong),

            "unit" => number(&mut self.metrics.unit),
            "space_xs" => number(&mut self.metrics.xs),
            "space_sm" => number(&mut self.metrics.sm),
            "space_md" => number(&mut self.metrics.md),
            "space_lg" => number(&mut self.metrics.lg),
            "space_xl" => number(&mut self.metrics.xl),
            "space_xxl" => number(&mut self.metrics.xxl),
            "space_xxxl" => number(&mut self.metrics.xxxl),
            "radius_xs" => number(&mut self.metrics.radius_xs),
            "radius_sm" => number(&mut self.metrics.radius_sm),
            "radius_md" => number(&mut self.metrics.radius_md),
            "radius_lg" => number(&mut self.metrics.radius_lg),
            "radius_xl" => number(&mut self.metrics.radius_xl),
            "hairline_width" => number(&mut self.metrics.hairline),
            "focus_stroke" => number(&mut self.metrics.focus_stroke),
            "margin" => number(&mut self.metrics.margin),
            "gutter" => number(&mut self.metrics.gutter),
            "rail_width" => number(&mut self.metrics.rail_width),
            "right_width" => number(&mut self.metrics.right_width),
            "bar_height" => number(&mut self.metrics.bar_height),
            "rail_item" => number(&mut self.metrics.rail_item),
            "panel_padding" => number(&mut self.metrics.panel_padding),
            "row_height" => number(&mut self.metrics.row_height),
            "titlebar_height" => number(&mut self.metrics.titlebar_height),

            "bevel_width" => number(&mut self.material.bevel_width),
            "bevel_shift" => number(&mut self.material.bevel_shift),
            "index_of_refraction" => number(&mut self.material.index_of_refraction),
            "rim" => color(&mut self.material.rim),
            "shadow_offset_y" => number(&mut self.material.shadow_offset_y),
            "shadow_spread" => number(&mut self.material.shadow_spread),

            "duration_entry" => millis(&mut self.timing.entry_ms),
            "duration_fast" => millis(&mut self.timing.fast_ms),
            "duration_base" => millis(&mut self.timing.base_ms),
            "duration_slow" => millis(&mut self.timing.slow_ms),
            "duration_lazy" => millis(&mut self.timing.lazy_ms),
            "caret_blink" => millis(&mut self.timing.caret_blink_ms),
            "scene_sky_top" => color(&mut self.scene.sky_top),
            "scene_sky_bottom" => color(&mut self.scene.sky_bottom),
            "scene_mist" => color(&mut self.scene.mist),
            "scene_mist_height" => number(&mut self.scene.mist_height),
            "scene_light" => color(&mut self.scene.light),
            "scene_light_x" => number(&mut self.scene.light_x),
            "scene_light_y" => number(&mut self.scene.light_y),
            "scene_light_radius" => number(&mut self.scene.light_radius),
            "scene_ridge_1" => color(&mut self.scene.ridges[0].color),
            "scene_ridge_2" => color(&mut self.scene.ridges[1].color),
            "scene_ridge_3" => color(&mut self.scene.ridges[2].color),
            "scene_ridge_1_base" => number(&mut self.scene.ridges[0].base),
            "scene_ridge_2_base" => number(&mut self.scene.ridges[1].base),
            "scene_ridge_3_base" => number(&mut self.scene.ridges[2].base),
            "scene_ridge_1_period" => number(&mut self.scene.ridges[0].period),
            "scene_ridge_2_period" => number(&mut self.scene.ridges[1].period),
            "scene_ridge_3_period" => number(&mut self.scene.ridges[2].period),
            "scene_ridge_1_phase" => number(&mut self.scene.ridges[0].phase),
            "scene_ridge_2_phase" => number(&mut self.scene.ridges[1].phase),
            "scene_ridge_3_phase" => number(&mut self.scene.ridges[2].phase),
            "scene_ridge_1_mist" => byte(&mut self.scene.ridges[0].mist),
            "scene_ridge_2_mist" => byte(&mut self.scene.ridges[1].mist),
            "scene_ridge_3_mist" => byte(&mut self.scene.ridges[2].mist),
            "scene_ridge_1_height" => number(&mut self.scene.ridges[0].amplitude),
            "scene_ridge_2_height" => number(&mut self.scene.ridges[1].amplitude),
            "scene_ridge_3_height" => number(&mut self.scene.ridges[2].amplitude),

            "curve_standard" => curve(&mut self.timing.curve_standard),
            "curve_travel" => curve(&mut self.timing.curve_travel),
            "curve_enter" => curve(&mut self.timing.curve_enter),
            "curve_exit" => curve(&mut self.timing.curve_exit),
            _ => {}
        }
    }
}

/// `#rrggbb` or `#rrggbbaa`, with or without the hash.
fn parse_color(value: &str) -> Option<Color> {
    let digits = value.strip_prefix('#').unwrap_or(value);
    let byte = |index: usize| u8::from_str_radix(&digits[index..index + 2], 16).ok();
    match digits.len() {
        6 => Some(Color::rgb(byte(0)?, byte(2)?, byte(4)?)),
        8 => Some(Color::rgba(byte(0)?, byte(2)?, byte(4)?, byte(6)?)),
        _ => None,
    }
}
