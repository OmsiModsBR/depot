//! What the rest of the game hands a vehicle's physics and reads of it: the driver's
//! [`Controls`], the frame's [`VehicleMotion`], what moves the vehicle ([`Dynamics`]) and its
//! physics as it stands ([`PhysicsState`]).

use super::{KinematicModel, RigidBody};
use glam::Vec3;
use omsi_cfg::PhysicsMode;

/// The rules a vehicle's physics follows where OMSI Classic and Project Depot Physics differ
/// (spec 002). Decided when the vehicle appears and held by its [`RigidBody`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Engine {
    #[default]
    Classic,
    Depot,
}

impl From<PhysicsMode> for Engine {
    fn from(mode: PhysicsMode) -> Engine {
        match mode {
            PhysicsMode::Classic => Engine::Classic,
            PhysicsMode::Depot => Engine::Depot,
        }
    }
}

impl From<Engine> for PhysicsMode {
    fn from(engine: Engine) -> PhysicsMode {
        match engine {
            Engine::Classic => PhysicsMode::Classic,
            Engine::Depot => PhysicsMode::Depot,
        }
    }
}

/// The engine a body follows and what only that engine keeps of it between steps: the rules
/// themselves are in `implementation/engine.rs`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EngineState {
    /// OMSI Classic, with the file's own `[rot_pnt_long]` (m, not counted from `[cog]`): where
    /// it measures the lead's arm to a joint when it bends the section behind (`K-4`).
    Classic { file_rot_pnt_long: f32 },
    /// Project Depot Physics, with the yaw its tyres were asked for (`D-3`), each wheel's
    /// tyre (`D-8`, indexed like the body's wheels) and its rolling over (`D-12`).
    Depot {
        yaw: YawLag,
        tyres: Vec<TyreState>,
        rollover: Rollover,
    },
}

/// A body's rolling over under Project Depot Physics (`D-12`): how far its sides stand from its
/// centre of gravity, and whether it has tipped over and lies on one of them, its physics
/// stopped until it is placed again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rollover {
    pub(crate) reach: SideReach,
    pub(crate) tipped: bool,
}

/// How far (m) a body's left and right sides stand from its centre of gravity: the height its
/// centre of gravity lies at on either side (`D-12`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SideReach {
    pub(crate) left: f32,
    pub(crate) right: f32,
}

/// A wheel's tyre under Project Depot Physics (`D-8`): how many tyres its axle side has (2 for
/// twin tyres), whether its axle follows the steering wheel, and where it is in its rolling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TyreState {
    pub(crate) tyres: f32,
    pub(crate) steered: bool,
    pub(crate) contact: TyreContact,
}

/// Where a tyre of `D-8` is in its rolling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum TyreContact {
    /// Starting again (new, put down, landed, or the body back under the handover band): its
    /// slip angle starts from the kinematic one and a wheel that gripped rolls with the road.
    Fresh,
    /// Rolling over the band: what its last substep took and gave, and the road's speed under
    /// it then (m/s), which the wheel keeps up with.
    Rolling { trace: TyreTrace, road: f32 },
}

/// A tyre's inputs to the law of `D-8` in a substep and what it gave: its load (N), the road's
/// grip, its tyre count and steering, its speed along it (m/s), its longitudinal slip, its
/// slip angle lagged over the relaxation length (rad), its force along (`x`, N, forward) and
/// across (`y`, N, to its right), and whether it slides.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TyreTrace {
    pub load: f32,
    pub mu: f32,
    pub tyres: f32,
    pub steered: bool,
    pub v_x: f32,
    pub kappa: f32,
    pub slip_angle: f32,
    pub x: f32,
    pub y: f32,
    pub sliding: bool,
}

impl TyreState {
    /// A tyre of `tyres` tyres on an axle side that does (or does not) follow the steering wheel.
    pub(crate) fn new(tyres: f32, steered: bool) -> TyreState {
        TyreState {
            tyres,
            steered,
            contact: TyreContact::Fresh,
        }
    }

    /// Starts the tyre again (see [`TyreContact::Fresh`]).
    pub(crate) fn restart(&mut self) {
        self.contact = TyreContact::Fresh;
    }

    /// What the tyre took and gave in its last substep over the band (None while it starts
    /// again).
    pub(crate) fn trace(&self) -> Option<TyreTrace> {
        match self.contact {
            TyreContact::Rolling { trace, .. } => Some(trace),
            TyreContact::Fresh => None,
        }
    }
}

