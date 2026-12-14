//! The markers of a run record: moments worth finding again when the record is read
//! (a hard braking, a skid, the doors, a stop, or a moment the user marked by hand), written
//! as `mark` lines while the record is written. Which kinds are watched, and from which
//! deceleration a braking is hard, is chosen on the panel's Record page, for the run.
//!
//! The watch only reads what the record already reads of the chosen vehicle (its physics,
//! its doors as the passengers see them, the player's duty): it changes nothing.

/// A kind of marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    /// The Mark button of the Record page.
    Manual,
    /// The vehicle slows down at least as hard as the chosen deceleration.
    HardBrake,
    /// The tyres start to slide across the road, or one spins or locks (a vehicle on its
    /// rigid body).
    Skid,
    /// The passenger doors open or close.
    Doors,
    /// The player's vehicle reaches the stop of its duty, or leaves it.
    Stop,
}

impl MarkerKind {
    /// The kinds the watch can switch on and off, in the order of the Record page.
    pub const WATCHED: [MarkerKind; 4] = [
        MarkerKind::HardBrake,
        MarkerKind::Skid,
        MarkerKind::Doors,
        MarkerKind::Stop,
    ];

    /// The kind as the record writes it.
    pub fn code(self) -> &'static str {
        match self {
            MarkerKind::Manual => "manual",
            MarkerKind::HardBrake => "hard_brake",
            MarkerKind::Skid => "skid",
            MarkerKind::Doors => "doors",
            MarkerKind::Stop => "stop",
        }
    }

    /// The kind as the Record page's switch for it names it.
    pub fn label(self) -> &'static str {
        match self {
            MarkerKind::Manual => "Marked by hand",
            MarkerKind::HardBrake => "Hard braking",
            MarkerKind::Skid => "Skids",
            MarkerKind::Doors => "Doors opening and closing",
            MarkerKind::Stop => "Stops reached and left",
        }
    }

    /// A marker of the kind as a line of the Record page's list names it.
    pub fn short_label(self) -> &'static str {
        match self {
            MarkerKind::Manual => "By hand",
            MarkerKind::HardBrake => "Hard braking",
            MarkerKind::Skid => "Skid",
            MarkerKind::Doors => "Doors",
            MarkerKind::Stop => "Bus stop",
        }
    }
}

/// The lowest and the highest deceleration a hard braking can be set to, and its step on
/// the Record page, m/s².
pub const HARD_BRAKE_MIN: f32 = 1.5;
pub const HARD_BRAKE_MAX: f32 = 8.0;
pub const HARD_BRAKE_STEP: f32 = 0.5;
/// A hard braking by default: 3 m/s², about twice a bus's ordinary braking at a stop.
pub const HARD_BRAKE_DEFAULT: f32 = 3.0;
/// Below this speed a vehicle is taken as standing (m/s, about 3.6 km/h): a deceleration
/// or a skid there is no marker.
pub const MOVING_MS: f32 = 1.0;

/// Which markers are written, for the run: every kind by default.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarkerSettings {
    pub hard_brake: bool,
    pub skid: bool,
    pub doors: bool,
    pub stop: bool,
    /// From which deceleration a braking is hard, m/s².
    pub hard_brake_ms2: f32,
}

impl Default for MarkerSettings {
    fn default() -> Self {
        MarkerSettings {
            hard_brake: true,
            skid: true,
            doors: true,
            stop: true,
            hard_brake_ms2: HARD_BRAKE_DEFAULT,
        }
    }
}

impl MarkerSettings {
    /// Whether markers of `kind` are written (a marker by hand always is).
    pub fn watches(&self, kind: MarkerKind) -> bool {
        match kind {
            MarkerKind::Manual => true,
            MarkerKind::HardBrake => self.hard_brake,
            MarkerKind::Skid => self.skid,
            MarkerKind::Doors => self.doors,
            MarkerKind::Stop => self.stop,
        }
    }

    /// Switch the watch of `kind` on or off (a marker by hand cannot be switched off).
    pub fn toggle(&mut self, kind: MarkerKind) {
        let on = match kind {
            MarkerKind::Manual => return,
            MarkerKind::HardBrake => &mut self.hard_brake,
            MarkerKind::Skid => &mut self.skid,
            MarkerKind::Doors => &mut self.doors,
            MarkerKind::Stop => &mut self.stop,
        };
        *on = !*on;
    }

    /// Move the hard braking's deceleration a step up (`up`) or down, within its bounds.
    pub fn step_hard_brake(&mut self, up: bool) {
        let step = if up {
            HARD_BRAKE_STEP
        } else {
            -HARD_BRAKE_STEP
        };
        self.hard_brake_ms2 = (self.hard_brake_ms2 + step).clamp(HARD_BRAKE_MIN, HARD_BRAKE_MAX);
    }
}

