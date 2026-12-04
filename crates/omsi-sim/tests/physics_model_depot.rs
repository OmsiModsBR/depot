//! Conformance of the player's vehicle in Project Depot Physics against the equations of
//! `docs/physics/` (spec 002, phase 7): the engine run on the standard test vehicles
//! (`support::vehicles`) and compared with the closed forms (`support::closed_form`), by the
//! checks of `support::model`.
//!
//! Each check is a module with one test per vehicle (`support::matrix`), named
//! `<check>::<vehicle>`; the module names the equations it checks.

mod support;

use omsi_sim::physics::Engine;
use support::matrix::per_vehicle;
use support::model::{
    articulation_angles, braking_distance, follower_axle_steering, pull_away, release_by_speed,
    static_rest, steady_turn,
};
use support::vehicles::v4_biarticulated;

per_vehicle! {
    /// Checks: C-3, C-9, D-1
    static_rest(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| static_rest(defs, Engine::Depot)
}

per_vehicle! {
    /// Checks: C-4, C-5, C-8, C-9
    braking(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| braking_distance(defs, Engine::Depot)
}

per_vehicle! {
    /// Checks: C-4, C-5, C-8, C-9
    pull_away(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| pull_away(defs, Engine::Depot)
}

per_vehicle! {
    /// Checks: C-6, C-7, C-9
    steady_turn(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| steady_turn(defs, Engine::Depot)
}

per_vehicle! {
    /// Checks: C-9
    articulation_angles(
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
    ) => |defs| articulation_angles(defs, Engine::Depot)
}

per_vehicle! {
    /// Checks: C-9
    follower_axle_steering(v5_articulated_8x2) => |defs| {
        follower_axle_steering(defs, Engine::Depot)
    }
}

per_vehicle! {
    /// Checks: C-7
    release(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| release_by_speed(defs, Engine::Depot, 0.6)
}

/// Checks: C-7
#[test]
fn release_v4_biarticulated() {
    // the weight shared about `[cog]` loads the last section's axle with 0.84 of its weight
    // (0.92 about the origin), so the bend the tyres hold lies lower: 0.45 of the limit
    release_by_speed(v4_biarticulated(), Engine::Depot, 0.45);
}

mod model_ai;

/// The AI's rows (Project Depot Physics, today's body unchanged): `DA-1` to `DA-3` the rear
/// axle led along the lane by pure pursuit, within about a metre in a 12 m bend: the look-ahead
/// grows with the wheelbase (`DA-2`), and so does the corner it cuts, up to 0.19 of the
/// wheelbase on the standard vehicles; `DA-5` the sprung body leaning into the bend; `DA-6` the
/// static sag shared about `[cog]`.
fn depot_ai_follows_the_lane(defs: Vec<omsi_vehicle::Vehicle>) {
    let (rot, wheelbase) = omsi_sim::ai::rotation_point(&defs[0]);
    let (off, roll, gap) = model_ai::route_following(&defs, omsi_cfg::PhysicsMode::Depot, rot);
    assert!(
        off < 0.19 * wheelbase as f64,
        "the rotation point {off} m off the lane (wheelbase {wheelbase} m)"
    );
    assert!(roll > 0.3 && roll < 5.0, "roll {roll} deg");
    assert!(gap < 0.02, "a joint {gap} m apart");
    assert!(model_ai::static_loads_follow_cog(&defs, Engine::Depot));
}

per_vehicle! {
    /// Checks: DA-1, DA-2, DA-3, DA-5, DA-6
    ai_route(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| depot_ai_follows_the_lane(defs)
}
