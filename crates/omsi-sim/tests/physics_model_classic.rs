//! Conformance of the player's vehicle in OMSI Classic against the equations of
//! `docs/physics/` (spec 002, phase 2): the engine run on the standard test vehicles
//! (`support::vehicles`) and compared with the closed forms (`support::closed_form`), by the
//! checks of `support::model`.
//!
//! Each check is a module with one test per vehicle (`support::matrix`), named
//! `<check>::<vehicle>`; the module names the equations it checks.

mod support;

use omsi_sim::physics::Engine;
use support::matrix::per_vehicle;
use support::model::{
    alpha_limit_lets_the_tyres_go, articulation_angles, braking_distance, follower_axle_steering,
    follower_kappa_is_its_turn, installed_sag, joints_closed_after_every_frame, pull_away,
    release_by_speed, static_rest, steady_turn,
};

per_vehicle! {
    /// Checks: C-3, C-9, K-1
    static_rest(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| static_rest(defs, Engine::Classic)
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
    ) => |defs| braking_distance(defs, Engine::Classic)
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
    ) => |defs| pull_away(defs, Engine::Classic)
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
    ) => |defs| steady_turn(defs, Engine::Classic)
}

per_vehicle! {
    /// Checks: C-9
    articulation_angles(
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
    ) => |defs| articulation_angles(defs, Engine::Classic)
}

per_vehicle! {
    /// Checks: C-9
    follower_axle_steering(v5_articulated_8x2) => |defs| {
        follower_axle_steering(defs, Engine::Classic)
    }
}

per_vehicle! {
    /// Checks: C-7
    release(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| release_by_speed(defs, Engine::Classic, 0.6)
}

per_vehicle! {
    /// Checks: K-2
    joints_closed(
        v3_articulated_6x2,
        v4_biarticulated,
        v7_articulated_6x2_puller,
    ) => |defs| joints_closed_after_every_frame(defs)
}

per_vehicle! {
    /// Checks: K-4
    follower_kappa(
        v3_articulated_6x2,
        v4_biarticulated,
        v7_articulated_6x2_puller,
    ) => |defs| follower_kappa_is_its_turn(defs)
}

per_vehicle! {
    /// Checks: K-3
    alpha_limit(v3_articulated_6x2, v7_articulated_6x2_puller) => |defs| {
        alpha_limit_lets_the_tyres_go(defs)
    }
}

mod model_ai;

/// The AI's rows (OMSI Classic): `KA-1` the front axle on the lane within 1 cm (SC-006),
/// `KA-4` no roll, `KA-5` the rear sections on their joints.
fn classic_ai_follows_the_lane(defs: Vec<omsi_vehicle::Vehicle>) {
    let front = defs[0]
        .axles
        .iter()
        .map(|a| a.long)
        .fold(f32::MIN, f32::max);
    let (off, roll, gap) = model_ai::route_following(&defs, omsi_cfg::PhysicsMode::Classic, front);
    assert!(off < 0.01, "the front axle {off} m off the lane");
    assert_eq!(roll, 0.0);
    assert!(gap < 0.02, "a joint {gap} m apart");
    // `KA-4`, FR-015: the static sag the scripts read is shared about the origin
    assert!(!model_ai::static_loads_follow_cog(&defs, Engine::Classic));
}

per_vehicle! {
    /// Checks: KA-1, KA-4, KA-5
    ai_route(
        v1_solo_4x2,
        v2_rigid_6x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v5_articulated_8x2,
        v7_articulated_6x2_puller,
        v8_rigid_6x2_twin_steer,
        v9_minibus_4x2,
    ) => |defs| classic_ai_follows_the_lane(defs)
}

per_vehicle! {
    /// Checks: KA-6, KA-6b, KA-7
    ai_release(
        v1_solo_4x2,
        v3_articulated_6x2,
        v4_biarticulated,
        v7_articulated_6x2_puller,
        v9_minibus_4x2,
    ) => |defs| assert!(model_ai::release_and_return(&defs) < 4.0)
}

/// T016: the static sag of an installed bus against what OMSI 2 shows for it, each axle within
/// 1 cm (SC-003). `OMSI_ROOT` is the OMSI 2 folder; `OMSI_SAG_BUS` the front section's `.bus`
/// file under it (by default the Mi5 articulated bus of T004); `OMSI_SAG_CM` the sag of each
/// axle in OMSI 2, in cm, front to back (by default T004's 9.1 9.8 9.1). Skipped without
/// `OMSI_ROOT`.
///
/// Checks: C-3, K-1
#[test]
fn static_sag_installed_bus() {
    let Some(root) = std::env::var_os("OMSI_ROOT") else {
        eprintln!("skipped: OMSI_ROOT is not set");
        return;
    };
    let bus = std::env::var("OMSI_SAG_BUS")
        .unwrap_or_else(|_| "Vehicles/Caio Millennium V byZane/_Mi5_O500UA-e6_F_ZF.bus".into());
    let want: Vec<f64> = std::env::var("OMSI_SAG_CM")
        .unwrap_or_else(|_| "9.1 9.8 9.1".into())
        .split_whitespace()
        .map(|v| {
            v.replace(',', ".")
                .parse()
                .expect("OMSI_SAG_CM: numbers in cm")
        })
        .collect();
    let path = std::path::Path::new(&root).join(bus.replace('\\', "/"));
    let got = installed_sag(&path, Engine::Classic);
    let shown: Vec<String> = got.iter().map(|g| format!("{g:.1}")).collect();
    eprintln!("{}: sag per axle {} cm", path.display(), shown.join(" / "));
    assert_eq!(
        got.len(),
        want.len(),
        "axles: game {}, OMSI_SAG_CM {}",
        got.len(),
        want.len()
    );
    for (i, (g, w)) in got.iter().zip(&want).enumerate() {
        assert!(
            (g - w).abs() <= 1.0,
            "axle {}: {g:.2} cm, OMSI 2 {w} cm",
            i + 1
        );
    }
}
