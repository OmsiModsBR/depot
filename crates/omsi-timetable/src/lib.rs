//! `maps/<map>/TTData/*` - bus stops, station links, trips, tracks and lines.

use omsi_cfg::CfgFile;
use std::path::{Path, PathBuf};

/// `Busstops.cfg` `[busstop]`: name, index within the group, object id, ?, ?, ?
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BusStopEntry {
    pub name: String,
    pub group: i32,
    pub object_id: i64,
    pub params: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StnLinkEntry {
    pub values: [f64; 7],
}

/// `StnLinks.cfg` `[StnLink]`: length, from stop id, to stop id, then 6 more numbers,
/// followed by `[StnLink_entry]` path steps.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StnLink {
    pub length: f64,
    pub from_id: i64,
    pub to_id: i64,
    pub params: [f64; 6],
    pub entries: Vec<StnLinkEntry>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TripProfile {
    pub name: String,
    pub factor: f32,
    pub man_arr_time: Vec<(i32, f32)>,
    pub man_dep_time: Vec<(i32, f32)>,
    pub other_stopping: Vec<(i32, i32)>,
}

/// `*.ttp`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Trip {
    pub path: PathBuf,
    pub name: String,
    /// First `[trip]` line: the track (`.ttr`) the trip runs on, for a trip that has one -
    /// the trains, and the type-1 trips of mod maps whose `[station]` records point into
    /// it - else empty (a bus trip goes by its station links).
    pub display_name: String,
    pub terminus: String,
    pub line: String,
    pub train_reverse: bool,
    pub stations: Vec<i64>,
    /// legacy `[station]` blocks (8 lines)
    pub stations_legacy: Vec<Vec<String>>,
    pub profiles: Vec<TripProfile>,
}

/// When a trip's bus is at each of its stations, as OMSI's timetable has it: the profile
/// gives the trip's duration and, for some stations, the minute the bus arrives or leaves
/// (`[profile_man_arr_time]`, `[profile_man_dep_time]`, minutes after the trip's start);
/// the stations in between are timed by the lengths of the station links (Spandau's line 5
/// gives nearly every station its minute; these used to be ignored for the whole duration
/// split by the link lengths, and the tours ran their first profile whatever `[addtrip]`
/// said). A station marked `[profile_otherstopping] 2` is passed without a stop (every
/// station of a depot run).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TripTimes {
    /// Seconds after the trip's departure: (arrival, departure) per station.
    pub stations: Vec<(f64, f64)>,
    /// Whether the bus stops at the station.
    pub stops: Vec<bool>,
    /// `[profile_otherstopping]` per station (0 when not given): 1 and 4 stop whoever
    /// wants to get on or off, 2 is passed, 3 is served when the bus would be more than 20 s
    /// early (as in OMSI; see `bus_service::BusService::must_serve`).
    pub kinds: Vec<u8>,
    /// Seconds from the departure to the arrival at the last station.
    pub duration: f64,
}

/// A missing station link counts this long (m) when the trip gives no distances itself.
pub const MISSING_LINK_LENGTH: f64 = 500.0;

/// The distance (m) along the trip to each of `stations`, from the first: each leg is the
/// station link's length, else the difference of the trip's own distances (`authored`, see
/// [`Trip::station_distances`]), else [`MISSING_LINK_LENGTH`]. Maps whose `StnLinks.cfg`
/// is empty (only its header) time their type-1 trips by the distances in the `.ttp`; with
/// 500 m for every leg the stops were spread evenly over the trip, and buses on time
/// reached the close-together stops early and stood at each one.
pub fn station_along(
    stations: &[i64],
    authored: Option<&[f64]>,
    link_length: &dyn Fn(i64, i64) -> Option<f64>,
) -> Vec<f64> {
    let authored = authored.filter(|d| d.len() == stations.len());
    let mut along = vec![0.0f64; stations.len()];
    for i in 1..stations.len() {
        let leg = link_length(stations[i - 1], stations[i])
            .or_else(|| authored.map(|d| d[i] - d[i - 1]).filter(|l| *l > 0.0))
            .unwrap_or(MISSING_LINK_LENGTH);
        along[i] = along[i - 1] + leg.max(1.0);
    }
    along
}

impl TripTimes {
    /// The times of a trip through `stations`, its legs timed by the station links alone
    /// (see [`TripTimes::with_distances`]).
    pub fn new(
        stations: &[i64],
        profile: Option<&TripProfile>,
        link_length: &dyn Fn(i64, i64) -> Option<f64>,
    ) -> TripTimes {
        Self::with_distances(stations, profile, None, link_length)
    }

