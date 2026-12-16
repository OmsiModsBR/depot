//! The run record of a game in developer mode: what the inspector reads of the chosen
//! object, written as JSON Lines (`omsi-devtools-record`) while the Record button is on.

use super::inspect::{Sample, Target};
use super::markers::MarkerWatch;
use super::physics::{PhysicsReading, WheelReading};
use omsi_devtools_proto::{
    PhysicsSnapshot, Snapshot, ToLauncher, TyreState, VarValue, WheelSnapshot,
};
use std::path::PathBuf;

/// Where a record's lines go. The tools' own rules know only this: the file behind it is
/// opened and written by the game's side (`implementation/record.rs`, on the run record
/// package's writer).
pub trait RecordOut {
    /// A message of the game, as the line or lines the record holds of it.
    fn message(&mut self, message: &ToLauncher) -> std::io::Result<()>;
    /// The line of the object the snapshots after it are of, from the frame `frame` on.
    fn object(&mut self, frame: u64, name: &str) -> std::io::Result<()>;
    /// A marker's line.
    fn marker(&mut self, frame: u64, sim_s: f64, kind: &str, note: &str) -> std::io::Result<()>;
    /// The line of a run that `commands` commands had changed before the record began.
    fn changed_before(&mut self, frame: u64, commands: u64) -> std::io::Result<()>;
    /// How many applied commands the record holds.
    fn commands(&self) -> u64;
    /// Whether the record reached its size limit.
    fn truncated(&self) -> bool;
    /// What is still in memory goes out, and the record ends.
    fn finish(self: Box<Self>) -> std::io::Result<()>;
}

/// A record being written.
pub struct Recording {
    pub(in crate::devtools) record: Box<dyn RecordOut>,
    /// The record's file.
    pub path: PathBuf,
    /// The object the last line written was of (none: no line yet).
    pub(in crate::devtools) target: Option<Target>,
    /// That object's every value has been written since its line.
    pub(in crate::devtools) whole: bool,
    /// The simulation's time the physics of the object was last written at, in whole
    /// milliseconds (none: not since its line).
    pub(in crate::devtools) physics_at: Option<i64>,
    /// What the markers' watch remembers of the object's frames before.
    pub(in crate::devtools) watch: MarkerWatch,
    /// The object the watch is of (none: not yet, or the player's vehicle is another one).
    pub(in crate::devtools) watched: Option<Target>,
    /// The player's vehicle the watch is of, while it watches the player's vehicle.
    pub(in crate::devtools) watched_vehicle: Option<u64>,
    /// The markers by hand written in this record, which numbers them.
    pub(in crate::devtools) by_hand: u32,
}

/// How often a record holds the physics of a vehicle, in milliseconds of the simulation:
/// ten times a second, so that an hour of driving stays well under the record's limit.
pub const PHYSICS_EVERY_MS: i64 = 100;

/// The simulation's time `sim_s` (seconds) in whole milliseconds, as the record counts
/// it between two physics lines.
pub fn sim_ms(sim_s: f64) -> i64 {
    (sim_s * 1000.0).round() as i64
}

/// Where the lines of a record stand: of which object (`target`), in which frame and how
/// many seconds into the simulation. `label` gives the name the object's line shows; it is
/// only called when that line is written (the record turns to another object).
#[derive(Clone, Copy)]
pub struct RecordAt<'a> {
    pub target: Target,
    pub label: &'a dyn Fn() -> String,
    pub frame: u64,
    pub sim_s: f64,
}

impl std::fmt::Debug for RecordAt<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecordAt")
            .field("target", &self.target)
            .field("frame", &self.frame)
            .field("sim_s", &self.sim_s)
            .finish()
    }
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("path", &self.path)
            .finish()
    }
}

impl Recording {
    /// The file's name, as the panel shows it.
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

impl Recording {
    /// Whether the physics of `target` is due in the snapshot of the time `sim_s`: in the
    /// first one of an object, then every [`PHYSICS_EVERY_MS`] (and again when the
    /// simulation's time went back, a session loaded anew).
    pub fn physics_due(&self, target: Target, sim_s: f64) -> bool {
        if self.target != Some(target) || !self.whole {
            return true;
        }
        let now = sim_ms(sim_s);
        self.physics_at
            .is_none_or(|at| now < at || now - at >= PHYSICS_EVERY_MS)
    }
}

/// What the record holds of a vehicle's physics reading: what the Physics page shows of
/// its motion, less what does not change while it runs (what moves it, the physics mode,
/// its mass, which wheels are driven).
pub fn physics_snapshot(r: &PhysicsReading) -> PhysicsSnapshot {
    PhysicsSnapshot {
        position: r.position,
        heading_deg: r.heading_deg,
        pitch_deg: r.pitch_deg,
        bank_deg: r.bank_deg,
        speed_ms: r.speed_ms,
        accel: r.accel,
        steer_deg: r.steer_deg,
        controls: r.controls,
        road_grade_pct: r.road_grade,
        skidding: r.skidding,
        wheels: r
            .wheels
            .iter()
            .map(|axle| axle.each_ref().map(wheel_snapshot))
            .collect(),
        joints_deg: r.joints_deg.clone(),
    }
}

/// What the record holds of a wheel's reading.
fn wheel_snapshot(w: &WheelReading) -> WheelSnapshot {
    WheelSnapshot {
        rpm: w.rpm,
        suspension_travel_m: w.suspension_m,
        load_n: w.tyre.map(|t| t.load_n),
        on_ground: w.tyre.map(|t| t.on_ground),
        tyre: w.tyre.map(|t| match (t.locked, t.slipping) {
            (true, _) => TyreState::Locked,
            (false, true) => TyreState::Slipping,
            (false, false) => TyreState::Gripping,
        }),
    }
}

/// The snapshot of the frame `frame` (the simulation `sim_s` seconds in) from the reading
/// `sample`: the values that changed in the reading taken last, or with `all` every one
/// of them (the first snapshot of an object). Numbers first, then the strings.
pub fn snapshot(sample: &Sample, frame: u64, sim_s: f64, all: bool) -> Snapshot {
    let mut vars = Vec::new();
    for (i, v) in sample.values.iter().enumerate() {
        if all || sample.changed_now(i) {
            if let Some(name) = sample.names.get(i) {
                vars.push((name.clone(), VarValue::Float(*v)));
            }
        }
    }
    for (i, (name, text)) in sample.strings.iter().enumerate() {
        if all || sample.str_changed_now(i) {
            vars.push((name.clone(), VarValue::Text(text.clone())));
        }
    }
    Snapshot {
        frame,
        sim_time_s: sim_s,
        vars,
        events: Vec::new(),
        physics: None,
    }
}
