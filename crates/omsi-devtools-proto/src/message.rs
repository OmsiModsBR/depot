use serde::{Deserialize, Serialize};

/// Bumped on every change of a message. Launcher and game of different versions refuse each
/// other in the handshake instead of misreading bytes.
pub const PROTOCOL_VERSION: u32 = 3;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// What a wheel's tyre does on the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TyreState {
    Gripping,
    /// It spins or skids.
    Slipping,
    /// A brake stopped the wheel.
    Locked,
}

/// A wheel after the frame. What the tyre does on the ground (`load_n`, `on_ground`,
/// `tyre`) only a vehicle on its rigid body knows: none for the kinematic model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WheelSnapshot {
    pub rpm: f32,
    /// The spring's travel, m (positive: the wheel pushed up into the body).
    pub suspension_travel_m: f32,
    /// The force the ground carries of the wheel, N.
    pub load_n: Option<f32>,
    pub on_ground: Option<bool>,
    pub tyre: Option<TyreState>,
}

/// Simulated state after the last physics substep of the frame (not the interpolated pose
/// that is drawn): what the inspector's Physics page shows of a vehicle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PhysicsSnapshot {
    /// The model origin in the world, m.
    pub position: [f64; 3],
    /// Degrees, clockwise from north.
    pub heading_deg: f64,
    pub pitch_deg: f32,
    pub bank_deg: f32,
    /// Forward speed, m/s.
    pub speed_ms: f32,
    /// The body's acceleration without gravity (x right, y forward, z up), m/s².
    pub accel: [f32; 3],
    /// The front wheels' steering angle, degrees, positive to the right.
    pub steer_deg: f32,
    /// The driver's inputs: throttle, brake, clutch (0..1) and steering (-1..1).
    pub controls: [f32; 4],
    /// The grade of the road under the body, percent (a rigid body on two axles or more).
    pub road_grade_pct: Option<f32>,
    /// The tyres slide across the road, or one spins or is locked (a rigid body).
    pub skidding: Option<bool>,
    /// Per axle from the front, its left wheel and then its right one.
    pub wheels: Vec<WheelSnapshot>,
    /// Per coupled part, front to back: the angle of its joint with the part before it,
    /// degrees.
    pub joints_deg: Vec<f32>,
}

/// One frame of the watched vehicle. Variables are only the ones the tool subscribed to and
/// only those that changed since the previous snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub frame: u64,
    pub sim_time_s: f64,
    pub vars: Vec<(String, VarValue)>,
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