    /// The times of `trip` under each of its profiles (one set, without a profile, for a
    /// trip that has none), its legs timed by the station links and else by its own
    /// distances.
    pub fn per_profile(
        trip: &Trip,
        link_length: &dyn Fn(i64, i64) -> Option<f64>,
    ) -> Vec<TripTimes> {
        let stations = trip.station_ids();
        let authored = trip.station_distances();
        let times = |p| Self::with_distances(&stations, p, authored.as_deref(), link_length);
        if trip.profiles.is_empty() {
            vec![times(None)]
        } else {
            trip.profiles.iter().map(|p| times(Some(p))).collect()
        }
    }

    /// As [`TripTimes::new`], with the trip's own distances to time the legs that have no
    /// station link (see [`station_along`]).
    pub fn with_distances(
        stations: &[i64],
        profile: Option<&TripProfile>,
        authored: Option<&[f64]>,
        link_length: &dyn Fn(i64, i64) -> Option<f64>,
    ) -> TripTimes {
        let n = stations.len();
        let duration = profile
            .map(|p| p.factor as f64 * 60.0)
            .filter(|d| *d > 0.0)
            .unwrap_or(600.0);
        let mut arr: Vec<Option<f64>> = vec![None; n];
        let mut dep: Vec<Option<f64>> = vec![None; n];
        let mut stops = vec![true; n];
        let mut kinds = vec![0u8; n];
        if let Some(p) = profile {
            let at = |i: i32| usize::try_from(i).ok().filter(|i| *i < n);
            for (i, m) in &p.man_arr_time {
                if let Some(i) = at(*i) {
                    arr[i] = Some(*m as f64 * 60.0);
                }
            }
            for (i, m) in &p.man_dep_time {
                if let Some(i) = at(*i) {
                    dep[i] = Some(*m as f64 * 60.0);
                }
            }
            for (i, v) in &p.other_stopping {
                if let Some(i) = at(*i) {
                    kinds[i] = (*v).clamp(0, 255) as u8;
                    if *v == 2 {
                        stops[i] = false;
                    }
                }
            }
        }
        // the trip leaves its first station at its departure and reaches the last one after
        // the profile's duration, unless the profile times them itself
        if n > 0 && arr[0].is_none() && dep[0].is_none() {
            dep[0] = Some(0.0);
        }
        if n > 1 && arr[n - 1].is_none() && dep[n - 1].is_none() {
            arr[n - 1] = Some(duration);
        }
        let along = station_along(stations, authored, link_length);
        let timed: Vec<usize> = (0..n)
            .filter(|&i| arr[i].is_some() || dep[i].is_some())
            .collect();
        let mut out = Vec::with_capacity(n);
        let mut last = 0.0f64;
        for i in 0..n {
            let (a, d) = match (arr[i], dep[i]) {
                (Some(a), Some(d)) => (a, d.max(a)),
                (Some(a), None) => (a, a),
                (None, Some(d)) => (d, d),
                (None, None) => {
                    let p = timed.iter().rev().find(|&&k| k < i).copied();
                    let q = timed.iter().find(|&&k| k > i).copied();
                    let t = match (p, q) {
                        (Some(p), Some(q)) => {
                            let t0 = dep[p].or(arr[p]).unwrap_or(0.0);
                            let t1 = arr[q].or(dep[q]).unwrap_or(t0);
                            let span = along[q] - along[p];
                            if span > 0.0 {
                                t0 + (t1 - t0) * (along[i] - along[p]) / span
                            } else {
                                t0
                            }
                        }
                        (Some(p), None) => dep[p].or(arr[p]).unwrap_or(0.0),
                        (None, Some(q)) => arr[q].or(dep[q]).unwrap_or(0.0),
                        (None, None) => 0.0,
                    };
                    (t, t)
                }
            };
            // never back in time
            let a = a.max(last);
            let d = d.max(a);
            last = d;
            out.push((a, d));
        }
        // a trip with a route of stations lasts until it reaches the last one
        let duration = if n > 1 { out[n - 1].0 } else { duration };
        TripTimes {
            stations: out,
            stops,
            kinds,
            duration: duration.max(1.0),
        }
    }
}

