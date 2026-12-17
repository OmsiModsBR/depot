use crate::round::{nullable, round};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Bumped on every change of a message. Launcher and game of different versions refuse each
/// other in the handshake instead of misreading bytes.
pub const PROTOCOL_VERSION: u32 = 5;

/// First message of each side after the connection opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    /// Free text for the tool's status line, such as the build's version.
    pub build: String,
}

/// A script variable's value. Strings and floats are the two kinds scripts have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VarValue {
    Float(f32),
    Text(String),
}

/// (In a run record: `macro`, `trigger` or `toggle`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EventKind {
    Macro,
    Trigger,
    Toggle,
}

/// A macro, trigger or toggle that fired. Sent as an event with its frame number, not as a
/// sampled value, so a pulse shorter than a frame is not lost between snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub frame: u64,
    pub kind: EventKind,
    pub name: String,
}

/// What a wheel's tyre does on the ground (in a run record: `grip`, `slip` or `locked`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TyreState {
    #[serde(rename = "grip")]
    Gripping,
    /// It spins or skids.
    #[serde(rename = "slip")]
    Slipping,
    /// A brake stopped the wheel.
    #[serde(rename = "locked")]
    Locked,
}

/// A wheel after the frame. What the tyre does on the ground (`load_n`, `on_ground`,
/// `tyre`) only a vehicle on its rigid body knows: none for the kinematic model.
///
/// The serde names and the rounding are those of a run record's `phys` line
/// (`omsi-devtools-record`); the wire's bytes hold neither names nor rounding.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WheelSnapshot {
    #[serde(serialize_with = "round::<1, _, _>", deserialize_with = "nullable")]
    pub rpm: f32,
    /// The spring's travel, m (positive: the wheel pushed up into the body).
    #[serde(
        rename = "suspension_m",
        serialize_with = "round::<4, _, _>",
        deserialize_with = "nullable"
    )]
    pub suspension_travel_m: f32,
    /// The force the ground carries of the wheel, N.
    #[serde(serialize_with = "round::<0, _, _>")]
    pub load_n: Option<f32>,
    pub on_ground: Option<bool>,
    pub tyre: Option<TyreState>,
}

/// Simulated state after the last physics substep of the frame (not the interpolated pose
/// that is drawn): what the inspector's Physics page shows of a vehicle.
///
/// Serialized as it is, this is the `phys` object of a run record: the field names and the
/// rounding below are the record's. (No field is left out when it is none: the wire's
/// format is not self-describing, so a record writes `null` for it.) A field a record's
/// line lacks reads as its default.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhysicsSnapshot {
    /// The model origin in the world, m.
    #[serde(serialize_with = "round::<3, _, _>", deserialize_with = "nullable")]
    pub position: [f64; 3],
    /// Degrees, clockwise from north.
    #[serde(serialize_with = "round::<2, _, _>", deserialize_with = "nullable")]
    pub heading_deg: f64,
    #[serde(serialize_with = "round::<2, _, _>", deserialize_with = "nullable")]
    pub pitch_deg: f32,
    #[serde(serialize_with = "round::<2, _, _>", deserialize_with = "nullable")]
    pub bank_deg: f32,
    /// Forward speed, m/s.
    #[serde(serialize_with = "round::<3, _, _>", deserialize_with = "nullable")]
    pub speed_ms: f32,
    /// The body's acceleration without gravity (x right, y forward, z up), m/s².
    #[serde(serialize_with = "round::<3, _, _>", deserialize_with = "nullable")]
    pub accel: [f32; 3],
    /// The front wheels' steering angle, degrees, positive to the right.
    #[serde(serialize_with = "round::<2, _, _>", deserialize_with = "nullable")]
    pub steer_deg: f32,
    /// The driver's inputs: throttle, brake, clutch (0..1) and steering (-1..1).
    #[serde(serialize_with = "round::<3, _, _>", deserialize_with = "nullable")]
    pub controls: [f32; 4],
    /// The grade of the road under the body, percent (a rigid body on two axles or more).
    #[serde(rename = "grade_pct", serialize_with = "round::<2, _, _>")]
    pub road_grade_pct: Option<f32>,
    /// The tyres slide across the road, or one spins or is locked (a rigid body).
    pub skidding: Option<bool>,
    /// Per axle from the front: its left wheel, then its right one.
    pub wheels: Vec<[WheelSnapshot; 2]>,
    /// Per coupled part, front to back: the angle of its joint with the part before it,
    /// degrees.
    #[serde(serialize_with = "round::<2, _, _>", deserialize_with = "nullable")]
    pub joints_deg: Vec<f32>,
}

