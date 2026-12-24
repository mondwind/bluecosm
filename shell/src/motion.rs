//! Movement: values that glide from one number to another.

use std::time::{Duration, Instant};

/// A number on its way from one value to another
#[derive(Debug, Clone, Copy)]
pub struct Motion {
    from: f32,
    to: f32,
    start: Instant,
    length: Duration,
}

impl Motion {
    pub fn new(value: f32, milliseconds: u64) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            length: Duration::from_millis(milliseconds),
        }
    }

    /// Heads for a new value from wherever it is now.
    pub fn go(&mut self, to: f32, now: Instant) {
        if to != self.to {
            self.from = self.at(now);
            self.to = to;
            self.start = now;
        }
    }

    pub fn at(self, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.start).as_secs_f32();
        mix(self.from, self.to, ease(passed / self.length.as_secs_f32()))
    }

    pub fn is_moving(self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.start) < self.length
    }
}

pub fn mix(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}

/// Starts fast and settles softly: the curve cubic-bezier(.3, .7, .2, 1) of the design
fn ease(time: f32) -> f32 {
    if time <= 0.0 {
        return 0.0;
    } else if time >= 1.0 {
        return 1.0;
    }
    let bezier = |a: f32, b: f32, t: f32| {
        let rest = 1.0 - t;
        3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
    };
    // The curve gives time and progress for t, so look for the t that belongs to this time
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..16 {
        let middle = f32::midpoint(low, high);
        if bezier(0.3, 0.2, middle) < time {
            low = middle;
        } else {
            high = middle;
        }
    }
    bezier(0.7, 1.0, low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_from_start_to_end() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        let steps: Vec<f32> = (0..=10).map(|step| ease(step as f32 / 10.0)).collect();
        assert!(steps.is_sorted());
        assert!(steps[3] > 0.5, "it starts fast");
    }

    #[test]
    fn turns_around_from_where_it_is() {
        let mut motion = Motion::new(0.0, 100);
        let start = Instant::now();
        assert!(!motion.is_moving(start));
        motion.go(1.0, start);
        let half = start + Duration::from_millis(50);
        assert!(motion.is_moving(half));
        let there = motion.at(half);
        motion.go(0.0, half);
        assert_eq!(motion.at(half), there);
        assert_eq!(motion.at(half + Duration::from_millis(100)), 0.0);
    }
}
