//! The OMSI Classic AI body (`KA-1` to `KA-11` of `docs/physics/classic-model.md`): on its route
//! a vehicle is no rigid body. Its front axle runs on the lane, its heading is a state of its
//! own integrated as a trailer pulled by that axle (the rotation point trails behind it and cuts
//! the inside of a bend), and its height and attitude come from the path: it has no springs, no
//! settling and no dynamic pitch or roll.
//!
//! Every rule here is **to validate** against OMSI 2 (see the status of each `KA-*` row).

mod speed;

pub use speed::{
    integrate, target_speed, within_detail_radius, DriveForces, Pedals, Regime, TARGET_HORIZON,
};

use crate::physics::AiSpec;
use crate::vehicle::VehicleInstance;
use glam::{DVec2, DVec3, Vec3};
use omsi_vehicle::Vehicle;
use std::f64::consts::FRAC_PI_2;

/// The stretch of the way, centred on the front axle, the curvature is measured over (m).
const CURVATURE_SPAN: f32 = 2.0;

#[derive(Debug, Clone)]
pub struct AiClassic {
    /// The line the body turns about, `[rot_pnt_long]`, and `L`, the length of the kinematic
    /// bicycle from it to the front axle (m).
    rot_long: f32,
    length: f32,
    front_long: f32,
    rear_long: f32,
    /// Each axle's place along the body (m), the largest front wheel angle (deg).
    axle_long: Vec<f32>,
    max_steer: f32,
    started: bool,
    /// Within the detail radius about the camera (`KA-9`): beyond it the rear sections keep
    /// the pose they have (`KA-5`).
    near: bool,
    /// Knocked off its route (`KA-6`): the vehicle runs its rigid body, and this is the
    /// kinematic state it goes back to.
    loose: Option<crate::physics::PhysicsState>,
    /// World position of the front axle, on the lane.
    front: DVec2,
    /// The path's heading at the front axle (deg, clockwise from north), how far the
    /// body's axis lags behind it, `ψ_r` (rad, + = behind a bend to the right), and the
    /// vehicle's curvature `κ_v = sin ψ_r / L` (1/m).
    path_heading: f64,
    lag: f64,
    kappa_v: f64,
    /// Heading (deg, clockwise from north).
    pub heading: f64,
    /// The front wheel angle (deg, + = right).
    pub steer: f32,
    last_speed: f32,
    /// The driver's throttle and brake for the scripts (`KA-2`).
    pedals: Pedals,
    /// Longitudinal and lateral acceleration (m/s², forward / right positive).
    pub a_long: f32,
    pub a_lat: f32,
    /// Pose for the vehicle: origin, pitch and bank (deg).
    pub position: DVec3,
    pub pitch_deg: f32,
    pub bank_deg: f32,
    /// Per axle (left, right): the spring travel about the static sag, always 0 on the route.
    pub suspension: Vec<[f32; 2]>,
}

fn dir(h: f64) -> DVec2 {
    let r = h.to_radians();
    DVec2::new(r.sin(), r.cos())
}

fn heading_of(d: DVec2) -> Option<f64> {
    (d.length() > 1e-6).then(|| d.x.atan2(d.y).to_degrees())
}

