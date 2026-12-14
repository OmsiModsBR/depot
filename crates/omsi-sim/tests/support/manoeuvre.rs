//! The manoeuvres of spec 007 (`D-8`): a coach held at a speed while the steering follows a
//! profile, with what the checks read of it (lateral acceleration, path radius, the angle of
//! the front wheels, wheel lift).

use super::model::{build, launch, step, DT};
use omsi_sim::physics::{Engine, RigidBody};
use omsi_vehicle::Vehicle;

/// The drive torque (N m at the driven wheels) that brings the first section towards `v`
/// m/s within about half a second and pays its rolling resistance.
pub fn hold_speed(bodies: &[RigidBody], v: f32) -> f32 {
    let b = &bodies[0];
    let radius = b
        .wheels()
        .iter()
        .find(|w| w.driven())
        .map_or(0.5, |w| w.radius());
    ((v - b.forward_speed()) * b.mass() * 2.0 + b.rolling_resistance()) * radius
}

/// How the first section moves in a frame, as the checks read it.
#[derive(Debug, Clone, Copy)]
pub struct Sample {
    /// Time since the start (s).
    pub t: f32,
    /// The speed along the body (m/s).
    pub speed: f32,
    /// The yaw rate (rad/s, positive to the right as the steering).
    pub yaw_rate: f32,
    /// The lateral acceleration of the path, `|v ω|` (m/s²).
    pub lateral: f32,
    /// The mean angle of the front axle's wheels (rad, magnitude).
    pub front_angle: f32,
    /// Whether any wheel is off the ground.
    pub lifted: bool,
    /// Whether the body's tyres hold (no tyre sliding, no wheel slipping).
    pub holding: bool,
}

impl Sample {
    fn of(bodies: &[RigidBody], t: f32) -> Sample {
        let b = &bodies[0];
        let front = b
            .wheels()
            .iter()
            .map(|w| w.attach().y)
            .fold(f32::MIN, f32::max);
        let steered: Vec<f32> = b
            .wheels()
            .iter()
            .filter(|w| w.attach().y == front)
            .map(|w| w.steer().abs())
            .collect();
        Sample {
            t,
            speed: b.forward_speed(),
            yaw_rate: -b.omega().z,
            lateral: (b.omega().z * b.forward_speed()).abs(),
            front_angle: steered.iter().sum::<f32>() / steered.len().max(1) as f32,
            lifted: b.wheels().iter().any(|w| !w.on_ground()),
            holding: b.holding(),
        }
    }
}

/// Runs `defs` under `engine` on the flat for `seconds`, launched at `v0` m/s: each frame the
/// steering is `steer(t)` and the drive `drive(bodies, t)`; `friction` sets every tyre's grip
/// when given. Returns a sample per frame.
pub fn run(
    defs: &[Vehicle],
    engine: Engine,
    v0: f32,
    seconds: f32,
    friction: Option<f32>,
    steer: impl Fn(f32) -> f32,
    drive: impl Fn(&[RigidBody], f32) -> f32,
) -> Vec<Sample> {
    let (mut bodies, joints) = build(defs, engine);
    if let Some(mu) = friction {
        for b in bodies.iter_mut() {
            b.set_friction(mu);
        }
    }
    launch(&mut bodies, v0);
    let brakes: Vec<Vec<f32>> = bodies.iter().map(|b| vec![0.0; b.wheels().len()]).collect();
    let frames = (seconds / DT).round() as usize;
    (0..frames)
        .map(|i| {
            let t = i as f32 * DT;
            let torque = drive(&bodies, t);
            step(&mut bodies, &joints, &brakes, torque, steer(t));
            Sample::of(&bodies, t + DT)
        })
        .collect()
}

/// The mean of `f` over the samples of the last `share` of a run.
pub fn tail_mean(samples: &[Sample], share: f32, f: impl Fn(&Sample) -> f32) -> f32 {
    let from = ((1.0 - share) * samples.len() as f32) as usize;
    let tail = &samples[from..];
    tail.iter().map(f).sum::<f32>() / tail.len() as f32
}

/// The brakes of one body through the test ABS of contract test-coach.md: each wheel's brake
/// (`full`, N m) opens while the wheel turns under 80 % of the road's speed and closes again
/// above 95 %; `open` keeps which brakes are open from frame to frame.
pub fn abs_brakes(body: &RigidBody, open: &mut [bool], full: &[f32]) -> Vec<f32> {
    let road = body.forward_speed().abs();
    body.wheels()
        .iter()
        .zip(open.iter_mut())
        .zip(full)
        .map(|((w, o), &f)| {
            let turning = w.spin().abs() * w.radius();
            if turning < 0.8 * road {
                *o = true;
            } else if turning > 0.95 * road {
                *o = false;
            }
            if *o {
                0.0
            } else {
                f
            }
        })
        .collect()
}

/// The test ABS on every body of a vehicle.
pub struct Abs {
    open: Vec<Vec<bool>>,
}

impl Abs {
    pub fn new(bodies: &[RigidBody]) -> Abs {
        Abs {
            open: bodies
                .iter()
                .map(|b| vec![false; b.wheels().len()])
                .collect(),
        }
    }

    /// Each body's brakes for this frame, from its full brakes.
    pub fn brakes(&mut self, bodies: &[RigidBody], full: &[Vec<f32>]) -> Vec<Vec<f32>> {
        bodies
            .iter()
            .zip(&mut self.open)
            .zip(full)
            .map(|((b, open), full)| abs_brakes(b, open, full))
            .collect()
    }
}

/// How long (s) the driver takes to straighten the wheel in `bend_and_let_go`.
pub const RELEASE: f32 = 0.5;

/// The bend and let-go of spec 010 (contract test-bus.md): 10 m/s, the steering turned to 0.25
/// over the second second, held to 10 s (about 2.8 m/s² on V1), then straightened over `RELEASE`
/// and driven straight to 15 s. Each frame the first section's bank (deg, positive rolled to the
/// right) and lateral acceleration (m/s²).
pub fn bend_and_let_go(defs: &[Vehicle], engine: Engine) -> Vec<(f32, f32)> {
    let (mut bodies, joints) = build(defs, engine);
    launch(&mut bodies, 10.0);
    let brakes: Vec<Vec<f32>> = bodies.iter().map(|b| vec![0.0; b.wheels().len()]).collect();
    (0..(15.0 / DT) as usize)
        .map(|i| {
            let t = i as f32 * DT;
            let steer = 0.25 * ((t - 1.0).clamp(0.0, 1.0) - ((t - 10.0) / RELEASE).clamp(0.0, 1.0));
            let torque = hold_speed(&bodies, 10.0);
            step(&mut bodies, &joints, &brakes, torque, steer);
            let b = &bodies[0];
            (
                b.heading_pitch_bank().2,
                (b.omega().z * b.forward_speed()).abs(),
            )
        })
        .collect()
}
