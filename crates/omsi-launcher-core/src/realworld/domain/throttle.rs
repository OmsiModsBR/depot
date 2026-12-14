//! When to ask OpenWeather: every few minutes while a session runs, sooner again after a
//! failure, never again with a key it refused (until the key changes).

/// How a request went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// 401: the key is wrong, or new and not active yet (that takes up to two hours).
    Unauthorized,
    /// 429: over the plan's limit.
    TooMany,
    /// The day's own budget of questions is spent (nothing was asked): until the next UTC day.
    DayLimit,
    /// No network, a timeout, a server error, an answer that cannot be read.
    Failed,
}

/// The schedule of the requests, in seconds of real time since the session started.
#[derive(Debug, Clone)]
pub struct Throttle {
    interval: f64,
    next_at: f64,
    failures: u32,
    stopped: bool,
}

impl Throttle {
    /// Asking every `interval_s` seconds (held between 5 and 30 minutes); the first is due at once.
    pub fn new(interval_s: f64) -> Throttle {
        Throttle {
            interval: interval_s.clamp(300.0, 1800.0),
            next_at: 0.0,
            failures: 0,
            stopped: false,
        }
    }

    pub fn interval(&self) -> f64 {
        self.interval
    }

    pub fn due(&self, now: f64) -> bool {
        !self.stopped && now >= self.next_at
    }

    /// Ask again at once (the player's "Refresh now"), unless the key was refused.
    pub fn now(&mut self, now: f64) {
        self.next_at = now;
    }

    pub fn stopped(&self) -> bool {
        self.stopped
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    pub fn record(&mut self, now: f64, out: Outcome) {
        match out {
            Outcome::Ok => {
                self.failures = 0;
                self.next_at = now + self.interval;
            }
            Outcome::Unauthorized => self.stopped = true,
            Outcome::TooMany => {
                self.failures += 1;
                self.next_at = now + 3600.0;
            }
            Outcome::DayLimit => {
                // (nothing went out: look again in an hour, the day turns over by itself)
                self.next_at = now + 3600.0;
            }
            Outcome::Failed => {
                // 30 s, 1 min, 2 min ... never longer than the interval
                self.failures += 1;
                let back = 30.0 * f64::from(1u32 << self.failures.min(6).saturating_sub(1));
                self.next_at = now + back.min(self.interval);
            }
        }
    }
}
