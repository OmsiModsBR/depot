//! `D-9`: the damper of an articulated bus's joint under Project Depot Physics.
//!
//! A pusher, whose rear section carries its engine in the tail (its centre of gravity
//! behind its axle) swung from side to side at the joint after a quick flick of the wheel,
//! with the wheel then held still: under the tyre forces of `D-8` the rear section's yaw is
//! lightly damped. A pusher pulling away hard at full lock folded in further than its track
//! asks for. A pusher has a hydraulic damper at the joint for both; a puller's joint has none.
//! The cases are made from the model alone (a synthetic bus), no reference material.

mod support;

use omsi_sim::physics::{Engine, RigidBody};
use omsi_vehicle::Vehicle;
use support::model::{build, launch, step, DT};
use support::vehicles::light_pusher;

/// The joint's bend (degrees, positive as the rear section turns left of the front).
fn alpha(bodies: &[RigidBody]) -> f32 {
    let yaw = |b: &RigidBody| b.orientation().to_euler(glam::EulerRot::ZXY).0;
    let a = (yaw(&bodies[1]) - yaw(&bodies[0])).to_degrees();
    (a + 540.0).rem_euclid(360.0) - 180.0
}

/// The bus driven for `secs` seconds from `v0` m/s, its wheel at `steer(t)`, the drive
/// `torque(bodies)` (N m at the driven wheels): the joint's bend each frame.
fn drive(
    defs: &[Vehicle],
    engine: Engine,
    v0: f32,
    secs: f32,
    steer: impl Fn(f32) -> f32,
    torque: impl Fn(&[RigidBody]) -> f32,
) -> Vec<f32> {
    let (mut bodies, joints) = build(defs, engine);
    launch(&mut bodies, v0);
    let brakes: Vec<Vec<f32>> = bodies.iter().map(|b| vec![0.0; b.wheels().len()]).collect();
    (0..(secs / DT) as usize)
        .map(|i| {
            let t = i as f32 * DT;
            let m = torque(&bodies);
            step(&mut bodies, &joints, &brakes, m, steer(t));
            alpha(&bodies)
        })
        .collect()
}

fn sections() -> Vec<Vehicle> {
    let (front, rear) = light_pusher();
    vec![front, rear]
}

/// The drive that holds the bus near `v` m/s.
fn hold(v: f32) -> impl Fn(&[RigidBody]) -> f32 {
    move |b: &[RigidBody]| {
        let m: f32 = b.iter().map(|x| x.mass()).sum();
        ((v - b[0].forward_speed()) * m * 2.0 + 4000.0) * 0.52
    }
}

/// The same sections joined as a puller: the joint pitches at the ball.
fn puller() -> Vec<Vehicle> {
    let mut defs = sections();
    defs[1].coupling_pitch_offset = None;
    defs
}

/// The flick of the wheel at 30 km/h: the joint's largest bend after it, and its largest
/// swing back through straight.
fn flick_response(defs: &[Vehicle]) -> (f32, f32) {
    // the wheel flicked to a third of its lock for half a second, then held straight
    let flick = |t: f32| {
        if (1.0..1.5).contains(&t) {
            -0.35
        } else {
            0.0
        }
    };
    let v = 30.0 / 3.6;
    let bends = drive(defs, Engine::Depot, v, 6.0, flick, hold(v));
    let after = &bends[(1.5 / DT) as usize..];
    let peak = after.iter().fold(0.0f32, |m, a| m.max(a.abs()));
    let first = after
        .iter()
        .copied()
        .find(|a| a.abs() > 0.9 * peak)
        .unwrap();
    let back = after
        .iter()
        .filter(|a| a.signum() != first.signum())
        .fold(0.0f32, |m, a| m.max(a.abs()));
    (peak, back)
}

/// Checks: D-9 (the bend damper, above 20 km/h)
#[test]
fn a_flick_of_the_wheel_leaves_no_swing_at_the_joint() {
    // the joint bends with the flick and comes back without swinging through
    let (peak, back) = flick_response(&sections());
    assert!(peak > 3.0, "the flick bends the joint: {peak:.1} deg");
    assert!(
        back < 0.2 * peak,
        "the joint swings back through {back:.1} deg after a bend of {peak:.1} deg"
    );
}

/// Checks: D-9 (hardening against folding past the track's bend)
#[test]
fn a_pusher_pulling_away_hard_at_full_lock_does_not_fold_in() {
    // full lock and a hard pull away: the drive in the rear section pushes the front round;
    // the joint keeps near the bend the track asks for (about 42 degrees) and does not fold in
    // to its stop at 62
    let bends = drive(&sections(), Engine::Depot, 0.0, 10.0, |_| 1.0, |_| 20_000.0);
    let most = bends.iter().fold(0.0f32, |m, a| m.max(a.abs()));
    assert!(most < 56.0, "the joint folds in to {most:.1} deg");
}

/// Checks: D-9 (no torque in a steady bend)
#[test]
fn a_steady_turn_bends_the_joint_as_far_with_the_damper() {
    // the damper acts only while the joint bends: at full lock and walking pace, the bend
    // the track asks for is reached in both physics modes alike
    let steady = |engine| {
        let bends = drive(&sections(), engine, 1.5, 20.0, |_| 1.0, hold(1.5));
        bends[bends.len() - 1].abs()
    };
    let (classic, depot) = (steady(Engine::Classic), steady(Engine::Depot));
    assert!(
        (classic - depot).abs() < 1.0,
        "Classic {classic:.1} deg, Depot {depot:.1} deg"
    );
}

/// Checks: D-9 (a pusher's joint only)
#[test]
fn a_puller_joint_has_no_damper() {
    // the same sections joined as a puller: the joint swings back as it does without `D-9`
    let (peak, back) = flick_response(&puller());
    assert!(
        back > 0.15 * peak,
        "the puller's joint swings back only {back:.1} deg after {peak:.1} deg: damped"
    );
}

/// The pusher's sections with the damper's strength set by the file (`[coupling_pitch_offset]`'s
/// second line).
fn with_strength(scale: f32) -> Vec<Vehicle> {
    let mut defs = sections();
    defs[1].coupling_damping = Some(scale);
    defs
}

/// Checks: D-9 (strength from the file: 1 is the default)
#[test]
fn a_strength_of_one_is_the_default_damper() {
    let pull = |defs: &[Vehicle]| drive(defs, Engine::Depot, 0.0, 6.0, |_| 1.0, |_| 20_000.0);
    assert_eq!(pull(&sections()), pull(&with_strength(1.0)));
    assert_eq!(
        flick_response(&sections()),
        flick_response(&with_strength(1.0))
    );
}

/// Checks: D-9 (strength from the file: 0 turns the damper off)
#[test]
fn a_strength_of_zero_takes_the_damper_away() {
    // without its damper the pusher's joint swings back after the flick, as a puller's does
    let (peak, back) = flick_response(&with_strength(0.0));
    assert!(
        back > 0.15 * peak,
        "the joint swings back only {back:.1} deg after {peak:.1} deg: still damped"
    );
}

/// Checks: D-9 (strength from the file: a weaker damper lets the joint bend further)
#[test]
fn a_weaker_damper_lets_the_joint_fold_further() {
    let most = |defs: &[Vehicle]| {
        drive(defs, Engine::Depot, 0.0, 10.0, |_| 1.0, |_| 20_000.0)
            .iter()
            .fold(0.0f32, |m, a| m.max(a.abs()))
    };
    let (full, weak) = (most(&sections()), most(&with_strength(0.05)));
    assert!(
        weak > full + 1.0,
        "default {full:.1} deg, weak {weak:.1} deg"
    );
}
