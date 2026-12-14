//! One answer of OpenWeather about the weather now: the "One Call" API (`/data/4.0/onecall/current`
//! and `/data/3.0/onecall`, the only one some free keys can use) or "Current weather"
//! (`/data/2.5/weather`), all with `units=metric`.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// When it was measured (Unix seconds, `dt`).
    pub dt: i64,
    pub temp_c: f32,
    pub humidity_pct: f32,
    pub pressure_hpa: f32,
    /// Where the wind comes from, degrees (as METAR and the weather files have it).
    pub wind_dir: f32,
    pub wind_ms: f32,
    /// Cloud cover, 0..100 %.
    pub clouds_pct: f32,
    /// Metres; OpenWeather gives at most 10 000.
    pub visibility_m: f32,
    /// mm/h; 0 when the answer has none (it leaves the field out when nothing falls).
    pub rain_mm_h: f32,
    pub snow_mm_h: f32,
    /// The first condition code (`weather[0].id`), 0 when there is none.
    pub code: u32,
    /// The place's offset from UTC in seconds, summer time included (`timezone`).
    pub utc_offset_s: Option<i32>,
    /// The name OpenWeather gives the place (`name`), for the player to see.
    pub name: String,
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    NotJson,
    /// OpenWeather answered with an error: its `cod` and `message`.
    Api {
        cod: i64,
        message: String,
    },
    Missing(&'static str),
}

fn num(v: &Value, path: &[&str]) -> Option<f32> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p)?;
    }
    cur.as_f64().map(|x| x as f32)
}

/// `cod` is a number on success and a text on some errors.
fn cod_of(v: &Value) -> Option<i64> {
    match v.get("cod")? {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// An answer read, or why it is not a weather (an error answer is never read as a clear day).
pub fn parse_current(body: &str) -> Result<Reading, ParseError> {
    let v: Value = serde_json::from_str(body).map_err(|_| ParseError::NotJson)?;
    if let Some(cod) = cod_of(&v) {
        if cod != 200 {
            let message = v
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            return Err(ParseError::Api { cod, message });
        }
    }
    let temp_c = num(&v, &["main", "temp"]).ok_or(ParseError::Missing("main.temp"))?;
    Ok(Reading {
        dt: v.get("dt").and_then(Value::as_i64).unwrap_or(0),
        temp_c,
        humidity_pct: num(&v, &["main", "humidity"])
            .unwrap_or(50.0)
            .clamp(0.0, 100.0),
        pressure_hpa: num(&v, &["main", "pressure"]).unwrap_or(1013.0),
        wind_dir: num(&v, &["wind", "deg"]).unwrap_or(0.0).rem_euclid(360.0),
        wind_ms: num(&v, &["wind", "speed"]).unwrap_or(0.0).max(0.0),
        clouds_pct: num(&v, &["clouds", "all"]).unwrap_or(0.0).clamp(0.0, 100.0),
        visibility_m: num(&v, &["visibility"]).unwrap_or(10_000.0),
        rain_mm_h: num(&v, &["rain", "1h"]).unwrap_or(0.0).max(0.0),
        snow_mm_h: num(&v, &["snow", "1h"]).unwrap_or(0.0).max(0.0),
        code: v
            .get("weather")
            .and_then(|w| w.get(0))
            .and_then(|w| w.get("id"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        utc_offset_s: v
            .get("timezone")
            .and_then(Value::as_i64)
            .map(|x| x as i32)
            .filter(|x| (-12 * 3600..=14 * 3600).contains(x)),
        name: v
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .chars()
            .take(80)
            .collect(),
    })
}

/// An answer of One Call (3.0: the weather in `current`; 4.0: in `data[0]`), read the same way
/// as `parse_current`. Its `timezone_offset` is the place's offset from UTC in seconds; it
/// has no place name.
pub fn parse_one_call(body: &str) -> Result<Reading, ParseError> {
    let v: Value = serde_json::from_str(body).map_err(|_| ParseError::NotJson)?;
    if let Some(cod) = cod_of(&v) {
        if cod != 200 {
            let message = v
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            return Err(ParseError::Api { cod, message });
        }
    }
    let cur = v
        .get("current")
        .or_else(|| v.get("data").and_then(|d| d.get(0)))
        .ok_or(ParseError::Missing("current"))?;
    let temp_c = num(cur, &["temp"]).ok_or(ParseError::Missing("current.temp"))?;
    Ok(Reading {
        dt: cur.get("dt").and_then(Value::as_i64).unwrap_or(0),
        temp_c,
        humidity_pct: num(cur, &["humidity"]).unwrap_or(50.0).clamp(0.0, 100.0),
        pressure_hpa: num(cur, &["pressure"]).unwrap_or(1013.0),
        wind_dir: num(cur, &["wind_deg"]).unwrap_or(0.0).rem_euclid(360.0),
        wind_ms: num(cur, &["wind_speed"]).unwrap_or(0.0).max(0.0),
        clouds_pct: num(cur, &["clouds"]).unwrap_or(0.0).clamp(0.0, 100.0),
        visibility_m: num(cur, &["visibility"]).unwrap_or(10_000.0),
        rain_mm_h: num(cur, &["rain", "1h"]).unwrap_or(0.0).max(0.0),
        snow_mm_h: num(cur, &["snow", "1h"]).unwrap_or(0.0).max(0.0),
        code: cur
            .get("weather")
            .and_then(|w| w.get(0))
            .and_then(|w| w.get("id"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        utc_offset_s: v
            .get("timezone_offset")
            .and_then(Value::as_i64)
            .map(|x| x as i32)
            .filter(|x| (-12 * 3600..=14 * 3600).contains(x)),
        name: String::new(),
    })
}
