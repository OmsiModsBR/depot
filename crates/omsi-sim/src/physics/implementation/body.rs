//! The body: its mass, inertia and pose built from the `.bus` file ([`RigidBody`]), the parts
//! it tows ([`CoupledPart`]), and its motion over a substep (semi-implicit Euler) with OMSI's
//! damping of pitch and roll ([`body_damping`]).

use super::depot;
use super::surface::surface_grip;
use super::train::step_train;
use super::tyre::Substep;
use crate::collision::Obb;
use crate::physics::domain::params::{
    BODY_DAMPING, BUMP, DRY_GRIP, GRAVITY, INERTIA_FLOOR_SHARE, OMSI_FRAME, SUBSTEP_DT, TIP_OVER,
};
use crate::physics::domain::{
    BodyInputs, Engine, EngineState, Ground, GroundProbe, Payload, PhysicsSpec, RigidBody,
    RigidWheel, RoadWeather, SteerState, SuspensionLaw, TyreState, TyreTrace,
};
use glam::{DVec3, Quat, Vec3};
use omsi_vehicle::Vehicle;

/// What is left of the body's pitch and roll rate after `dt` seconds of OMSI's damping.
pub fn body_damping(body_freq: f32, dt: f32) -> f32 {
    let x0 = BODY_DAMPING * body_freq * OMSI_FRAME;
    if x0 <= 1e-6 || dt <= 0.0 {
        return 1.0;
    }
    (x0.sin() / x0).clamp(0.1, 1.0).powf(dt / OMSI_FRAME)
}

impl RigidBody {
    /// What the tyre law of `D-8` took and gave for wheel `wheel`'s tyre in its last substep
    /// over the handover band (for the physics log; None under OMSI Classic, under the band, or
    /// with the wheel in the air).
    pub fn tyre_trace(&self, wheel: usize) -> Option<TyreTrace> {
        self.rules.tyre_trace(wheel)
    }

    /// `hub_heights[a]`: unloaded hub height of axle `a` above the model origin; the tyre
    /// radius when not given. The player's vehicle gives none: OMSI's springs stand on the
    /// model origin's plane, whatever the model's wheels look like.
    pub fn from_definition(def: &Vehicle, hub_heights: &[Option<f32>]) -> RigidBody {
        RigidBody::for_engine(def, hub_heights, Engine::Classic)
    }

