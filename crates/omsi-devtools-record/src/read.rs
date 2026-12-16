//! Reading a run record back, for the recorded-session viewer: its lines become the
//! series of each value over the simulation's time, the markers, the triggers and the
//! commands, part by part (a part is what was recorded of one object).

use crate::line::{CmdLine, Line, VarLine};
use omsi_devtools_proto::PhysicsSnapshot;
use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

/// A value of the `phys` part of a snapshot that is kept as a series (they come before the
/// script variables in the viewer's list, in this order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicsSeries {
    Speed,
    ForwardAccel,
    Throttle,
    Brake,
    Clutch,
    Steering,
    SteerAngle,
    RoadGrade,
}

impl PhysicsSeries {
    /// Every series, in the order of the viewer's list.
    pub const ALL: [PhysicsSeries; 8] = [
        PhysicsSeries::Speed,
        PhysicsSeries::ForwardAccel,
        PhysicsSeries::Throttle,
        PhysicsSeries::Brake,
        PhysicsSeries::Clutch,
        PhysicsSeries::Steering,
        PhysicsSeries::SteerAngle,
        PhysicsSeries::RoadGrade,
    ];

    /// The name the viewer gives the series (a text to translate).
    pub fn label(self) -> &'static str {
        match self {
            PhysicsSeries::Speed => "Speed (km/h)",
            PhysicsSeries::ForwardAccel => "Acceleration forward (m/s²)",
            PhysicsSeries::Throttle => "Throttle",
            PhysicsSeries::Brake => "Brake",
            PhysicsSeries::Clutch => "Clutch",
            PhysicsSeries::Steering => "Steering",
            PhysicsSeries::SteerAngle => "Steering angle (°)",
            PhysicsSeries::RoadGrade => "Road grade (%)",
        }
    }

    /// The series' value in the physics `p`; none when the vehicle has no such value now
    /// (the road's grade of a vehicle on its kinematic model, or with too few wheels on
    /// the ground).
    pub fn of(self, p: &PhysicsSnapshot) -> Option<f32> {
        // (the driver's inputs: throttle, brake, clutch, steering)
        let [throttle, brake, clutch, steering] = p.controls;
        match self {
            PhysicsSeries::Speed => Some(p.speed_ms * 3.6),
            PhysicsSeries::ForwardAccel => Some(p.forward_accel()),
            PhysicsSeries::Throttle => Some(throttle),
            PhysicsSeries::Brake => Some(brake),
            PhysicsSeries::Clutch => Some(clutch),
            PhysicsSeries::Steering => Some(steering),
            PhysicsSeries::SteerAngle => Some(p.steer_deg),
            PhysicsSeries::RoadGrade => p.road_grade_pct,
        }
    }
}

/// The name of a value of a part: a series of the physics, or a script variable's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueName {
    Physics(PhysicsSeries),
    Variable(String),
}

impl ValueName {
    /// The name as text: the series' label (a text to translate), the variable's own name.
    pub fn text(&self) -> &str {
        match self {
            ValueName::Physics(series) => series.label(),
            ValueName::Variable(name) => name,
        }
    }
}

/// A value over time: (the simulation's time in seconds, the value), oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub points: Vec<(f64, f32)>,
}

impl Series {
    /// The value at the time `t`: the last one written at or before it (a variable is
    /// written when it changes); none before the first.
    pub fn at(&self, t: f64) -> Option<f32> {
        let i = self.points.partition_point(|(at, _)| *at <= t);
        i.checked_sub(1).map(|i| self.points[i].1)
    }

    /// The lowest and the highest value (none for an empty series; values that are not
    /// finite are left out).
    pub fn range(&self) -> Option<(f32, f32)> {
        self.points
            .iter()
            .map(|(_, v)| *v)
            .filter(|v| v.is_finite())
            .fold(None, |r, v| match r {
                None => Some((v, v)),
                Some((lo, hi)) => Some((lo.min(v), hi.max(v))),
            })
    }

    fn push(&mut self, t: f64, v: f32) {
        self.points.push((t, v));
    }
}

/// A moment the record marks: a `mark` line, a trigger that ran or a command applied.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub frame: u64,
    /// The simulation's time, s.
    pub sim_s: f64,
    /// For a marker its kind (`hard_brake`, `manual`, ...); `trigger` for a trigger, `cmd`
    /// for a command.
    pub kind: String,
    /// The marker's note, the trigger's name or the command as text.
    pub text: String,
}

