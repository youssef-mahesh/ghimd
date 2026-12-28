//! One test per reason, in the order V5 says the checks run. These are the
//! contract: a reason that cannot fire from today's screen still has a test,
//! because the shape is what is being tested, not the reachable part of it.

use kit::material::{
    resolve, Budget, Reason, Realisation, Request, Role, State, Surroundings,
};
use kit::surface::Rect;

fn panel(x: i32, y: i32) -> Rect {
    Rect::new(x, y, 400, 300)
}

fn surroundings(panels: &[Rect]) -> Surroundings<'_> {
    Surroundings {
        reduce_transparency: false,
        panels,
        glass_count: panels.len(),
        repetitive_in_column: 0,
        has_backdrop: true,
    }
}

fn budget() -> Budget {
    Budget { last_two_ms: [7, 7] }
}

fn ask_as(
    role: Role,
    request: Request,
    rect: Rect,
    state: State,
    budget: Budget,
    world: &Surroundings,
) -> (Realisation, Reason) {
    resolve(request, role, rect, state, budget, world)
}

fn ask(
    request: Request,
    rect: Rect,
    state: State,
    budget: Budget,
    world: &Surroundings,
) -> (Realisation, Reason) {
    resolve(request, Role::Main, rect, state, budget, world)
}

#[test]
fn nothing_fired_is_the_request() {
    let empty: [Rect; 0] = [];
    let (realisation, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &surroundings(&empty),
    );
    assert!(matches!(realisation, Realisation::GlassPanel));
    assert_eq!(reason, Reason::AsRequested);
}

#[test]
fn reduce_transparency_beats_everything() {
    let taken = [panel(100, 100)];
    let mut world = surroundings(&taken);
    world.reduce_transparency = true;
    world.has_backdrop = false;
    let (realisation, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &world,
    );
    assert!(matches!(realisation, Realisation::SolidFill { .. }));
    assert_eq!(reason, Reason::ReduceTransparency);
}

#[test]
fn no_backdrop_is_solid() {
    let empty: [Rect; 0] = [];
    let mut world = surroundings(&empty);
    world.has_backdrop = false;
    let (realisation, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &world,
    );
    assert!(matches!(realisation, Realisation::SolidFill { .. }));
    assert_eq!(reason, Reason::NoBackdrop);
}

#[test]
fn overlapping_a_panel_is_glass_on_glass() {
    let taken = [panel(200, 150)];
    let (realisation, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &surroundings(&taken),
    );
    assert!(matches!(realisation, Realisation::RaisedFill { .. }));
    assert_eq!(reason, Reason::GlassOnGlass);
}

#[test]
fn a_short_side_under_sixty_four_is_a_fill() {
    let empty: [Rect; 0] = [];
    let (realisation, reason) = ask(
        Request::Glass,
        Rect::new(10, 10, 200, 63),
        State::Resting,
        budget(),
        &surroundings(&empty),
    );
    assert!(matches!(realisation, Realisation::RaisedFill { .. }));
    assert_eq!(reason, Reason::TooSmall);
}

#[test]
fn a_fifth_surface_is_a_fill() {
    let taken = [panel(0, 0), panel(500, 0), panel(0, 400), panel(500, 400)];
    let (realisation, reason) = ask(
        Request::Glass,
        Rect::new(1000, 400, 200, 200),
        State::Resting,
        budget(),
        &surroundings(&taken),
    );
    assert!(matches!(realisation, Realisation::RaisedFill { .. }));
    assert_eq!(reason, Reason::OverCount);
}

#[test]
fn two_slow_frames_drop_the_bevel() {
    let empty: [Rect; 0] = [];
    let slow = Budget {
        last_two_ms: [17, 21],
    };
    let (realisation, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        slow,
        &surroundings(&empty),
    );
    assert!(matches!(realisation, Realisation::GlassPanelFlat));
    assert_eq!(reason, Reason::FrameBudget);
}

#[test]
fn one_slow_frame_is_not_a_budget_problem() {
    let empty: [Rect; 0] = [];
    let mixed = Budget {
        last_two_ms: [21, 7],
    };
    let (_, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        mixed,
        &surroundings(&empty),
    );
    assert_eq!(reason, Reason::AsRequested);
}

#[test]
fn three_identical_surfaces_in_a_column_stop_being_glass() {
    let empty: [Rect; 0] = [];
    let mut world = surroundings(&empty);
    world.repetitive_in_column = 3;
    let (realisation, reason) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &world,
    );
    assert!(matches!(realisation, Realisation::RaisedFill { .. }));
    assert_eq!(reason, Reason::RepetitiveContent);
}

#[test]
fn text_is_not_a_surface() {
    let taken = [panel(100, 100)];
    let (realisation, reason) = ask(
        Request::None,
        panel(100, 100),
        State::Resting,
        budget(),
        &surroundings(&taken),
    );
    assert!(matches!(realisation, Realisation::Nothing));
    assert_eq!(reason, Reason::NotASurface);
}

#[test]
fn a_raised_fill_answers_the_pointer() {
    let empty: [Rect; 0] = [];
    let (realisation, reason) = ask(
        Request::RaisedInteractive,
        panel(100, 100),
        State::Hovered,
        budget(),
        &surroundings(&empty),
    );
    assert!(matches!(realisation, Realisation::RaisedFill { .. }));
    assert_eq!(reason, Reason::AsRequested);
}

#[test]
fn a_window_over_a_panel_is_above_the_stack_not_inside_it() {
    // A window has its own opaque canvas, so the reason that makes a panel a
    // fill inside another panel makes a window a surface above the stack. Same
    // reason, different role, different realisation - and the role is the only
    // thing that tells them apart.
    let taken = [panel(200, 150)];
    let (window, reason) = ask_as(
        Role::Window,
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &surroundings(&taken),
    );
    assert!(matches!(window, Realisation::SurfaceAbove { .. }));
    assert_eq!(reason, Reason::GlassOnGlass);
    let (fill, _) = ask(
        Request::Glass,
        panel(100, 100),
        State::Resting,
        budget(),
        &surroundings(&taken),
    );
    assert!(matches!(fill, Realisation::RaisedFill { .. }));
}
