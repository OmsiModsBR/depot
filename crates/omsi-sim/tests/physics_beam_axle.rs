//! `D-11` (spec 010): a beam axle's springs at their own track, its anti-roll bar, its roll
//! centre and its dampers' rebound share, on the axles whose file gives them.

mod support;

use glam::Vec3;
use omsi_sim::physics::{step_train, BodyInputs, Engine, RigidBody};
use omsi_vehicle::{SuspensionType, Vehicle};
use support::ground::flat;
use support::manoeuvre::{bend_and_let_go, hold_speed};
use support::model::{build, launch, step, DT};
use support::vehicles::{v1_physical, v2_tag_steer};

/// The leaf-sprung V1 with physical inertia (calculator springs at 1.8 Hz, ζ 0.35).
fn leaf() -> Vec<Vehicle> {
    v1_physical(Some(SuspensionType::Leaf), 1.8, 0.35)
}

/// `defs` with beam entries on both axles (front, rear): spring track (m), roll centre (m),
/// anti-roll bar as a share of the axle's springs' own roll stiffness `2 k (t_s/2)²`, rebound
/// share. `None` leaves the entry out.
fn with(
    defs: &[Vehicle],
    spring_track: Option<[f32; 2]>,
    roll_centre: Option<[f32; 2]>,
    bar_share: Option<[f32; 2]>,
    rebound: Option<f32>,
) -> Vec<Vehicle> {
    let mut d = defs.to_vec();
    for (i, a) in d[0].axles.iter_mut().enumerate() {
        let k = a.spring * 1000.0;
        let t_s = spring_track.map_or((a.max_width + a.min_width) / 2.0, |t| t[i]);
        a.roll.spring_track = spring_track.map(|t| t[i]);
        a.roll.roll_centre = roll_centre.map(|t| t[i]);
        // (kN m/rad)
        a.roll.antiroll = bar_share.map(|b| b[i] * 2.0 * k * (t_s / 2.0).powi(2) / 1000.0);
        a.roll.rebound_share = rebound;
    }
    d
}

/// A leaf coach's beam axles: springs at 0.80 m (steered) and 0.97 m, roll centres at the hub
/// and 0.2 m over it, anti-roll bars on both axles, rebound share 0.75.
fn leaf_coach() -> Vec<Vehicle> {
    with(
        &leaf(),
        Some([0.80, 0.97]),
        Some([0.47, 0.67]),
        Some([3.0, 2.0]),
        Some(0.75),
    )
}

/// The steady roll (deg) and lateral acceleration (m/s²) at the end of the bend of
/// `bend_and_let_go`, and the samples after the let-go.
fn bend(defs: &[Vehicle]) -> (f32, f32, Vec<f32>) {
    let s = bend_and_let_go(defs, Engine::Depot);
    let at = |t: f32| s[(t / DT) as usize];
    let after = s[(10.0 / DT) as usize..].iter().map(|x| x.0).collect();
    (at(9.5).0, at(9.5).1, after)
}

/// Checks: D-11 (T10-1). With the springs at the tyres, the roll centre on the road, no bar and
/// no rebound share, a beam axle is `D-10`'s, frame for frame.
#[test]
fn neutral_entries_are_the_plain_axle_frame_for_frame() {
    // (`achse_minwidth` = `achse_maxwidth`: OMSI's strut lever is the tyres' too)
    let mut plain = leaf();
    for a in plain[0].axles.iter_mut() {
        a.min_width = a.max_width;
    }
    let track = plain[0].axles[0].max_width;
    let neutral = with(
        &plain,
        Some([track, track]),
        Some([0.0, 0.0]),
        Some([0.0, 0.0]),
        None,
    );
    let a = bend_and_let_go(&plain, Engine::Depot);
    let b = bend_and_let_go(&neutral, Engine::Depot);
    assert_eq!(a, b);
}

/// Checks: D-11 (T019, leaf with entries). A leaf coach with its beam axles' springs, roll
/// centres and bars rolls 3 to 8°/g in a steady bend and stands straight again within 3 s of
/// the let-go; its springs alone at their track (no bar, roll centre on the road) roll it far
/// more than OMSI's strut lever did.
#[test]
fn a_leaf_coach_rolls_by_its_springs_bars_and_roll_centres() {
    let per_g = |(roll, a, _): &(f32, f32, Vec<f32>)| roll.abs() / (a / 9.81);
    let coach = bend(&leaf_coach());
    let roll = per_g(&coach);
    assert!((3.0..=8.0).contains(&roll), "{roll} deg/g");
    let settled = (3.0 / DT) as usize;
    let late = coach.2[settled..]
        .iter()
        .fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(late < 0.1, "{late} deg 3 s after the let-go");
    let springs_only = per_g(&bend(&with(&leaf(), Some([0.80, 0.97]), None, None, None)));
    let omsi = per_g(&bend(&leaf()));
    assert!(springs_only > 3.0 * omsi, "{springs_only} vs {omsi} deg/g");
}

