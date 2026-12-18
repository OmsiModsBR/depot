//! `D-12`: a vehicle may roll over. The body's roll is not damped by OMSI's per-frame damping
//! (`C-8`) while every wheel of one side is off the ground, and a body that has tipped over lies
//! on its side on the ground, its physics stopped, until it is put back on its wheels
//! (`docs/physics/depot-model.md`).

use crate::physics::domain::params::OMSI_PROBE_HEIGHT;
use crate::physics::domain::{GroundProbe, RigidBody, Rollover, SideReach};
use glam::{Quat, Vec3};
use omsi_vehicle::Vehicle;

/// The least distance (m) from the centre of gravity to a side of the body it lies on.
const SIDE_REACH_MIN: f32 = 0.5;

/// How far (m) the body's left and right sides stand from its centre of gravity `cog`: from the
/// `[boundingbox]`, or without one from the outer edge `outer` (half the widest
/// `achse_maxwidth`) of its tyres.
pub(in crate::physics) fn side_reach(def: &Vehicle, cog: Vec3, outer: f32) -> SideReach {
    let (left, right) = match def.bounding_box {
        Some(bb) => (bb[3] - 0.5 * bb[0], bb[3] + 0.5 * bb[0]),
        None => (-outer, outer),
    };
    SideReach {
        left: (cog.x - left).max(SIDE_REACH_MIN),
        right: (right - cog.x).max(SIDE_REACH_MIN),
    }
}

/// Whether OMSI's per-frame damping takes the body's roll rate this substep: not while every
/// wheel of one side is off the ground, where the body turns about the tyres of the other side.
pub(in crate::physics) fn roll_damped(body: &RigidBody) -> bool {
    let side_up = |left: bool| {
        let mut side = body
            .wheels
            .iter()
            .filter(|w| (w.attach.x < body.cog.x) == left)
            .peekable();
        side.peek().is_some() && side.all(|w| !w.on_ground)
    };
    !(side_up(true) || side_up(false))
}

/// The tipped body laid on the side it fell to, on the ground under its centre of gravity
/// (`probe`), at rest: its heading is kept, its pitch is gone. Its wheels touch nothing.
pub(in crate::physics) fn lay_down(
    body: &mut RigidBody,
    probe: &dyn Fn(f64, f64, f64) -> GroundProbe,
) {
    let Some(&Rollover { reach, .. }) = body.rules.rollover() else {
        return;
    };
    let (heading, _, bank) = body.heading_pitch_bank();
    // (a bank to the right turns the body's right side, +x, down)
    let (angle, reach) = if bank >= 0.0 {
        (std::f32::consts::FRAC_PI_2, reach.right)
    } else {
        (-std::f32::consts::FRAC_PI_2, reach.left)
    };
    body.orientation =
        Quat::from_rotation_z((-heading).to_radians() as f32) * Quat::from_rotation_y(angle);
    let p = body.position;
    if let Some(ground) = probe(p.x, p.y, p.z + OMSI_PROBE_HEIGHT).below {
        body.position.z = ground + reach as f64;
    }
    rest(body);
    for w in body.wheels.iter_mut() {
        w.on_ground = false;
        w.touch = None;
        w.load = 0.0;
        w.compression_rate = 0.0;
        w.point_v_up = 0.0;
        w.spin = 0.0;
        w.rpm = 0.0;
    }
}

/// The body held where it is, at rest: no speed, no turning, shown where it stands.
pub(in crate::physics) fn rest(body: &mut RigidBody) {
    body.velocity = Vec3::ZERO;
    body.omega = Vec3::ZERO;
    body.unstepped = 0.0;
    (body.last_position, body.last_orientation) = (body.position, body.orientation);
}
