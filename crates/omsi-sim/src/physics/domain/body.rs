//! The body ([`RigidBody`]) and the parts it tows ([`CoupledPart`]), with what reading them gives.

use super::{
    BeamAxle, Engine, EngineState, Impact, RigidWheel, RoadWeather, SteerAxle, SteerState,
};
use glam::{DVec3, Quat, Vec3};

/// A part towed behind the body (the rear section of an articulated bus). The parts follow
/// kinematically, so what acts on them along their length arrives at the joint: the drive
/// of a driven axle - the O530G/GL Facelift and the stock GN92 are pushers, whose front
/// sections roll free -, the brakes and rolling resistance, the weight on a grade and the
/// mass. The body takes the part of it along its own axis (cosine of the articulation
/// angle); the side part is what a pusher's joint damping and the rear section's tyres
/// hold. Handed on whole, it turned a pusher standing against its brakes round on the spot
/// and drove every bend into a jack-knife: the kinematic rear section has no tyres of its
/// own to resist it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoupledPart {
    /// The coupling on this body (body frame, relative to the model origin).
    pub point: Vec3,
    /// The direction of travel of the part hung on that coupling (world).
    pub dir: Vec3,
    /// Mass (kg).
    pub mass: f32,
    /// Driven wheels, their radius (m) and the static load on them (N): they pass on no
    /// more than friction times that load.
    pub driven_wheels: usize,
    pub radius: f32,
    pub driven_load: f32,
    /// What its brakes and its rolling resistance hold (N), and the static load on all its
    /// wheels (N).
    pub brake: f32,
    pub load: f32,
}

/// What a body carries (the people aboard a section): its mass and where that mass is
/// centred in the body.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Payload {
    /// Mass (kg).
    pub kg: f32,
    /// Where the mass is centred (m, right, forward, up from the model origin).
    pub centre: Vec3,
    /// How the mass spreads about `centre` along each axis: the sum of each part's mass times
    /// its squared distance from `centre` along x, y and z (kg m²). With the mass and the
    /// centre it gives the payload's share of the body's inertia.
    pub spread: Vec3,
}