/// What the watch reads of the chosen vehicle after a frame: three numbers of its motion,
/// its doors and its duty's stop, not the whole physics reading. A part the vehicle does
/// not have is none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkerInput<'a> {
    /// Forward speed, m/s (negative backwards).
    pub speed_ms: f32,
    /// The body's acceleration along its length, without gravity, m/s² (forward positive).
    pub forward_accel: f32,
    /// The tyres slide (a vehicle on its rigid body only).
    pub skidding: Option<bool>,
    /// A passenger door is open (a vehicle whose scripts say so).
    pub doors_open: Option<bool>,
    /// The player's vehicle stands at the stop of its duty, and that stop's name (copied
    /// by the watch only when the stop is reached).
    pub at_stop: Option<(bool, Option<&'a str>)>,
}

/// A marker the watch found, or one marked by hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Marker {
    pub kind: MarkerKind,
    /// What the marker says beyond its kind ("3.4 m/s² at 42 km/h", a stop's name).
    pub note: String,
}

/// What the watch remembers of the frames before: a marker is written when something
/// starts, not on every frame it lasts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkerWatch {
    /// The vehicle was read before: the states below are its own.
    started: bool,
    braking: bool,
    skidding: bool,
    doors_open: Option<bool>,
    at_stop: Option<bool>,
    /// The stop the vehicle stands at, named when it was reached.
    stop: Option<String>,
}

impl MarkerWatch {
    /// The markers of the reading `input`, after those before it. The first reading of a
    /// vehicle only sets where things stand: a door open when the record starts is no
    /// marker.
    pub fn step(&mut self, input: &MarkerInput<'_>, settings: &MarkerSettings) -> Vec<Marker> {
        let mut found = Vec::new();
        let moving = input.speed_ms.abs() >= MOVING_MS;
        let kmh = input.speed_ms.abs() * 3.6;
        // a hard braking: the deceleration against the direction of travel, from the set
        // value, once; again after it fell to half of it or the vehicle stopped
        let decel = -input.forward_accel * input.speed_ms.signum();
        let threshold = settings.hard_brake_ms2;
        if self.braking {
            self.braking = moving && decel >= threshold * 0.5;
        } else if moving && decel >= threshold {
            self.braking = true;
            if self.started && settings.watches(MarkerKind::HardBrake) {
                found.push(Marker {
                    kind: MarkerKind::HardBrake,
                    note: format!("{decel:.1} m/s² at {kmh:.0} km/h"),
                });
            }
        }
        // a skid: the tyres start to slide while the vehicle moves
        let skidding = input.skidding.unwrap_or(false) && moving;
        if skidding && !self.skidding && self.started && settings.watches(MarkerKind::Skid) {
            found.push(Marker {
                kind: MarkerKind::Skid,
                note: format!("at {kmh:.0} km/h"),
            });
        }
        self.skidding = skidding;
        // the doors: each change, once the vehicle was read before
        if let Some(open) = input.doors_open {
            if self.doors_open.is_some_and(|was| was != open)
                && self.started
                && settings.watches(MarkerKind::Doors)
            {
                found.push(Marker {
                    kind: MarkerKind::Doors,
                    note: if open { "open" } else { "closed" }.to_string(),
                });
            }
        }
        self.doors_open = input.doors_open;
        // the stop of the player's duty: reached, and left (named as when it was reached)
        if let Some((at, name)) = input.at_stop {
            let was = self.at_stop;
            if at && was != Some(true) {
                self.stop = name.map(str::to_string);
            }
            if was.is_some_and(|was| was != at)
                && self.started
                && settings.watches(MarkerKind::Stop)
            {
                let what = if at { "reached" } else { "left" };
                found.push(Marker {
                    kind: MarkerKind::Stop,
                    note: match self.stop.as_deref().filter(|s| !s.is_empty()) {
                        Some(stop) => format!("{what}: {stop}"),
                        None => what.to_string(),
                    },
                });
            }
            self.at_stop = Some(at);
        } else {
            self.at_stop = None;
        }
        self.started = true;
        found
    }
}

/// The most markers the Record page keeps of a record; older ones leave the page (not the
/// record).
pub const MARKS_KEPT: usize = 200;

/// A marker written to the record being written, as the Record page lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkRow {
    /// When: the simulation's time and the frame.
    pub when: String,
    pub kind: MarkerKind,
    pub note: String,
}

impl MarkRow {
    pub fn of(marker: &Marker, frame: u64, sim_s: f64) -> MarkRow {
        MarkRow {
            when: format!("{sim_s:.2} s · f{frame}"),
            kind: marker.kind,
            note: marker.note.clone(),
        }
    }
}