    /// [`RigidBody::from_definition`] under the rules of `engine`, which the body keeps.
    pub fn for_engine(def: &Vehicle, hub_heights: &[Option<f32>], engine: Engine) -> RigidBody {
        let spec = PhysicsSpec::for_engine(def, engine);
        let mass = spec.mass_kg;
        let mut wheels = Vec::new();
        let mut wheel_axle = Vec::new();
        for (ai, a) in spec.axles.iter().enumerate() {
            let r = a.radius;
            let z = hub_heights.get(ai).copied().flatten().unwrap_or(r);
            for side in [-1.0f32, 1.0] {
                wheels.push(RigidWheel {
                    spin: 0.0,
                    slipping: false,
                    locked: false,
                    inertia_inv: a.inertia_inv,
                    attach: Vec3::new(side * a.track, a.long, z),
                    lever: side * (a.outer - a.track),
                    radius: r,
                    driven: a.driven,
                    steered: (a.long - spec.front_long).abs() < 0.01,
                    steer: 0.0,
                    hold_reach: f32::INFINITY,
                    spring: a.spring,
                    damper: a.damper,
                    max_force: a.max_force,
                    spring_factor: 1.0,
                    rest_load: 0.0,
                    compression: 0.0,
                    compression_rate: 0.0,
                    touch: None,
                    on_ground: true,
                    rotation_deg: 0.0,
                    rpm: 0.0,
                    load: 0.0,
                    ground_z: 0.0,
                    ground_seen: false,
                    surface: 0,
                    mu: DRY_GRIP,
                    walls: Vec::new(),
                    step_force: 0.0,
                    design_travel: 0.0,
                    unsprung: 0.0,
                    tyre_k: 0.0,
                    tyre_c: 0.0,
                    point_v_up: 0.0,
                    law: SuspensionLaw::Linear,
                    leaf_friction: 0.0,
                    beam: None,
                });
                wheel_axle.push(ai);
            }
        }
        for (w, a) in wheels.iter_mut().zip(&wheel_axle) {
            w.rest_load = spec.rest_loads.get(*a).copied().unwrap_or(0.0);
        }
        let mut body = RigidBody {
            rules: EngineState::new(
                engine,
                spec.rot_pnt_long,
                wheels.iter().zip(&wheel_axle).map(|(w, &a)| {
                    let tyres = def.axles.get(a).map_or(1.0, |x| {
                        depot::tyre::tyres_per_side(x.max_width, x.min_width)
                    });
                    TyreState::new(tyres, w.steered)
                }),
                depot::rollover::side_reach(
                    def,
                    spec.cog,
                    spec.axles.iter().map(|a| a.outer).fold(0.0, f32::max),
                ),
            ),
            mass,
            empty_mass: mass,
            payload: 0.0,
            inertia: spec.inertia,
            empty_inertia: spec.inertia,
            cog: spec.cog,
            empty_cog: spec.cog,
            position: DVec3::ZERO,
            orientation: Quat::IDENTITY,
            velocity: Vec3::ZERO,
            omega: Vec3::ZERO,
            wheels,
            wheel_axle,
            steer_deg: 0.0,
            steer_axles: spec
                .steer_axles
                .iter()
                .map(|s| (*s, SteerState::default()))
                .collect(),
            leading: false,
            file_turn_line: spec.turn_line,
            kappa: 0.0,
            max_steer_deg: spec.max_steer_deg,
            rot_pnt_long: spec.turn_line,
            inv_min_turn_radius: spec.inv_min_turn_radius,
            body_freq: spec.body_freq,
            empty_body_freq: spec.body_freq,
            holding: true,
            joint_across: 0.0,
            rolling_resistance: spec.rolling_resistance,
            accel_body: Vec3::ZERO,
            friction: DRY_GRIP,
            road: None,
            wheel_impacts: Vec::new(),
            coupled: Vec::new(),
            spawned_inside: None,
            wheel_walls: true,
            unstepped: 0.0,
            last_position: DVec3::ZERO,
            last_orientation: Quat::IDENTITY,
            axle_mass: 0.0,
            axle_inertia: Vec3::ZERO,
            beams: Vec::new(),
        };
        engine.fit_axles(&mut body, def);
        body
    }

    /// The body leads its vehicle: its front axle is the driver's, so a steerable axle
    /// declared there is left out (spec 004; reported when the vehicle appears,
    /// `resolve_physics_mode`).
    pub fn lead(&mut self) {
        self.leading = true;
        let wheels = &self.wheels;
        let axles = &self.wheel_axle;
        self.steer_axles.retain(|(s, _)| {
            !axles
                .iter()
                .zip(wheels)
                .any(|(a, w)| *a == s.axle && w.steered)
        });
        let rest = self.wheel_axle.iter().step_by(2).count().saturating_sub(1);
        if !self.steer_axles.is_empty() && self.steer_axles.len() == rest {
            log::info!(
                "every axle but the front one steers: while they do, the bus turns about its [rot_pnt_long] line"
            );
        }
    }

    /// Place the body at rest with its wheels on the ground plane at `origin.z`: heading
    /// `heading_deg`, springs already carrying the load (no drop and bounce at the start).
    pub fn place(&mut self, origin: DVec3, heading_deg: f64) {
        self.orientation = Quat::from_rotation_z((-heading_deg).to_radians() as f32);
        let origin = origin + DVec3::Z * self.rest_sag() as f64;
        self.position = origin + self.orientation.mul_vec3(self.cog).as_dvec3();
        self.velocity = Vec3::ZERO;
        self.omega = Vec3::ZERO;
        self.rules.reset();
        self.spawned_inside = None;
        self.unstepped = 0.0;
        (self.last_position, self.last_orientation) = (self.position, self.orientation);
        for w in self.wheels.iter_mut() {
            w.compression = w.rest_compression().min(BUMP);
            w.compression_rate = 0.0;
            w.touch = None;
            w.point_v_up = 0.0;
            w.leaf_friction = 0.0;
        }
        for beam in self.beams.iter_mut() {
            beam.lateral = 0.0;
        }
        // standing: the ground holds the body up against gravity
        self.accel_body = Vec3::new(0.0, 0.0, GRAVITY);
        for w in self.wheels.iter_mut() {
            w.ground_seen = false;
            w.walls.clear();
        }
    }