/// The yaw acceleration the body's turning asked of the tyres (rad/s², body z), smoothed over
/// the tyres' relaxation, and the yaw rate it was measured from (`D-3`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct YawLag {
    pub(crate) accel: f32,
    pub(crate) last_rate: f32,
}

impl EngineState {
    /// The state a new body of `engine` starts with; `file_rot_pnt_long` the `.bus` file's
    /// `[rot_pnt_long]` (m); `tyres` each wheel's tyre and `reach` its sides' reach, which only
    /// Project Depot Physics keeps.
    pub(crate) fn new(
        engine: Engine,
        file_rot_pnt_long: f32,
        tyres: impl Iterator<Item = TyreState>,
        reach: SideReach,
    ) -> EngineState {
        match engine {
            Engine::Classic => EngineState::Classic { file_rot_pnt_long },
            Engine::Depot => EngineState::Depot {
                yaw: YawLag::default(),
                tyres: tyres.collect(),
                rollover: Rollover {
                    reach,
                    tipped: false,
                },
            },
        }
    }

    /// The engine.
    pub(crate) fn engine(&self) -> Engine {
        match self {
            EngineState::Classic { .. } => Engine::Classic,
            EngineState::Depot { .. } => Engine::Depot,
        }
    }

    /// Forgets what the body's motion left behind (the body was put down anew, on its wheels).
    pub(crate) fn reset(&mut self) {
        if let EngineState::Depot {
            yaw,
            tyres,
            rollover,
        } = self
        {
            *yaw = YawLag::default();
            tyres.iter_mut().for_each(TyreState::restart);
            rollover.tipped = false;
        }
    }

    /// The body's rolling over (`D-12`), which only Project Depot Physics keeps.
    pub(crate) fn rollover(&self) -> Option<&Rollover> {
        match self {
            EngineState::Depot { rollover, .. } => Some(rollover),
            EngineState::Classic { .. } => None,
        }
    }
}

/// Driver inputs, all in `0..1` except steering in `-1..1` (positive = right).
#[derive(Debug, Clone, Copy, Default)]
pub struct Controls {
    pub throttle: f32,
    pub brake: f32,
    pub clutch: f32,
    pub steering: f32,
}

#[derive(Debug, Clone)]
pub struct WheelState {
    /// Longitudinal axle position (m, forward positive) and lateral offset (m, right positive).
    pub long: f32,
    pub lat: f32,
    pub radius: f32,
    pub driven: bool,
    pub rotation_deg: f32,
    pub rpm: f32,
    pub suspension: f32,
}

/// The vehicle's motion this frame, as the rest of the game reads it (the dashboard, the
/// sounds, the passengers, the network ...), whichever model moves the vehicle: its rigid
/// body, the kinematic model or the AI. Read-only outside the physics: it writes it once a
/// frame, together with the scripts' variables (see `VehicleInstance::motion`).
#[derive(Debug, Clone)]
pub struct VehicleMotion {
    /// Longitudinal speed, m/s (forward positive).
    pub speed: f32,
    /// The front wheels' steering angle, degrees, positive = right.
    pub steer_deg: f32,
    /// The body's acceleration (m/s², x right, y forward, z up) as its model has it: the
    /// rigid body's carries gravity, as an accelerometer reads it.
    pub accel: Vec3,
    /// What the scripts read as `A_Trans_*`: the acceleration without gravity.
    pub a_trans: Vec3,
    /// Per axle: (left, right) wheels.
    pub wheels: Vec<[WheelState; 2]>,
}

impl VehicleMotion {
    pub fn velocity_kmh(&self) -> f32 {
        self.speed * 3.6
    }
}

/// What moves a vehicle. (A simplified body for the AI is to come as a third kind.)
// (the rigid body unboxed: there is one a vehicle, and it moves out for its step and back
// every frame, which a box would allocate anew)
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum Dynamics {
    /// A rigid body on its wheels: the player's vehicle, and the one the launcher shows (see
    /// `crate::rigid`).
    Rigid(RigidBody),
    /// The kinematic model: the player's vehicle on rails, and the copies the AI and other
    /// games drive (their pose is set from outside, the model is not stepped).
    Kinematic(KinematicModel),
}

/// A vehicle's physics as it stands - what moves it, its motion and the driver's controls -
/// to be put back with `VehicleInstance::set_physics_state` (runs tried from the same start).
#[derive(Debug, Clone)]
pub struct PhysicsState {
    pub(crate) dynamics: Dynamics,
    pub(crate) motion: VehicleMotion,
    pub(crate) controls: Controls,
}