impl PhysicsSnapshot {
    /// The body's acceleration along its length, forward positive (`accel`'s y), m/s².
    pub fn forward_accel(&self) -> f32 {
        self.accel[1]
    }
}

/// One frame of the watched vehicle. Variables are only the ones the tool subscribed to and
/// only those that changed since the previous snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub frame: u64,
    pub sim_time_s: f64,
    /// (a name is shared with the game's reading of the object: a snapshot copies none)
    pub vars: Vec<(Arc<str>, VarValue)>,
    pub events: Vec<Event>,
    pub physics: Option<PhysicsSnapshot>,
}

/// What the tool may ask the game to do. The game applies them at the start of a frame,
/// before input and scripts, and validates each one (see `validate_command`). None carries a
/// file path: a file is named by the game's own list of the vehicle's files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Choose which variables are sent in snapshots.
    Subscribe {
        names: Vec<String>,
    },
    SetVariable {
        name: String,
        value: VarValue,
    },
    /// Reload one script or sound of the watched vehicle, by index in the game's file list.
    Reload {
        file_index: u32,
    },
    /// Compile the watched vehicle's scripts again from their files, all of them, and put
    /// the result in the running program's place: whole, or not at all.
    ReloadScripts,
    /// Read the watched object's sound configurations and their sound files again and make
    /// its sounds anew from them: whole, or not at all.
    ReloadSounds,
    /// Give a value of the watched vehicle's own file (its `.bus`) other numbers, for the
    /// running vehicle and from the next frame on, as if the file said so; the file itself is
    /// not written. `key` names the value as the file does (`mass`, `cog`,
    /// `newachse 2 achse_feder`).
    SetFileValue {
        key: String,
        values: Vec<f32>,
    },
    /// Put the watched vehicle's file values back as the file gives them.
    RevertFileValues,
    /// The weights put in the watched vehicle's cabin are these and no others: each one's
    /// place in the cabin's frame (x to the right, y forward, z up, metres) and its weight
    /// in kg. None empties the cabin of them.
    SetCargo {
        weights: Vec<[f32; 4]>,
    },
}

impl Command {
    /// The command as the tools write it for a person (`throttle_in = 1`, `reload
    /// scripts`, `mass = 11200`), a variable's number as `number` writes it: the panel's
    /// notes and the record viewer's moments say it alike.
    pub fn text(&self, number: impl Fn(f32) -> String) -> String {
        match self {
            Command::SetVariable { name, value } => match value {
                VarValue::Float(v) => format!("{name} = {}", number(*v)),
                VarValue::Text(t) => format!("{name} = \"{t}\""),
            },
            Command::Reload { file_index } => format!("reload file {file_index}"),
            Command::ReloadScripts => "reload scripts".to_string(),
            Command::ReloadSounds => "reload sounds".to_string(),
            // (a file value as the file gets it: the shortest decimal that reads back alike)
            Command::SetFileValue { key, values } => {
                let numbers: Vec<String> = values
                    .iter()
                    .map(|v| if *v == 0.0 { "0".into() } else { v.to_string() })
                    .collect();
                format!("{key} = {}", numbers.join(" "))
            }
            Command::RevertFileValues => "file values put back".to_string(),
            Command::SetCargo { weights } => {
                let kg: f32 = weights.iter().map(|w| w[3]).sum();
                format!("cargo = {} kg in {} weights", number(kg), weights.len())
            }
            Command::Subscribe { names } => format!("subscribe to {} names", names.len()),
        }
    }
}

/// Game to launcher.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToLauncher {
    Hello(Hello),
    Snapshot(Snapshot),
    /// A command was applied at this frame; the run record marks it.
    Applied {
        frame: u64,
        command: Command,
    },
    Rejected {
        reason: String,
    },
}

/// Launcher to game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ToGame {
    Hello(Hello),
    Command(Command),
}