    /// The body made again from `def` (the developer mode gave a value of its file another
    /// one) where it stands and as it moves. What the file gives is the new file's: mass,
    /// inertia, centre of gravity, the axles' places, springs, dampers and wheels, the
    /// turning line. The motion is the body's own: the model origin stays where it is, with
    /// the heading, tilt and speeds, and each wheel keeps its spin, spring travel and ground.
    /// The payload's mass stays on (where it sits is the next `set_payload`'s, a frame on).
    /// False, with the body untouched, when `def` gives it another number of wheels or a
    /// body the physics cannot step (a mass, inertia, centre, wheel place or radius that is
    /// not a finite number, or whose inverse is not).
    pub fn refit(&mut self, def: &Vehicle) -> bool {
        let fresh = RigidBody::for_engine(def, &[], self.engine());
        if fresh.wheels.len() != self.wheels.len() || !fresh.can_step() {
            return false;
        }
        let old = std::mem::replace(self, fresh);
        // Every field of the old body is named here, without `..`: one added to the body
        // later does not build until it is said here whether it is the file's (the new
        // body's, `_`) or the motion's (carried over).
        let RigidBody {
            rules,
            mass: _,
            empty_mass: _,
            payload,
            inertia: _,
            empty_inertia: _,
            cog,
            empty_cog: _,
            position,
            orientation,
            velocity,
            omega,
            wheels,
            wheel_axle: _,
            steer_deg,
            steer_axles,
            leading,
            file_turn_line: _,
            kappa,
            max_steer_deg: _,
            rot_pnt_long: _,
            inv_min_turn_radius: _,
            body_freq: _,
            empty_body_freq: _,
            holding,
            joint_across,
            rolling_resistance: _,
            accel_body,
            friction,
            road,
            wheel_impacts,
            coupled,
            spawned_inside,
            wheel_walls,
            unstepped,
            axle_mass: _,
            axle_inertia: _,
            beams,
            last_position,
            last_orientation,
        } = old;
        if leading {
            self.lead();
        }
        // (the engine's own state: Project Depot Physics' yaw lag, each tyre's rolling and
        // whether the body lies tipped over; a tyre's count and steering and the sides' reach
        // are the file's)
        if let (
            EngineState::Depot {
                yaw,
                tyres,
                rollover,
            },
            EngineState::Depot {
                yaw: new_yaw,
                tyres: new_tyres,
                rollover: new_rollover,
            },
        ) = (rules, &mut self.rules)
        {
            *new_yaw = yaw;
            new_rollover.tipped = rollover.tipped;
            for (new, old) in new_tyres.iter_mut().zip(tyres) {
                new.contact = old.contact;
            }
        }
        // (the motion as it is, then the centre moved to the new `[cog]`: the new centre is
        // where the body's point at it is, moving as that point moves)
        let new_cog = self.cog;
        self.cog = cog;
        self.position = position;
        self.orientation = orientation;
        self.velocity = velocity;
        self.omega = omega;
        self.last_position = last_position;
        self.last_orientation = last_orientation;
        self.move_cog(new_cog);
        self.unstepped = unstepped;
        self.steer_deg = steer_deg;
        self.kappa = kappa;
        self.holding = holding;
        self.joint_across = joint_across;
        self.accel_body = accel_body;
        self.friction = friction;
        self.road = road;
        self.wheel_walls = wheel_walls;
        self.spawned_inside = spawned_inside;
        self.wheel_impacts = wheel_impacts;
        self.coupled = coupled;
        for (new, old) in self.wheels.iter_mut().zip(wheels) {
            new.carry_motion(old);
        }
        // (a beam axle the file still has on the same sides keeps the side force of the
        // substep before; what it is made of is the file's)
        for beam in self.beams.iter_mut() {
            if let Some(old) = beams.iter().find(|b| b.sides == beam.sides) {
                beam.lateral = old.lateral;
            }
        }
        // (a steering axle the file still has keeps its angle and mode)
        for (axle, state) in self.steer_axles.iter_mut() {
            if let Some((_, old)) = steer_axles.iter().find(|(a, _)| a.axle == axle.axle) {
                *state = *old;
            }
        }
        if payload > 0.0 {
            let centre = self.empty_cog;
            self.set_payload(Payload {
                kg: payload,
                centre,
                spread: Vec3::ZERO,
            });
        }
        true
    }

