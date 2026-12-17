//! A wheel of the body ([`RigidWheel`]), with what reading it gives.

use super::{BeamSide, SuspensionLaw, WallFace};
use glam::Vec3;

#[derive(Debug, Clone)]
pub struct RigidWheel {
    /// The wheel's own turning (rad/s) and its state as OMSI keeps it:
    /// gripping (turning with the ground), slipping (spinning or skidding: the tyre passes on
    /// the sliding friction and the wheel turns by its own torques), locked (a brake that
    /// stopped it). `inertia_inv`: the axle's `achse_inertia_inv` (0.002 when not given).
    pub(crate) spin: f32,
    pub(crate) slipping: bool,
    pub(crate) locked: bool,
    pub(crate) inertia_inv: f32,
    /// Hub in the body frame (x right, y forward, z up, relative to the model origin) with
    /// the spring unloaded: the model's wheel centre when `Axle_Suspension` reads zero.
    pub(crate) attach: Vec3,
    /// How much farther out than the hub the strut's force acts (m, signed like `attach.x`).
    /// OMSI measures the spring's travel where the tyres stand - halfway between
    /// `achse_minwidth` and `achse_maxwidth`, (max + min) / 4 from the middle - but turns the
    /// body with the force at `achse_maxwidth` / 2.
    pub(crate) lever: f32,
    pub(crate) radius: f32,
    pub(crate) driven: bool,
    pub(crate) steered: bool,
    /// The wheel's steering angle this step (rad, positive to the right): every axle points
    /// at the turning centre on the `[rot_pnt_long]` line, atan((long - rot_pnt_long) x
    /// curvature), so an axle behind that line steers the other way.
    pub(crate) steer: f32,
    /// How much of the road's grip the tyre may take across while the tyres hold: unlimited
    /// for a tyre that rolls where it points; for a rigid or steerable axle of a section with
    /// steerable axles, a share growing with how far it points off the centre of the turn,
    /// whole from `SCRUB_FULL_ANGLE` on: it scrubs (`D-7`).
    pub(crate) hold_reach: f32,
    /// Spring rate (N/m), damper rate (N s/m) and the load the strut is built for (N).
    pub(crate) spring: f32,
    pub(crate) damper: f32,
    pub(crate) max_force: f32,
    /// `Axle_Springfactor_*`: air suspensions scale the spring with the bellows pressure.
    pub(crate) spring_factor: f32,
    /// Static load at rest (N), from the mass split over the axles.
    pub(crate) rest_load: f32,
    /// Current compression (m, positive = the wheel pushed up into the body) and its rate.
    pub(crate) compression: f32,
    pub(crate) compression_rate: f32,
    /// The compression at which the tyre would just touch the ground, last substep (None
    /// in the air or right after [`RigidBody::place`](crate::physics::RigidBody::place)).
    pub(crate) touch: Option<f32>,
    pub(crate) on_ground: bool,
    pub(crate) rotation_deg: f32,
    pub(crate) rpm: f32,
    /// Load on the tyre this step (N).
    pub(crate) load: f32,
    /// World height of the ground the tyre stands on this step (the surface under the hub
    /// or the edge it is climbing).
    pub(crate) ground_z: f64,
    /// `ground_z` came from the ground (not yet after [`RigidBody::place`](crate::physics::RigidBody::place)): steps up to
    /// [`CLIMB`](crate::physics::CLIMB) radii over it are ground, higher ones walls.
    pub(crate) ground_seen: bool,
    /// The ground byte of the last road face the wheel stood on (its texture's `[surface]`
    /// kind in the low five bits, `0x20` wets, `0x40` puddles): OMSI keeps it while the
    /// wheel is on the terrain or in the air, and starts from 0.
    pub(crate) surface: u8,
    /// The friction coefficient of the ground under the tyre (`C-5`): from its `surface` and
    /// the road's weather ([`RigidBody::set_road`](crate::physics::RigidBody::set_road)),
    /// or the body's one value ([`RigidBody::set_friction`](crate::physics::RigidBody::set_friction)).
    pub(crate) mu: f32,
    /// Faces the tyre is up against.
    pub(crate) walls: Vec<WallFace>,
    /// Horizontal push (N) of a step the tyre climbs or a wall it stands against.
    pub(crate) step_force: f32,
    /// The travel (m) an air or mixed spring stands at with its nominal pressure (`D-10`); 0 on
    /// any other side.
    pub(crate) design_travel: f32,
    /// `D-10` (0 under Classic, whose strut stands on the ground): the side's own mass (kg, half
    /// the axle's), its tyre's vertical stiffness (N/m) and damping (N s/m), and the body's speed
    /// along its up axis at the side the substep before (m/s).
    pub(crate) unsprung: f32,
    pub(crate) tyre_k: f32,
    pub(crate) tyre_c: f32,
    pub(crate) point_v_up: f32,
    /// `D-10`: the side's strut law, and its leaves' friction force (N) now.
    pub(crate) law: SuspensionLaw,
    pub(crate) leaf_friction: f32,
    /// `D-11`: what its beam axle gives the side's next step (None: a side of no beam).
    pub(crate) beam: Option<BeamSide>,
}

