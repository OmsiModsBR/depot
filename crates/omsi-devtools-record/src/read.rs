//! Reading a run record back, for the recorded-session viewer: its lines become the
//! series of each value over the simulation's time, the markers, the triggers and the
//! commands, part by part (a part is what was recorded of one object).

use serde_json::Value;
use std::collections::BTreeMap;
use std::io::BufRead;
use std::path::Path;

/// The values of the `phys` part of a snapshot that are kept as series, with the name the
/// viewer gives each (they come before the script variables in its list).
pub const PHYSICS_SERIES: [&str; 8] = [
    "Speed (km/h)",
    "Acceleration forward (m/s²)",
    "Throttle",
    "Brake",
    "Clutch",
    "Steering",
    "Steering angle (°)",
    "Road grade (%)",
];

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
    /// The numbers: the physics' series first ([`PHYSICS_SERIES`], those the part has),
    /// then the script variables by name.
    pub numbers: Vec<(String, Series)>,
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
    /// Lines that could not be read (not JSON, or of no known kind).
    pub unread: u64,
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
        let mut numbers: Vec<(String, Series)> = PHYSICS_SERIES
            .iter()
            .zip(self.physics)
            .filter(|(_, s)| !s.points.is_empty())
            .map(|(n, s)| (n.to_string(), s))
            .collect();
        numbers.extend(self.vars);
        RecordPart {
            name: self.name,
            from_s: self.from_s.unwrap_or(self.to_s),
            to_s: self.to_s,
            numbers,
            texts: self.texts,
        }
    }
}

/// Read the record of the file `path` ([`read_record`]).
pub fn read_record_file(path: &Path) -> std::io::Result<RecordView> {
    let file = std::fs::File::open(path)?;
    read_record(std::io::BufReader::new(file))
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
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            view.unread += 1;
            continue;
        };
        let frame = v["frame"].as_u64().unwrap_or(0);
        match v["t"].as_str().unwrap_or("") {
            "run" => {
                view.build = v["build"].as_str().unwrap_or("").to_string();
                view.started = v["started"].as_str().unwrap_or("").to_string();
            }
            "changed" => view.changed = true,
            "truncated" => view.truncated = true,
            "obj" => {
                if let Some(p) = part.take() {
                    view.parts.push(p.finish());
                }
                part = Some(PartBuilder {
                    name: v["name"].as_str().unwrap_or("").to_string(),
                    ..Default::default()
                });
            }
            "snap" => {
                let Some(t) = v["sim_s"].as_f64() else {
                    view.unread += 1;
                    continue;
                };
                clock = Some((frame, t));
                for i in timeless.drain(..) {
                    view.moments[i].sim_s = t;
                }
                let p = part.get_or_insert_with(PartBuilder::default);
                p.from_s.get_or_insert(t);
                p.to_s = t;
                if let Some(vars) = v["vars"].as_object() {
                    for (name, value) in vars {
                        match value {
                            Value::String(text) => p
                                .texts
                                .entry(name.clone())
                                .or_default()
                                .push((t, text.clone())),
                            // (a number that is none is written as null)
                            _ => p
                                .vars
                                .entry(name.clone())
                                .or_default()
                                .push(t, value.as_f64().map_or(f32::NAN, |x| x as f32)),
                        }
                    }
                }
                if let Some(phys) = v.get("phys").filter(|p| p.is_object()) {
                    let num = |x: &Value| x.as_f64().map(|x| x as f32);
                    let controls = &phys["controls"];
                    let values = [
                        num(&phys["speed_ms"]).map(|s| s * 3.6),
                        num(&phys["accel"][1]),
                        num(&controls[0]),
                        num(&controls[1]),
                        num(&controls[2]),
                        num(&controls[3]),
                        num(&phys["steer_deg"]),
                        num(&phys["grade_pct"]),
                    ];
                    for (series, value) in p.physics.iter_mut().zip(values) {
                        if let Some(value) = value {
                            series.push(t, value);
                        }
                    }
                }
            }
            kind @ ("ev" | "cmd" | "mark") => {
                let (kind, text) = match kind {
                    "ev" => (
                        v["kind"].as_str().unwrap_or("trigger").to_string(),
                        v["name"].as_str().unwrap_or("").to_string(),
                    ),
                    "cmd" => ("cmd".to_string(), command_text(&v["cmd"])),
                    _ => (
                        v["kind"].as_str().unwrap_or("").to_string(),
                        v["note"].as_str().unwrap_or("").to_string(),
                    ),
                };
                // (choosing what the snapshots hold changes nothing of the run)
                if kind == "cmd" && v["cmd"].get("subscribe").is_none() {
                    view.changed = true;
                }
                let sim_s = match (v["sim_s"].as_f64(), clock) {
                    (Some(t), _) => t,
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
            _ => view.unread += 1,
        }
    }
    if let Some(p) = part.take() {
        view.parts.push(p.finish());
    }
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

/// A command of a `cmd` line as text: `throttle_in = 1`, `reload scripts`.
fn command_text(cmd: &Value) -> String {
    if let Some(name) = cmd["set"].as_str() {
        let value = match &cmd["value"] {
            Value::String(s) => format!("\"{s}\""),
            other => other.to_string(),
        };
        return format!("{name} = {value}");
    }
    if let Some(names) = cmd["subscribe"].as_array() {
        let names: Vec<&str> = names.iter().filter_map(|n| n.as_str()).collect();
        return format!("watch {}", names.join(", "));
    }
    match &cmd["reload"] {
        Value::String(s) => format!("reload {s}"),
        Value::Null => cmd.to_string(),
        other => format!("reload file {other}"),
    }
}
