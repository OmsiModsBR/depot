//! What the physics is about: the objects, their fields and what reading them gives. What they
//! do is in `implementation`, one module per domain.

mod beam_axle;
mod body;
mod ground;
mod impact;
mod kinematic;
pub(crate) mod params;
mod spec;
mod steering;
mod suspension;
mod train;
mod vehicle;
mod wheel;

pub use beam_axle::BeamAxle;
pub(crate) use beam_axle::BeamSide;
pub use body::{CoupledPart, Payload, RigidBody};
pub use ground::{Ground, GroundProbe, RoadWeather, WallFace};
pub use impact::Impact;
pub use kinematic::KinematicModel;
pub use spec::{AiSpec, AiWheelSpec, AxleSpec, PhysicsSpec, SteerAxle};
pub use steering::{SteerMode, SteerState};
pub use suspension::SuspensionLaw;
pub use train::{BodyInputs, Joint, JointKind};
pub use vehicle::TyreTrace;
pub use vehicle::{Controls, Dynamics, Engine, PhysicsState, VehicleMotion, WheelState};
pub(crate) use vehicle::{EngineState, Rollover, SideReach, TyreContact, TyreState};
pub use wheel::RigidWheel;