    /// The body's numbers are ones the physics can step: finite, with finite inverses.
    fn can_step(&self) -> bool {
        let finite = |v: f32| v.is_finite() && (1.0 / v).is_finite();
        let vec = |v: Vec3| v.is_finite();
        finite(self.mass)
            && finite(self.inertia.x)
            && finite(self.inertia.y)
            && finite(self.inertia.z)
            && vec(self.cog)
            && self.rot_pnt_long.is_finite()
            && self.inv_min_turn_radius.is_finite()
            && self.wheels.iter().all(|w| {
                finite(w.radius)
                    && vec(w.attach)
                    && w.lever.is_finite()
                    && w.spring.is_finite()
                    && w.damper.is_finite()
                    && w.max_force.is_finite()
                    && w.rest_load.is_finite()
            })
    }

    /// Each tyre's grip from the ground it last stood on and the road's weather `road` (`C-5`,
    /// [`surface_grip`]); the body's own value, for the parts coupled behind it, is the mean of
    /// its tyres'.
    pub fn set_road(&mut self, road: &RoadWeather) {
        for w in self.wheels.iter_mut() {
            w.mu = surface_grip(w.surface, road);
        }
        if !self.wheels.is_empty() {
            self.friction =
                self.wheels.iter().map(|w| w.mu).sum::<f32>() / self.wheels.len() as f32;
        }
        self.road = Some(*road);
    }

    /// The ground byte under each wheel that found the ground this step: the road face at
    /// the height it found under the wheel's point on the model's origin plane (where the
    /// spring measures, see `suspension`). A wheel on the terrain, or with nothing under it,
    /// keeps the byte it had, as OMSI's wheels do.
    pub fn read_surfaces(&mut self, ground: &dyn Ground) {
        let (rot, position, cog) = (self.orientation, self.position, self.cog);
        for w in self.wheels.iter_mut().filter(|w| w.touch.is_some()) {
            let at = position
                + rot
                    .mul_vec3(Vec3::new(w.attach.x, w.attach.y, 0.0) - cog)
                    .as_dvec3();
            if let Some(kind) = ground.surface(at.x, at.y, w.ground_z) {
                w.surface = kind;
            }
        }
    }

    /// What the body carries (the people aboard): its mass weighs on the body as the body's own
    /// mass does - in the gravity on the springs and the tyres' grip, and in what it takes to
    /// speed it up, brake it and turn it. The body's pitch and roll damping (`body_freq`) stays
    /// the empty body's under Classic (`K-5`); under Depot it follows the heavier body on the
    /// same springs. Where the payload sits moves the centre of
    /// gravity and adds to the inertia by the engine's rule (`loaded_body`: Classic keeps
    /// `[cog]` and `[momentofintertia]`, Depot sums the people into the body); the model
    /// origin stays where it is and the body keeps its motion.
    pub fn set_payload(&mut self, load: Payload) {
        let kg = if load.kg.is_finite() {
            load.kg.max(0.0)
        } else {
            0.0
        };
        let load = Payload { kg, ..load };
        self.payload = kg;
        self.mass = self.empty_mass + kg;
        let engine = self.engine();
        self.body_freq = engine.loaded_body_freq(self.empty_body_freq, self.empty_mass, self.mass);
        let (cog, inertia) =
            engine.loaded_body((self.empty_cog, self.empty_mass, self.empty_inertia), load);
        self.inertia = inertia;
        self.move_cog(cog);
        if self.axle_mass > 0.0 {
            // (`D-10`: the axles' share of pitch and roll about the new centre)
            self.axle_inertia = super::depot::suspension::axle_inertia(self);
        }
    }

