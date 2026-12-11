//! The real-time sync's jump and the timetable: a long pause makes the clock jump to the
//! device's time, and the timetable's buses have to be put out again for it.

use omsi_sim::SimClock;
use openomsi_game::testing::real_time::*;

fn clock(day: i32, time: f64) -> SimClock {
    SimClock {
        year: 2026,
        day_of_year: day,
        time,
        ..SimClock::default()
    }
}

#[test]
fn a_long_pause_is_a_jump_that_restarts_the_timetable() {
    // paused at 08:00, resumed at 11:30 the same day
    let gap = gap(&clock(100, 8.0 * 3600.0), &clock(100, 11.5 * 3600.0));
    assert_eq!(gap, 3.5 * 3600.0);
    assert!(jump_restarts_timetable(gap));
}

#[test]
fn a_pause_over_midnight_restarts_the_timetable() {
    let gap = gap(&clock(100, 23.0 * 3600.0), &clock(101, 1.0 * 3600.0));
    assert_eq!(gap, 2.0 * 3600.0);
    assert!(jump_restarts_timetable(gap));
}

#[test]
fn a_clock_set_back_restarts_the_timetable() {
    assert!(jump_restarts_timetable(-3600.0));
}

#[test]
fn the_small_corrections_of_the_sync_do_not() {
    assert!(!jump_restarts_timetable(0.3));
    assert!(!jump_restarts_timetable(-5.0));
    assert!(!jump_restarts_timetable(119.9));
    assert!(jump_restarts_timetable(120.0));
}
