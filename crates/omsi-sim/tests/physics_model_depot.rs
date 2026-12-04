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

// ---------------------------------------------------------------------------------------------
// D-8: the force of each tyre from its slip (spec 007, phase 2)
// ---------------------------------------------------------------------------------------------

mod tyres {
    use super::support::manoeuvre::{hold_speed, run, tail_mean};
    use super::support::model::{build, launch, settled, step, DT};
    use super::support::vehicles::{v1_solo_4x2, v6_coach};
    use glam::Vec3;
    use omsi_sim::physics::{Engine, RigidBody};
    use omsi_sim::testing::physics::domain::params::{
        DRY_GRIP, PEAK_SCALE, SLIDING_SHARE, TYRE_RELAXATION,
    };
    use omsi_sim::testing::physics::implementation::depot::tyre::{
        cornering_stiffness, dugoff, friction, handover_weight, kinematic_slip_angle,
        longitudinal_slip, relax, spin_step, tyre_cornering_stiffness, tyre_force, tyres_per_side,
        SpinInput, TyreInput,
    };
    use omsi_sim::testing::physics::RigidBodyInternals;
    use omsi_vehicle::Vehicle;

    const G: f32 = 9.81;

    fn close(got: f32, want: f32, tolerance: f32) -> bool {
        (got - want).abs() <= tolerance * want.abs().max(1e-6)
    }

    /// Checks: D-8 (Dugoff, the branch below the peak: `λ ≥ 1`, linear in the slip)
    #[test]
    fn dugoff_is_linear_while_the_tyre_holds() {
        let f = dugoff(50_000.0, 0.0, 0.01, 1.0, 300_000.0, 600_000.0);
        assert!(close(f.y, -3_000.0, 1e-5), "{f:?}");
        assert_eq!(f.x, 0.0);
        assert!(!f.sliding);
        let f = dugoff(50_000.0, 0.01, 0.0, 1.0, 300_000.0, 600_000.0);
        // C_s κ / (1 − |κ|)
        assert!(close(f.x, 6_000.0 / 0.99, 1e-5), "{f:?}");
        assert_eq!(f.y, 0.0);
    }

    /// Checks: D-8 (Dugoff, past the peak: `λ < 1`, the force `(1 − λ/2)` of the road's grip)
    #[test]
    fn dugoff_follows_lambda_past_the_peak() {
        // pure cornering: demand 60 kN, λ = 50 / 120
        let f = dugoff(50_000.0, 0.0, 0.2, 1.0, 300_000.0, 600_000.0);
        let lambda = 50_000.0 / 120_000.0;
        assert!(close(f.y, -(1.0 - lambda / 2.0) * 50_000.0, 1e-5), "{f:?}");
        // combined: the resultant is `μ F (2 − λ) / 2` along the slip's direction
        let (kappa, tan) = (0.1_f32, 0.1_f32);
        let demand = ((600_000.0 * kappa).powi(2) + (300_000.0 * tan).powi(2)).sqrt();
        let lambda = 50_000.0 * (1.0 - kappa) / (2.0 * demand);
        let f = dugoff(50_000.0, kappa, tan, 1.0, 300_000.0, 600_000.0);
        let resultant = (f.x * f.x + f.y * f.y).sqrt();
        assert!(
            close(resultant, 50_000.0 * (2.0 - lambda) / 2.0, 1e-4),
            "{f:?}"
        );
        assert!(close(
            f.x / -f.y,
            600_000.0 * kappa / (300_000.0 * tan),
            1e-4
        ));
        // a locked wheel passes the road's grip, in the direction of its slip
        let f = dugoff(50_000.0, -1.0, 0.0, 0.8, 300_000.0, 600_000.0);
        assert!(close(f.x, -0.8 * 50_000.0, 1e-5) && f.y == 0.0, "{f:?}");
        assert!(f.sliding);
    }