    /// Puts the centre of gravity at `cog` (body frame) with the model origin and the motion
    /// of every point of the body unchanged: the new centre is where the body's point at
    /// `cog` is, moving as that point moves.
    fn move_cog(&mut self, cog: Vec3) {
        let shift = cog - self.cog;
        if shift == Vec3::ZERO {
            return;
        }
        let along = self.orientation.mul_vec3(shift);
        self.position += along.as_dvec3();
        self.velocity += self.orientation.mul_vec3(self.omega).cross(along);
        self.last_position += self.last_orientation.mul_vec3(shift).as_dvec3();
        self.cog = cog;
    }

    /// Model origin (the point the renderer places) in the world.
    pub fn origin(&self) -> DVec3 {
        self.position - self.orientation.mul_vec3(self.cog).as_dvec3()
    }

    /// Heading (deg, clockwise from north), pitch and bank (deg) of the body.
    pub fn heading_pitch_bank(&self) -> (f64, f32, f32) {
        let f = self.orientation.mul_vec3(Vec3::Y);
        let r = self.orientation.mul_vec3(Vec3::X);
        let heading = (f.x.atan2(f.y) as f64).to_degrees().rem_euclid(360.0);
        let pitch = f.z.clamp(-1.0, 1.0).asin().to_degrees();
        let bank = (-r.z).clamp(-1.0, 1.0).asin().to_degrees();
        (heading, pitch, bank)
    }

    /// The steering angle of wheel `i`'s axle (rad, positive to the right): the angle at the
    /// middle of the axle, atan((long - rot_pnt_long) x curvature), the same for its left and
    /// right wheel. That is what OMSI hands the scripts as `Axle_Steering_<n>_L` and
    /// `_R` alike (both variables get the same value) -
    /// the tyres' own angles (Ackermann, `RigidWheel::steer`) made the steering
    /// wheel of the cab, which turns with `Axle_Steering_0_L`, go further to the left than
    /// to the right (#953, #1073).
    pub fn axle_steer(&self, i: usize) -> f32 {
        if self.steers_axles() {
            return depot::steering::axle_angle(self, i);
        }
        let Some(w) = self.wheels.get(i) else {
            return 0.0;
        };
        ((w.attach.y - self.rot_pnt_long) * self.kappa).atan()
    }

    /// The body steers its own axles (`Engine::steers_axles`).
    pub(super) fn steers_axles(&self) -> bool {
        self.engine().steers_axles(self)
    }

    /// The curvature (1/m) the driver's steering `s` (−1..1) asks for: `s` times the full lock
    /// (`C-6`, `D-5`).
    pub(super) fn steering_kappa(&self, s: f32) -> f32 {
        let s = s.clamp(-1.0, 1.0);
        if self.steers_axles() {
            s * depot::steering::body_full_lock(self)
        } else {
            s * self.inv_min_turn_radius
        }
    }

    /// Forward speed (m/s) in the body frame.
    pub fn forward_speed(&self) -> f32 {
        self.velocity.dot(self.orientation.mul_vec3(Vec3::Y))
    }

