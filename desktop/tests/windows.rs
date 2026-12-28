//! The stack: what raising a window does to the order, and what the order
//! means for which window the pointer lands on.

use desktop::{raise_to_top, WINDOW_COUNT};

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
