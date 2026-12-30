//! The icons: Lubb's own set.
//!
//! One language, carried through every icon:
//!
//! * **One module.** The building block is a squircle — the same continuous
//!   corner curvature as the panels — eight units across with a three-unit
//!   corner. Icons are made of modules and of strokes that meet them at their
//!   edge midpoints, so nothing has an arbitrary shape in it.
//! * **One stroke.** 1.5 px at 1x, drawn from the distance field, so ends and
//!   bends are round without being told.
//! * **One box.** A 24-unit design box with a 20-unit live area; a circle-like
//!   element overshoots by half a unit so it does not look smaller than a
//!   square of the same width.
//! * **Selection is the icon itself.** A selected icon is filled, in its own
//!   silhouette, rather than sitting on a tile: the shape of the icon is the
//!   indicator, so no second box is drawn anywhere.
//!
//! The overview icon is the desktop: four modules in the arrangement the four
//! zones sit in. That is the clearest statement of what the set is for.

use gfx::Draw;
use gfx::blend::Color;
use gfx::shape::{self, Shape};
use gfx::surface::{Rect, Surface};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    /// Four modules, laid out like the desktop's zones.
    Overview,
    /// One stroke rising through the module grid: performance.
    Performance,
    /// A wide module with keys inside: the input devices.
    Input,
    /// Two strokes with squircle knobs: settings.
    Settings,
    /// The power symbol.
    Power,
    /// A module with a tab.
    Folder,
    /// A module with a folded corner.
    File,
    /// One module above a bar on two legs: a machine on a network.
    Network,
    /// A squircle lens and a handle.
    Search,
    /// A chevron with rounded bends.
    Chevron,
    /// A small filled module: something is there.
    StatusDot,
}

/// The design box, and the corner radius every module shares.
const BOX: i32 = 24;
const CORNER: f32 = 3.0;
/// Stroke weight in quarters of a pixel: 1.5 px.
const WEIGHT: i32 = 6;

impl Icon {
    /// Draws the icon into `box_`. `filled` is the selected state: the icon's
    /// own silhouette, solid, with no tile behind it.
    pub fn paint(self, target: &Surface, box_: Rect, color: Color, filled: bool, clip: Rect) {
        let scale = box_.w.min(box_.h) as f32 / BOX as f32;
        let at = |x: f32, y: f32| {
            shape::at(
                box_.x + (x * scale) as i32,
                box_.y + (y * scale) as i32,
            )
        };
        // A stroke follows an open run: the arc of the power button is not a
        // closed loop, and closing it would draw a chord across its mouth.
        let stroke = |path: &[shape::Point]| {
            Shape::Polyline(path).stroke_weight(target, WEIGHT, color, clip)
        };
        let module = |x: f32, y: f32, w: f32, h: f32| {
            Shape::Squircle {
                rect: Rect::new(
                    box_.x + (x * scale) as i32,
                    box_.y + (y * scale) as i32,
                    ((w * scale) as i32).max(2),
                    ((h * scale) as i32).max(2),
                ),
                radius: ((CORNER * scale) as i32).max(1),
                exponent: 4,
            }
        };
        // A module in whichever state the icon is in.
        let draw_module = |x: f32, y: f32, w: f32, h: f32| {
            let shape = module(x, y, w, h);
            if filled {
                shape.fill(target, color, clip);
            } else {
                shape.stroke_weight(target, WEIGHT, color, clip);
            }
        };
        let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
            let points = [at(x1, y1), at(x2, y2)];
            stroke(&points);
        };
        // A closed path: filled or stroked, the same geometry either way.
        let outline = |points: &[shape::Point]| {
            let path = Shape::Path(points);
            if filled {
                path.fill(target, color, clip);
            } else {
                path.stroke_weight(target, WEIGHT, color, clip);
            }
        };