/// `*.ttr` `[track_entry]`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackEntry {
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Track {
    pub path: PathBuf,
    pub entries: Vec<TrackEntry>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TourTrip {
    pub trip: String,
    pub profile: i32,
    /// departure, minutes after midnight
    pub departure: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tour {
    pub number: String,
    pub ai_group: String,
    pub extra: String,
    pub trips: Vec<TourTrip>,
}

/// `*.ttl`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    pub path: PathBuf,
    pub name: String,
    pub user_allowed: bool,
    pub priority: i32,
    pub tours: Vec<Tour>,
}

/// `car_use/*.ocu`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CarUse {
    pub valid: (i32, i32),
    pub line: String,
    pub only_types: Vec<String>,
    pub types_prefered: Option<(f32, Vec<String>)>,
    pub number_tour: Vec<(String, String)>,
    pub type_tour: Vec<String>,
}

pub fn parse_busstops(f: &CfgFile) -> Vec<BusStopEntry> {
    let mut out = Vec::new();
    let mut r = f.reader();
    while let Some(k) = r.next_keyword() {
        if k == "busstop" {
            let name = r.str().to_string();
            let group = r.i32();
            let object_id = r.i64();
            let params = r.f64s::<3>();
            out.push(BusStopEntry {
                name,
                group,
                object_id,
                params,
            });
        }
    }
    out
}

pub fn parse_stnlinks(f: &CfgFile) -> Vec<StnLink> {
    let mut out: Vec<StnLink> = Vec::new();
    let mut r = f.reader();
    while let Some(k) = r.next_keyword() {
        match k.as_str() {
            "stnlink" => {
                let length = r.f64();
                let from_id = r.i64();
                let to_id = r.i64();
                let params = r.f64s::<6>();
                out.push(StnLink {
                    length,
                    from_id,
                    to_id,
                    params,
                    entries: Vec::new(),
                });
            }
            "stnlink_entry" => {
                let values = r.f64s::<7>();
                if let Some(l) = out.last_mut() {
                    l.entries.push(StnLinkEntry { values });
                }
            }
            _ => {}
        }
    }
    out
}

impl Trip {
    pub fn load(path: &Path) -> Result<Trip, omsi_cfg::CfgError> {
        let f = CfgFile::read(path)?;
        Ok(Self::parse(&f))
    }

    /// The trip's stations: its `[station_typ2]` objects, else the objects of its `[station]`
    /// records (a type-1 trip), in order.
    pub fn station_ids(&self) -> Vec<i64> {
        if !self.stations.is_empty() {
            return self.stations.clone();
        }
        self.legacy_records().map(|(id, _)| id).collect()
    }

    /// How far along the trip (m) each station of [`Trip::station_ids`] lies, as a type-1
    /// trip's `[station]` records give it (their sixth line, counted from the start of the
    /// trip's track). None for a `[station_typ2]` trip, or when a record has no readable
    /// distance.
    pub fn station_distances(&self) -> Option<Vec<f64>> {
        if !self.stations.is_empty() {
            return None;
        }
        self.legacy_records()
            .map(|(_, r)| r.get(5).and_then(|v| v.trim().parse::<f64>().ok()))
            .collect::<Option<Vec<f64>>>()
            .filter(|d| !d.is_empty())
    }

    /// The `[station]` records that name a station object, with that object.
    fn legacy_records(&self) -> impl Iterator<Item = (i64, &[String])> {
        self.stations_legacy
            .iter()
            .filter_map(|r| Some((r.first()?.trim().parse::<i64>().ok()?, r.as_slice())))
    }

    pub fn parse(f: &CfgFile) -> Trip {
        let mut t = Trip {
            path: f.path.clone(),
            name: f
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Default::default()
        };
        let mut r = f.reader();
        while let Some(k) = r.next_keyword() {
            match k.as_str() {
                "trip" => {
                    // three lines: its track (usually empty), the terminus, the line string
                    t.display_name = r.str().trim().to_string();
                    t.terminus = r.str().trim().to_string();
                    t.line = r.str().trim().to_string();
                }
                "trainreverse" => t.train_reverse = true,
                "station_typ2" => t.stations.push(r.i64()),
                "station" => t
                    .stations_legacy
                    .push((0..8).map(|_| r.str().to_string()).collect()),
                "profile" => {
                    let name = r.str().to_string();
                    let factor = r.f32();
                    t.profiles.push(TripProfile {
                        name,
                        factor,
                        ..Default::default()
                    });
                }
                "profile_man_arr_time" => {
                    let i = r.i32();
                    let v = r.f32();
                    if let Some(p) = t.profiles.last_mut() {
                        p.man_arr_time.push((i, v));
                    }
                }
                "profile_man_dep_time" => {
                    let i = r.i32();
                    let v = r.f32();
                    if let Some(p) = t.profiles.last_mut() {
                        p.man_dep_time.push((i, v));
                    }
                }
                "profile_otherstopping" => {
                    let i = r.i32();
                    let v = r.i32();
                    if let Some(p) = t.profiles.last_mut() {
                        p.other_stopping.push((i, v));
                    }
                }
                _ => {}
            }
        }
        t
    }
}

