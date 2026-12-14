//! What the bus's own motion does to the driver's head.
//!
//! The head sits on its neck like a mass on a spring, so it lags behind what the body does
//! *where the eye is*: when the seat is thrown up the head is left behind and sinks towards
//! the shoulders, when the bus brakes it goes forward. What the eye feels is the body's
//! acceleration at its centre of gravity plus what the body's turning adds there - the
//! change of the turning rate times the eye's lever from the centre of gravity. A driver
//! sitting over the front axle is lifted hard when the front wheels climb a bump (the body
//! rises and pitches nose up, both lift the eye) and hardly at all when the rear wheels do
//! (the body rises but pitches nose down, which lowers the eye again).

use glam::Vec3;

/// The change of the head's velocity, in the bus's frame (across, along, up; m/s), that one
/// step of `dt` seconds gives it: the opposite of what the eye is pushed by.
///
/// `accel` is the body's acceleration at its centre of gravity in its own frame, gravity's
/// 9.81 m/s² up included (what `RigidBody::accel_body` holds), `d_omega` the change of the
/// body's turning rate over the step (rad/s, body frame, right-handed: a positive x turn
/// lifts the nose) and `lever` the eye's place from the centre of gravity (m, body frame).
pub fn eye_kick(accel: Vec3, d_omega: Vec3, lever: Vec3, dt: f32) -> Vec3 {
    let at_eye = (accel - Vec3::new(0.0, 0.0, 9.81)) * dt + d_omega.cross(lever);
    -at_eye
}