    /// Checks: D-8 (the road's grip with the sliding speed, `PEAK_SCALE = 1 / ρ`)
    #[test]
    fn friction_falls_from_the_peak_to_the_road_grip() {
        assert!(close(friction(0.85, 0.0), PEAK_SCALE * 0.85, 1e-6));
        assert!(close(friction(0.85, 1e3), 0.85, 1e-5));
        assert!(close(PEAK_SCALE * SLIDING_SHARE, 1.0, 1e-6));
        assert!(friction(0.85, 2.0) < friction(0.85, 1.0));
    }

    /// Checks: D-8 (a tyre sliding sideways passes the road's grip, `μ F_z`; its peak is at most
    /// 4 % above it at 3 to 25 m/s, FR-003)
    #[test]
    fn the_largest_side_force_is_the_road_grip() {
        let load = 22_600.0;
        for v in [3.0_f32, 8.0, 16.7, 25.0] {
            let tyre = TyreInput {
                load,
                mu: DRY_GRIP,
                tyres: 1.0,
                steered: true,
                v_x: v,
                kappa: 0.0,
            };
            let peak = (1..1500)
                .map(|i| tyre_force(&tyre, i as f32 * 0.001).y.abs())
                .fold(0.0_f32, f32::max);
            let grip = DRY_GRIP * load;
            assert!(
                peak <= 1.04 * grip && peak >= 0.99 * grip,
                "v {v}: peak {peak}, μ F_z {grip}"
            );
            let sliding = tyre_force(&tyre, 1.4).y.abs();
            assert!(
                close(sliding, grip, 0.02),
                "v {v}: sliding {sliding}, μ F_z {grip}"
            );
        }
    }

    /// Checks: D-8 (the slip angle lags over `TYRE_RELAXATION`, by the exact exponential step)
    #[test]
    fn the_slip_angle_follows_over_the_relaxation_length() {
        assert_eq!(relax(0.1, 0.0, 10.0, 0.0), 0.1);
        assert!(relax(0.0, 0.1, 20.0, 1.0) > 0.1 * (1.0 - 1e-6));
        let one = relax(0.0, 0.1, 10.0, 1.0 / 240.0);
        let want = 0.1 * (1.0 - (-10.0 / 240.0 / TYRE_RELAXATION).exp());
        assert!(close(one, want, 1e-5));
        let mut a = 0.0;
        for _ in 0..2_000 {
            a = relax(a, 0.1, 5.0, 1.0 / 240.0);
        }
        assert!(close(a, 0.1, 1e-4));
        assert!(close(kinematic_slip_angle(10.0, 1.0), 0.1_f32.atan(), 1e-6));
        // under the smallest speed it divides by, whichever way the wheel rolls
        assert!(close(kinematic_slip_angle(-0.1, 0.5), 0.5_f32.atan(), 1e-6));
    }

    /// Checks: D-8 (the handover band, 1 to 3 m/s)
    #[test]
    fn the_tyre_forces_take_over_from_one_to_three_metres_a_second() {
        let w: Vec<f32> = [0.5, 1.0, 2.0, 3.0, 4.0, -2.0]
            .iter()
            .map(|&v| handover_weight(v))
            .collect();
        assert_eq!(w, vec![0.0, 0.0, 0.5, 1.0, 1.0, 0.5]);
    }

    /// Checks: D-8 (cornering stiffness against the load, research R-4)
    #[test]
    fn the_cornering_stiffness_grows_less_than_the_load() {
        let per_degree =
            |load: f32| tyre_cornering_stiffness(load) * 180.0_f32.recip() * std::f32::consts::PI;
        assert!(
            close(per_degree(23_000.0), 4_743.0, 0.01),
            "{}",
            per_degree(23_000.0)
        );
        assert!(
            close(per_degree(53_000.0), 6_101.0, 0.03),
            "{}",
            per_degree(53_000.0)
        );
        assert_eq!(per_degree(60_000.0), per_degree(53_000.0));
        // twin tyres share the load; the steered axle gives way by its compliance
        assert!(
            cornering_stiffness(46_000.0, 2.0, false) > cornering_stiffness(46_000.0, 1.0, false)
        );
        assert!(
            cornering_stiffness(23_000.0, 1.0, true) < cornering_stiffness(23_000.0, 1.0, false)
        );
    }

