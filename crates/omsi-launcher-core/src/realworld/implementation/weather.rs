//! An answer as a weather of the game, with the units and rules `from_metar` uses, so the
//! rest of the game sees the same kind of weather a METAR report gives.

use super::super::domain::reading::Reading;
use super::super::domain::sky::{intensity_of_mm_h, of_code, Ladder};
use super::super::interface::output::{absolute_humidity, Weather};

/// The weather of an answer. `place` names it (as `real:<place>`).
pub fn weather_of(r: &Reading, place: &str) -> Weather {
    let (mut kind, mut strength) = (0.0, 0.0);
    if r.snow_mm_h > 0.0 {
        kind = 2.0;
        // snow is thicker to look at than rain for the same water
        strength = intensity_of_mm_h(r.snow_mm_h * 2.0);
    }
    if r.rain_mm_h > 0.0 && intensity_of_mm_h(r.rain_mm_h) >= strength {
        kind = 1.0;
        strength = intensity_of_mm_h(r.rain_mm_h);
    }
    if kind == 0.0 {
        (kind, strength) = of_code(r.code);
    }
    let cover = r.clouds_pct / 100.0;
    let storm = (200..=232).contains(&r.code);
    let mut vis = if r.visibility_m >= 10_000.0 {
        50_000.0
    } else {
        r.visibility_m.max(50.0)
    };
    if matches!(r.code, 741 | 751 | 761 | 762) {
        vis = vis.min(800.0);
    }
    let mut w = Weather {
        path: std::path::PathBuf::from(format!("real:{place}")),
        name: place.to_string(),
        fog: (vis, 1.0),
        wind: (r.wind_dir, r.wind_ms),
        temp: (r.temp_c, absolute_humidity(r.temp_c, r.humidity_pct)),
        pressure: r.pressure_hpa,
        clouds: (Ladder::of_cover(cover, None).name().to_string(), 1500.0),
        precip: vec![kind, strength, 0.0, 0.0, 0.0],
        ..Default::default()
    };
    if kind != 0.0 {
        // the same wet ground a METAR report with rain or snow gives
        w.ground_wet = [if kind == 1.0 { 80.0 } else { 20.0 }, 255.0, 115.0];
        w.snow = kind == 2.0 && r.temp_c < 2.0;
    }
    if storm {
        w.clouds = ("Cumulonimbus".to_string(), 1000.0);
        w.storm_cover = Some(match r.clouds_pct as u32 {
            0..=25 => 1,
            26..=50 => 2,
            51..=87 => 3,
            _ => 4,
        });
    }
    w
}
