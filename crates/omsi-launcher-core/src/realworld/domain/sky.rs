//! An answer as a weather of the game, with the units and rules `from_metar` uses, so the
//! rest of the game sees the same kind of weather a METAR report gives.

use super::super::interface::output::{absolute_humidity, Weather};
use super::reading::Reading;

/// The cloud types of the game, thinnest to thickest (a storm comes from the condition code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ladder {
    Clear,
    Cumulus1,
    Cumulus2,
    Cumulus3,
    Overcast,
}

impl Ladder {
    /// The `[clouds]` type it is written as.
    pub fn name(self) -> &'static str {
        match self {
            Ladder::Clear => "-1",
            Ladder::Cumulus1 => "Cumulus 1",
            Ladder::Cumulus2 => "Cumulus 2",
            Ladder::Cumulus3 => "Cumulus 3",
            Ladder::Overcast => "Overcast 1",
        }
    }

    fn up(self) -> Ladder {
        match self {
            Ladder::Clear => Ladder::Cumulus1,
            Ladder::Cumulus1 => Ladder::Cumulus2,
            Ladder::Cumulus2 => Ladder::Cumulus3,
            _ => Ladder::Overcast,
        }
    }

    /// The lowest cover (0..1) of this type.
    fn floor(self) -> f32 {
        match self {
            Ladder::Clear => 0.0,
            Ladder::Cumulus1 => 0.10,
            Ladder::Cumulus2 => 0.30,
            Ladder::Cumulus3 => 0.55,
            Ladder::Overcast => 0.82,
        }
    }

    /// The type of a cover 0..1. With `prev`, a cover that has just crossed into the next
    /// type keeps the old one until it is 0.03 past the edge: a cover that wobbles on an edge
    /// does not switch the sky back and forth.
    pub fn of_cover(c: f32, prev: Option<Ladder>) -> Ladder {
        const HYST: f32 = 0.03;
        let all = [
            Ladder::Overcast,
            Ladder::Cumulus3,
            Ladder::Cumulus2,
            Ladder::Cumulus1,
        ];
        let raw = all
            .into_iter()
            .find(|l| c >= l.floor())
            .unwrap_or(Ladder::Clear);
        match prev {
            Some(p) if raw > p && c < p.up().floor() + HYST => p,
            Some(p) if raw < p && c > p.floor() - HYST => p,
            _ => raw,
        }
    }
}

/// mm/h as a `[precip]` strength 0..255: 1, 4 and 10 mm/h land near METAR's light (70),
/// moderate (150) and heavy (230).
pub fn intensity_of_mm_h(mm: f32) -> f32 {
    (255.0 * (mm.max(0.0) / 12.0).sqrt()).clamp(0.0, 255.0)
}

/// The kind (1 rain, 2 snow) and strength when the answer gives a condition code but no
/// amount (it happens).
fn of_code(code: u32) -> (f32, f32) {
    match code {
        200..=232 => (1.0, 150.0),
        300..=321 => (1.0, 40.0),
        500 | 520 => (1.0, 70.0),
        501 | 521 => (1.0, 120.0),
        502 | 522 => (1.0, 200.0),
        503 | 504 | 531 => (1.0, 235.0),
        511 => (1.0, 90.0),
        600 | 620 => (2.0, 70.0),
        601 | 621 => (2.0, 150.0),
        602 | 622 => (2.0, 230.0),
        611..=616 => (2.0, 100.0),
        _ => (0.0, 0.0),
    }
}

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