impl Track {
    pub fn load(path: &Path) -> Result<Track, omsi_cfg::CfgError> {
        let f = CfgFile::read(path)?;
        let mut t = Track {
            path: f.path.clone(),
            entries: Vec::new(),
        };
        let mut r = f.reader();
        while let Some(k) = r.next_keyword() {
            if k == "track_entry" {
                let mut values = Vec::with_capacity(7);
                for _ in 0..6 {
                    values.push(r.f64());
                }
                // optional 7th value in newer files
                let save = r.pos();
                let l = r.str();
                if !l.trim().is_empty()
                    && omsi_cfg::keyword_of(l).is_none()
                    && !l.trim().ends_with(':')
                {
                    values.push(omsi_cfg::parse_f64(l));
                } else {
                    r.seek(save);
                }
                t.entries.push(TrackEntry { values });
            }
        }
        Ok(t)
    }
}

impl Line {
    pub fn load(path: &Path) -> Result<Line, omsi_cfg::CfgError> {
        let f = CfgFile::read(path)?;
        Ok(Self::parse(&f))
    }
    pub fn parse(f: &CfgFile) -> Line {
        let mut l = Line {
            path: f.path.clone(),
            name: f
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ..Default::default()
        };
        let mut r = f.reader();
        while let Some(k) = r.next_keyword() {
            match k.as_str() {
                "userallowed" => l.user_allowed = true,
                "priority" => l.priority = r.i32(),
                "newtour" => {
                    let number = r.str().to_string();
                    let ai_group = r.str().to_string();
                    let extra = r.str().to_string();
                    l.tours.push(Tour {
                        number,
                        ai_group,
                        extra,
                        trips: Vec::new(),
                    });
                }
                "addtrip" => {
                    let trip = r.str().to_string();
                    let profile = r.i32();
                    let departure = r.f32();
                    if let Some(t) = l.tours.last_mut() {
                        t.trips.push(TourTrip {
                            trip,
                            profile,
                            departure,
                        });
                    }
                }
                _ => {}
            }
        }
        l
    }
}

impl Line {
    /// The line as OMSI writes a `.ttl`: the header, `[userallowed]`, `[priority]`, then each
    /// tour with its trips (a `Dep.: h:m:s` note above each, as the game's editor puts it).
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        o.push_str("-----------------------\r\nTime Table Line File\r\n-----------------------\r\n\r\nCreated with Project Depot\r\n\r\n");
        if self.user_allowed {
            o.push_str("[userallowed]\r\n\r\n");
        }
        o.push_str(&format!("[priority]\r\n{}\r\n", self.priority));
        for t in &self.tours {
            o.push_str("------------------------------------\r\n\r\n");
            o.push_str(&format!(
                "[newtour]\r\n{}\r\n{}\r\n{}\r\n\r\n------------------------------------\r\n\r\n",
                t.number, t.ai_group, t.extra
            ));
            for tr in &t.trips {
                let secs = (tr.departure as f64 * 60.0).round() as i64;
                o.push_str(&format!(
                    "  Dep.: {}:{}:{}\r\n",
                    secs / 3600,
                    secs / 60 % 60,
                    secs % 60
                ));
                o.push_str(&format!(
                    "[addtrip]\r\n{}\r\n{}\r\n{:.3}\r\n\r\n",
                    tr.trip, tr.profile, tr.departure
                ));
            }
        }
        o
    }

    /// Write the line to `path`, in the code page of the file it replaces (else Windows-1252).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let page = std::fs::read(path)
            .map(|b| omsi_cfg::codepage::detect(&b))
            .unwrap_or(omsi_cfg::codepage::CodePage::Windows1252);
        let text = self.to_text();
        let (bytes, _, _) = page.encoding().encode(&text);
        std::fs::write(path, bytes)
    }
}

