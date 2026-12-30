/// Critically damped analytical spring used for hover reveal/hide.
///
/// Guarantees monotonic approach with zero overshoot, clamped `dt <= 1/30 s`,
/// and exact stop (`is_settled()`) so all frame callbacks halt at rest.
#[derive(Debug, Clone, Copy)]
pub struct CriticallyDampedSpring {
    value: f64,
    velocity: f64,
    target: f64,
    omega: f64,
    epsilon: f64,
}

impl CriticallyDampedSpring {
    pub fn new(initial: f64, response_omega: f64, epsilon: f64) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            omega: response_omega.max(1.0),
            epsilon: epsilon.max(1e-5),
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn target(&self) -> f64 {
        self.target
    }

    pub fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f64) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() <= self.epsilon
            && self.velocity.abs() <= self.epsilon * self.omega
    }

    /// Advance analytically using `dt` clamped to `1/30 s`.
    /// Returns `true` if the spring is still moving after this step.
    pub fn step(&mut self, dt_secs: f64) -> bool {
        let dt = dt_secs.clamp(0.0, 1.0 / 30.0);
        if dt <= 0.0 {
            return !self.is_settled();
        }

        let x0 = self.value - self.target;
        let v0 = self.velocity;
        let w = self.omega;
        let exp_term = (-w * dt).exp();
        let coeff = v0 + w * x0;

        self.value = self.target + (x0 + coeff * dt) * exp_term;
        self.velocity = (v0 - w * coeff * dt) * exp_term;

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
    fn spring_converges_without_overshoot_and_settles() {
        let mut s = CriticallyDampedSpring::new(0.0, 18.0, 0.002);
        s.set_target(1.0);

        let mut prev = s.value();
        let mut steps = 0;
        while s.step(1.0 / 165.0) {
            let cur = s.value();
            assert!(cur >= prev - 1e-9, "non-monotonic step: {prev} -> {cur}");
            assert!(cur <= 1.0001, "overshoot detected: {cur}");
            prev = cur;
            steps += 1;
            assert!(steps < 1000, "spring failed to settle");
        }
        assert!(s.is_settled());
        assert_eq!(s.value(), 1.0);
    }

    #[test]
    fn large_frame_hitch_clamps_dt_safely() {
        let mut s = CriticallyDampedSpring::new(0.0, 18.0, 0.002);
        s.set_target(1.0);
        let moving = s.step(5.0); // huge hitch clamped to 1/30 s
        assert!(moving);
        assert!(s.value() > 0.0 && s.value() < 0.8);
    }
}
