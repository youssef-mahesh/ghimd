//! Motion: springs, curves and animated values. Data and maths, no pixels.

#![no_std]

// Motion, from mechanics rather than from a curve someone liked the look of.
//!
// Two primitives, and every animation in the system goes through one of them:
//!
// * [`Spring`] is a damped harmonic oscillator with mass, stiffness and
//   damping, integrated with semi-implicit Euler against real elapsed time.
//   It is what something moving between two places uses: the rail's selection
//   indicator, a value that has to feel attached to the pointer.
// * [`Animated`] is a value travelling from where it was to where it should be
//   over a named duration, on a named curve from [`Curve`]. It is what a state
//   change uses: hover, press, focus, a panel's content arriving.
//!
// Both are driven by a millisecond clock the caller owns, so the same code
// animates at whatever frame rate the machine manages, and a dropped frame
// does not change the timing, only the smoothness.
//!
// Momentum for scrolling is still not here: nothing scrolls yet. It belongs
// beside the spring, and gets written when there is a scroll container to
// call it.

/// A damped spring pulling `position` towards `target`.
///
/// `stiffness` is in units of 1/s^2 and `damping` in 1/s, so the numbers mean
/// something: `mass = 1`, `stiffness = 180` and `damping = 26` settle in about
/// a third of a second with a slight overshoot.
#[derive(Clone, Copy)]
pub struct Spring {
    pub position: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl Spring {
    pub const fn new(position: f32, target: f32) -> Self {
        Self {
            position,
            velocity: 0.0,
            target,
            stiffness: 180.0,
            damping: 26.0,
            mass: 1.0,
        }
    }

    /// A softer spring, for something large moving a short distance.
    pub const fn soft(position: f32, target: f32) -> Self {
        Self {
            position,
            velocity: 0.0,
            target,
            stiffness: 120.0,
            damping: 22.0,
            mass: 1.0,
        }
    }

    pub fn to(&mut self, target: f32) {
        self.target = target;
    }

    /// Advances the spring by `seconds` and returns the new position.
    pub fn step(&mut self, seconds: f32) -> f32 {
        // Hooke's law for the spring, plus a drag proportional to speed:
        //   F = -k * (x - target) - c * v
        //   a = F / m
        let displacement = self.position - self.target;
        let force = -self.stiffness * displacement - self.damping * self.velocity;
        let acceleration = force / self.mass;

        self.velocity += acceleration * seconds;
        self.position += self.velocity * seconds;
        self.position
    }

    /// Whether the spring has effectively arrived.
    pub fn settled(&self) -> bool {
        (self.position - self.target).abs() < 0.25 && self.velocity.abs() < 4.0
    }
}

pub use tokens::curve::Curve;

/// A value that moves to a new target over a duration on a curve.
#[derive(Clone, Copy)]
pub struct Animated {
    from: f32,
    to: f32,
    start_ms: u64,
    duration_ms: u64,
    curve: Curve,
}

impl Animated {
    /// A value that is already settled where it is.
    pub const fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start_ms: 0,
            duration_ms: 0,
            curve: Curve::Linear,
        }
    }

    /// Starts a move to `to` from wherever the value is now.
    pub fn set(&mut self, to: f32, now_ms: u64, duration_ms: u64, curve: Curve) {
        if self.to == to {
            return;
        }
        self.from = self.value(now_ms);
        self.to = to;
        self.start_ms = now_ms;
        self.duration_ms = duration_ms;
        self.curve = curve;
    }

    /// Moves without animating: for a first frame, or a jump.
    pub fn jump(&mut self, to: f32) {
        self.from = to;
        self.to = to;
        self.duration_ms = 0;
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value(&self, now_ms: u64) -> f32 {
        if self.duration_ms == 0 {
            return self.to;
        }
        let elapsed = now_ms.saturating_sub(self.start_ms);
        if elapsed >= self.duration_ms {
            return self.to;
        }
        let progress = elapsed as f32 / self.duration_ms as f32;
        let eased = self.curve.at(progress);
        self.from + (self.to - self.from) * eased
    }

    pub fn is_animating(&self, now_ms: u64) -> bool {
        self.duration_ms != 0 && now_ms.saturating_sub(self.start_ms) < self.duration_ms
    }
}