fn wrap(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

impl AiClassic {
    /// The body of a road vehicle `def` (rail vehicles and aircraft keep the Depot body in
    /// both engines).
    pub fn new(def: &Vehicle) -> AiClassic {
        let spec = AiSpec::from(def);
        let axle_long: Vec<f32> = def.axles.iter().map(|a| a.long).collect();
        AiClassic {
            rot_long: spec.rot_long,
            length: (spec.front_long - spec.rot_long).abs().max(0.8),
            front_long: spec.front_long,
            rear_long: spec.rear_long,
            suspension: vec![[0.0; 2]; spec.axle_count],
            axle_long,
            max_steer: spec.max_steer,
            started: false,
            near: true,
            loose: None,
            front: DVec2::ZERO,
            path_heading: 0.0,
            lag: 0.0,
            kappa_v: 0.0,
            heading: 0.0,
            steer: 0.0,
            last_speed: 0.0,
            pedals: Pedals::default(),
            a_long: 0.0,
            a_lat: 0.0,
            position: DVec3::ZERO,
            pitch_deg: 0.0,
            bank_deg: 0.0,
        }
    }

    /// The path's curvature at its point `d` metres along it (1/m, + = to the right): the
    /// change of heading over [`CURVATURE_SPAN`] centred on it.
    fn curvature(way: &dyn Fn(f32) -> DVec3, d: f32) -> f64 {
        let (a, b, c) = (
            way(d - 0.5 * CURVATURE_SPAN).truncate(),
            way(d).truncate(),
            way(d + 0.5 * CURVATURE_SPAN).truncate(),
        );
        match (heading_of(b - a), heading_of(c - b)) {
            (Some(h0), Some(h1)) => wrap(h1 - h0).to_radians() / (0.5 * CURVATURE_SPAN as f64),
            _ => 0.0,
        }
    }

    /// How far ahead of the origin (m) the body reads its way to place itself: the front
    /// axle and the stretch about it that its heading and curvature come from. The way up
    /// to there must not change from one frame to the next, or the body jumps with it.
    pub fn way_reach(&self) -> f32 {
        self.front_long.max(0.0) + 0.5 * CURVATURE_SPAN
    }

    /// Put the body onto its way, standing still and straight.
    pub fn place(
        &mut self,
        way: &dyn Fn(f32) -> DVec3,
        ground: Option<&dyn Fn(f64, f64) -> Option<f64>>,
        contact: Option<&dyn crate::physics::Ground>,
        speed: f32,
    ) {
        self.started = false;
        self.last_speed = speed;
        self.step(0.0, speed, way, ground, contact);
    }

    /// Follow the way for `dt` seconds at `speed` (m/s, the planner's speed). The ground and
    /// the contacts are not asked: the route's own height is the vehicle's (`KA-4`).
    pub fn step(
        &mut self,
        dt: f32,
        speed: f32,
        way: &dyn Fn(f32) -> DVec3,
        _ground: Option<&dyn Fn(f64, f64) -> Option<f64>>,
        _contact: Option<&dyn crate::physics::Ground>,
    ) {
        if dt > 0.0 {
            let a = (speed - self.last_speed) / dt;
            self.a_long += (a - self.a_long) * (dt / 0.15).min(1.0);
        }
        self.last_speed = speed;
        // (KA-1) the front axle is on the lane. The body's axis lags the path's tangent there
        // by `ψ_r`: the path turns by `Δθ = Δs κ` and the axis follows it as a trailer of
        // length `L` pulled by the front axle, its rotation point not slipping sideways,
        // `Δψ_r = Δθ - (Δs / L) sin(ψ_r + Δθ / 2)`, so that in a steady bend `sin ψ_r = L κ`
        // with the rotation point on the inside of the bend; the tangent from a chord centred on the axle, so that it does not lead into a bend
        self.front = way(self.front_long).truncate();
        let (behind, ahead) = (
            way(self.front_long - 0.5).truncate(),
            way(self.front_long + 0.5).truncate(),
        );
        let path = heading_of(ahead - behind).unwrap_or(self.path_heading);
        let kappa = Self::curvature(way, self.front_long);
        let length = self.length as f64;
        if !self.started {
            // put down already in the steady state of its bend, with no swing at the start
            self.lag = (length * kappa).clamp(-1.0, 1.0).asin();
            self.started = true;
        } else {
            let ds = (speed * dt) as f64;
            let turn = ds * kappa;
            self.lag += turn - (ds / length) * (self.lag + 0.5 * turn).sin();
        }
        // a bend tighter than `L` has no steady state: the axis stops square across the path
        // rather than spinning round
        self.lag = self.lag.clamp(-FRAC_PI_2, FRAC_PI_2);
        self.path_heading = path;
        self.heading = (path - self.lag.to_degrees()).rem_euclid(360.0);
        // each axle's wheels point at the turning centre, `δ_i = atan((y_i - r) κ_v)`, with the
        // vehicle's curvature of the frame before; the front wheel angle is what the scripts read
        let front = self.axle_long.iter().copied().fold(f32::MIN, f32::max);
        self.steer = if self.axle_long.is_empty() {
            0.0
        } else {
            (((front - self.rot_long) as f64 * self.kappa_v)
                .atan()
                .to_degrees() as f32)
                .clamp(-self.max_steer.max(1.0), self.max_steer.max(1.0))
        };
        self.kappa_v = self.lag.sin() / length;
        self.a_lat = (speed * speed) * self.kappa_v as f32;
        self.pose(way);
    }

    /// (KA-4) The pose from the path alone: the height of the origin, the pitch between the
    /// axles' heights and no roll.
    fn pose(&mut self, way: &dyn Fn(f32) -> DVec3) {
        let o = self.front - dir(self.heading) * self.front_long as f64;
        let (front, rear) = (way(self.front_long), way(self.rear_long));
        let span = (self.front_long - self.rear_long).abs().max(0.5);
        self.position = DVec3::new(o.x, o.y, way(0.0).z);
        self.pitch_deg = (((front.z - rear.z) as f32) / span).atan().to_degrees();
        self.bank_deg = 0.0;
    }

    /// One frame of the speed (`KA-2`, `KA-9`, `KA-10`): from `speed` by the forces the
    /// scripts left in the physical regime, the driver's `target` otherwise; then the driver's
    /// pedals for the scripts' next frame. The grip `mu` bounds the change (`KA-3`).
    pub fn speed_step(
        &mut self,
        regime: Regime,
        speed: f32,
        target: f32,
        forces: DriveForces,
        mu: f32,
        dt: f32,
    ) -> f32 {
        let v = match regime {
            Regime::Physical => integrate(speed, forces, mu, dt),
            Regime::Target => target,
        };
        self.pedals.update(v, target, dt);
        v
    }

    pub fn pedals(&self) -> Pedals {
        self.pedals
    }

    /// Whether the vehicle is off its route, on its rigid body (`KA-6`).
    pub fn is_loose(&self) -> bool {
        self.loose.is_some()
    }

    /// Knock the vehicle off its route (`KA-6`, `KA-6b`): all its sections become the
    /// player's rigid bodies where they stand, moving on at the speed they had. A `[fixed]`
    /// vehicle stays on its route. True when it was released now.
    pub fn release(&mut self, v: &mut VehicleInstance) -> bool {
        if self.loose.is_some() || v.ty.def.fixed {
            return false;
        }
        self.loose = Some(v.physics_state());
        v.hold_coupled_parts(false);
        v.enable_rigid_body();
        v.set_speed(self.last_speed);
        true
    }

    /// Put the vehicle back on its route (`KA-6`, `KA-11`): its sections leave their bodies
    /// all together and the body is placed on the way again (`place`).
    pub fn settle(&mut self, v: &mut VehicleInstance) {
        if let Some(state) = self.loose.take() {
            v.set_physics_state(state);
            v.put_parts_down();
            self.started = false;
            self.last_speed = 0.0;
            self.pedals = Pedals::default();
        }
    }

    /// Whether the vehicle is within the detail radius about the camera (`KA-9`).
    pub fn near(&self) -> bool {
        self.near
    }

    pub fn set_near(&mut self, near: bool) {
        self.near = near;
    }

    /// Hand the pose to the vehicle: position and attitude, the accelerations its scripts
    /// read, each wheel's travel and the driver's pedals.
    pub fn apply(&self, v: &mut VehicleInstance) {
        // `KA-5`: the rear sections follow as kinematic trailers (the part's turning axle
        // pulled along the line to its coupling), and not at all beyond the detail radius
        v.hold_coupled_parts(!self.near);
        v.set_ai_pedals(self.pedals);
        let (lift, delta) = v.ai_rest_offset();
        v.position = self.position + DVec3::new(0.0, 0.0, lift as f64);
        v.heading = self.heading;
        v.pitch = self.pitch_deg;
        v.bank = self.bank_deg;
        v.motion.accel = Vec3::new(self.a_lat, self.a_long, 0.0);
        for (axle, s) in v.motion.wheels.iter_mut().zip(&self.suspension) {
            axle[0].suspension = s[0] + delta;
            axle[1].suspension = s[1] + delta;
        }
    }
}

impl super::sweep::Sweep for AiClassic {
    fn advance(&mut self, dt: f32, speed: f32, way: &dyn Fn(f32) -> DVec3) {
        self.step(dt, speed, way, None, None);
    }

    fn footprint(&self) -> (DVec2, f64) {
        (self.position.truncate(), self.heading)
    }
}
