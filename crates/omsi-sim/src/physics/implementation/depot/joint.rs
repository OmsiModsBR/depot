//! The joints of articulated vehicles as Project Depot Physics bends the section behind.

/// The least arm (m) from a section's `[rot_pnt_long]` line to its joint that the curvature
/// divides by: a guard for a file whose joint stands on that line.
const ARM_MIN: f32 = 0.5;

use crate::physics::domain::params::{
    JOINT_BLOCK_DAMPING, JOINT_BLOCK_MARGIN, JOINT_BLOCK_RAMP, JOINT_DAMPING, JOINT_DAMPING_SPEEDS,
};

/// The curvature (1/m, positive to the right) a section behind a joint bent by `alpha` turns
/// on: sin alpha over the distance `follow_arm` from its joint to its own `[rot_pnt_long]` line.
pub(in crate::physics) fn follower_kappa(alpha: f32, follow_arm: f32) -> f32 {
    alpha.sin() / follow_arm.abs().max(ARM_MIN)
}

/// `D-9`: the bend (rad, magnitude) a joint takes when the follower runs in its lead's track
/// round a circle of curvature `kappa` (1/m) about the lead's turning line: the follower's own
/// turning line, `follow_arm` (m) behind the joint, square to the line to the centre; the
/// joint `lead_arm` (m, negative behind) from the lead's turning line.
pub(in crate::physics) fn steady_alpha(kappa: f32, lead_arm: f32, follow_arm: f32) -> f32 {
    let k = kappa.abs();
    let reach = follow_arm.abs() * k / (1.0 + lead_arm * lead_arm * k * k).sqrt();
    (reach.min(1.0).asin() - (lead_arm * k).atan()).max(0.0)
}

/// `D-9`: how the damper of a joint bent by `alpha` (rad), whose sections' track asks for
/// `steady` (rad, magnitude), resists its bending at `speed` (m/s) (N m s/rad): either way
/// `JOINT_DAMPING`, growing with the speed between `JOINT_DAMPING_SPEEDS` (a manoeuvring bus
/// bends freely), and on top of it, against bending further, up to `JOINT_BLOCK_DAMPING` as the
/// bend passes `steady` by more than `JOINT_BLOCK_MARGIN` - the section behind folding in on
/// its own, as a pusher's does when it pushes its front section round (jackknifing). The
/// hardening acts only going forward (`speed` above 0): reversing, the driver bends the joint
/// past the track's bend on purpose, up to its stop.
pub(in crate::physics) fn damping(alpha: f32, steady: f32, speed: f32) -> (f32, f32) {
    let (low, high) = JOINT_DAMPING_SPEEDS;
    let either = JOINT_DAMPING * ((speed.abs() - low) / (high - low)).clamp(0.0, 1.0);
    let excess = alpha.abs() - steady - JOINT_BLOCK_MARGIN;
    let further = if speed > 0.0 {
        JOINT_BLOCK_DAMPING * (excess / JOINT_BLOCK_RAMP).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (either, further)
}
