//! Harmonic spring physics (`U1`) and rolling KPI counters (`U3`) for `corevia-ui`.

/// Configuration for a damped harmonic spring (`F = -k(x - target) - c*v`).
#[derive(Debug, Clone, Copy)]
pub struct SpringConfig {
    /// Spring stiffness (`k`). Higher = snappier response.
    pub stiffness: f32,
    /// Viscous damping (`c`). Critical damping is `2 * sqrt(stiffness * mass)`.
    pub damping: f32,
    /// Mass (`m`).
    pub mass: f32,
}

impl SpringConfig {
    /// Snappy, critically-damped UI transition (tabs, pills, modals).
    pub const SNAPPY: Self = Self {
        stiffness: 340.0,
        damping: 36.0,
        mass: 1.0,
    };

    /// Gentle, buttery glide (sidebars, panels, sheets).
    pub const GENTLE: Self = Self {
        stiffness: 180.0,
        damping: 26.0,
        mass: 1.0,
    };

    /// Playful, subtle overshoot (toasts, badges, drag drop settle).
    pub const BOUNCY: Self = Self {
        stiffness: 280.0,
        damping: 22.0,
        mass: 1.0,
    };
}

/// Stateful 1D damped harmonic spring with semi-implicit Euler integration.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub config: SpringConfig,
}

impl Spring {
    /// Creates a settled spring at `initial`.
    pub fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            config,
        }
    }

    /// Updates the spring's target value.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Returns `true` while the spring is still moving toward `target`.
    pub fn is_active(&self) -> bool {
        (self.target - self.value).abs() > 0.0005 || self.velocity.abs() > 0.0005
    }

    /// Advances the spring by `dt_secs` (clamped to `0.05 s` for stability) and returns `value`.
    pub fn step(&mut self, dt_secs: f32) -> f32 {
        if !self.is_active() {
            self.value = self.target;
            self.velocity = 0.0;
            return self.value;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        // Sub-step at 120 Hz+ granularity so high stiffness stays rock-solid on 60 Hz screens.
        let substeps = 4;
        let h = dt / substeps as f32;
        for _ in 0..substeps {
            let force = -self.config.stiffness * (self.value - self.target)
                - self.config.damping * self.velocity;
            let accel = force / self.config.mass.max(0.01);
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }
        if !self.is_active() {
            self.value = self.target;
            self.velocity = 0.0;
        }
        self.value
    }
}

/// Smoothly interpolating KPI counter (`U3`) that rolls numeric values toward their latest target.
#[derive(Debug, Clone, Copy)]
pub struct RollingNumber {
    pub current: f64,
    pub target: f64,
    pub speed: f64,
}

impl RollingNumber {
    /// Creates a counter initialized at `initial`.
    pub fn new(initial: f64) -> Self {
        Self {
            current: initial,
            target: initial,
            speed: 10.0,
        }
    }

    /// Sets a new numeric target to roll toward.
    pub fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    /// Returns `true` if the displayed number is still rolling toward `target`.
    pub fn is_rolling(&self) -> bool {
        (self.target - self.current).abs() > 0.01
    }

    /// Advances exponential smoothing by `dt_secs` and returns the current displayed value.
    pub fn step(&mut self, dt_secs: f32) -> f64 {
        let dt = (dt_secs as f64).clamp(0.0, 0.05);
        let alpha = 1.0 - (-self.speed * dt).exp();
        self.current += (self.target - self.current) * alpha;
        if !self.is_rolling() {
            self.current = self.target;
        }
        self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring::new(0.0, SpringConfig::SNAPPY);
        s.set_target(1.0);
        for _ in 0..120 {
            s.step(1.0 / 60.0);
        }
        assert!((s.value - 1.0).abs() < 0.005);
        assert!(!s.is_active());
    }

    #[test]
    fn rolling_number_smoothly_reaches_target() {
        let mut n = RollingNumber::new(0.0);
        n.set_target(12_500.0);
        for _ in 0..120 {
            n.step(1.0 / 60.0);
        }
        assert!((n.current - 12_500.0).abs() < 0.5);
    }
}
