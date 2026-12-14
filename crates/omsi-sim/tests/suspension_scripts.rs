//! The scripts' view of the suspension types (spec 008, `contracts/bus-entries.md`, T8-16):
//! `Axle_DesignTravel_<n>`, rewritten by the game every frame with minus the travel an air or
//! mixed axle stands at with its nominal pressure, 0 on the other axles (`D-10`).

mod support;

use omsi_model::Model;
use omsi_script::Program;
use omsi_sim::physics::Ground;
use omsi_sim::{SimClock, VehicleHost, VehicleInstance, VehicleType};
use std::path::PathBuf;
use std::sync::Arc;
use support::ground::flat;
use support::vehicles::{v1_solo_4x2, v3_articulated_6x2};

const DT: f32 = 1.0 / 60.0;

/// A vehicle of `def` under Project Depot Physics on the flat, its scripts declaring
/// `Axle_DesignTravel_<n>` for `axles` axles.
fn instance(def: omsi_vehicle::Vehicle, axles: usize) -> VehicleInstance {
    let mut host = VehicleHost::new(SimClock::default());
    host.street_cond = 0.0;
    host.temperature = 15.0;
    let mut v = VehicleInstance::new(vehicle_type(def, axles), host);
    v.set_physics_mode(omsi_cfg::PhysicsMode::Depot);
    v.contact = Some(Arc::new(flat) as Arc<dyn Ground>);
    v
}

fn vehicle_type(def: omsi_vehicle::Vehicle, axles: usize) -> Arc<VehicleType> {
    let mut program = Program::default();
    for n in ["M_Wheel", "Velocity"] {
        program.declare_var(n);
    }
    for a in 0..axles {
        program.declare_var(&format!("Axle_DesignTravel_{a}"));
    }
    Arc::new(VehicleType {
        def: def.into(),
        model: Model::default(),
        model_dir: PathBuf::new(),
        program: program.into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    })
}

fn run(v: &mut VehicleInstance, n: usize) {
    for _ in 0..n {
        v.update(DT);
    }
}

/// Checks: D-10, D-11 (an axle without a type runs as air and reads the design travel; a script's
/// own value lasts one frame)
/// The design travel (m) an air side without `[depot_design_travel]` stands at.
const AIR_T0: f32 = 0.118;

#[test]
fn an_axle_without_a_type_reads_the_air_travel_and_the_game_rewrites_it() {
    let mut v = instance(v1_solo_4x2().remove(0), 2);
    v.enable_rigid_body();
    run(&mut v, 10);
    for a in 0..2 {
        assert_eq!(
            v.var(&format!("Axle_DesignTravel_{a}")),
            Some(-AIR_T0),
            "axle {a}"
        );
    }
    v.set_var("Axle_DesignTravel_1", 0.3);
    run(&mut v, 1);
    assert_eq!(v.var("Axle_DesignTravel_1"), Some(-AIR_T0));
}

/// Checks: D-10 (a rear section's axles answer to their numbers over the whole vehicle)
#[test]
fn a_rear_sections_axles_answer_to_their_numbers_over_the_vehicle() {
    let mut defs = v3_articulated_6x2();
    let rear = vehicle_type(defs.remove(1), 0);
    let mut v = instance(defs.remove(0), 3);
    v.attach_trailer(rear);
    v.enable_rigid_body();
    v.set_var("Axle_DesignTravel_2", 0.3);
    run(&mut v, 10);
    assert_eq!(v.var("Axle_DesignTravel_2"), Some(-AIR_T0));
}

/// Checks: D-10 (scripts that do not declare the variable: nothing is written, nothing fails)
#[test]
fn undeclared_scripts_run_as_before() {
    let mut v = instance(v1_solo_4x2().remove(0), 0);
    v.enable_rigid_body();
    run(&mut v, 10);
    assert_eq!(v.var("Axle_DesignTravel_0"), None);
}

/// Checks: D-10 (an air or mixed axle reads minus its design travel, 0.118 m by default; a
/// leaf axle reads 0)
#[test]
fn an_air_or_mixed_axle_reads_minus_its_design_travel() {
    use omsi_vehicle::SuspensionType;
    for (kind, travel, want) in [
        (SuspensionType::Air, None, -0.118),
        (SuspensionType::Mixed, Some(0.09), -0.09),
        (SuspensionType::Leaf, Some(0.09), 0.0),
    ] {
        let defs = support::vehicles::v1_typed(Some(kind), 1.15, travel);
        let mut v = instance(defs.into_iter().next().unwrap(), 2);
        v.enable_rigid_body();
        run(&mut v, 10);
        for a in 0..2 {
            let got = v.var(&format!("Axle_DesignTravel_{a}")).unwrap();
            assert!(
                (got - want).abs() < 1e-6,
                "{kind:?} axle {a}: {got}, want {want}"
            );
        }
    }
}