/// What was recorded of one object, from its `obj` line to the next.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordPart {
    /// The object as the panel named it.
    pub name: String,
    pub from_s: f64,
    pub to_s: f64,
    /// The numbers: the physics' series first (in the order of [`PhysicsSeries::ALL`],
    /// those the part has), then the script variables by name.
    pub numbers: Vec<(ValueName, Series)>,
    /// The string variables: (time, text) each.
    pub texts: BTreeMap<String, Vec<(f64, String)>>,
}

/// A run record as the viewer reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecordView {
    pub build: String,
    /// When the record started (RFC 3339, UTC), as its first line says.
    pub started: String,
    pub parts: Vec<RecordPart>,
    /// The markers, the triggers and the commands, by time.
    pub moments: Vec<Moment>,
    /// The record began in a run already changed (its `changed` line), or holds a command:
    /// it is no 1:1 comparison run.
    pub changed: bool,
    /// It reached the size limit.
    pub truncated: bool,
    /// Lines that could not be read (not UTF-8, not JSON, longer than [`LINE_MOST_BYTES`],
    /// or of no known kind).
    pub unread: u64,
    /// How many times the simulation's clock went back in the record (a session loaded
    /// anew): the times of the view run on from where they were, so that they only grow.
    pub clock_back: u64,
    pub from_s: f64,
    pub to_s: f64,
}

/// Where the parts' series are gathered while the record is read.
#[derive(Default)]
struct PartBuilder {
    name: String,
    from_s: Option<f64>,
    to_s: f64,
    physics: [Series; 8],
    vars: BTreeMap<String, Series>,
    texts: BTreeMap<String, Vec<(f64, String)>>,
}

impl PartBuilder {
    fn finish(self) -> RecordPart {
        let mut numbers: Vec<(ValueName, Series)> = PhysicsSeries::ALL
            .into_iter()
            .zip(self.physics)
            .filter(|(_, s)| !s.points.is_empty())
            .map(|(n, s)| (ValueName::Physics(n), s))
            .collect();
        numbers.extend(
            self.vars
                .into_iter()
                .map(|(n, s)| (ValueName::Variable(n), s)),
        );
        RecordPart {
            name: self.name,
            from_s: self.from_s.unwrap_or(self.to_s),
            to_s: self.to_s,
            numbers,
            texts: self.texts,
        }
    }
}

/// The largest file read as a record: the game stops its own at 50 MB, so a larger one is
/// no record of it, and reading it whole would take memory for nothing.
pub const READ_MOST_BYTES: u64 = 128 * 1024 * 1024;
/// The longest line read; a longer one is counted in `unread` and passed over.
pub const LINE_MOST_BYTES: usize = 1024 * 1024;

/// Read the record of the file `path` ([`read_record`]); a file larger than
/// [`READ_MOST_BYTES`] is refused.
pub fn read_record_file(path: &Path) -> std::io::Result<RecordView> {
    let file = std::fs::File::open(path)?;
    let size = file.metadata()?.len();
    if size > READ_MOST_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "{} MB, larger than a record can be ({} MB at most)",
                size / (1024 * 1024),
                READ_MOST_BYTES / (1024 * 1024)
            ),
        ));
    }
    read_record(std::io::BufReader::new(file))
}

/// The view's time of the simulation's time `raw`: `raw` moved by `offset`, which grows
/// whenever the clock goes back so that the view's times only grow.
struct Clock {
    offset: f64,
    last: Option<f64>,
    back: u64,
}

impl Clock {
    fn at(&mut self, raw: f64) -> f64 {
        let mut t = raw + self.offset;
        if let Some(last) = self.last {
            if t < last {
                self.offset += last - t;
                self.back += 1;
                t = last;
            }
        }
        self.last = Some(t);
        t
    }
}

