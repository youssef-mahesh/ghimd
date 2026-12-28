//! Motion, tested on the host: curves and springs, no pixels involved.

use motion::{Curve, Spring};

#[test]
fn every_curve_starts_at_zero_and_ends_at_one() {
    for curve in [
        Curve::Linear,
        Curve::Decelerate,
        Curve::Accelerate,
        Curve::Emphasized,
    ] {
        assert!(curve.at(0.0).abs() < 0.001, "{curve:?} does not start at 0");
        assert!((curve.at(1.0) - 1.0).abs() < 0.001, "{curve:?} does not end at 1");
    }
}

#[test]
fn a_spring_settles_on_its_target_and_stops() {
    let mut spring = Spring::new(0.0, 100.0);
    for _ in 0..600 {
        spring.step(1.0 / 60.0);
    }
    assert!((spring.position - 100.0).abs() < 1.0, "position {}", spring.position);
    assert!(spring.settled());
}
