use std::time::{Duration, Instant};

/// Simple token-bucket rate limiter.
/// Call `wait()` before dispatching each command; it will sleep if needed
/// to stay within the configured rate (commands per second).
pub struct RateLimiter {
    interval: Duration,
    next_allowed: Instant,
}

impl RateLimiter {
    /// Create a limiter for `rate` commands per second.
    pub fn new(rate: f64) -> Self {
        assert!(rate > 0.0, "rate must be positive");
        let interval = Duration::from_secs_f64(1.0 / rate);
        Self {
            interval,
            next_allowed: Instant::now(),
        }
    }

    /// Block until the next command is allowed to run.
    pub fn wait(&mut self) {
        let now = Instant::now();
        if now < self.next_allowed {
            std::thread::sleep(self.next_allowed - now);
        }
        self.next_allowed = Instant::now() + self.interval;
    }
}