    /// The grade of the road under the body, in percent, positive where the front stands
    /// higher: the rise of the ground from the rearmost to the frontmost axle with a tyre on
    /// it, over the run between them. It is the road's and not the body's pitch, so braking
    /// or a load does not change it. None while fewer than two axles stand on the ground.
    pub fn road_grade(&self) -> Option<f32> {
        // (each axle: where it stands along the body, and the mean height of the ground
        // under its tyres that touch it)
        let axles: Vec<(f32, f64)> = self
            .wheels
            .chunks(2)
            .filter_map(|pair| {
                let down: Vec<f64> = pair
                    .iter()
                    .filter(|w| w.on_ground && w.ground_seen)
                    .map(|w| w.ground_z)
                    .collect();
                (!down.is_empty()).then(|| {
                    (
                        pair[0].attach.y,
                        down.iter().sum::<f64>() / down.len() as f64,
                    )
                })
            })
            .collect();
        let rear = axles.iter().min_by(|a, b| a.0.total_cmp(&b.0))?;
        let front = axles.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        let length = front.0 - rear.0;
        let rise = (front.1 - rear.1) as f32;
        // (one axle on the ground, or two at the same place, has no run to measure a slope on)
        if length < 0.5 || rise.abs() >= length {
            return None;
        }
        Some(rise / (length * length - rise * rise).sqrt() * 100.0)
    }

    /// Whether the body skids: its tyres slide across the road (they let go of it, see
    /// [`holding`](Self::holding)), or a tyre on the ground spins or is locked by its brake.
    pub fn skidding(&self) -> bool {
        !self.holding || self.wheels.iter().any(|w| w.on_ground && w.slipping)
    }

    pub fn kinetic_energy(&self) -> f32 {
        0.5 * self.mass * self.velocity.length_squared()
            + 0.5 * (self.inertia * self.omega * self.omega).element_sum()
    }

    /// Inverse of the effective mass the body shows along world direction `n` at world
    /// offset `r` from its centre of gravity.
    pub(crate) fn inv_mass_at(&self, r: Vec3, n: Vec3) -> f32 {
        let inv = self.orientation.inverse();
        let (rb, nb) = (inv.mul_vec3(r), inv.mul_vec3(n));
        let w = rb.cross(nb) / self.inertia;
        1.0 / self.mass + w.cross(rb).dot(nb)
    }

    /// Apply the world impulse `p` at world offset `r` from the centre of gravity.
    pub(super) fn apply_impulse(&mut self, r: Vec3, p: Vec3) {
        let inv = self.orientation.inverse();
        self.velocity += p / self.mass;
        self.omega += inv.mul_vec3(r).cross(inv.mul_vec3(p)) / self.inertia;
    }

    /// The body's `[boundingbox]` in the world: its footprint turned with the heading, its
    /// height range over all eight corners (a pitched bus reaches lower at one end).
    pub fn body_box(&self, bb: [f32; 6]) -> Obb {
        let (heading, _, _) = self.heading_pitch_bank();
        let origin = self.origin();
        let mut o = Obb::from_box(bb, origin, heading);
        let centre = origin
            + self
                .orientation
                .mul_vec3(Vec3::new(bb[3], bb[4], bb[5]))
                .as_dvec3();
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for sx in [-0.5f32, 0.5] {
            for sy in [-0.5f32, 0.5] {
                for sz in [-0.5f32, 0.5] {
                    let z = centre.z
                        + self
                            .orientation
                            .mul_vec3(Vec3::new(bb[0] * sx, bb[1] * sy, bb[2] * sz))
                            .z as f64;
                    lo = lo.min(z);
                    hi = hi.max(z);
                }
            }
        }
        o.z0 = lo;
        o.z1 = hi;
        o
    }

    /// The body's `[boundingbox]` as it stands, turned, pitched and banked, grown by
    /// `margin` on every side.
    pub fn body_solid(&self, bb: [f32; 6], margin: f32) -> crate::collision::Box3 {
        let r = self.orientation;
        let centre = self.origin() + r.mul_vec3(Vec3::new(bb[3], bb[4], bb[5])).as_dvec3();
        crate::collision::Box3 {
            center: centre,
            axes: [
                r.mul_vec3(Vec3::X).as_dvec3(),
                r.mul_vec3(Vec3::Y).as_dvec3(),
                r.mul_vec3(Vec3::Z).as_dvec3(),
            ],
            half: (Vec3::new(bb[0], bb[1], bb[2]) * 0.5 + Vec3::splat(margin)).as_dvec3(),
        }
    }

