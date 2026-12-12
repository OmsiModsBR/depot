//! The window that chooses a real place (the real world, OpenWeather): where the default
//! place is, or where a map is. What it holds between frames, and what it answers.

use omsi_launcher_lib::realworld::{Hit, Place};
use std::sync::mpsc::Receiver;

/// Where the place comes from, as the window lists them.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaceSource {
    /// The map's own files (`timezone.txt`): None when the map gives no place.
    MapFiles(Option<Place>),
    /// The player's default place: None when none is set.
    DefaultPlace(Option<Place>),
    /// A search by name (OpenStreetMap's Nominatim).
    Search,
    /// Latitude and longitude typed.
    Coordinates,
}

/// What the place is for, when the window asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlaceScope {
    /// This start only.
    #[default]
    Session,
    /// This map, kept on this PC (never in the map's files).
    Map,
}

/// The window's state.
#[derive(Default)]
pub struct PlaceView {
    pub open: bool,
    pub title: &'static str,
    /// What it is about (a map's name), at the right of the title.
    pub note: String,
    pub sources: Vec<PlaceSource>,
    pub source: usize,
    pub query: String,
    pub hits: Vec<Hit>,
    pub hit: usize,
    pub searching: Option<Receiver<Result<Vec<Hit>, String>>>,
    /// The search's answer when it found nothing, or failed.
    pub search_msg: String,
    pub coords: String,
    /// The choice of scope, when the window offers one.
    pub scope: Option<PlaceScope>,
    /// "Use this place": the place, and its scope.
    pub answer: Option<(Place, PlaceScope)>,
}

impl PlaceView {
    /// Open the window with these sources, the first that gives a place chosen.
    pub fn open_with(
        &mut self,
        title: &'static str,
        note: &str,
        sources: Vec<PlaceSource>,
        scope: Option<PlaceScope>,
    ) {
        self.open = true;
        self.title = title;
        self.note = note.to_string();
        self.source = sources
            .iter()
            .position(|s| {
                matches!(
                    s,
                    PlaceSource::MapFiles(Some(_)) | PlaceSource::DefaultPlace(Some(_))
                )
            })
            .or_else(|| sources.iter().position(|s| *s == PlaceSource::Search))
            .unwrap_or(0);
        self.sources = sources;
        self.scope = scope;
        self.answer = None;
        self.search_msg.clear();
    }

    /// The place the chosen source gives now, if any.
    pub fn chosen(&self) -> Option<Place> {
        match self.sources.get(self.source)? {
            PlaceSource::MapFiles(p) | PlaceSource::DefaultPlace(p) => p.clone(),
            PlaceSource::Search => self
                .hits
                .get(self.hit)
                .and_then(|h| Place::new(&short_name(&h.name), h.lat, h.lon)),
            PlaceSource::Coordinates => {
                let (lat, lon) = Place::parse_lat_lon(&self.coords)?;
                Place::new(&coordinates_text(lat, lon), lat, lon)
            }
        }
    }
}

/// A search result's name as a place's: its first three parts (a full OpenStreetMap name runs
/// to the country and the postcode).
pub fn short_name(full: &str) -> String {
    full.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Coordinates as the player reads them, to two decimals.
pub fn coordinates_text(lat: f64, lon: f64) -> String {
    format!("{lat:.2}, {lon:.2}")
}

/// How a place is shown in a line: its name, then its coordinates.
pub fn place_line(p: &Place) -> String {
    let c = coordinates_text(p.lat, p.lon);
    if p.name.is_empty() || p.name == c {
        c
    } else {
        format!("{} · {c}", p.name)
    }
}