/// The body's pose and the tyres' loads at the end of a steady bend.
fn steady_bend(defs: &[Vehicle]) -> RigidBody {
    let (mut bodies, joints) = build(defs, Engine::Depot);
    launch(&mut bodies, 10.0);
    let brakes = vec![vec![0.0; bodies[0].wheels().len()]];
    for i in 0..(10.0 / DT) as usize {
        let steer = 0.25 * (i as f32 * DT - 1.0).clamp(0.0, 1.0);
        let torque = hold_speed(&bodies, 10.0);
        step(&mut bodies, &joints, &brakes, torque, steer);
    }
    bodies.remove(0)
}

/// Checks: D-11 (T10-7). In a steady bend the load the beam axles move between their tyres
/// closes the statics of the whole bus: the tyres' loads (less the axles' own weight) about the
/// centre of gravity balance the bend's pull at its height, within 5 %. (A roll centre's moment
/// taken off the body and not handed to the tyres, or handed the wrong way, misses it by about
/// its own size.)
#[test]
fn the_load_moved_between_the_tyres_closes_the_statics() {
    let b = steady_bend(&leaf_coach());
    let rot = b.orientation();
    let right = {
        let r = rot.mul_vec3(Vec3::X);
        Vec3::new(r.x, r.y, 0.0).normalize()
    };
    let tyres: f32 = b
        .wheels()
        .iter()
        .map(|w| {
            let hub = rot.mul_vec3(w.attach() + Vec3::Z * w.compression() - b.cog());
            (w.load() - w.unsprung() * 9.81) * hub.dot(right)
        })
        .sum();
    let pull = b.mass() * b.omega().z * b.forward_speed() * b.position().z as f32;
    assert!(
        (tyres / pull - 1.0).abs() < 0.05,
        "tyres {tyres} N m against the pull {pull} N m"
    );
}

/// The body's height (m) over the 4 s after a downward kick of a standing `defs`.
fn heave_after_kick(defs: &[Vehicle]) -> Vec<f32> {
    let (mut bodies, joints) = build(defs, Engine::Depot);
    let brakes = vec![vec![0.0; bodies[0].wheels().len()]];
    for _ in 0..(3.0 / DT) as usize {
        step(&mut bodies, &joints, &brakes, 0.0, 0.0);
    }
    let rest = bodies[0].position().z as f32;
    let v = bodies[0].velocity();
    bodies[0].set_velocity(v - Vec3::Z * 0.3);
    (0..(4.0 / DT) as usize)
        .map(|_| {
            step(&mut bodies, &joints, &brakes, 0.0, 0.0);
            bodies[0].position().z as f32 - rest
        })
        .collect()
}

/// The swings' extremes of `xs` (m), in order.
fn extremes(xs: &[f32]) -> Vec<f32> {
    (1..xs.len() - 1)
        .filter(|&i| (xs[i] - xs[i - 1]) * (xs[i + 1] - xs[i]) < 0.0)
        .map(|i| xs[i])
        .collect()
}

/// The log decrement `πζ/√(1 − ζ²)` of half a swing with damping ratio `zeta`, and back.
fn decrement(zeta: f32) -> f32 {
    std::f32::consts::PI * zeta / (1.0 - zeta * zeta).sqrt()
}
fn ratio_of(decrement: f32) -> f32 {
    let x = decrement / std::f32::consts::PI;
    x / (1.0 + x * x).sqrt()
}

