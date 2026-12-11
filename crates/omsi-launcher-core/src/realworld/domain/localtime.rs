//! The date and time at a place: this PC's clock (UTC) plus the place's offset from the
//! OpenWeather answer. Never this PC's own time zone: a player in São Paulo on a Hamburg map
//! gets Hamburg's time.

/// A calendar date and the seconds since local midnight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalNow {
    pub year: i32,
    pub month: i32,
    pub day: i32,
    pub secs: f64,
}

/// Days since 1970-01-01 as (year, month, day), proleptic Gregorian.
fn civil_from_days(z: i64) -> (i64, i32, i32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as i32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as i32;
    let y = yoe + era * 400;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The local date and time at `utc_unix` (seconds since 1970, UTC, fractions kept) for a
/// place `offset_s` seconds east of UTC; None for an offset no time zone has.
pub fn local_now(utc_unix: f64, offset_s: i32) -> Option<LocalNow> {
    if !(-12 * 3600..=14 * 3600).contains(&offset_s) || !utc_unix.is_finite() {
        return None;
    }
    let t = utc_unix + offset_s as f64;
    let days = (t / 86_400.0).floor();
    let secs = (t - days * 86_400.0).clamp(0.0, 86_399.999);
    let (y, m, d) = civil_from_days(days as i64);
    Some(LocalNow {
        year: y as i32,
        month: m,
        day: d,
        secs,
    })
}