impl RigidWheel {
    /// Take on the motion of `old`, the same wheel of the body before it was made again from
    /// a changed file (`RigidBody::refit`): its spin and grip, steering, spring travel,
    /// ground and loads. Every field is named, without `..`: one added later does not build
    /// until it is said here whether it is the file's (this wheel's, `_`) or the motion's.
    pub(crate) fn carry_motion(&mut self, old: RigidWheel) {
        let RigidWheel {
            spin,
            slipping,
            locked,
            inertia_inv: _,
            attach: _,
            lever: _,
            radius: _,
            driven: _,
            steered: _,
            steer,
            hold_reach: _,
            spring: _,
            damper: _,
            max_force: _,
            spring_factor,
            rest_load: _,
            compression,
            compression_rate,
            touch,
            on_ground,
            rotation_deg,
            rpm,
            load,
            ground_z,
            ground_seen,
            surface,
            mu,
            walls,
            step_force,
            design_travel: _,
            unsprung: _,
            tyre_k: _,
            tyre_c: _,
            point_v_up,
            law: _,
            leaf_friction,
            // (made again from the wheels' travel and the file's beam at each substep's start)
            beam: _,
        } = old;
        self.spin = spin;
        self.slipping = slipping;
        self.locked = locked;
        self.steer = steer;
        self.spring_factor = spring_factor;
        self.compression = compression;
        self.compression_rate = compression_rate;
        self.touch = touch;
        self.on_ground = on_ground;
        self.rotation_deg = rotation_deg;
        self.rpm = rpm;
        self.load = load;
        self.ground_z = ground_z;
        self.ground_seen = ground_seen;
        self.surface = surface;
        self.mu = mu;
        self.walls = walls;
        self.step_force = step_force;
        self.point_v_up = point_v_up;
        self.leaf_friction = leaf_friction;
    }

    /// The hub in the body frame (x right, y forward, z up, relative to the model origin) with
    /// the spring unloaded.
    pub fn attach(&self) -> Vec3 {
        self.attach
    }

    /// The tyre radius (m).
    pub fn radius(&self) -> f32 {
        self.radius
    }

    /// Whether the wheel steers.
    pub fn steered(&self) -> bool {
        self.steered
    }

    /// The spring rate (N/m).
    pub fn spring(&self) -> f32 {
        self.spring
    }

    /// `Axle_Springfactor_*`: the spring's scale by the bellows pressure.
    pub fn spring_factor(&self) -> f32 {
        self.spring_factor
    }

    /// The static load at rest (N).
    pub fn rest_load(&self) -> f32 {
        self.rest_load
    }

    /// The compression (m, positive = the wheel pushed up into the body).
    pub fn compression(&self) -> f32 {
        self.compression
    }

    /// The compression's rate (m/s).
    pub fn compression_rate(&self) -> f32 {
        self.compression_rate
    }

    /// Whether the tyre stands on the ground.
    pub fn on_ground(&self) -> bool {
        self.on_ground
    }

    /// The load on the tyre this step (N).
    pub fn load(&self) -> f32 {
        self.load
    }

    /// The ground byte of the last road face the wheel stood on (see the field).
    pub fn surface(&self) -> u8 {
        self.surface
    }

    /// The `[surface]` kind of the last road face the wheel stood on.
    pub fn surface_kind(&self) -> u8 {
        self.surface & 0x1f
    }

    /// `Axle_SurfaceID`: [`RigidWheel::surface_kind`] as the scripts read it.
    pub fn surface_id(&self) -> f32 {
        f32::from(self.surface_kind())
    }

    /// The friction coefficient of the ground under the tyre.
    pub fn mu(&self) -> f32 {
        self.mu
    }

    /// The world height of the ground the tyre stands on this step.
    pub fn ground_z(&self) -> f64 {
        self.ground_z
    }

    /// The horizontal push (N) of a step the tyre climbs or a wall it stands against.
    pub fn step_force(&self) -> f32 {
        self.step_force
    }

    /// The wheel's own turning (rad/s).
    pub fn spin(&self) -> f32 {
        self.spin
    }

    /// Whether the wheel slips (spins or skids).
    pub fn slipping(&self) -> bool {
        self.slipping
    }

    /// Whether a brake stopped the wheel.
    pub fn locked(&self) -> bool {
        self.locked
    }

    /// Whether the wheel is driven.
    pub fn driven(&self) -> bool {
        self.driven
    }

    /// The wheel's steering angle this step (rad, positive to the right).
    pub fn steer(&self) -> f32 {
        self.steer
    }

    /// The compression at which the tyre would just touch the ground, last substep.
    pub fn touch(&self) -> Option<f32> {
        self.touch
    }

    /// Whether `ground_z` came from the ground (not yet after `RigidBody::place`).
    pub fn ground_seen(&self) -> bool {
        self.ground_seen
    }

    /// The wheel's revolutions per minute.
    pub fn rpm(&self) -> f32 {
        self.rpm
    }

    /// The wheel's turn about its axle (deg).
    pub fn rotation_deg(&self) -> f32 {
        self.rotation_deg
    }

    /// Sets the wheel's own turning (rad/s).
    pub fn set_spin(&mut self, spin: f32) {
        self.spin = spin;
    }

    /// Sets `Axle_Springfactor_*`, the spring's scale by the bellows pressure.
    pub fn set_spring_factor(&mut self, factor: f32) {
        self.spring_factor = factor;
    }

    /// The travel (m) an air or mixed spring stands at with its nominal pressure (`D-10`); 0 on
    /// any other side.
    pub fn design_travel(&self) -> f32 {
        self.design_travel
    }

    /// The side's own mass (kg) under Project Depot Physics (`D-10`); 0 under Classic.
    pub fn unsprung(&self) -> f32 {
        self.unsprung
    }

    /// The tyre's vertical stiffness (N/m) under Project Depot Physics (`D-10`); 0 under Classic.
    pub fn tyre_k(&self) -> f32 {
        self.tyre_k
    }

    /// The side's strut law (`D-10`); `Linear` under Classic.
    pub fn law(&self) -> SuspensionLaw {
        self.law
    }

    /// The faces the tyre is up against.
    pub fn walls(&self) -> &[WallFace] {
        &self.walls
    }
}