/// Checks: D-11 (T10-6). With a rebound share of 0.75 a kicked bus rises back slower than it
/// falls: each half swing decays by its own damping, bump `2c(1 − r)` and rebound `2c r`, and the
/// ratio of their decrements is the closed form's within 10 % (the mean damping ratio read from
/// the same bus with dampers alike both ways).
#[test]
fn the_dampers_hold_the_rebound() {
    let coil = v1_physical(Some(SuspensionType::Coil), 1.8, 0.25);
    let half = |xs: &[f32], k: usize| -(extremes(xs)[k + 1] / extremes(xs)[k]).abs().ln();
    // (the first extreme is the bottom of the kick: then a rebound half, a bump half)
    let alike = heave_after_kick(&with(&coil, Some([0.97, 0.97]), None, None, None));
    let zeta = ratio_of(0.5 * (half(&alike, 0) + half(&alike, 1)));
    let split = heave_after_kick(&with(&coil, Some([0.97, 0.97]), None, None, Some(0.75)));
    let (rebound, bump) = (half(&split, 0), half(&split, 1));
    let want = decrement(zeta * 1.5) / decrement(zeta * 0.5);
    assert!(rebound > bump, "rebound {rebound}, bump {bump}");
    assert!(
        ((rebound / bump) / want - 1.0).abs() < 0.10,
        "rebound / bump {} against {want} (mean damping ratio {zeta})",
        rebound / bump
    );
}

/// The leaf coach driven into the bend over frames of `frames` seconds: its bank (deg) after
/// each.
fn bend_at(frames: &[f32]) -> Vec<f32> {
    let (mut bodies, joints) = build(&leaf_coach(), Engine::Depot);
    launch(&mut bodies, 10.0);
    let brakes = [vec![0.0; bodies[0].wheels().len()]];
    let mut t = 0.0;
    frames
        .iter()
        .map(|&dt| {
            t += dt;
            let inputs = [BodyInputs {
                brake: &brakes[0],
                steer: Some(0.25 * (t - 1.0).clamp(0.0, 1.0)),
                air: true,
            }];
            let torque = hold_speed(&bodies, 10.0);
            step_train(&mut bodies, &joints, dt, torque, &inputs, &flat);
            bodies[0].heading_pitch_bank().2
        })
        .collect()
}

/// Checks: D-11 (T10-9). At 20 to 300 fps, through pauses and half-second frames, the coach in
/// the bend never rolls beyond twice its steady roll and ends where it ends at 60 fps.
#[test]
fn any_frame_rate_rolls_alike() {
    let reference = *bend_at(&vec![DT; 600]).last().unwrap();
    let mut odd = vec![1.0 / 20.0; 40];
    odd.extend([0.5, 0.0, 0.5, 0.0, 0.0]);
    odd.extend(vec![1.0 / 300.0; 1200]);
    odd.extend(vec![1.0 / 20.0; 60]);
    let other = bend_at(&odd);
    for x in &other {
        assert!(
            x.is_finite() && x.abs() < 2.0 * reference.abs(),
            "{x} deg, steady {reference}"
        );
    }
    let end = *other.last().unwrap();
    assert!(
        (end - reference).abs() < 0.05,
        "{end} deg against {reference} deg at 60 fps"
    );
}

/// Checks: D-11. A 6x2 bus with a steered tag axle and beam entries on every axle, at full lock
/// below 10 km/h (its tyres held, the bend's pull rolling the body), leans steadily into the
/// turn: the tyres' scrubbing forces, whose roll the hold leaves out, are not taken up to the roll
/// centres (they rocked it by ±6°).
#[test]
fn a_steered_tag_bus_at_full_lock_leans_steadily() {
    let mut defs = v2_tag_steer();
    defs[0].moment_of_inertia = [190.0, 17.0, 188.0];
    for a in defs[0].axles.iter_mut() {
        a.suspension = Some(SuspensionType::Air);
        a.roll.spring_track = Some(1.1);
        a.roll.roll_centre = Some(0.7);
        a.roll.antiroll = Some(200.0);
        a.roll.rebound_share = Some(0.75);
    }
    for kmh in [5.0f32, 8.0] {
        let v = kmh / 3.6;
        let (mut bodies, joints) = build(&defs, Engine::Depot);
        launch(&mut bodies, v);
        let brakes = [vec![0.0; bodies[0].wheels().len()]];
        let mut banks = Vec::new();
        for i in 0..(12.0 / DT) as usize {
            let steer = (i as f32 * DT / 1.5).min(1.0);
            let torque = hold_speed(&bodies, v);
            step(&mut bodies, &joints, &brakes, torque, steer);
            banks.push(bodies[0].heading_pitch_bank().2);
        }
        let tail = &banks[(6.0 / DT) as usize..];
        let (lo, hi) = tail
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), x| (l.min(*x), h.max(*x)));
        assert!(hi - lo < 0.05, "{kmh} km/h: bank {lo}..{hi} deg");
    }
}
