//! Which place a session follows: the first that applies wins.

use serde::{Deserialize, Serialize};

/// A place on Earth and what the player calls it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    /// A place, or None for coordinates that cannot be one. (0, 0) is what a missing field
    /// reads as: it is no place, never a question about the sea off Africa.
    pub fn new(name: &str, lat: f64, lon: f64) -> Option<Place> {
        let ok = lat.is_finite()
            && lon.is_finite()
            && lat.abs() <= 90.0
            && lon.abs() <= 180.0
            && !(lat == 0.0 && lon == 0.0);
        ok.then(|| Place {
            name: name.trim().chars().take(80).collect(),
            lat,
            lon,
        })
    }

    /// Latitude and longitude to a hundredth of a degree (about a kilometre): what is sent,
    /// and the key the place's time zone is kept under.
    pub fn rounded(&self) -> (f64, f64) {
        let r = |x: f64| (x * 100.0).round() / 100.0;
        (r(self.lat), r(self.lon))
    }

    pub fn key(&self) -> String {
        let (a, b) = self.rounded();
        format!("{a:.2},{b:.2}")
    }

    /// `"lat,lon"` (the command line's `--real-place`).
    pub fn parse_lat_lon(text: &str) -> Option<(f64, f64)> {
        let (a, b) = text.split_once(',')?;
        Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
    }
}

/// Where a place came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Chosen for this start only.
    Session,
    /// Saved for this map on this PC.
    SavedForMap,
    /// The map's own `timezone.txt` (`[location]`).
    MapFiles,
    /// The player's default place.
    DefaultPlace,
}

/// The places there are for a start; `map_files` only when the map really gives one (a map
/// without `[location]` is put at OMSI's default place for the sun, which is not its place).
#[derive(Debug, Default, Clone)]
pub struct Candidates {
    pub session: Option<Place>,
    pub saved_for_map: Option<Place>,
    pub map_files: Option<Place>,
    pub default_place: Option<Place>,
}

pub fn resolve(c: &Candidates) -> Option<(Place, Origin)> {
    c.session
        .clone()
        .map(|p| (p, Origin::Session))
        .or_else(|| c.saved_for_map.clone().map(|p| (p, Origin::SavedForMap)))
        .or_else(|| c.map_files.clone().map(|p| (p, Origin::MapFiles)))
        .or_else(|| c.default_place.clone().map(|p| (p, Origin::DefaultPlace)))
}