    /// The tyres of each axle side of `def` (D-8 twin rule).
    fn tyres(def: &Vehicle) -> Vec<f32> {
        def.axles
            .iter()
            .map(|a| tyres_per_side(a.max_width, a.min_width))
            .collect()
    }

    /// Checks: D-8 (V6: single front tyres, twin rear tyres, the linear understeer of R-4)
    #[test]
    fn v6_understeers_by_its_tyres() {
        let defs = v6_coach();
        assert_eq!(tyres(&defs[0]), vec![1.0, 2.0]);
        let body = &settled(&defs, Engine::Depot)[0];
        let wheels = body.wheels();
        // K = W_f / C_f − W_r / C_r, per g
        let axle = |front: bool| {
            let side: Vec<_> = wheels
                .iter()
                .filter(|w| (w.attach().y > 0.0) == front)
                .collect();
            let load: f32 = side.iter().map(|w| w.load()).sum();
            let n = if front { 1.0 } else { 2.0 };
            let c: f32 = side
                .iter()
                .map(|w| cornering_stiffness(w.load(), n, front))
                .sum();
            load / c
        };
        let gradient = (axle(true) - axle(false)).to_degrees();
        assert!(
            (gradient - 1.2).abs() <= 0.15,
            "understeer gradient {gradient} °/g"
        );
    }

    /// Checks: D-8 (FR-016: no input makes a force that is not finite, nor a panic)
    #[test]
    fn the_tyre_law_takes_any_input() {
        let odd = [
            0.0,
            -1.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1e30,
            -1e-30,
        ];
        for &a in &odd {
            assert!(handover_weight(a).is_finite());
            assert!(kinematic_slip_angle(a, 1.0).is_finite());
            assert!(kinematic_slip_angle(1.0, a).is_finite());
            assert!(relax(0.0, a, 1.0, 0.01).is_finite());
            assert!(relax(a, 0.0, a, a).is_finite() || !a.is_finite());
            assert!(tyre_cornering_stiffness(a).is_finite() || a.is_nan());
            assert!(tyres_per_side(a, 1.0).is_finite());
            assert!(friction(0.8, a).is_finite() || a.is_nan());
            for &b in &odd {
                let f = dugoff(a, b, 0.1, 0.8, 3e5, 6e5);
                assert!(
                    f.x.is_finite() && f.y.is_finite(),
                    "dugoff({a}, {b}): {f:?}"
                );
                let f = dugoff(5e4, 0.1, a, b, 3e5, 6e5);
                assert!(
                    f.x.is_finite() && f.y.is_finite(),
                    "dugoff tan {a} mu {b}: {f:?}"
                );
                let t = TyreInput {
                    load: a,
                    mu: 0.8,
                    tyres: 1.0,
                    steered: false,
                    v_x: b,
                    kappa: 0.0,
                };
                let f = tyre_force(&t, 0.1);
                assert!(
                    f.x.is_finite() && f.y.is_finite(),
                    "tyre_force {a} {b}: {f:?}"
                );
            }
        }
    }