impl CarUse {
    /// Whether the record is in force on `date` (yyyymmdd): OMSI keeps
    /// only a `[valid]` whose start is not after its end, and the original applies it
    /// from its start to its end day, both inclusive.
    pub fn valid_on(&self, date: i32) -> bool {
        let (a, b) = self.valid;
        a <= b && a <= date && date <= b
    }

    /// The types a tour of the line is given (`[onlytypes]`: always, `[types_prefered]`:
    /// with its probability), with that probability.
    pub fn types(&self) -> Option<(f32, &[String])> {
        if !self.only_types.is_empty() {
            return Some((1.0, &self.only_types));
        }
        self.types_prefered
            .as_ref()
            .map(|(f, l)| (*f, l.as_slice()))
    }

    /// Every `car_use/*.ocu` of a map folder, in the order the folder lists them.
    pub fn load_dir(map_dir: &Path) -> Vec<CarUse> {
        let mut files: Vec<std::path::PathBuf> =
            omsi_cfg::vfs::read_dir_paths(&omsi_cfg::resolve_path(map_dir, "car_use"))
                .into_iter()
                .filter(|p| {
                    p.extension()
                        .map(|e| e.eq_ignore_ascii_case("ocu"))
                        .unwrap_or(false)
                })
                .collect();
        files.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
        files
            .iter()
            .filter_map(|p| {
                CarUse::load(p)
                    .map_err(|e| log::warn!("{}: {e}", p.display()))
                    .ok()
            })
            .collect()
    }

    pub fn load(path: &Path) -> Result<CarUse, omsi_cfg::CfgError> {
        let f = CfgFile::read(path)?;
        let mut c = CarUse::default();
        let mut r = f.reader();
        while let Some(k) = r.next_keyword() {
            match k.as_str() {
                "valid" => {
                    let a = r.i32();
                    let b = r.i32();
                    c.valid = (a, b);
                }
                "line" => c.line = r.str().to_string(),
                "onlytypes" => {
                    c.only_types = r
                        .until("[end]")
                        .into_iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                }
                "types_prefered" => {
                    let factor = r.f32();
                    let list = r
                        .rest_of_block()
                        .into_iter()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    c.types_prefered = Some((factor, list));
                }
                "number_tour" => {
                    for l in r.rest_of_block() {
                        if let Some((a, b)) = l.split_once('\t') {
                            c.number_tour
                                .push((a.trim().to_string(), b.trim().to_string()));
                        }
                    }
                }
                "type_tour" => c.type_tour.push(r.str().to_string()),
                _ => {}
            }
        }
        Ok(c)
    }
}

/// All timetable data of a map.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TimetableData {
    pub bus_stops: Vec<BusStopEntry>,
    pub stn_links: Vec<StnLink>,
    pub trips: Vec<Trip>,
    pub tracks: Vec<Track>,
    pub lines: Vec<Line>,
    pub errors: Vec<String>,
}

impl TimetableData {
    /// Load `TTData` under a map directory.
    pub fn load(map_dir: &Path) -> TimetableData {
        let mut d = TimetableData::default();
        d.merge_dir(&omsi_cfg::resolve_path(map_dir, "TTData"), true);
        d
    }

