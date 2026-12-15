//! Critically-damped / under-damped spring physics for smooth 60/120fps UI animations.

/// A 1D spring-damper integrator that settles cleanly to zero CPU when idle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringValue {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Default for SpringValue {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl SpringValue {
    /// Default snappy UI spring (`stiffness = 320.0`, `damping = 30.0`).
    pub const fn new(initial: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness: 320.0,
            damping: 30.0,
        }
    }

    /// Creates a spring with custom stiffness and damping constants.
    pub const fn with_params(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    /// Sets a new target value without resetting velocity.
    pub const fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Immediately snaps the value and target, clearing velocity.
    pub const fn snap_to(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Returns `true` when the spring has settled within the epsilon threshold.
    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() < 0.001 && self.velocity.abs() < 0.001
    }

    /// Advances the spring simulation by `dt_secs`.
    ///
    /// Returns `true` if still animating, or `false` once settled (snapping
    /// `value = target` and `velocity = 0.0` so the shell can sleep at 0% CPU).
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        let clamped_dt = dt_secs.clamp(0.0, 0.05);
        if clamped_dt <= 0.0 {
            return true;
        }

        // Sub-step at <= 8ms to preserve numerical stability across frame hitches.
        let substeps = ((clamped_dt / 0.008).ceil() as u32).max(1);
        let sub_dt = clamped_dt / (substeps as f32);

        for _ in 0..substeps {
            let force = (self.target - self.value) * self.stiffness;
            let damping_force = -self.velocity * self.damping;
            let accel = force + damping_force;
            self.velocity += accel * sub_dt;
            self.value += self.velocity * sub_dt;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_starts_settled_at_initial_value() {
        let mut s = SpringValue::new(1.0);
        assert!(s.is_settled());
        assert!(!s.step(0.016));
        assert!((s.value - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn spring_animates_and_settles_to_target() {
        let mut s = SpringValue::new(0.0);
        s.set_target(1.0);

        let mut steps = 0;
        let mut animating = true;
        while animating && steps < 600 {
            animating = s.step(1.0 / 60.0);
            steps += 1;
        }

        assert!(!animating, "spring should settle within 10s");
        assert!(steps > 5, "spring should take multiple frames to animate");
        assert!((s.value - 1.0).abs() < f32::EPSILON);
        assert!((s.velocity - 0.0).abs() < f32::EPSILON);
        assert!(s.is_settled());
    }

    #[test]
    fn spring_handles_zero_and_large_dt_gracefully() {
        let mut s = SpringValue::new(0.0);
        s.set_target(10.0);
        assert!(s.step(0.0));
        assert!((s.value - 0.0).abs() < f32::EPSILON);

        // Large dt is clamped and sub-stepped without NaN/Inf.
        assert!(s.step(5.0));
        assert!(s.value.is_finite());
        assert!(s.velocity.is_finite());
    }

    #[test]
    fn snap_to_clears_velocity() {
        let mut s = SpringValue::new(0.0);
        s.set_target(1.0);
        s.step(0.016);
        assert!(s.velocity.abs() > 0.0);

        s.snap_to(0.5);
        assert!(s.is_settled());
        assert!((s.value - 0.5).abs() < f32::EPSILON);
        assert!((s.velocity - 0.0).abs() < f32::EPSILON);
    }
}
