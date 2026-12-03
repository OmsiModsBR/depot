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
use omsi_vehicle::vehicle::Coupling;
use omsi_vehicle::{Axle, Vehicle};
use support::ground::flat;
use support::vehicles::gn92;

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

/// A pusher with the weight and inertia of a modern 18 m low-floor bus: heavy on soft springs
/// for a light pitch inertia, its joint 0.5 m up, the hinge 0.785 m behind the ball.
fn light_pusher() -> (Vehicle, Vehicle) {
    let axle =
        |long: f32, max_width: f32, min_width: f32, spring: f32, max_force: f32, damper: f32| {
            Axle {
                long,
                max_width,
                min_width,
                wheel_diameter: 1.04,
                spring,
                max_force,
                damper,
                inertia_inv: 0.034,
                ..Default::default()
            }
        };
    let front = Vehicle {
        mass: 11.3,
        moment_of_inertia: [119.0, 23.0, 113.0],
        cog: Some([0.0, 0.77, 1.38]),
        cog_height: 1.38,
        rolling_resistance: 950.0,
        rot_pnt_long: -2.67,
        inv_min_turn_radius: 0.11,
        axles: vec![
            axle(3.35, 2.39, 1.8, 171.0, 68.7, 14.2),
            axle(-1.9, 2.43, 1.22, 144.5, 98.1, 12.0),
        ],
        coupling_back: Some(Coupling {
            pos: [0.0, -4.43, 0.5],
        }),
        ..Default::default()
    };
    let rear = Vehicle {
        mass: 9.1,
        moment_of_inertia: [50.0, 15.5, 45.0],
        cog: Some([0.0, -0.74, 1.35]),
        cog_height: 1.35,
        rolling_resistance: 860.0,
        axles: vec![Axle {
            driven: true,
            ..axle(0.0, 2.43, 1.22, 286.0, 120.6, 23.8)
        }],
        coupling_front: Some(Coupling {
            pos: [0.0, 4.17, 0.5],
        }),
        coupling_pitch_offset: Some(0.785),
        coupling_front_character: Some([62.0, -20.0, 20.0, 1.0]),
        ..Default::default()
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