    /// One step. `drive_torque` (N m at the driven wheels, from `M_Wheel`), `brake` per
    /// wheel (N), `steer` −1..1, `probe(x, y, z_top)` the ground at a point: a train of one
    /// body (see [`step_train`]).
    pub fn step(
        &mut self,
        dt: f32,
        drive_torque: f32,
        brake: &[f32],
        steer: f32,
        probe: &dyn Fn(f64, f64, f64) -> GroundProbe,
    ) {
        step_train(
            std::slice::from_mut(self),
            &[],
            dt,
            drive_torque,
            &[BodyInputs {
                brake,
                steer: Some(steer),
                air: true,
            }],
            probe,
        );
    }

    /// The start of a substep: the body turns on curvature `kappa` (1/m, positive to the right),
    /// set by the steering or, for a section behind a joint (`follower`), by the joint's bend;
    /// `lead_full_lock` is the leading section's full-lock curvature, which the steerable axles
    /// of a section behind a joint measure that bend against (`D-6`).
    pub(super) fn steer_to(&mut self, kappa: f32, follower: bool, lead_full_lock: f32) {
        // The steering sets the curvature the bus turns on (`steer` 1 = the full lock of
        // `[inv_min_turnradius]`) and every axle points at the centre of that turn on the
        // `[rot_pnt_long]` line, as OMSI does it. How fast the curvature may change is the
        // input's business (keys, mouse, wheel), not the axle's: the old fixed rate here
        // lagged every mouse and controller movement by up to 0.4 s.
        // (a section with steerable axles: `D-5` to `D-7`, its axles in the basic mode following
        // the steering, or behind a joint the joint's bend over the leading section's full lock)
        if self.steers_axles() {
            let lead = follower.then_some(lead_full_lock);
            return depot::steering::steer_to(self, kappa, lead);
        }
        self.kappa = kappa;
        let front = self
            .wheels
            .iter()
            .map(|w| w.attach.y)
            .fold(f32::MIN, f32::max);
        for w in self.wheels.iter_mut() {
            // a section behind a joint: its axles show the bend (`axle_steer`), its tyres stay
            // square to the body (`C-9`)
            if follower {
                w.steer = 0.0;
                w.steered = false;
                continue;
            }
            // each tyre square to the line from the centre of the turn to itself - the inner
            // one turned further than the outer (Ackermann). With both at the axle's angle the
            // tyres of an axle pulled against each other through the side constraint: the
            // scrub ate the drive, 60 % steering left a twentieth of the push and full lock
            // none ("the engine revs but the bus gets slower the more I steer")
            let across = (1.0 - w.attach.x * kappa).max(0.2);
            w.steer = ((w.attach.y - self.rot_pnt_long) * kappa / across).atan();
            w.steered = w.steer != 0.0;
        }
        self.steer_deg = ((front - self.rot_pnt_long) * kappa).atan().to_degrees();
    }

    /// The body moved on by the substep under what acts on it.
    pub(super) fn integrate(&mut self, s: &Substep, h: f32, accel_sum: &mut Vec3) {
        (self.last_position, self.last_orientation) = (self.position, self.orientation);
        let (rot, body_fwd, towed, force, torque) = (s.rot, s.body_fwd, s.towed, s.force, s.torque);
        let acc = if self.axle_mass > 0.0 {
            // (`D-10`: along its up axis the body moves without its axles, whose weight the
            // tyres carry (taken off in `wheel_contacts`); along and across the road, with them)
            let up = rot.mul_vec3(Vec3::Z);
            let f_up = force.dot(up);
            let flat = force - up * f_up;
            let along = flat.dot(body_fwd);
            (flat - body_fwd * along) / self.mass
                + body_fwd * (along / (self.mass + towed))
                + up * (f_up / (self.mass - self.axle_mass))
        } else {
            let along = force.dot(body_fwd);
            (force - body_fwd * along) / self.mass + body_fwd * (along / (self.mass + towed))
        };
        *accel_sum += rot.inverse().mul_vec3(acc - Vec3::new(0.0, 0.0, -GRAVITY));
        self.velocity += acc * h;
        self.position += (self.velocity * h).as_dvec3();
        let inertia = self.sprung_inertia();
        let iw = inertia * self.omega;
        let omega_dot = (torque - self.omega.cross(iw)) / inertia;
        self.omega += omega_dot * h;
        let dq = Quat::from_scaled_axis(rot.mul_vec3(self.omega) * h);
        self.orientation = (dq * rot).normalize();
    }