        match self {
            // The desktop: rail, main, right, bar.
            Icon::Overview => {
                // Four cells of one size, on the grid: equal gaps, equal
                // modules, so the glyph reads as a plan and not as a mosaic.
                draw_module(2.0, 2.0, 9.0, 9.0);
                draw_module(13.0, 2.0, 9.0, 9.0);
                draw_module(2.0, 13.0, 9.0, 9.0);
                draw_module(13.0, 13.0, 9.0, 9.0);
            }
            // Three bars off one baseline: the reading, in the same module the
            // rest of the set is built from.
            Icon::Performance => {
                draw_module(3.5, 13.5, 4.0, 7.5);
                draw_module(10.0, 8.0, 4.0, 13.0);
                draw_module(16.5, 3.0, 4.0, 18.0);
            }
            // The wide module, with three keys in it.
            Icon::Input => {
                draw_module(2.0, 6.5, 20.0, 11.0);
                if !filled {
                    line(6.0, 10.5, 8.5, 10.5);
                    line(11.5, 10.5, 14.0, 10.5);
                    line(7.0, 14.0, 17.0, 14.0);
                }
            }
            // One module on top, a bar under it, two legs down: the machine and
            // the wire it sits on, in the set's own language.
            Icon::Network => {
                draw_module(9.0, 2.5, 6.0, 6.0);
                line(12.0, 8.5, 12.0, 14.0);
                line(4.5, 14.0, 19.5, 14.0);
                line(6.5, 14.0, 6.5, 19.5);
                line(17.5, 14.0, 17.5, 19.5);
            }
            // Two strokes, one squircle knob each: the same module, small.
            Icon::Settings => {
                line(2.5, 8.0, 21.5, 8.0);
                line(2.5, 16.0, 21.5, 16.0);
                let top = module(12.0, 5.0, 6.0, 6.0);
                let bottom = module(6.0, 13.0, 6.0, 6.0);
                for shape in [top, bottom] {
                    if filled {
                        shape.fill(target, color, clip);
                    } else {
                        shape.stroke_weight(target, WEIGHT, color, clip);
                    }
                }
            }
            Icon::Power => {
                let arc = [
                    at(7.5, 4.5),
                    at(4.0, 7.0),
                    at(2.5, 12.0),
                    at(4.5, 17.5),
                    at(9.0, 20.5),
                    at(15.0, 20.5),
                    at(19.5, 17.5),
                    at(21.5, 12.0),
                    at(20.0, 7.0),
                    at(16.5, 4.5),
                ];
                stroke(&arc);
                line(12.0, 2.0, 12.0, 11.5);
            }
            // A module with a tab: the tab is the same corner curvature.
            Icon::Folder => {
                let body = [
                    at(2.0, 6.0),
                    at(9.5, 6.0),
                    at(12.0, 9.0),
                    at(22.0, 9.0),
                    at(22.0, 19.0),
                    at(2.0, 19.0),
                ];
                outline(&body);
                if !filled {
                    line(2.0, 6.0, 2.0, 19.0);
                }
            }
            // A page with the corner folded along the module's curve.
            Icon::File => {
                let page = [
                    at(5.0, 2.5),
                    at(14.0, 2.5),
                    at(19.0, 7.5),
                    at(19.0, 21.5),
                    at(5.0, 21.5),
                ];
                outline(&page);
                if !filled {
                    line(5.0, 2.5, 5.0, 21.5);
                    line(14.0, 2.5, 14.0, 7.5);
                    line(14.0, 7.5, 19.0, 7.5);
                }
            }
            // The lens is a module, not a circle: the same curve as a panel
            // corner, which is what makes it Lubb's magnifier.
            Icon::Search => {
                let lens = module(3.0, 3.0, 12.0, 12.0);
                if filled {
                    lens.fill(target, color, clip);
                } else {
                    lens.stroke_weight(target, WEIGHT, color, clip);
                }
                line(14.5, 14.5, 21.0, 21.0);
            }
            Icon::Chevron => {
                let path = [at(9.0, 5.0), at(16.0, 12.0), at(9.0, 19.0)];
                stroke(&path);
            }
            Icon::StatusDot => {
                let dot = module(9.0, 9.0, 6.0, 6.0);
                dot.fill(target, color, clip);
            }
        }
    }
}
