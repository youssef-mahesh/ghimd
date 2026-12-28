//! What a surface asks for, what it is given, and why.
//!
//! §5 of the visual guide: every surface asks for a material and is told what
//! it got and why, and nothing degrades silently. Any reason other than
//! `AsRequested` is a value the interface can print, so a surface that lost its
//! glass says so instead of quietly turning grey.
//!
//! `resolve` is a pure function of its arguments (V3), which is why it lives
//! here and not in the glass crate: it can be tested without a screen, and the
//! tests are the contract.

use crate::blend::Color;
use crate::surface::Rect;
use ::tokens::tokens::color;

/// What a surface asks to be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    /// A panel over the scene.
    Glass,
    /// The rail: the same stack, its own tint.
    GlassQuiet,
    /// A fill inside a panel.
    Raised,
    /// A fill inside a panel that answers the pointer.
    RaisedInteractive,
    /// A one-pixel line.
    Hairline,
    /// An opaque fill with no glass in it.
    Solid,
    /// Not a surface at all: this is text or an icon. It resolves to nothing
    /// and says so, rather than being given a material it should not have.
    None,
}

/// Which surface this is, for the tints that belong to one zone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Rail,
    Main,
    Right,
    Bar,
    Window,
}

/// What the surface is doing right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Resting,
    Hovered,
    Pressed,
}

/// What a surface was given.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Realisation {
    /// The full recipe: shadow, blurred backdrop, tint, bevel, rim.
    GlassPanel,
    /// The same panel with the bevel and the blur dropped, keeping its tint and
    /// rim: the frame budget's answer.
    GlassPanelFlat,
    /// A fill inside a panel. `colour` carries its own alpha.
    RaisedFill { colour: Color },
    /// A one-pixel line.
    HairlineStroke { colour: Color },
    /// An opaque face, for when there is nothing to see through.
    SolidFill { colour: Color },
    /// A surface that stands above the stack rather than inside it: a window.
    /// A window has its own canvas and nothing behind it can composite
    /// through, so it is never a raised fill - a raised fill sits below the
    /// panel it is raised within, and a window over one would read as a hole
    /// in it.
    /// `lift` is the elevation as a percentage of the surface's own face: 138
    /// is a plane standing 38 percent above what it covers. An integer because
    /// a realisation is compared, and a float is not comparable.
    SurfaceAbove { lift: u16, whiten: u16 },
    /// Nothing is drawn.
    Nothing,
}

/// Why the surface got what it got. Exactly these, and the first one that fires
/// decides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    AsRequested,
    ReduceTransparency,
    NoBackdrop,
    GlassOnGlass,
    TooSmall,
    OverCount,
    FrameBudget,
    RepetitiveContent,
    NotASurface,
}

/// The frame times the budget check reads. The same two the panel prints, not a
/// second measurement.
#[derive(Clone, Copy)]
pub struct Budget {
    pub last_two_ms: [u16; 2],
}

/// The facts the checks cannot derive from the request itself.
pub struct Surroundings<'a> {
    /// The accessibility setting. It outranks everything else.
    pub reduce_transparency: bool,
    /// The rects of the glass surfaces already up. A surface that overlaps one
    /// of them is glass on glass, which G6 forbids.
    pub panels: &'a [Rect],
    /// How many glass surfaces are up. G7 allows four.
    pub glass_count: usize,
    /// How many identical surfaces already stand in this column, this one
    /// included.
    pub repetitive_in_column: usize,
    /// Whether there is a scene behind this surface to sample. False at frame
    /// zero, and false for anything outside the screen.
    pub has_backdrop: bool,
}

