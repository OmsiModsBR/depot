//! An articulated bus stopped on its brakes with a gear in: an automatic gearbox in reverse
//! keeps pushing the driven axle against the brakes at a stop (it shifts to neutral by itself
//! only in a forward gear). The bus must stand still, its sections at rest on their springs;
//! once the drive beats the brakes it must roll.
//!
//! Observed in game (a pusher in Project Depot Physics, reverse engaged, brake held): the
//! middle axle and the joint bobbed up and down until the brake was released or the gear
//! taken out. The case is made from the model alone (a synthetic bus), no reference material.

mod support;

use glam::{DVec3, Vec3};
use omsi_sim::physics::{
    place_train, step_train, support_rest_loads, BodyInputs, Engine, Joint, RigidBody,
};
use omsi_vehicle::Vehicle;
use support::ground::flat;
use support::vehicles::{gn92, light_pusher};

/// The pusher (rear section driven) settled on its brakes, then `secs` seconds of `torque`
/// (N m at the driven wheels) against `brake` (N on every wheel): the spread (max - min) of
/// the middle axle's compression (mm) over the last half, the largest horizontal speed of a
/// section there (m/s), and how far the front section went (m).
fn stand_in_gear(engine: Engine, brake: f32, torque: f32, secs: f32) -> (f32, f32, f32) {
    let (front, rear) = pusher();
    stand(engine, front, rear, brake, torque, secs)
}

/// GN92's sections as a pusher with the hinge of `[coupling_pitch_offset]`.
fn pusher() -> (Vehicle, Vehicle) {
    let (front, rear) = gn92(false);
    let rear = Vehicle {
        coupling_pitch_offset: Some(0.8),
        ..rear
    };
    (front, rear)
}

/// [`stand_in_gear`] for the sections `front` and `rear`.
fn stand(
    engine: Engine,
    front: Vehicle,
    rear: Vehicle,
    brake: f32,
    torque: f32,
    secs: f32,
) -> (f32, f32, f32) {
    let mut bodies = vec![
        RigidBody::for_engine(&front, &[], engine),
        RigidBody::for_engine(&rear, &[], engine),
    ];
    let back = Vec3::from(front.coupling_back.as_ref().unwrap().pos);
    let at = Vec3::from(rear.coupling_front.as_ref().unwrap().pos);
    let joints = vec![Joint::new(0, 1, &rear, back, at)];
    support_rest_loads(&mut bodies, &joints, &[&front, &rear]);
    place_train(&mut bodies, &joints, DVec3::ZERO, &[0.0, 0.0]);
    let frame = |bodies: &mut Vec<RigidBody>, brake: f32, torque: f32| {
        let brakes = [
            vec![brake; bodies[0].wheels().len()],
            vec![brake; bodies[1].wheels().len()],
        ];
        let inputs = [
            BodyInputs {
                brake: &brakes[0],
                steer: Some(0.0),
                air: true,
            },
            BodyInputs {
                brake: &brakes[1],
                steer: None,
                air: false,
            },
        ];
        step_train(bodies, &joints, 1.0 / 60.0, torque, &inputs, &flat);
    };
    for _ in 0..600 {
        frame(&mut bodies, 5000.0, 0.0);
    }
    let start = bodies[0].position();
    let frames = (secs * 60.0) as usize;
    let (mut axle, mut speed) = (Vec::new(), 0.0f32);
    for k in 0..frames {
        frame(&mut bodies, brake, torque);
        if k >= frames / 2 {
            // the front section's rear axle: the middle one of the bus
            axle.push(bodies[0].wheels()[2].compression() * 1000.0);
            for b in &bodies {
                speed = speed.max(Vec3::new(b.velocity().x, b.velocity().y, 0.0).length());
            }
        }
    }
    let spread = |v: &[f32]| {
        v.iter().copied().fold(f32::MIN, f32::max) - v.iter().copied().fold(f32::MAX, f32::min)
    };
    let went = (bodies[0].position() - start).length() as f32;
    (spread(&axle), speed, went)
}

/// A gear in against the brakes: the bus stands truly still, as it does with no drive. It used
/// to fail: only a bus with no drive at all was put to rest, so a drive the brakes held left
/// the tyres' last millimetres per second in, and on an articulated bus whose sections rock on
/// their springs standing (a heavy pusher with a light pitch inertia) the middle axle and the
/// joint bobbed some 20-30 mm for as long as the gear stayed in.
#[test]
fn a_braked_articulated_bus_in_gear_stands_still() {
    for engine in [Engine::Classic, Engine::Depot] {
        for torque in [-2000.0, -5000.0, 2000.0] {
            let (axle, speed, went) = stand_in_gear(engine, 5000.0, torque, 10.0);
            assert!(
                axle < 0.5 && speed == 0.0 && went < 0.01,
                "{engine:?}, {torque} N m: middle axle {axle} mm, speed {speed} m/s, went {went} m"
            );
        }
    }
}

/// A drive the brakes cannot bear still moves the bus: 15 kN of reverse against 6 kN of
/// brakes rolls it back.
#[test]
fn a_drive_beating_the_brakes_still_moves_the_bus() {
    for engine in [Engine::Classic, Engine::Depot] {
        let (_, _, went) = stand_in_gear(engine, 1000.0, -7000.0, 4.0);
        assert!(went > 1.0, "{engine:?}: went {went} m");
    }
}

