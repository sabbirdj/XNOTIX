//! Numbers that move to their target like a spring.

/// How everything moves. The control center changes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motion {
    pub speed: f64,
    /// 0 stops without overshooting, 1 swings back and forth.
    pub bounce: f64,
    pub is_on: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self { speed: 1.0, bounce: 0.35, is_on: true }
    }
}

/// Changing the target halfway keeps the speed, so movement never jumps or restarts.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f64,
    pub target: f64,
    /// Units per second.
    pub velocity: f64,
    /// Roughly how many seconds the movement takes.
    pub response: f64,
    /// Whether it may overshoot.
    pub bounces: bool,
    /// How close to the target counts as arrived.
    precision: f64,
}

impl Spring {
    pub fn new(value: f64) -> Self {
        Self { value, target: value, velocity: 0.0, response: 0.42, bounces: true, precision: 0.1 }
    }

    /// For values between 0 and 1.
    pub fn fine(value: f64) -> Self {
        Self { precision: 0.002, ..Self::new(value) }
    }

    pub fn calm(self) -> Self {
        Self { bounces: false, ..self }
    }

    pub fn response(self, response: f64) -> Self {
        Self { response, ..self }
    }

    pub fn is_resting(&self) -> bool {
        self.value == self.target && self.velocity == 0.0
    }

    /// Puts it somewhere without changing where it's going.
    pub fn set(&mut self, value: f64) {
        self.value = value;
        self.velocity = 0.0;
    }

    pub fn jump(&mut self, value: f64) {
        self.set(value);
        self.target = value;
    }

    /// Returns false once it has arrived.
    pub fn step(&mut self, seconds: f64, motion: Motion) -> bool {
        const LONGEST_STEP: f64 = 1.0 / 240.0;
        if self.is_resting() {
            return false;
        }
        if !motion.is_on {
            self.set(self.target);
            return false;
        }
        let damping = if self.bounces { 1.0 - 0.6 * motion.bounce } else { 1.0 };
        let stiffness = (std::f64::consts::TAU / self.response).powi(2);
        let friction = 2.0 * std::f64::consts::TAU * damping / self.response;
        let mut left = seconds * motion.speed;
        while left > 0.0 {
            let step = left.min(LONGEST_STEP);
            self.velocity += (stiffness * (self.target - self.value) - friction * self.velocity) * step;
            self.value += self.velocity * step;
            left -= step;
        }
        if (self.target - self.value).abs() < self.precision && self.velocity.abs() < self.precision * 20.0 {
            self.set(self.target);
        }
        !self.is_resting()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(motion: Motion) -> (f64, f64) {
        let mut spring = Spring::new(0.0);
        spring.target = 100.0;
        let (mut highest, mut time) = (0.0f64, 0.0);
        while spring.step(1.0 / 60.0, motion) {
            highest = highest.max(spring.value);
            time += 1.0 / 60.0;
            assert!(time < 10.0, "never arrives");
        }
        assert_eq!(spring.value, 100.0);
        (highest, time)
    }

    #[test]
    fn arrives_with_every_setting() {
        assert!(run(Motion { bounce: 0.0, ..Default::default() }).0 <= 100.1);
        assert!(run(Motion { bounce: 1.0, ..Default::default() }).0 > 115.0);
        assert!(run(Motion { speed: 2.5, ..Default::default() }).1 < run(Motion::default()).1 / 2.0);
        assert!(run(Motion { speed: 0.4, bounce: 1.0, is_on: true }).1 < 6.0);
        assert_eq!(run(Motion { is_on: false, ..Default::default() }).1, 0.0);
    }
}