    /// The inertia the body turns with: under `D-10` the axles' share is taken out of pitch and
    /// roll (at least `INERTIA_FLOOR_SHARE` of it kept); yaw keeps it, the axles turn with the
    /// body.
    pub(crate) fn sprung_inertia(&self) -> Vec3 {
        if self.axle_mass <= 0.0 {
            return self.inertia;
        }
        let floor = self.inertia * INERTIA_FLOOR_SHARE;
        Vec3::new(
            (self.inertia.x - self.axle_inertia.x).max(floor.x),
            (self.inertia.y - self.axle_inertia.y).max(floor.y),
            self.inertia.z,
        )
    }

    /// The end of a substep: OMSI's damping of pitch and roll over it, and the safety net
    /// against tipping over (Project Depot Physics: the body has tipped over, `D-12`).
    pub(super) fn end_substep(&mut self, h: f32) {
        // OMSI damps the body's pitch and roll - never its yaw - by sin(x)/x each frame,
        // x = 1.5 x sqrt(springs / mass) x frame. Its frames are OMSI's (its options.cfg caps
        // them at 30 a second): taken per frame of this game, a machine drawing 150 frames a
        // second damped the body a fifth as much, and the bus rocked on its springs like a
        // boat. The same damping a second as OMSI's at 30 frames, however many are drawn:
        let k = body_damping(self.body_freq, h);
        self.omega.x *= k;
        if self.engine().damps_roll(self) {
            self.omega.y *= k;
        }
        // rotation keeps the body from tipping over completely (safety net for bad ground);
        // in Project Depot Physics it has tipped over (`D-12`, laid down by the train's step)
        let up = self.orientation.mul_vec3(Vec3::Z);
        if up.z < TIP_OVER && !self.rules.tip_over() {
            let (heading, _, _) = self.heading_pitch_bank();
            self.orientation = Quat::from_rotation_z((-heading).to_radians() as f32);
            self.omega = Vec3::ZERO;
        }
    }

    /// The model origin as the body is shown: between where it stood a substep before the
    /// last and where it stands, as far as the time not yet stepped reaches into the next
    /// substep (a substep behind the physics at most).
    pub fn shown_origin(&self) -> DVec3 {
        let (position, orientation) = self.shown_pose();
        position - orientation.mul_vec3(self.cog).as_dvec3()
    }

    /// Heading (deg, clockwise from north), pitch and bank (deg) of the body as it is shown
    /// (see [`Self::shown_origin`]).
    pub fn shown_heading_pitch_bank(&self) -> (f64, f32, f32) {
        let (_, orientation) = self.shown_pose();
        let f = orientation.mul_vec3(Vec3::Y);
        let r = orientation.mul_vec3(Vec3::X);
        let heading = (f.x.atan2(f.y) as f64).to_degrees().rem_euclid(360.0);
        let pitch = f.z.clamp(-1.0, 1.0).asin().to_degrees();
        let bank = (-r.z).clamp(-1.0, 1.0).asin().to_degrees();
        (heading, pitch, bank)
    }

    fn shown_pose(&self) -> (DVec3, Quat) {
        let t = (self.unstepped / SUBSTEP_DT).clamp(0.0, 1.0);
        (
            self.last_position.lerp(self.position, t as f64),
            self.last_orientation.slerp(self.orientation, t),
        )
    }
}
