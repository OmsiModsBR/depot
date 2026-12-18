//! `D-12`: under Project Depot Physics a vehicle may roll over; under OMSI Classic the safety
//! net still sets it back on its wheels (`C-8`).

mod support;

use glam::Vec3;
use omsi_sim::physics::{Engine, RigidBody};
use omsi_vehicle::Vehicle;
use support::manoeuvre::hold_speed;
use support::model::{build, launch, step, DT};
use support::vehicles::{v1_solo_4x2, v6_coach, v9_minibus_4x2};

/// The bank (deg) of the first section.
fn bank(bodies: &[RigidBody]) -> f32 {
    bodies[0].heading_pitch_bank().2
}

/// `defs` settled on the flat, braked, then kicked into a roll of `rate` rad/s (positive to the
/// right) and left for `seconds`: the bodies and the most they leaned (deg).
fn kicked(defs: &[Vehicle], engine: Engine, rate: f32, seconds: f32) -> (Vec<RigidBody>, f32) {
    let (mut bodies, joints) = build(defs, engine);
    let brakes = braked(&bodies);
    for _ in 0..300 {
        step(&mut bodies, &joints, &brakes, 0.0, 0.0);
    }
    bodies[0].set_omega(Vec3::new(0.0, rate, 0.0));
    let mut most = 0.0f32;
    for _ in 0..(seconds / DT) as usize {
        step(&mut bodies, &joints, &brakes, 0.0, 0.0);
        most = most.max(bank(&bodies).abs());
    }
    (bodies, most)
}

/// Every wheel braked.
fn braked(bodies: &[RigidBody]) -> Vec<Vec<f32>> {
    bodies
        .iter()
        .map(|b| vec![5000.0; b.wheels().len()])
        .collect()
}

/// Checks: D-12
#[test]
fn a_roll_kick_short_of_tipping_comes_back_and_one_past_it_tips_over() {
    // (OMSI's damping of the roll stops with a side in the air: kicked at 1.6 rad/s the minibus
    // went to 31 deg and came back with it, at 2 rad/s to 50 deg)
    let (bodies, most) = kicked(&v9_minibus_4x2(), Engine::Depot, 1.0, 6.0);
    assert!(
        !bodies[0].tipped(),
        "a kick to {most:.1} deg tipped it over"
    );
    assert!(bank(&bodies).abs() < 1.0, "it stands upright again");
    let (bodies, _) = kicked(&v9_minibus_4x2(), Engine::Depot, 1.6, 6.0);
    assert!(bodies[0].tipped(), "past its tipping angle it falls over");
}

/// Checks: D-12
#[test]
fn a_tipped_bus_lies_on_its_side_on_the_ground_and_stays_there() {
    for (defs, side) in [(v1_solo_4x2(), 1.0f32), (v9_minibus_4x2(), -1.0)] {
        let (mut bodies, _) = kicked(&defs, Engine::Depot, 3.0 * side, 6.0);
        let b = &bodies[0];
        assert!(b.tipped());
        assert!(
            (bank(&bodies) - 90.0 * side).abs() < 0.5,
            "on its side: {}",
            bank(&bodies)
        );
        // its centre stands as far over the road as the side it lies on stands from it
        let outer = defs[0]
            .axles
            .iter()
            .map(|a| a.max_width / 2.0)
            .fold(0.0, f32::max);
        let (left, right) = defs[0].bounding_box.map_or((-outer, outer), |bb| {
            (bb[3] - bb[0] / 2.0, bb[3] + bb[0] / 2.0)
        });
        let reach = if side > 0.0 {
            right - b.cog().x
        } else {
            b.cog().x - left
        };
        assert!(
            (b.position().z as f32 - reach).abs() < 1e-3,
            "{} vs {reach}",
            b.position().z
        );
        assert!(b.wheels().iter().all(|w| !w.on_ground()));
        let (at, turned) = (b.position(), b.orientation());
        let (_, joints) = build(&defs, Engine::Depot);
        let brakes = braked(&bodies);
        step(&mut bodies, &joints, &brakes, 50_000.0, 1.0);
        let obstacles = [omsi_sim::collision::Obb::from_box([4.0; 6], at, 0.0)];
        assert!(bodies[0]
            .collide([2.5, 12.0, 3.0, 0.0, 0.0, 1.5], &obstacles, &|_| false, DT)
            .is_empty());
        let b = &bodies[0];
        assert_eq!(
            (b.position(), b.orientation()),
            (at, turned),
            "its physics stays off"
        );
        assert_eq!(b.velocity(), Vec3::ZERO);
    }
}

