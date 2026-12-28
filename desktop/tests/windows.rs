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