#[derive(Debug, Clone)]
pub struct RigidBody {
    /// The rules the body follows where the engines differ (see [`Engine`]), and what only
    /// that engine keeps of the body.
    pub(crate) rules: EngineState,
    /// The mass the body moves with (kg): its own and what it carries (`payload`).
    pub(crate) mass: f32,
    /// The body's own mass (kg, the `.bus` file's `[mass]`) and the mass it carries (kg: the
    /// people aboard the section), which weighs on it as its own does.
    pub(crate) empty_mass: f32,
    pub(crate) payload: f32,
    /// Body-frame inertia (diagonal, kg m²) about the centre of gravity: the empty body's
    /// (`empty_inertia`, the file's `[momentofintertia]`) with the payload's where the engine
    /// says so (see [`RigidBody::set_payload`]).
    pub(crate) inertia: Vec3,
    pub(crate) empty_inertia: Vec3,
    /// Centre of gravity relative to the model origin (m): the empty body's (`empty_cog`, the
    /// file's `[cog]` and `[schwerpunkt]`), moved by the payload where the engine says so (see
    /// [`RigidBody::set_payload`]).
    pub(crate) cog: Vec3,
    pub(crate) empty_cog: Vec3,
    /// World position of the centre of gravity.
    pub(crate) position: DVec3,
    pub(crate) orientation: Quat,
    pub(crate) velocity: Vec3,
    /// Angular velocity in the body frame (rad/s).
    pub(crate) omega: Vec3,
    pub(crate) wheels: Vec<RigidWheel>,
    /// Axle index of each wheel (two per axle, left then right).
    pub(crate) wheel_axle: Vec<usize>,
    pub(crate) steer_deg: f32,
    /// The section's steerable axles and where each stands (`D-5`, `D-6`); none under OMSI
    /// Classic, nor on the leading section's front axle, which the driver steers.
    pub(crate) steer_axles: Vec<(SteerAxle, SteerState)>,
    /// The body leads its vehicle (see `RigidBody::lead`): the driver steers its front axle.
    pub(crate) leading: bool,
    /// The `C-6` turning line (`PhysicsSpec::turn_line`), which a section whose axles all
    /// steer turns about (`D-5`); `rot_pnt_long` is the line it turns about now.
    pub(crate) file_turn_line: f32,
    /// The curvature the steering asks for this step (1/m, positive to the right).
    pub(crate) kappa: f32,
    pub(crate) max_steer_deg: f32,
    /// The line the bus turns about (m forward of the model origin: `PhysicsSpec::turn_line`,
    /// a section behind a joint its own `[rot_pnt_long]`) and `[inv_min_turnradius]`, the
    /// curvature of the full lock.
    pub(crate) rot_pnt_long: f32,
    pub(crate) inv_min_turn_radius: f32,
    /// sqrt(sum of the springs / mass) (1/s): OMSI damps the body's pitch and roll by
    /// sin(x)/x a frame with x = 1.5 of it times the frame.
    pub(crate) body_freq: f32,
    /// `body_freq` with the body empty (the springs stay, the mass grows with the payload);
    /// OMSI Classic keeps it under any payload (`K-5`).
    pub(crate) empty_body_freq: f32,
    /// OMSI's two states of the tyres across: holding - the bus follows
    /// its wheels however quickly they are turned, as long as the bend asks no more than
    /// the grip of all its tyres and no wheel spins or locks - or sliding, each tyre giving
    /// at most its own grip until the sideways speed at every tyre is under 0.1 m/s again.
    pub(crate) holding: bool,
    /// The force (N) a joint pushed the body with across it over the last substep (to its
    /// right): the tyres take it besides the bend's pull while they hold.
    pub(crate) joint_across: f32,
    pub(crate) rolling_resistance: f32,
    /// Body-frame acceleration of the last step (m/s²), for `A_Trans_*`.
    pub(crate) accel_body: Vec3,
    pub(crate) friction: f32,
    /// The road's weather its tyres' grip was last worked out from ([`RigidBody::set_road`]);
    /// None while the body has one grip for all ([`RigidBody::set_friction`]).
    pub(crate) road: Option<RoadWeather>,
    /// Wheels a face stopped during the last step, one entry per wheel.
    pub(crate) wheel_impacts: Vec<Impact>,
    /// The parts coupled behind (see [`CoupledPart`]); `drive_torque` is shared by their
    /// driven wheels and the body's own.
    pub(crate) coupled: Vec<CoupledPart>,
    /// Obstacles (by id) the body was put down inside: left alone until it is out of them
    /// (a bus spawned in a shelter's or a depot hall's box was held there for good - every
    /// move towards the nearest side pushed it back in). `None` until the first collision
    /// check after `place`.
    pub(crate) spawned_inside: Option<Vec<i64>>,
    /// The faces a wheel cannot climb stop it (a platform's edge, a kerb too high for it).
    /// Off with the collisions with objects: the wheels then keep to the ground under them,
    /// as OMSI's do - its wheels know no faces - and a step nobody sees (a height profile
    /// over the drawn road, a helper object's collision box) is no invisible wall.
    pub(crate) wheel_walls: bool,
    /// The time the frames brought that no substep has run yet (s, less than a substep), and
    /// where the body stood a substep before the last: the body is shown that far between the
    /// two (see `RigidBody::shown_origin`), so that its motion on screen stays smooth while a
    /// frame runs one substep and the next two.
    pub(crate) unstepped: f32,
    /// `D-10`: the axles' mass (kg) and their share of the pitch and roll inertia (kg m²), which
    /// the body moves without along its up axis and in pitch and roll; 0 under Classic.
    pub(crate) axle_mass: f32,
    pub(crate) axle_inertia: Vec3,
    /// `D-11`: the beam axles of the body that carry its entries; none under Classic.
    pub(crate) beams: Vec<BeamAxle>,
    pub(crate) last_position: DVec3,
    pub(crate) last_orientation: Quat,
    /// `D-12`: how far (m) the body's left and right sides stand from its centre of gravity (the
    /// height it lies at on either side), and whether it has tipped over and lies there, its
    /// physics stopped until it is placed again.
    pub(crate) side_reach: [f32; 2],
    pub(crate) tipped: bool,
}

impl RigidBody {
    /// The rules the body follows where the engines differ.
    pub fn engine(&self) -> Engine {
        self.rules.engine()
    }

    /// The body's mass (kg): its own and its payload's.
    pub fn mass(&self) -> f32 {
        self.mass
    }

    /// The mass the body carries (kg, see [`RigidBody::set_payload`]).
    pub fn payload(&self) -> f32 {
        self.payload
    }

    /// The empty body's inertia (diagonal, kg m²): the file's.
    pub fn empty_inertia(&self) -> Vec3 {
        self.empty_inertia
    }

    /// The empty body's centre of gravity relative to the model origin (m): the file's.
    pub fn empty_cog(&self) -> Vec3 {
        self.empty_cog
    }