    /// Load `TTData` of a map plus the active chrono folders' (in the game's order), as
    /// the original does: stops, links, trips and tracks of a later folder replace
    /// those of the same name; a line (`<name>.ttl`) is taken from the last folder that has
    /// it, unless a scenario after that folder takes it off with `[deactivate_lines]`
    /// (`deactivated`: line and the chrono folder saying so). A scenario can so replace a
    /// line of the map, take it off, and a later one bring it back.
    pub fn load_with_chrono(
        map_dir: &Path,
        chrono_dirs: &[PathBuf],
        deactivated: &[(String, PathBuf)],
    ) -> TimetableData {
        let mut folders = vec![omsi_cfg::resolve_path(map_dir, "TTData")];
        for c in chrono_dirs {
            let dir = omsi_cfg::resolve_path(c, "TTData");
            if omsi_cfg::vfs::is_dir(&dir) {
                folders.push(dir);
            } else {
                folders.push(PathBuf::new());
            }
        }
        let mut d = TimetableData::default();
        for f in folders.iter().filter(|f| !f.as_os_str().is_empty()) {
            d.merge_dir(f, false);
        }
        // the lines, from the last folder back: folder k is the map's (0) or chrono k-1's
        let off_after = |name: &str, k: usize| {
            deactivated.iter().any(|(l, dir)| {
                l.trim().eq_ignore_ascii_case(name.trim())
                    && chrono_dirs
                        .iter()
                        .position(|c| c == dir)
                        .is_some_and(|ci| ci + 1 > k)
            })
        };
        for (k, f) in folders.iter().enumerate().rev() {
            if f.as_os_str().is_empty() {
                continue;
            }
            let mut names: Vec<PathBuf> = omsi_cfg::vfs::read_dir_paths(f);
            names.sort_by_key(|p| p.to_string_lossy().to_uppercase());
            for p in names {
                if !p
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("ttl"))
                {
                    continue;
                }
                let stem = p
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if d.lines.iter().any(|x| x.name.eq_ignore_ascii_case(&stem)) || off_after(&stem, k)
                {
                    continue;
                }
                match Line::load(&p) {
                    Ok(l) => d.lines.push(l),
                    Err(e) => d.errors.push(e.to_string()),
                }
            }
        }
        d
    }

    fn merge_dir(&mut self, dir: &Path, lines: bool) {
        let d = self;
        if let Ok(f) = CfgFile::read(dir.join("Busstops.cfg")) {
            for b in parse_busstops(&f) {
                if !d
                    .bus_stops
                    .iter()
                    .any(|x| x.object_id == b.object_id && x.group == b.group)
                {
                    d.bus_stops.push(b);
                }
            }
        }
        if let Ok(f) = CfgFile::read(dir.join("StnLinks.cfg")) {
            for l in parse_stnlinks(&f) {
                d.stn_links
                    .retain(|x| !(x.from_id == l.from_id && x.to_id == l.to_id));
                d.stn_links.push(l);
            }
        }
        let mut names: Vec<PathBuf> = omsi_cfg::vfs::read_dir_paths(dir);
        names.sort();
        for p in names {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let res = match ext.as_str() {
                "ttp" => Trip::load(&p).map(|t| {
                    d.trips.retain(|x| !x.name.eq_ignore_ascii_case(&t.name));
                    d.trips.push(t)
                }),
                "ttr" => Track::load(&p).map(|t| {
                    d.tracks.retain(|x| {
                        x.path
                            .file_stem()
                            .map(|s| !s.to_string_lossy().eq_ignore_ascii_case(&stem))
                            .unwrap_or(true)
                    });
                    d.tracks.push(t)
                }),
                "ttl" if lines => Line::load(&p).map(|t| {
                    d.lines.retain(|x| !x.name.eq_ignore_ascii_case(&t.name));
                    d.lines.push(t)
                }),
                _ => Ok(()),
            };
            if let Err(e) = res {
                d.errors.push(e.to_string());
            }
        }
    }

    pub fn trip(&self, name: &str) -> Option<&Trip> {
        self.trips
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod line_tests {
    use super::*;

    #[test]
    fn line_text_reads_back() {
        let l = Line {
            name: "76".into(),
            user_allowed: true,
            priority: 1,
            tours: vec![Tour {
                number: "1".into(),
                ai_group: "Busses".into(),
                extra: "799".into(),
                trips: vec![
                    TourTrip {
                        trip: "76_BH-Kk".into(),
                        profile: 0,
                        departure: 247.0,
                    },
                    TourTrip {
                        trip: "76_Kk-BH".into(),
                        profile: 1,
                        departure: 262.5,
                    },
                ],
            }],
            ..Default::default()
        };
        let f = CfgFile::from_str("76.ttl", &l.to_text());
        let back = Line::parse(&f);
        assert_eq!(back.tours, l.tours);
        assert!(back.user_allowed);
        assert_eq!(back.priority, 1);
    }
}

#[cfg(test)]
mod stock_line_tests {
    use super::*;

    /// Every line of the stock maps reads back the same after it is written.
    #[test]
    fn stock_lines_round_trip() {
        let maps = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../OMSI 2 Original/maps");
        let mut n = 0;
        for m in ["Grundorf", "Berlin-Spandau"] {
            let d = maps.join(m).join("TTData");
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten().filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("ttl"))
            }) {
                let l = Line::load(&e.path()).unwrap();
                let back = Line::parse(&CfgFile::from_str(e.path(), &l.to_text()));
                assert_eq!(back.tours, l.tours, "{}", e.path().display());
                assert_eq!(
                    (back.user_allowed, back.priority),
                    (l.user_allowed, l.priority)
                );
                n += 1;
            }
        }
        eprintln!("{n} lines");
    }
}