    /// The single-track steady state of contract test-coach.md: for the lateral acceleration
    /// `a_y` (m/s²) of a section at `v` m/s with front wheels at `delta` (rad), the path
    /// curvature `(δ − α_f + α_r) / L`, each axle's slip angle solved so that its two sides
    /// (static loads, the roll moment shared by the axles' roll stiffness) carry its share of
    /// `m a_y`.
    fn single_track_curvature(
        body: &RigidBody,
        def: &Vehicle,
        v: f32,
        delta: f32,
        a_y: f32,
    ) -> f32 {
        let tyres = tyres(def);
        let wheels = body.wheels();
        let axles: Vec<(f32, f32, f32, f32, bool)> = def
            .axles
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let side: Vec<_> = wheels
                    .iter()
                    .filter(|w| (w.attach().y - a.long).abs() < 0.01)
                    .collect();
                let load: f32 = side.iter().map(|w| w.rest_load()).sum();
                let track = 2.0 * side[0].attach().x.abs();
                // roll stiffness ∝ k t²
                let roll = a.spring * track * track;
                (a.long, load, track, roll, i == 0)
            })
            .collect();
        let roll_total: f32 = axles.iter().map(|a| a.3).sum();
        let mass = body.mass();
        let moment = mass * a_y * def.cog_height;
        let slip = |&(_, load, track, roll, steered): &(f32, f32, f32, f32, bool), n: f32| {
            let transfer = moment * roll / roll_total / track;
            let need = load / G * a_y;
            let force = |alpha: f32| {
                [load / 2.0 - transfer, load / 2.0 + transfer]
                    .iter()
                    .map(|&f| {
                        tyre_force(
                            &TyreInput {
                                load: f,
                                mu: DRY_GRIP,
                                tyres: n,
                                steered,
                                v_x: v,
                                kappa: 0.0,
                            },
                            alpha,
                        )
                        .y
                        .abs()
                    })
                    .sum::<f32>()
            };
            let (mut lo, mut hi) = (0.0_f32, 0.3_f32);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if force(mid) < need {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        };
        let alpha_f = slip(&axles[0], tyres[0]);
        let alpha_r = slip(&axles[1], tyres[1]);
        (delta - alpha_f + alpha_r) / (axles[0].0 - axles[1].0)
    }

    /// Checks: D-8 (T7-1, SC-004, FR-017: steady bends of V6 at 0.1 to 0.4 g; the radius
    /// grows with g and follows the single-track steady state within 5 %)
    #[test]
    fn steady_bends_v6_coach() {
        let defs = v6_coach();
        let body = &settled(&defs, Engine::Depot)[0];
        let v = 16.7_f32;
        let mut last = 0.0_f32;
        for step in 0..7 {
            let g = 0.1 + 0.05 * step as f32;
            let steer = g * G / (v * v * defs[0].inv_min_turn_radius);
            let samples = run(
                &defs,
                Engine::Depot,
                v,
                12.0,
                None,
                |t| steer * (t / 2.0).min(1.0),
                |b, _| hold_speed(b, v),
            );
            let a_y = tail_mean(&samples, 0.2, |s| s.lateral);
            let w = tail_mean(&samples, 0.2, |s| s.yaw_rate.abs());
            let speed = tail_mean(&samples, 0.2, |s| s.speed);
            let delta = tail_mean(&samples, 0.2, |s| s.front_angle);
            let radius = speed / w;
            let want = 1.0 / single_track_curvature(body, &defs[0], speed, delta, a_y);
            assert!(
                close(radius, want, 0.05),
                "{g} g: radius {radius} m, single track {want} m"
            );
            let kinematic = 1.0 / (steer * defs[0].inv_min_turn_radius);
            let ratio = radius / kinematic;
            assert!(ratio > last, "{g} g: R / R_kin {ratio} not above {last}");
            last = ratio;
        }
    }

    /// Checks: D-8 (T7-6, SC-003: ramp steer, the front wheels to 13.5° in 2 s, throttle off;
    /// the first wheel lifts between 50 and 70 km/h)
    #[test]
    fn ramp_steer_v6_coach() {
        let defs = v6_coach();
        let first_lift = (40..=80).step_by(2).find(|&kmh| {
            let samples = run(
                &defs,
                Engine::Depot,
                kmh as f32 / 3.6,
                5.0,
                None,
                |t| 0.288 * (t / 2.0).min(1.0),
                |_, _| 0.0,
            );
            samples.iter().any(|s| s.lifted)
        });
        let kmh = first_lift.expect("no wheel lifts up to 80 km/h");
        assert!((50..=70).contains(&kmh), "first wheel lift at {kmh} km/h");
    }

    /// Checks: D-8 (T7-2, T7-3: a double lane change at 60 km/h, 0.5 Hz. Asking 0.1 g the yaw
    /// follows the linear single track; asking 0.8 g the coach runs wide, the yaw lagging the
    /// steering and the return yaw under the linear one)
    #[test]
    fn double_lane_change_v6_coach() {
        let defs = v6_coach();
        let v = 16.7_f32;
        let return_yaw = |g: f32| {
            let amplitude = g * G / (v * v * defs[0].inv_min_turn_radius);
            let samples = run(
                &defs,
                Engine::Depot,
                v,
                6.0,
                None,
                |t| {
                    if t < 2.0 {
                        amplitude * (std::f32::consts::PI * t).sin()
                    } else {
                        0.0
                    }
                },
                |b, _| hold_speed(b, v),
            );
            assert!(samples.iter().all(|s| s.yaw_rate.is_finite()));
            let peak = samples
                .iter()
                .filter(|s| s.t > 1.0 && s.t < 2.5)
                .map(|s| s.yaw_rate.abs())
                .fold(0.0_f32, f32::max);
            (peak / amplitude, samples)
        };
        let (linear, gentle) = return_yaw(0.1);
        assert!(gentle.iter().all(|s| s.holding), "a tyre slid asking 0.1 g");
        let (limit, _) = return_yaw(0.8);
        assert!(
            limit < 0.9 * linear,
            "return yaw per steer {limit} against {linear}"
        );
    }

    /// Checks: D-8 (T7-9, FR-008: through the handover band the path's lateral acceleration
    /// changes smoothly)
    #[test]
    fn speed_sweep_through_the_band_v6_coach() {
        let defs = v6_coach();
        let samples = run(
            &defs,
            Engine::Depot,
            0.5,
            30.0,
            None,
            |_| 0.25,
            |b, t| hold_speed(b, 0.5 + 3.5 * (t / 25.0).min(1.0)),
        );
        let limit = 0.05 * DRY_GRIP * G;
        for pair in samples.windows(2).skip(60) {
            let step = (pair[1].lateral - pair[0].lateral).abs();
            assert!(
                step < limit,
                "at {} s, {} m/s: a_y step {step}",
                pair[1].t,
                pair[1].speed
            );
        }
        assert!(samples.last().unwrap().speed > 3.5);
    }

    /// Checks: D-8 (T7-12: reversing at 15 km/h at a quarter of the lock, the yaw follows the
    /// path the other way)
    #[test]
    fn reverse_at_a_quarter_lock_v6_coach() {
        let defs = v6_coach();
        let v = -15.0 / 3.6;
        let samples = run(
            &defs,
            Engine::Depot,
            v,
            15.0,
            None,
            |_| 0.25,
            |b, _| hold_speed(b, v),
        );
        let speed = tail_mean(&samples, 0.2, |s| s.speed);
        let w = tail_mean(&samples, 0.2, |s| s.yaw_rate);
        let want = speed * 0.25 * defs[0].inv_min_turn_radius;
        assert!(close(w, want, 0.02), "yaw {w} rad/s, v κ {want}");
    }

    /// Checks: D-8 (T7-13, FR-003: on ice the demand rises 0.02 g a second; the largest lateral
    /// acceleration is within 5 % of `μ g`, then the coach slides)
    #[test]
    fn steady_bend_on_ice_v6_coach() {
        let defs = v6_coach();
        let (v, mu) = (12.0_f32, 0.175_f32);
        let samples = run(
            &defs,
            Engine::Depot,
            v,
            15.0,
            Some(mu),
            |t| (0.02 * t * G / (v * v * defs[0].inv_min_turn_radius)).min(1.0),
            |b, _| hold_speed(b, v),
        );
        let largest = samples.iter().map(|s| s.lateral).fold(0.0_f32, f32::max);
        assert!(
            close(largest, mu * G, 0.05),
            "largest a_y {largest}, μ g {}",
            mu * G
        );
        assert!(samples.iter().any(|s| !s.holding), "the coach never slid");
    }

    /// Checks: D-8 (T7-8, SC-004: the full lock at 5 km/h turns on the radius of the lock,
    /// 1 / `[inv_min_turnradius]`, within 2 %)
    #[test]
    fn full_lock_at_walking_pace_v6_coach() {
        let defs = v6_coach();
        let v = 5.0 / 3.6;
        let samples = run(
            &defs,
            Engine::Depot,
            v,
            20.0,
            None,
            |_| 1.0,
            |b, _| hold_speed(b, v),
        );
        let radius = tail_mean(&samples, 0.2, |s| s.speed / s.yaw_rate.abs());
        let want = 1.0 / defs[0].inv_min_turn_radius;
        assert!(
            close(radius, want, 0.02),
            "radius {radius} m, lock {want} m"
        );
    }

    /// Checks: D-8 (T7-10, FR-018: a loose body under Depot, the AI's, pushed sideways at
    /// 30 km/h: its tyres pass the forces of the law)
    #[test]
    fn loose_body_pushed_sideways_v1_solo_4x2() {
        let defs = v1_solo_4x2();
        let mut body = settled(&defs, Engine::Depot).remove(0);
        let (v, across) = (30.0 / 3.6, 0.4_f32);
        let r = body.orientation();
        body.set_velocity(r.mul_vec3(Vec3::new(across, v, 0.0)));
        for w in body.wheels_mut() {
            w.set_spin(v / w.radius());
        }
        let tyres = tyres(&defs[0]);
        let want: f32 = body
            .wheels()
            .iter()
            .map(|w| {
                let axle = defs[0]
                    .axles
                    .iter()
                    .position(|a| (a.long - w.attach().y).abs() < 0.01)
                    .unwrap();
                let tyre = TyreInput {
                    load: w.load(),
                    mu: w.mu(),
                    tyres: tyres[axle],
                    steered: axle == 0,
                    v_x: v,
                    kappa: 0.0,
                };
                tyre_force(&tyre, kinematic_slip_angle(v, across)).y
            })
            .sum();
        let brakes = vec![0.0; body.wheels().len()];
        body.step(DT, 0.0, &brakes, 0.0, &super::support::ground::flat);
        let now = r.inverse().mul_vec3(body.velocity()).x;
        let pushed = (now - across) * body.mass() / DT;
        assert!(
            close(pushed, want, 0.1),
            "side force {pushed} N, law {want} N"
        );
    }

    /// Checks: D-8 (T7-7, SC-004: parked on 8 % with the parking brake, the coach stays within
    /// 1 cm for 60 s, under the band nothing changed)
    #[test]
    fn parked_on_a_grade_v6_coach() {
        use omsi_sim::physics::GroundProbe;
        let defs = v6_coach();
        let grade = |_x: f64, y: f64, _top: f64| GroundProbe {
            below: Some(0.08 * y),
            above: None,
        };
        let mut body = settled(&defs, Engine::Depot).remove(0);
        let brakes = vec![30_000.0; body.wheels().len()];
        for _ in 0..300 {
            body.step(DT, 0.0, &brakes, 0.0, &grade);
        }
        let start = body.position();
        for _ in 0..3_600 {
            body.step(DT, 0.0, &brakes, 0.0, &grade);
        }
        let moved = (body.position() - start).length();
        assert!(moved < 0.01, "moved {moved} m");
    }

    /// The test ABS of contract test-coach.md: each wheel's brake opens while the wheel turns
    /// under 80 % of the road's speed and closes again above 95 %.
    struct Abs {
        open: Vec<Vec<bool>>,
    }

    impl Abs {
        fn new(bodies: &[RigidBody]) -> Abs {
            Abs {
                open: bodies
                    .iter()
                    .map(|b| vec![false; b.wheels().len()])
                    .collect(),
            }
        }

        fn brakes(&mut self, bodies: &[RigidBody], full: &[Vec<f32>]) -> Vec<Vec<f32>> {
            bodies
                .iter()
                .zip(&mut self.open)
                .zip(full)
                .map(|((b, open), full)| {
                    let road = b.forward_speed().abs();
                    b.wheels()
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
                })
                .collect()
        }
    }

    /// A coach driven at `v` m/s with the steering at `steer` (0 for straight on), held there
    /// for `settle` s, then braked with every wheel's brake at twice its static load (enough to
    /// lock it), through the test ABS or not, until it stops or `secs` s pass: each frame after
    /// the brakes close, the time since, the speed and the path's curvature (1/m, from the turn
    /// of the velocity; positive towards the side the coach turned to before the brakes).
    fn braked(v: f32, steer: f32, settle: f32, secs: f32, abs: bool) -> Vec<(f32, f32, f32)> {
        let defs = v6_coach();
        let (mut bodies, joints) = build(&defs, Engine::Depot);
        launch(&mut bodies, v);
        let open: Vec<Vec<f32>> = bodies.iter().map(|b| vec![0.0; b.wheels().len()]).collect();
        for _ in 0..(settle / DT) as usize {
            let torque = hold_speed(&bodies, v);
            step(&mut bodies, &joints, &open, torque, steer);
        }
        let full: Vec<Vec<f32>> = bodies
            .iter()
            .map(|b| b.wheels().iter().map(|w| 2.0 * w.rest_load()).collect())
            .collect();
        let side = -bodies[0].omega().z.signum();
        let mut test_abs = Abs::new(&bodies);
        let mut out = Vec::new();
        for i in 0..(secs / DT) as usize {
            let before = bodies[0].velocity();
            let brakes = if abs {
                test_abs.brakes(&bodies, &full)
            } else {
                full.clone()
            };
            step(&mut bodies, &joints, &brakes, 0.0, steer);
            let after = bodies[0].velocity();
            let (a, b) = (before.truncate(), after.truncate());
            let turned = -a.perp_dot(b).atan2(a.dot(b)) * side;
            let speed = b.length();
            out.push((i as f32 * DT + DT, speed, turned / (speed * DT).max(1e-6)));
            if speed < 0.05 {
                break;
            }
        }
        out
    }

    /// The steering that asks 0.2 g of the coach at `v` m/s, and the curvature it asks.
    fn bend(v: f32) -> (f32, f32) {
        let kappa = 0.2 * G / (v * v);
        (kappa / v6_coach()[0].inv_min_turn_radius, kappa)
    }

    /// Checks: D-8 (T7-4, SC-002: a braked bend at 50 km/h with every wheel locked; within
    /// 0.5 s the path bends towards the turn by under 30 % of the curvature asked, and no more
    /// after that while the tyres' forces act)
    #[test]
    fn locked_wheels_lose_the_steering_v6_coach() {
        let v = 50.0 / 3.6;
        let (steer, kappa) = bend(v);
        let path = braked(v, steer, 5.0, 2.0, false);
        let lost = path
            .iter()
            .position(|p| p.2 < 0.3 * kappa)
            .expect("the path kept its bend");
        assert!(
            path[lost].0 <= 0.5,
            "the bend held until {} s",
            path[lost].0
        );
        let most = path[lost..]
            .iter()
            .filter(|p| p.1 > 3.0)
            .fold(f32::MIN, |m, p| m.max(p.2));
        assert!(
            most < 0.3 * kappa,
            "the path bent back towards the turn by {most} 1/m, asked {kappa}"
        );
    }

    /// Checks: D-8 (T7-5, SC-002: the same braked bend through the test ABS; after its first
    /// cycle the path keeps at least 70 % of the curvature asked while the tyres' forces act,
    /// over a quarter of a second, about the ABS's cycle, at a time)
    #[test]
    fn a_script_abs_keeps_the_steering_v6_coach() {
        let v = 50.0 / 3.6;
        let (steer, kappa) = bend(v);
        let path = braked(v, steer, 5.0, 6.0, true);
        let acting: Vec<f32> = path
            .iter()
            .filter(|p| p.0 > 0.25 && p.1 > 3.0)
            .map(|p| p.2)
            .collect();
        let window = (0.25 / DT) as usize;
        let least = acting
            .windows(window)
            .map(|w| w.iter().sum::<f32>() / w.len() as f32)
            .fold(f32::MAX, f32::min);
        assert!(
            least >= 0.7 * kappa,
            "path curvature down to {least} 1/m, asked {kappa}"
        );
    }

    /// Checks: D-8 (US2 scenario 3: a full stop on the straight from 50 km/h stops with and
    /// without the test ABS, the distances no further apart than the tyre's peak grip over its
    /// sliding grip allows, 5 % more for the ABS's on and off cycle)
    #[test]
    fn a_straight_stop_with_and_without_abs_v6_coach() {
        let v = 50.0 / 3.6;
        let distance = |abs: bool| {
            let path = braked(v, 0.0, 1.0, 20.0, abs);
            let last = path.last().unwrap();
            assert!(last.1 < 0.05, "still at {} m/s after 20 s", last.1);
            path.iter().map(|p| p.1 * DT).sum::<f32>()
        };
        let (locked, abs) = (distance(false), distance(true));
        assert!(
            locked * PEAK_SCALE * 1.05 >= abs && locked <= PEAK_SCALE * 1.05 * abs,
            "locked {locked} m, ABS {abs} m"
        );
    }

    /// Checks: D-8 (R-5: a light wheel, `achse_inertia_inv` 0.02, under full brake at 1 and at
    /// 30 m/s: its spin never turns back nor rings over 10 substeps)
    #[test]
    fn a_light_wheel_under_full_brake_is_stable() {
        let (load, r, h) = (30_000.0_f32, 0.5_f32, 1.0 / 240.0);
        for v in [1.0_f32, 30.0] {
            let force = |omega: f32| {
                let t = TyreInput {
                    load,
                    mu: DRY_GRIP,
                    tyres: 1.0,
                    steered: false,
                    v_x: v,
                    kappa: longitudinal_slip(omega, r, v),
                };
                tyre_force(&t, 0.0).x
            };
            let mut omega = v / r;
            let mut last_change = 0.0_f32;
            let mut rings = 0;
            for _ in 0..10 {
                let next = spin_step(
                    SpinInput {
                        omega,
                        radius: r,
                        inertia_inv: 0.02,
                        drive: 0.0,
                        brake: 1.5 * DRY_GRIP * load,
                        h,
                    },
                    force,
                );
                assert!(next.is_finite() && next >= 0.0, "{v} m/s: spin {next}");
                let change = next - omega;
                if change * last_change < 0.0 && change.abs() > 1e-3 {
                    rings += 1;
                }
                last_change = change;
                omega = next;
            }
            assert!(rings == 0, "{v} m/s: the spin rang {rings} times");
        }
    }

    /// Checks: D-8 (T040, US3 scenario 1: in the substep a wheel of V6 lifts in a ramp steer at
    /// 70 km/h, every tyre still on the ground passes the force the law gives for its own load and
    /// slips, and the lifted one passes none)
    #[test]
    fn a_lifted_wheel_leaves_the_other_tyres_to_their_own_slip_v6_coach() {
        let defs = v6_coach();
        let (mut bodies, joints) = build(&defs, Engine::Depot);
        let v = 70.0 / 3.6;
        launch(&mut bodies, v);
        let brakes: Vec<Vec<f32>> = bodies.iter().map(|b| vec![0.0; b.wheels().len()]).collect();
        let lifted = (0..(5.0 / DT) as usize).find(|&i| {
            let t = i as f32 * DT;
            step(
                &mut bodies,
                &joints,
                &brakes,
                0.0,
                0.288 * (t / 2.0).min(1.0),
            );
            bodies[0].wheels().iter().any(|w| !w.on_ground())
        });
        assert!(lifted.is_some(), "no wheel lifted at 70 km/h");
        let b = &bodies[0];
        for (i, w) in b.wheels().iter().enumerate() {
            let trace = b.tyre_trace(i);
            if !w.on_ground() {
                assert!(trace.is_none(), "the lifted wheel {i} still has a force");
                continue;
            }
            let t = trace.expect("a tyre on the ground has a force");
            let input = TyreInput {
                load: t.load,
                mu: t.mu,
                tyres: t.tyres,
                steered: t.steered,
                v_x: t.v_x,
                kappa: t.kappa,
            };
            let want = tyre_force(&input, t.slip_angle);
            assert!(
                t.load > 0.0 && t.x == want.x && t.y == want.y,
                "wheel {i}: passed ({}, {}) N, the law ({}, {}) N",
                t.x,
                t.y,
                want.x,
                want.y
            );
        }
    }
}
