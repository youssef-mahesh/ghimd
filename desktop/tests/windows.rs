//! The stack: what raising a window does to the order, and what the order
//! means for which window the pointer lands on.

use desktop::{follow_raise, raise_to_top, WINDOW_COUNT};

#[test]
fn raising_moves_a_window_to_the_top_and_the_rest_down() {
    let mut order: [usize; WINDOW_COUNT] = [1, 0];
    raise_to_top(&mut order, 1);
    assert_eq!(order, [0, 1]);
    raise_to_top(&mut order, 0);
    assert_eq!(order, [1, 0]);
}

#[test]
fn raising_the_window_already_on_top_changes_nothing() {
    let mut order: [usize; WINDOW_COUNT] = [1, 0];
    raise_to_top(&mut order, 0);
    assert_eq!(order, [1, 0]);
}

#[test]
fn raising_something_that_is_not_in_the_stack_changes_nothing() {
    let mut order: [usize; WINDOW_COUNT] = [1, 0];
    raise_to_top(&mut order, WINDOW_COUNT + 3);
    assert_eq!(order, [1, 0]);
}

#[test]
fn raising_the_lower_window_gives_every_window_its_own_slot() {
    // The top slot is one past the last window index, which is the number the
    // compositor's raise returns: a window at the top is not "below the count".
    let mut slots = [1usize, 2];
    follow_raise(&mut slots, 0, 1, 2);
    assert_eq!(slots, [2, 1]);
    follow_raise(&mut slots, 1, 1, 2);
    assert_eq!(slots, [1, 2]);
}

#[test]
fn raising_the_window_already_on_top_leaves_the_others_alone() {
    let mut slots = [1usize, 2];
    follow_raise(&mut slots, 1, 2, 2);
    assert_eq!(slots, [1, 2]);
}

// The focus rule when a window goes away. It is a function of the stack and two
// flags, so it is tested here rather than through a compositor.

use desktop::{next_focus, NO_WINDOW};

#[test]
fn the_focus_goes_to_the_topmost_window_still_shown() {
    let order = [0, 1];
    let alive = [true, true];
    let shown = [true, true];
    assert_eq!(next_focus(order, alive, shown), Some(1));
}

#[test]
fn a_hidden_window_is_skipped() {
    let order = [0, 1];
    let alive = [true, true];
    let shown = [true, false];
    assert_eq!(next_focus(order, alive, shown), Some(0));
}

#[test]
fn a_closed_window_is_skipped_even_when_it_is_on_top() {
    let order = [0, 1];
    let alive = [true, false];
    let shown = [true, false];
    assert_eq!(next_focus(order, alive, shown), Some(0));
}

#[test]
fn with_nothing_left_the_focus_is_nothing() {
    let order = [NO_WINDOW, NO_WINDOW];
    let alive = [false, false];
    let shown = [false, false];
    assert_eq!(next_focus(order, alive, shown), None);
}

#[test]
fn an_index_outside_the_windows_is_not_a_focus_target() {
    // A stack entry that is not a window - what a closed window leaves behind -
    // must never be handed back as the focus.
    let order = [NO_WINDOW, 0];
    let alive = [true, true];
    let shown = [true, true];
    assert_eq!(next_focus(order, alive, shown), Some(0));
}
