//! The named easing curves, as data.

/// The named easing curves. Each is a closed-form function of time, so the
/// same curve evaluated at the same progress gives the same value, whatever
/// the frame rate did in between.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Curve {
    Linear,
    /// Leaves quickly, arrives gently. The default.
    Decelerate,
    /// Leaves gently, arrives quickly. For something leaving.
    Accelerate,
    /// Symmetric ease-in-out, for something travelling between two places.
    Emphasized,
}

impl Curve {
    /// Progress `t` in 0..=1, eased.
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Curve::Linear => t,
            // 1 - (1 - t)^3
            Curve::Decelerate => {
                let inverse = 1.0 - t;
                1.0 - inverse * inverse * inverse
            }
            // t^3
            Curve::Accelerate => t * t * t,
            // The standard symmetric cubic: 4t^3 before the midpoint,
            // 1 - (-2t + 2)^3 / 2 after it.
            Curve::Emphasized => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let inverse = -2.0 * t + 2.0;
                    1.0 - inverse * inverse * inverse / 2.0
                }
            }
        }
    }
}
