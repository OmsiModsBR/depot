//! The real world's rules (OpenWeather, opt-in): how the weather goes over to a new reading
//! without a jump, and where the sun is while the clock follows a real place.
//!
//! A reading comes every few minutes. The numbers (visibility, wind, temperature, rain) blend
//! as any change of weather does (`weather_cycle::lerp`); the kind of clouds cannot blend, so
//! a clear sky that becomes overcast goes there one cloud type at a time, and rain that turns
//! to snow first stops.

use omsi_content::weather::Weather;
use omsi_launcher_lib::realworld::{Fetched, Place, Reading, Throttle};
use std::collections::VecDeque;
use std::sync::mpsc::Receiver;

/// The cloud types a reading can give, thinnest to thickest (as `realworld::Ladder` names them).
const LADDER: [&str; 5] = ["-1", "Cumulus 1", "Cumulus 2", "Cumulus 3", "Overcast 1"];

/// The place of a cloud type on the ladder; None for a type off it (a storm's Cumulonimbus,
/// a weather file's own types), which is reached in one step.
pub fn rung_of(clouds: &str) -> Option<usize> {
    let c = clouds.trim();
    let c = if c.is_empty() { "-1" } else { c };
    LADDER.iter().position(|l| l.eq_ignore_ascii_case(c))
}

fn kind(w: &Weather) -> f32 {
    w.precip.first().copied().unwrap_or(0.0)
}

fn strength(w: &Weather) -> f32 {
    w.precip.get(1).copied().unwrap_or(0.0)
}

fn with_precip(w: &Weather, kind: f32, strength: f32) -> Weather {
    let mut w = w.clone();
    if w.precip.len() < 5 {
        w.precip.resize(5, 0.0);
    }
    w.precip[0] = kind;
    w.precip[1] = strength;
    w
}

/// The weathers to go through, in order, from the weather on screen `from` to a reading
/// `to`: one per cloud type on the way (the numbers spread evenly over them), a dry step
/// between rain and snow, and `to` last. The first step starts from `from`.
///
/// A blend of the precipitation's kind would pass through no kind at all (1.5 is neither
/// rain nor snow): the kind is held while the strength goes to or comes from nothing.
pub fn steps(from: &Weather, to: &Weather) -> Vec<Weather> {
    let mut out = Vec::new();
    let (kf, kt) = (kind(from), kind(to));
    let mut start = from.clone();
    if kf != 0.0 && kt != 0.0 && kf != kt && strength(from) > 0.0 {
        // rain to snow (or back): it stops first
        let dry = with_precip(&crate::weather::weather_cycle::lerp(from, to, 0.0), kf, 0.0);
        out.push(dry.clone());
        start = dry;
    }
    // the steps keep one kind: the one coming, or the one going when it stops
    let start = from_for_blend(&start, to);
    let k = if kind(to) != 0.0 {
        kind(to)
    } else {
        kind(&start)
    };
    let (a, b) = (rung_of(&start.clouds.0), rung_of(&to.clouds.0));
    if let (Some(a), Some(b)) = (a, b) {
        let n = a.abs_diff(b);
        for i in 1..n {
            let r = if b > a { a + i } else { a - i };
            let mut w = crate::weather::weather_cycle::lerp(&start, to, i as f32 / n as f32);
            w.clouds.0 = LADDER[r].to_string();
            let st = strength(&w);
            out.push(with_precip(&w, k, st));
        }
    }
    out.push(with_precip(to, k, strength(to)));
    out
}

/// The kind to start a blend from: a dry weather on screen takes the kind of the weather it
/// goes to, so rain fades in as rain (and not as half a kind).
pub fn from_for_blend(from: &Weather, to: &Weather) -> Weather {
    if strength(from) <= 0.0 && kind(to) != 0.0 {
        with_precip(from, kind(to), 0.0)
    } else {
        from.clone()
    }
}

/// Where the sun is while the clock follows the local time of a real place: there, with the
/// offset (summer time included) the clock already has.
pub fn sun_place(lat: f64, lon: f64, offset_s: i32) -> omsi_sim::daylight::SunPlace {
    omsi_sim::daylight::SunPlace {
        latitude: lat,
        longitude: lon,
        timezone: offset_s as f64 / 3600.0,
        dst: Vec::new(),
    }
}

/// The map's own sun place to keep, when the sun goes to the real place and `cur` is the one
/// in use: `cur`, unless the real world put it there itself (`placed`) - then it is the real
/// place's with an older offset, and the map's kept so far (`saved`) stays.
pub fn map_sun_to_keep(
    cur: &omsi_sim::daylight::SunPlace,
    placed: Option<&omsi_sim::daylight::SunPlace>,
    saved: Option<omsi_sim::daylight::SunPlace>,
) -> Option<omsi_sim::daylight::SunPlace> {
    if placed == Some(cur) {
        saved
    } else {
        Some(cur.clone())
    }
}

/// The real world of a session.
pub(crate) struct RealWorld {
    /// The place, when the session was started with one.
    pub(crate) place: Option<Place>,
    /// The place's offset from UTC in seconds, once known.
    pub(crate) offset_s: Option<i32>,
    /// The session was started with the real weather / the real time: the game's options
    /// offer the switch only then.
    pub(crate) weather_offered: bool,
    pub(crate) time_offered: bool,
    /// They follow the real world now (the switches).
    pub(crate) weather_on: bool,
    pub(crate) time_on: bool,
    /// The last reading, for the options to show.
    pub(crate) last: Option<Reading>,
    /// What went wrong with the last question, for the options to show (never the key).
    pub(crate) problem: Option<&'static str>,
    pub(crate) key: Option<String>,
    pub(crate) throttle: Throttle,
    /// Real seconds since the session started.
    pub(crate) clock_s: f64,
    pub(crate) rx: Option<Receiver<Fetched>>,
    /// The weathers still to go through to the last reading (`real_world_rules::steps`),
    /// each over `step_secs`.
    pub(crate) queue: VecDeque<omsi_content::weather::Weather>,
    pub(crate) step_secs: f32,
    /// The map's own sun place, to go back to when the real time is switched off.
    pub(crate) map_sun: Option<omsi_sim::daylight::SunPlace>,
    /// The sun place the real world set (told apart from the map's when it changes).
    pub(crate) placed_sun: Option<omsi_sim::daylight::SunPlace>,
}

impl Default for RealWorld {
    fn default() -> Self {
        RealWorld {
            place: None,
            offset_s: None,
            weather_offered: false,
            time_offered: false,
            weather_on: false,
            time_on: false,
            last: None,
            problem: None,
            key: None,
            throttle: Throttle::new(600.0),
            clock_s: 0.0,
            rx: None,
            queue: VecDeque::new(),
            step_secs: 60.0,
            map_sun: None,
            placed_sun: None,
        }
    }
}
