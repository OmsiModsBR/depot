//! The forecast of OpenWeather ("5 day / 3 hour", `/data/2.5/forecast`, which a free key can
//! use) and how the game uses it: not to show a future weather, but to know where the weather
//! is heading, so a change goes toward what is coming and does not start over with every
//! reading.

use super::reading::{ParseError, Reading};
use serde_json::Value;

/// The forecast steps are three hours apart; one older than this (nothing newer came) is no
/// longer a forecast of what is next.
pub const STALE_S: i64 = 4 * 3600;

fn num(v: &Value, path: &[&str]) -> Option<f32> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p)?;
    }
    cur.as_f64().map(|x| x as f32)
}

/// The steps of an answer, oldest first, each as a reading (what falls is `rain.3h` and
/// `snow.3h`, millimetres in three hours: it becomes millimetres an hour). A step that cannot
/// be read is left out; an answer with none is an error, as is an error answer.
pub fn parse_forecast(body: &str) -> Result<Vec<Reading>, ParseError> {
    let v: Value = serde_json::from_str(body).map_err(|_| ParseError::NotJson)?;
    // (`cod` is a text, "200", in an answer that worked)
    let cod = match v.get("cod") {
        Some(Value::Number(n)) => n.as_i64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    };
    if let Some(cod) = cod.filter(|c| *c != 200) {
        let message = v
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(200)
            .collect();
        return Err(ParseError::Api { cod, message });
    }
    let list = v
        .get("list")
        .and_then(Value::as_array)
        .ok_or(ParseError::Missing("list"))?;
    let mut out: Vec<Reading> = list
        .iter()
        .filter_map(|s| {
            let dt = s.get("dt").and_then(Value::as_i64)?;
            let temp_c = num(s, &["main", "temp"])?;
            Some(Reading {
                dt,
                temp_c,
                humidity_pct: num(s, &["main", "humidity"])
                    .unwrap_or(50.0)
                    .clamp(0.0, 100.0),
                pressure_hpa: num(s, &["main", "pressure"]).unwrap_or(1013.0),
                wind_dir: num(s, &["wind", "deg"]).unwrap_or(0.0).rem_euclid(360.0),
                wind_ms: num(s, &["wind", "speed"]).unwrap_or(0.0).max(0.0),
                clouds_pct: num(s, &["clouds", "all"]).unwrap_or(0.0).clamp(0.0, 100.0),
                visibility_m: num(s, &["visibility"]).unwrap_or(10_000.0),
                rain_mm_h: num(s, &["rain", "3h"]).unwrap_or(0.0).max(0.0) / 3.0,
                snow_mm_h: num(s, &["snow", "3h"]).unwrap_or(0.0).max(0.0) / 3.0,
                code: s
                    .get("weather")
                    .and_then(|w| w.get(0))
                    .and_then(|w| w.get("id"))
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as u32,
                utc_offset_s: None,
                name: String::new(),
            })
        })
        .collect();
    out.sort_by_key(|r| r.dt);
    if out.is_empty() {
        return Err(ParseError::Missing("list[].main.temp"));
    }
    Ok(out)
}

fn mix(a: f32, b: f32, f: f32) -> f32 {
    a + (b - a) * f
}

/// The direction between two, the short way round (350° and 10° meet at 0°).
fn mix_deg(a: f32, b: f32, f: f32) -> f32 {
    let d = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    (a + d * f).rem_euclid(360.0)
}

/// Where the weather is heading, at the time `at` (Unix seconds): the reading `now` moved
/// toward the next forecast step by the share of the way `at` is. None when the forecast has
/// no step after `now`, or it is further away than `STALE_S` (then the reading alone is used).
/// The place's own data (offset, name) stay those of the reading.
pub fn ahead(now: &Reading, steps: &[Reading], at: i64) -> Option<Reading> {
    let next = steps.iter().find(|s| s.dt > now.dt)?;
    let span = next.dt - now.dt;
    if span > STALE_S {
        return None;
    }
    let f = ((at - now.dt) as f32 / span as f32).clamp(0.0, 1.0);
    Some(Reading {
        dt: at.max(now.dt),
        temp_c: mix(now.temp_c, next.temp_c, f),
        humidity_pct: mix(now.humidity_pct, next.humidity_pct, f),
        pressure_hpa: mix(now.pressure_hpa, next.pressure_hpa, f),
        wind_dir: mix_deg(now.wind_dir, next.wind_dir, f),
        wind_ms: mix(now.wind_ms, next.wind_ms, f),
        clouds_pct: mix(now.clouds_pct, next.clouds_pct, f),
        visibility_m: mix(now.visibility_m, next.visibility_m, f),
        rain_mm_h: mix(now.rain_mm_h, next.rain_mm_h, f),
        snow_mm_h: mix(now.snow_mm_h, next.snow_mm_h, f),
        // (a condition is not a number: it is the step's from half the way on)
        code: if f >= 0.5 { next.code } else { now.code },
        utc_offset_s: now.utc_offset_s,
        name: now.name.clone(),
    })
}