/// Read a record from its lines. A line that is not JSON, or of a kind this build does
/// not know, is counted in `unread` and passed over: a record cut short by a crash is read
/// up to its last whole line.
pub fn read_record(input: impl BufRead) -> std::io::Result<RecordView> {
    let mut view = RecordView::default();
    let mut part: Option<PartBuilder> = None;
    // (an `ev` or `cmd` line has a frame and no time: the time of the latest snapshot
    // at or before its frame, or of the next one when it comes first)
    let mut clock: Option<(u64, f64)> = None;
    let mut timeless: Vec<usize> = Vec::new();
    let mut time = Clock {
        offset: 0.0,
        last: None,
        back: 0,
    };
    let mut input = input;
    let mut raw = Vec::new();
    loop {
        raw.clear();
        // (a line cut by a crash, even inside a character, is one unread line)
        if input.read_until(b'\n', &mut raw)? == 0 {
            break;
        }
        if raw.len() > LINE_MOST_BYTES {
            view.unread += 1;
            continue;
        }
        let Ok(line) = std::str::from_utf8(&raw) else {
            view.unread += 1;
            continue;
        };
        if line.trim().is_empty() {
            continue;
        }
        // (a line of a kind this build does not know, or not of its layout, is no line)
        let Ok(line) = serde_json::from_str::<Line>(line) else {
            view.unread += 1;
            continue;
        };
        let (frame, sim_s, kind, text) = match line {
            Line::Run { build, started, .. } => {
                view.build = build;
                view.started = started;
                continue;
            }
            Line::Changed { .. } => {
                view.changed = true;
                continue;
            }
            Line::Truncated => {
                view.truncated = true;
                continue;
            }
            Line::Obj { name, .. } => {
                if let Some(p) = part.take() {
                    view.parts.push(p.finish());
                }
                part = Some(PartBuilder {
                    name,
                    ..Default::default()
                });
                continue;
            }
            Line::Snap {
                frame,
                sim_s,
                vars,
                phys,
            } => {
                let t = time.at(sim_s);
                clock = Some((frame, t));
                for i in timeless.drain(..) {
                    view.moments[i].sim_s = t;
                }
                let p = part.get_or_insert_with(PartBuilder::default);
                p.from_s.get_or_insert(t);
                p.to_s = t;
                for (name, value) in vars {
                    match value {
                        VarLine::Text(text) => {
                            p.texts.entry(name.to_string()).or_default().push((t, text))
                        }
                        // (a number that is none is written as null)
                        VarLine::Number(x) => p
                            .vars
                            .entry(name.to_string())
                            .or_default()
                            .push(t, x.map_or(f32::NAN, |x| x as f32)),
                    }
                }
                if let Some(phys) = phys {
                    for (series, kind) in p.physics.iter_mut().zip(PhysicsSeries::ALL) {
                        // (a snapshot holds the whole physics: a value it no longer has,
                        // the grade with the wheels off the ground, breaks the line)
                        match kind.of(&phys) {
                            Some(value) => series.push(t, value),
                            None if !series.points.is_empty() => series.push(t, f32::NAN),
                            None => {}
                        }
                    }
                }
                continue;
            }
            Line::Ev { frame, kind, name } => {
                let kind = serde_json::to_value(kind)
                    .ok()
                    .and_then(|k| k.as_str().map(str::to_string))
                    .unwrap_or_default();
                (frame, None, kind, name)
            }
            Line::Mark {
                frame,
                sim_s,
                kind,
                note,
            } => (frame, Some(sim_s), kind, note),
            Line::Cmd { frame, cmd } => {
                // (choosing what the snapshots hold changes nothing of the run)
                if !matches!(cmd, CmdLine::Subscribe { .. }) {
                    view.changed = true;
                }
                let text = match cmd.command() {
                    Some(command) => command.text(|v| format!("{v}")),
                    None => serde_json::to_string(&cmd).unwrap_or_default(),
                };
                (frame, None, "cmd".to_string(), text)
            }
        };
        let sim_s = match (sim_s, clock) {
            (Some(t), _) => time.at(t),
            (None, Some((_, t))) => t,
            (None, None) => {
                timeless.push(view.moments.len());
                0.0
            }
        };
        view.moments.push(Moment {
            frame,
            sim_s,
            kind,
            text,
        });
    }
    if let Some(p) = part.take() {
        view.parts.push(p.finish());
    }
    view.clock_back = time.back;
    // (an object chosen and left before any snapshot of it has nothing to show)
    view.parts
        .retain(|p| !(p.numbers.is_empty() && p.texts.is_empty()));
    view.moments
        .sort_by(|a, b| a.sim_s.total_cmp(&b.sim_s).then(a.frame.cmp(&b.frame)));
    // (a marker can come after the last snapshot: the record runs to it)
    let times: Vec<f64> = view
        .parts
        .iter()
        .flat_map(|p| [p.from_s, p.to_s])
        .chain(view.moments.iter().map(|m| m.sim_s))
        .collect();
    view.from_s = times.iter().copied().fold(f64::INFINITY, f64::min);
    view.to_s = times.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !view.from_s.is_finite() {
        view.from_s = 0.0;
        view.to_s = 0.0;
    }
    Ok(view)
}
