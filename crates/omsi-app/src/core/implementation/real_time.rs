//! Real-time sync, the device's clock: reading it, setting a clock to it, and the start on
//! the real time.

use super::super::domain::real_time::Now;
use omsi_sim::SimClock;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The game was started on the real time (a duty must not move the clock then).
static START_SYNCED: AtomicBool = AtomicBool::new(false);

/// The real world's place time (OpenWeather): while on, "the real time" is the local time
/// of that place, its offset from UTC in seconds; off, it is this device's own.
static PLACE_ON: AtomicBool = AtomicBool::new(false);
static PLACE_OFFSET: AtomicI32 = AtomicI32::new(0);

/// Follow the local time of a place `offset_s` seconds east of UTC (None: this device's).
pub(crate) fn set_place_time(offset_s: Option<i32>) {
    PLACE_OFFSET.store(offset_s.unwrap_or(0), Ordering::Relaxed);
    PLACE_ON.store(offset_s.is_some(), Ordering::Relaxed);
}

pub(crate) fn now() -> Option<Now> {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    if PLACE_ON.load(Ordering::Relaxed) {
        let n = omsi_launcher_lib::realworld::local_now(
            d.as_secs_f64(),
            PLACE_OFFSET.load(Ordering::Relaxed),
        )?;
        return Some(Now {
            year: n.year,
            month: n.month,
            day: n.day,
            secs: n.secs,
        });
    }
    local(d)
}

#[cfg(unix)]
fn local(d: Duration) -> Option<Now> {
    // SAFETY: localtime_r only writes the struct handed to it
    unsafe {
        let t = d.as_secs() as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return None;
        }
        Some(Now {
            year: tm.tm_year + 1900,
            month: tm.tm_mon + 1,
            day: tm.tm_mday,
            secs: tm.tm_hour as f64 * 3600.0
                + tm.tm_min as f64 * 60.0
                + tm.tm_sec as f64
                + d.subsec_nanos() as f64 / 1e9,
        })
    }
}

#[cfg(windows)]
fn local(_d: Duration) -> Option<Now> {
    // SAFETY: GetLocalTime only returns a value
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Some(Now {
        year: t.wYear as i32,
        month: t.wMonth as i32,
        day: t.wDay as i32,
        secs: t.wHour as f64 * 3600.0
            + t.wMinute as f64 * 60.0
            + t.wSecond as f64
            + t.wMilliseconds as f64 / 1000.0,
    })
}

#[cfg(not(any(unix, windows)))]
fn local(_d: Duration) -> Option<Now> {
    None
}

/// The real date and time as a clock (the other fields of `base` stay).
pub(crate) fn clock_now(base: &SimClock) -> Option<SimClock> {
    let n = now()?;
    let mut c = base.clone();
    c.set_date(n.year, n.month, n.day);
    c.time = n.secs.clamp(0.0, 86399.999);
    Some(c)
}

/// Make the arguments start the game at this device's date and time.
pub(crate) fn start_at_now(args: &mut crate::core::cli::Args) {
    let Some(n) = now() else { return };
    args.date = Some(format!("{:04}-{:02}-{:02}", n.year, n.month, n.day));
    args.day_of_year = None;
    let s = n.secs as u64;
    args.time = format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60);
    START_SYNCED.store(true, Ordering::Relaxed);
}

pub(crate) fn started_synced() -> bool {
    START_SYNCED.load(Ordering::Relaxed)
}
