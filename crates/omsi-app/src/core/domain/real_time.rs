//! Real-time sync, the arithmetic: a device's calendar date and time of day, and how far
//! one clock is ahead of another, across midnight too.

use omsi_sim::SimClock;

/// This device's local calendar date and time of day.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Now {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    /// Seconds since local midnight.
    pub secs: f64,
}

/// The days from year 1 to the given day (a running number to subtract dates with).
fn day_number(year: i32, day_of_year: i32) -> i64 {
    let y = year as i64 - 1;
    365 * y + y / 4 - y / 100 + y / 400 + day_of_year as i64
}

/// Seconds `real` is ahead of `mine` (negative: behind), across midnight too.
pub fn gap(mine: &SimClock, real: &SimClock) -> f64 {
    (day_number(real.year, real.day_of_year) - day_number(mine.year, mine.day_of_year)) as f64
        * 86400.0
        + (real.time - mine.time)
}

/// A clock set by this many seconds (or more) puts the timetable's buses out again.
pub const TIMETABLE_RESTART_SECS: f64 = 120.0;

/// Whether a jump of the clock (seconds, either way) is big enough for the timetable to be
/// put out again for the new time. Small corrections of the real-time sync are not: they
/// are only the clock catching up with the device a fraction of a second at a time.
pub fn jump_restarts_timetable(jump: f64) -> bool {
    jump.abs() >= TIMETABLE_RESTART_SECS
}