    /// The body's own frequency on its springs (1/s, see `body_freq`), with its payload.
    pub fn body_freq(&self) -> f32 {
        self.body_freq
    }

    /// The body-frame inertia (diagonal, kg m²).
    pub fn inertia(&self) -> Vec3 {
        self.inertia
    }

    /// The centre of gravity relative to the model origin (m).
    pub fn cog(&self) -> Vec3 {
        self.cog
    }

    /// The centre of gravity in the world.
    pub fn position(&self) -> DVec3 {
        self.position
    }

    /// The body's rotation, model frame to world.
    pub fn orientation(&self) -> Quat {
        self.orientation
    }

    /// The velocity of the centre of gravity (m/s, world).
    pub fn velocity(&self) -> Vec3 {
        self.velocity
    }

    /// The angular velocity (rad/s, body frame).
    pub fn omega(&self) -> Vec3 {
        self.omega
    }

    /// The body-frame acceleration of the last step (m/s²), for `A_Trans_*`.
    pub fn accel_body(&self) -> Vec3 {
        self.accel_body
    }

    /// The wheels, two per axle (left then right).
    pub fn wheels(&self) -> &[RigidWheel] {
        &self.wheels
    }

    /// The wheel of the axle `axle` (in the vehicle file's order) on `side`: 0 left,
    /// 1 right. Whoever wants one wheel asks here and not by its place in
    /// [`RigidBody::wheels`].
    pub fn wheel(&self, axle: usize, side: usize) -> Option<&RigidWheel> {
        if side > 1 {
            return None;
        }
        self.wheels.get(axle * 2 + side)
    }

    /// The wheels a face stopped during the last step.
    pub fn wheel_impacts(&self) -> &[Impact] {
        &self.wheel_impacts
    }

    /// The steering angle (deg).
    pub fn steer_deg(&self) -> f32 {
        self.steer_deg
    }

    /// The steering lock of the front wheels (deg).
    pub fn max_steer_deg(&self) -> f32 {
        self.max_steer_deg
    }

    /// The curvature the steering asks for this step (1/m, positive to the right).
    pub fn kappa(&self) -> f32 {
        self.kappa
    }

    /// Whether the body has tipped over and lies on its side, its physics stopped (`D-12`).
    pub fn tipped(&self) -> bool {
        self.tipped
    }

    /// Whether the tyres hold across (OMSI's holding state) rather than slide.
    pub fn holding(&self) -> bool {
        self.holding
    }

    /// The rolling resistance (N).
    pub fn rolling_resistance(&self) -> f32 {
        self.rolling_resistance
    }

    /// The grip of the road under the body: the one value of its tyres, or their mean.
    pub fn friction(&self) -> f32 {
        self.friction
    }

    /// The parts coupled behind.
    pub fn coupled(&self) -> &[CoupledPart] {
        &self.coupled
    }

    /// The obstacles (by id) the body was put down inside, `None` until the first collision check after `place`.
    pub fn spawned_inside(&self) -> Option<&[i64]> {
        self.spawned_inside.as_deref()
    }

    /// Sets one grip for every tyre of the body, whatever it stands on.
    pub fn set_friction(&mut self, friction: f32) {
        self.friction = friction;
        for w in self.wheels.iter_mut() {
            w.mu = friction;
        }
        self.road = None;
    }

    /// The road's weather the tyres' grip was last worked out from, if it was.
    pub fn road(&self) -> Option<RoadWeather> {
        self.road
    }
}

/// What the tests set on a body, built only with the `test-support` feature.
#[cfg(feature = "test-support")]
impl RigidBody {
    /// The wheels, to set what a test changes on them (see the setters of
    /// [`RigidWheel`]).
    pub fn wheels_mut(&mut self) -> &mut [RigidWheel] {
        &mut self.wheels
    }

    /// Sets the velocity of the centre of gravity (m/s, world).
    pub fn set_velocity(&mut self, v: Vec3) {
        self.velocity = v;
    }

    /// Sets the angular velocity (rad/s, body frame).
    pub fn set_omega(&mut self, omega: Vec3) {
        self.omega = omega;
    }

    /// The trailers' parts towed by the body, to change their brakes.
    pub fn coupled_mut(&mut self) -> &mut Vec<CoupledPart> {
        &mut self.coupled
    }

    /// Sets the body's own mass (kg); it carries its payload on top.
    pub fn set_mass(&mut self, mass: f32) {
        self.empty_mass = mass;
        self.mass = mass + self.payload;
    }
}
