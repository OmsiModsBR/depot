//! The day's budget of One Call questions. The free One Call subscription gives 1,000 calls
//! a day (the day of OpenWeather turns over at midnight UTC) and charges for the ones above
//! it, so the game keeps well under that and stops asking, with nothing sent, once it is spent.

use serde::{Deserialize, Serialize};

/// The most One Call questions asked in a UTC day. Under the free 1,000, so a key tried now
/// and then, or a second program using it, never reaches a paid call.
pub const DAILY_LIMIT: u32 = 900;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    /// The UTC day (days since 1970-01-01) the count belongs to.
    pub day: u64,
    /// Questions asked that day.
    pub count: u32,
}

impl Budget {
    /// What was asked on `day`: the count of an older day is gone.
    pub fn on(self, day: u64) -> Budget {
        if self.day == day {
            self
        } else {
            Budget { day, count: 0 }
        }
    }

    /// One more question on `day`, unless the day's budget is spent (then false, count kept).
    pub fn spend(&mut self, day: u64) -> bool {
        *self = self.on(day);
        if self.count >= DAILY_LIMIT {
            return false;
        }
        self.count += 1;
        true
    }
}

/// The UTC day of a Unix time in seconds.
pub fn day_of(unix_s: u64) -> u64 {
    unix_s / 86_400
}