/// Checks: D-12
#[test]
fn placed_again_a_tipped_bus_stands_on_its_wheels_and_drives() {
    let (mut bodies, _) = kicked(&v1_solo_4x2(), Engine::Depot, 3.0, 6.0);
    assert!(bodies[0].tipped());
    bodies[0].place(glam::DVec3::ZERO, 0.0);
    assert!(!bodies[0].tipped());
    let (_, joints) = build(&v1_solo_4x2(), Engine::Depot);
    let brakes = vec![vec![0.0; bodies[0].wheels().len()]];
    for _ in 0..120 {
        let drive = hold_speed(&bodies, 5.0);
        step(&mut bodies, &joints, &brakes, drive, 0.0);
    }
    assert!(bank(&bodies).abs() < 1.0);
    assert!(bodies[0].forward_speed() > 2.0, "it drives off");
}

/// Checks: D-12
#[test]
fn a_coach_thrown_into_a_fishhook_on_a_dry_road_rolls_over() {
    let defs = v6_coach();
    let (mut bodies, joints) = build(&defs, Engine::Depot);
    launch(&mut bodies, 22.0);
    let brakes = vec![vec![0.0; bodies[0].wheels().len()]];
    for i in 0..(6.0 / DT) as usize {
        let t = i as f32 * DT;
        let steer = if t < 0.3 {
            0.0
        } else if t < 1.3 {
            1.0
        } else {
            -1.0
        };
        let drive = if t < 1.0 {
            hold_speed(&bodies, 22.0)
        } else {
            0.0
        };
        step(&mut bodies, &joints, &brakes, drive, steer);
    }
    assert!(
        bodies[0].tipped(),
        "79 km/h, full lock one way then the other"
    );
    assert!(bank(&bodies).abs() > 89.0);
}

/// Checks: C-8
#[test]
fn under_omsi_classic_the_safety_net_still_sets_it_back_on_its_wheels() {
    let (bodies, most) = kicked(&v1_solo_4x2(), Engine::Classic, 3.0, 6.0);
    assert!(most > 70.0, "it leaned to the net: {most:.1}");
    assert!(!bodies[0].tipped());
    assert!(bank(&bodies).abs() < 1.0, "back on its wheels");
}

/// `D-12`: once the bus lies on its side its `[isshadow]` blob is no longer drawn (it would
/// stand up beside the body, laid on the plane through the wheels); the other meshes still are,
/// and put back on its wheels the blob shows again.
#[test]
fn a_tipped_bus_shows_no_shadow_blob() {
    let mut v = shadowed_bus();
    for _ in 0..120 {
        v.update(DT);
    }
    assert!(v.mesh_props[SHADOW].visible && v.mesh_props[BODY].visible);
    v.rigid_mut().unwrap().set_omega(Vec3::new(0.0, 3.0, 0.0));
    for _ in 0..(6.0 / DT) as usize {
        v.update(DT);
    }
    assert!(v.tipped(), "the kick did not tip the bus");
    assert!(!v.mesh_props[SHADOW].visible, "shadow blob still drawn");
    assert!(v.mesh_props[BODY].visible, "body hidden");
    v.teleport(glam::DVec3::ZERO, 0.0);
    v.update(DT);
    assert!(!v.tipped() && v.mesh_props[SHADOW].visible);
}

/// The model's body mesh and its `[isshadow]` blob.
const BODY: usize = 0;
const SHADOW: usize = 1;

/// V1 under Project Depot Physics on the flat, its model a body mesh and a shadow blob.
fn shadowed_bus() -> omsi_sim::VehicleInstance {
    use omsi_sim::vehicle::VehicleMesh;
    use omsi_sim::{SimClock, VehicleHost, VehicleInstance, VehicleType};
    use std::sync::Arc;
    let mut model = omsi_model::Model::default();
    for is_shadow in [false, true] {
        model.meshes.push(omsi_model::MeshDef {
            is_shadow,
            ..Default::default()
        });
    }
    let meshes = (0..2)
        .map(|def_index| VehicleMesh {
            def_index,
            data: Default::default(),
            file: Default::default(),
            materials: Vec::new(),
            overrides: Vec::new(),
            pivot: glam::Mat4::IDENTITY,
            viewpoint: 0,
            skin: Vec::new(),
            keep_winding: false,
            tree: Default::default(),
        })
        .collect();
    let ty = Arc::new(VehicleType {
        def: v1_solo_4x2().remove(0).into(),
        model,
        model_dir: Default::default(),
        program: omsi_script::Program::default().into(),
        meshes,
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    let mut v = VehicleInstance::new(ty, VehicleHost::new(SimClock::default()));
    v.set_physics_mode(omsi_cfg::PhysicsMode::Depot);
    v.contact = Some(Arc::new(support::ground::flat) as Arc<dyn omsi_sim::physics::Ground>);
    v.enable_rigid_body();
    v
}