/// Decides what a surface becomes, and why (V1).
///
/// The order is part of the contract (V5): accessibility first, then geometry,
/// then count, then the budget. `NotASurface` comes before all of them because
/// it is a fact about the request rather than about the world: text does not
/// stop being text because the frame was slow.
pub fn resolve(
    request: Request,
    role: Role,
    rect: Rect,
    state: State,
    budget: Budget,
    surroundings: &Surroundings,
) -> (Realisation, Reason) {
    // Not a surface at all.
    if request == Request::None {
        return (Realisation::Nothing, Reason::NotASurface);
    }

    // A fill or a line was asked for by name: there is no glass to degrade, so
    // the answer is the thing that was asked for.
    if !wants_glass(request) {
        return (fill_for(request, state), Reason::AsRequested);
    }

    // Accessibility before geometry.
    if surroundings.reduce_transparency {
        // Solid, with the rim kept at 60 percent: the edge still separates the
        // surface from the scene without the scene showing through it.
        return (
            Realisation::SolidFill {
                colour: solid_face(role),
            },
            Reason::ReduceTransparency,
        );
    }

    // Nothing behind it to sample.
    if !surroundings.has_backdrop {
        return (
            Realisation::SolidFill {
                colour: solid_face(role),
            },
            Reason::NoBackdrop,
        );
    }

    // Geometry: glass on glass, then too small.
    for panel in surroundings.panels {
        if !rect.intersect(*panel).is_empty() {
            return (degraded(role, state), Reason::GlassOnGlass);
        }
    }
    if rect.w.min(rect.h) < MIN_GLASS_SIDE {
        return (degraded(role, state), Reason::TooSmall);
    }

    // Count.
    if surroundings.glass_count >= MAX_GLASS {
        return (degraded(role, state), Reason::OverCount);
    }

    // Budget: the last two frames both over the target.
    if budget.last_two_ms[0] > FRAME_TARGET_MS && budget.last_two_ms[1] > FRAME_TARGET_MS {
        return (Realisation::GlassPanelFlat, Reason::FrameBudget);
    }

    // Three or more identical surfaces in a column stop being glass.
    if surroundings.repetitive_in_column >= REPETITIVE_LIMIT {
        return (degraded(role, state), Reason::RepetitiveContent);
    }

    (Realisation::GlassPanel, Reason::AsRequested)
}

/// A panel's short side must be at least this, so the bevel has room (G8).
const MIN_GLASS_SIDE: i32 = 64;
/// G7: four glass surfaces on screen, no more.
const MAX_GLASS: usize = 4;
/// The frame the interface is drawn to.
const FRAME_TARGET_MS: u16 = 16;
/// Three identical surfaces in a column is a list, not a stack of glass.
const REPETITIVE_LIMIT: usize = 3;

fn wants_glass(request: Request) -> bool {
    matches!(request, Request::Glass | Request::GlassQuiet)
}

/// The fill a non-glass request asked for.
fn fill_for(request: Request, state: State) -> Realisation {
    match request {
        Request::Raised | Request::RaisedInteractive => Realisation::RaisedFill {
            colour: raised_for(state),
        },
        Request::Hairline => Realisation::HairlineStroke {
            colour: color::HAIRLINE,
        },
        Request::Solid => Realisation::SolidFill {
            colour: solid_face(Role::Main),
        },
        // Glass is handled above; this arm is what a new request kind hits
        // before anybody has decided what it should look like.
        Request::Glass | Request::GlassQuiet | Request::None => Realisation::Nothing,
    }
}

/// What a surface becomes when it cannot be glass. A window is above the stack
/// and a panel's fill is inside one, so the same reason lands differently
/// depending on the role - which is why the role is an argument.
fn degraded(role: Role, state: State) -> Realisation {
    match role {
        Role::Window => Realisation::SurfaceAbove {
            lift: color::SURFACE_ABOVE_LIFT,
            whiten: color::SURFACE_ABOVE_WHITEN,
        },
        _ => Realisation::RaisedFill {
            colour: raised_for(state),
        },
    }
}

fn raised_for(state: State) -> Color {
    match state {
        State::Resting => color::RAISED,
        State::Hovered => color::RAISED_HOVER,
        State::Pressed => color::RAISED_PRESSED,
    }
}

/// The face a surface falls back to when it cannot be glass. The scene's own
/// light decides a real face (§5, derived tint); this is the floor under it.
fn solid_face(role: Role) -> Color {
    match role {
        Role::Rail => color::RAIL_TINT,
        Role::Bar => color::BAR_TINT,
        Role::Main | Role::Right | Role::Window => color::PANEL_TINT,
    }
}