/// Neither brakes nor drive: the bus stands on its rolling resistance alone, its sections still
/// on their springs. It used to fail: the standing tyres held the centre of gravity's speed
/// along the road, which the body's pitch on its springs moves while the tyres stand, so they
/// pushed against every swing a substep late and kept it going; the middle axle rocked for ever,
/// the more the larger the rolling resistance.
#[test]
fn an_articulated_bus_without_brakes_stands_still_on_its_springs() {
    for engine in [Engine::Classic, Engine::Depot] {
        let (front, rear) = light_pusher();
        let (axle, speed, went) = stand(engine, front, rear, 0.0, 0.0, 20.0);
        assert!(
            axle < 0.05 && speed < 0.001 && went < 0.01,
            "{engine:?}: middle axle {axle} mm, speed {speed} m/s, went {went} m"
        );
    }
}

/// A pusher on air springs whose rear section has `[cog]` behind its axle: the joint pulls the
/// front section's tail up, and carries its load at the hinge ahead of the ball. Every side
/// must stand at the design travel once settled (the front axle sank when the rest loads put
/// the joint's load on the ball and never let it pull).
#[test]
fn an_air_pusher_with_its_rear_weight_behind_the_axle_stands_level() {
    let (front, rear) = pusher();
    let air = |mut v: Vehicle| {
        for a in v.axles.iter_mut() {
            a.suspension = Some(omsi_vehicle::SuspensionType::Air);
        }
        v
    };
    let (front, rear) = (
        air(front),
        Vehicle {
            cog: Some([0.0, -1.2, 1.3]),
            ..air(rear)
        },
    );
    let mut bodies = vec![
        RigidBody::for_engine(&front, &[], Engine::Depot),
        RigidBody::for_engine(&rear, &[], Engine::Depot),
    ];
    let back = Vec3::from(front.coupling_back.as_ref().unwrap().pos);
    let at = Vec3::from(rear.coupling_front.as_ref().unwrap().pos);
    let joints = vec![Joint::new(0, 1, &rear, back, at)];
    support_rest_loads(&mut bodies, &joints, &[&front, &rear]);
    place_train(&mut bodies, &joints, DVec3::ZERO, &[0.0, 0.0]);
    for _ in 0..900 {
        let brakes = [
            vec![5000.0; bodies[0].wheels().len()],
            vec![5000.0; bodies[1].wheels().len()],
        ];
        let inputs = [
            BodyInputs {
                brake: &brakes[0],
                steer: Some(0.0),
                air: true,
            },
            BodyInputs {
                brake: &brakes[1],
                steer: None,
                air: false,
            },
        ];
        step_train(&mut bodies, &joints, 1.0 / 60.0, 0.0, &inputs, &flat);
    }
    for (i, b) in bodies.iter().enumerate() {
        for w in b.wheels() {
            let s = w.compression();
            assert!(
                (s - 0.118).abs() < 0.003,
                "section {i} axle at {}: travel {s}",
                w.attach().y
            );
        }
    }
}

/// A bus braked to a stop rocks on its springs as its dampers let it, and only then stands
/// still. It used to fail: the rule that puts a braked bus to rest took the centre of
/// gravity's horizontal speed away every step, which the body's pitch on its springs swings
/// over the standing tyres, so it stopped after one swing whatever its dampers.
#[test]
fn a_braked_bus_rocks_on_its_springs_before_it_stands_still() {
    for engine in [Engine::Classic, Engine::Depot] {
        // (soft dampers, about a fifth of critical: three swings or more)
        let (mut front, mut rear) = pusher();
        for a in front.axles.iter_mut().chain(rear.axles.iter_mut()) {
            a.damper = 10.0;
        }
        let mut bodies = vec![
            RigidBody::for_engine(&front, &[], engine),
            RigidBody::for_engine(&rear, &[], engine),
        ];
        let back = Vec3::from(front.coupling_back.as_ref().unwrap().pos);
        let at = Vec3::from(rear.coupling_front.as_ref().unwrap().pos);
        let joints = vec![Joint::new(0, 1, &rear, back, at)];
        support_rest_loads(&mut bodies, &joints, &[&front, &rear]);
        place_train(&mut bodies, &joints, DVec3::ZERO, &[0.0, 0.0]);
        let frame = |bodies: &mut Vec<RigidBody>| {
            let brakes = [
                vec![5000.0; bodies[0].wheels().len()],
                vec![5000.0; bodies[1].wheels().len()],
            ];
            let inputs = [
                BodyInputs {
                    brake: &brakes[0],
                    steer: Some(0.0),
                    air: true,
                },
                BodyInputs {
                    brake: &brakes[1],
                    steer: None,
                    air: false,
                },
            ];
            step_train(bodies, &joints, 1.0 / 60.0, 0.0, &inputs, &flat);
        };
        for _ in 0..600 {
            frame(&mut bodies);
        }
        let w = bodies[0].omega();
        bodies[0].set_omega(w + Vec3::new(0.03, 0.0, 0.0));
        let pitch: Vec<f32> = (0..360)
            .map(|_| {
                frame(&mut bodies);
                bodies[0].heading_pitch_bank().1
            })
            .collect();
        let rest = pitch[pitch.len() - 20..].iter().sum::<f32>() / 20.0;
        let swing: Vec<f32> = pitch.iter().map(|p| p - rest).collect();
        let first = swing.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        let turns = swing
            .windows(3)
            .filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0 && w[1].abs() > 0.1 * first)
            .count();
        assert!(
            turns >= 3,
            "{engine:?}: {turns} swings over a tenth of the first"
        );
        let end = &pitch[pitch.len() - 60..];
        let still = end.iter().fold(f32::MIN, |m, p| m.max(*p))
            - end.iter().fold(f32::MAX, |m, p| m.min(*p));
        assert!(
            still < 1e-3,
            "{engine:?}: still rocks {still} deg after 5 s"
        );
    }
}
