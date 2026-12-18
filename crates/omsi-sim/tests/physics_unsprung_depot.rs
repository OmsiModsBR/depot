//! `D-10` (spec 008, phase 3): the axles' own mass between the road and the body under Project
//! Depot Physics. A bump hits the axle first and the body through its strut; the body bounces,
//! pitches and rolls on its struts in series with the tyres without the axles' mass; the
//! vehicle stands, climbs kerbs and settles as before, at any frame rate, and Classic has none
//! of it.

mod support;

use glam::{DVec3, Vec3};
use omsi_sim::physics::{
    place_train, step_train, support_rest_loads, BodyInputs, Engine, GroundProbe, RigidBody,
};
use omsi_vehicle::Vehicle;
use support::closed_form::{hop_hz, in_series, natural_hz};
use support::ground::{flat, road};
use support::vehicles::{bus, d10, v1_solo_4x2, v1_tuned, v5_articulated_8x2, v9_minibus_4x2};

const DT: f32 = 1.0 / 60.0;
/// The strut's travel limits of `C-3` (m).
const BUMP: f32 = 0.24;
const DROOP: f32 = 0.15;

/// The road at 0, rising by `rise` over `len` metres from y = `at` on (a half cosine; `len` 0: a
/// sharp step).
fn ramp(at: f64, rise: f64, len: f64) -> impl Fn(f64, f64, f64) -> GroundProbe {
    move |_x, y, _top| {
        let u = if len > 0.0 {
            ((y - at) / len).clamp(0.0, 1.0)
        } else if y >= at {
            1.0
        } else {
            0.0
        };
        GroundProbe {
            below: Some(rise * 0.5 * (1.0 - (std::f64::consts::PI * u).cos())),
            above: None,
        }
    }
}

/// A body of `def` put down at the origin facing +y and held by its brakes for ten seconds.
fn settled(def: &Vehicle, engine: Engine) -> RigidBody {
    let mut rb = RigidBody::for_engine(def, &[], engine);
    rb.place(DVec3::ZERO, 0.0);
    let held = vec![5000.0; rb.wheels().len()];
    for _ in 0..600 {
        rb.step(DT, 0.0, &held, 0.0, &flat);
    }
    rb
}

/// Rolling at `v` m/s along +y, the wheels turning with the road.
fn launch(rb: &mut RigidBody, v: f32) {
    rb.set_velocity(rb.orientation().mul_vec3(Vec3::Y) * v);
    for w in rb.wheels_mut() {
        w.set_spin(v / w.radius());
    }
}

/// The times (s) at which `xs`, sampled every `dt`, changes sign, a change counted once the
/// swing has gone past a tenth of its largest value (the noise around zero left out).
fn crossings(xs: &[f32], dt: f32) -> Vec<f32> {
    let band = 0.1 * xs.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    let mut side = 0.0f32;
    let mut out = Vec::new();
    for i in 1..xs.len() {
        if xs[i].abs() < band {
            continue;
        }
        let now = xs[i].signum();
        if side != 0.0 && now != side {
            // the last sign change before here
            let j = (1..=i)
                .rev()
                .find(|&j| xs[j - 1].signum() != xs[j].signum())
                .unwrap_or(i);
            out.push((j as f32 - 1.0 + xs[j - 1] / (xs[j - 1] - xs[j])) * dt);
        }
        side = now;
    }
    out
}

/// The frequency (Hz) of the first swing of `xs`, sampled every `dt`, from its first half
/// (the damped swings die within a period or two).
fn first_swing_hz(xs: &[f32], dt: f32) -> f32 {
    let c = crossings(xs, dt);
    assert!(c.len() >= 2, "no swing: crossings at {c:?}");
    0.5 / (c[1] - c[0])
}

/// The front left side over a 5 cm sharp step at 30 km/h, sampled at 600 Hz: its tyre load,
/// with the body's slow motion taken out (the load less its mean over a hop period).
fn hop_over_step(rb: &mut RigidBody) -> (Vec<f32>, f32) {
    let dt = 1.0 / 600.0;
    launch(rb, 30.0 / 3.6);
    let free = vec![0.0; rb.wheels().len()];
    let step = ramp(6.0, 0.05, 0.0);
    let mut loads = Vec::new();
    while rb.wheels()[0].ground_z() < 0.02 {
        rb.step(dt, 0.0, &free, 0.0, &step);
    }
    for _ in 0..600 {
        rb.step(dt, 0.0, &free, 0.0, &step);
        loads.push(rb.wheels()[0].load());
    }
    // the hop is far above the body's motion: a centred mean over 60 samples (0.1 s) holds the
    // body's part
    let n = 30;
    let ripple: Vec<f32> = (n..loads.len() - n)
        .map(|i| loads[i] - loads[i - n..i + n].iter().sum::<f32>() / (2 * n) as f32)
        .collect();
    (ripple, dt)
}

/// T8-1 (SC-002 hop, SC-003 decay): the front axle of V1 hops on its tyre between 8 and
/// 15 Hz, at the closed form's frequency within 15 %, and its hop dies to a tenth within 0.5 s;
/// the player's bus and a loose AI body built with the same engine alike (FR-015).
#[test]
fn the_axle_hops_on_its_tyre_over_a_step_and_settles() {
    let def = &d10(v1_solo_4x2())[0];
    for player in [true, false] {
        let mut rb = settled(def, Engine::Depot);
        if player {
            rb.lead();
        }
        let w = &rb.wheels()[0];
        let want = hop_hz(w.spring() as f64, w.tyre_k() as f64, w.unsprung() as f64) as f32;
        let (ripple, dt) = hop_over_step(&mut rb);
        let hz = first_swing_hz(&ripple, dt);
        assert!(
            (8.0..=15.0).contains(&hz) && (hz - want).abs() < 0.15 * want,
            "player {player}: hop at {hz:.1} Hz, closed form {want:.1} Hz"
        );
        let peak = |a: usize, b: usize| ripple[a..b].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let (first, late) = (peak(0, 60), peak(270, 330));
        assert!(
            late < 0.1 * first,
            "player {player}: hop {first:.0} N, still {late:.0} N after 0.5 s"
        );
    }
}

/// T8-14 (SC-001): under Classic the side has no mass of its own and no tyre spring; its travel
/// follows the ground at once, as before.
#[test]
fn classic_has_no_axle_mass() {
    let def = &d10(v1_solo_4x2())[0];
    let mut rb = settled(def, Engine::Classic);
    assert!(rb
        .wheels()
        .iter()
        .all(|w| w.unsprung() == 0.0 && w.tyre_k() == 0.0));
    let (ripple, _) = hop_over_step(&mut rb);
    let late = ripple[270..330].iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(late < 200.0, "Classic rings at {late:.0} N");
}

/// T8-2 (SC-002): V1 with calculator values (1.15 Hz, damping 0.3) bounces between 1.0 and
/// 1.5 Hz, and bounces, pitches and rolls within 10 % of its struts in series with its tyres
/// on the body without its axles (the closed forms undamped: the damping lowers the swing by
/// less than 5 %; the roll about the roll centres on the road).
#[test]
fn the_body_swings_on_struts_and_tyres_in_series() {
    let def = &d10(v1_tuned(1.15, 0.3))[0];
    let rb = settled(def, Engine::Depot);
    let ws = rb.wheels();
    let cog = rb.cog();
    let axles: f32 = ws.iter().map(|w| w.unsprung()).sum();
    let sprung = rb.mass() - axles;
    let k = |w: &omsi_sim::physics::RigidWheel| in_series(w.spring() as f64, w.tyre_k() as f64);
    let k_up: f64 = ws.iter().map(k).sum();
    let k_pitch: f64 = ws
        .iter()
        .map(|w| k(w) * ((w.attach().y - cog.y) as f64).powi(2))
        .sum();
    let k_roll: f64 = ws
        .iter()
        .map(|w| k(w) * (w.attach().x as f64).powi(2))
        .sum();
    let arm = |w: &omsi_sim::physics::RigidWheel, along: f32| {
        let d = w.attach() - cog;
        w.unsprung() * (along * along + d.z * d.z)
    };
    let i_pitch: f32 =
        rb.inertia().x - ws.iter().map(|w| arm(w, w.attach().y - cog.y)).sum::<f32>();
    let h = rb.position().z;
    let i_roll: f32 = rb.inertia().y - ws.iter().map(|w| arm(w, w.attach().x - cog.x)).sum::<f32>();
    let cases = [
        ("bounce", natural_hz(k_up, sprung as f64)),
        ("pitch", natural_hz(k_pitch, i_pitch as f64)),
        // (the beam axles roll the body about their roll centres, here on the road: it swings
        // about the ground with its weight leaning over, `m h²` more inertia, `m g h` less
        // stiffness, h the centre of gravity's height)
        (
            "roll",
            natural_hz(
                k_roll - sprung as f64 * 9.81 * h,
                i_roll as f64 + sprung as f64 * h * h,
            ),
        ),
    ];
    for (kick, (name, want)) in cases.into_iter().enumerate() {
        let mut rb = settled(def, Engine::Depot);
        let (z0, q0) = (rb.position().z as f32, rb.orientation());
        match kick {
            0 => rb.set_velocity(Vec3::new(0.0, 0.0, 0.1)),
            1 => rb.set_omega(Vec3::new(0.02, 0.0, 0.0)),
            _ => rb.set_omega(Vec3::new(0.0, 0.05, 0.0)),
        }
        let free = vec![0.0; rb.wheels().len()];
        let xs: Vec<f32> = (0..300)
            .map(|_| {
                rb.step(DT, 0.0, &free, 0.0, &flat);
                let (axis, angle) = (q0.inverse() * rb.orientation()).to_axis_angle();
                match kick {
                    0 => rb.position().z as f32 - z0,
                    1 => axis.x * angle,
                    _ => axis.y * angle,
                }
            })
            .collect();
        let hz = first_swing_hz(&xs, DT);
        let want = want as f32;
        assert!(
            (hz - want).abs() < 0.1 * want,
            "{name}: {hz:.2} Hz, closed form {want:.2} Hz"
        );
        if kick == 0 {
            assert!((1.0..=1.5).contains(&hz), "bounce at {hz:.2} Hz");
        }
    }
}

/// T8-6 (SC-007): a 15 cm kerb takes a firm push from a standstill but not the idle creep, and
/// a 60 cm wall stops the bus, as under `C-3`.
#[test]
fn a_kerb_is_climbed_and_a_wall_is_not() {
    let climb = |g: &dyn Fn(f64, f64, f64) -> GroundProbe, torque: f32| {
        let mut rb = settled(&bus(), Engine::Depot);
        let free = vec![0.0; rb.wheels().len()];
        for _ in 0..600 {
            rb.step(DT, torque, &free, 0.0, g);
        }
        (rb.origin().y + 3.238, rb)
    };
    let kerb = road(6.0, 0.15);
    let (front, rb) = climb(&kerb, 9500.0);
    assert!(front > 9.0, "front axle at {front}");
    assert!((rb.wheels()[0].ground_z() - 0.15).abs() < 0.01);
    let (front, _) = climb(&kerb, 1400.0);
    assert!(
        front < 6.0,
        "idle creep climbed the kerb: front axle at {front}"
    );
    let (front, _) = climb(&road(6.0, 0.6), 6000.0);
    assert!(front < 6.0 && front > 5.3, "front axle at {front}");
}

/// T8-6 (US3): with one front wheel on a 15 cm kerb the axle tilts with the kerb, far more than
/// the body; in a steady bend the axle stays nearly level while the body leans (the axle's
/// tilt, from its tyres' deflections, under a tenth of the body's roll).
#[test]
fn the_axle_tilts_with_the_kerb_and_not_with_the_body() {
    let def = &d10(v1_solo_4x2())[0];
    // the front left wheel (x < 0, y > 0) up on a 15 cm kerb
    let kerb = |x: f64, y: f64, _top: f64| GroundProbe {
        below: Some(if x < 0.0 && y > 0.0 { 0.15 } else { 0.0 }),
        above: None,
    };
    let mut rb = RigidBody::for_engine(def, &[], Engine::Depot);
    rb.place(DVec3::ZERO, 0.0);
    let held = vec![5000.0; rb.wheels().len()];
    for _ in 0..600 {
        rb.step(DT, 0.0, &held, 0.0, &kerb);
    }
    let (l, r) = (&rb.wheels()[0], &rb.wheels()[1]);
    let track = r.attach().x - l.attach().x;
    let tilt = |l: &omsi_sim::physics::RigidWheel, r: &omsi_sim::physics::RigidWheel| {
        // each hub's height over the road: the road, plus the tyre's free radius, less its
        // deflection
        let hub = |w: &omsi_sim::physics::RigidWheel| w.ground_z() as f32 - w.load() / w.tyre_k();
        (hub(l) - hub(r)) / track
    };
    let axle = tilt(l, r);
    let (_, _, bank) = rb.heading_pitch_bank();
    let body = bank.to_radians().abs();
    assert!(
        axle.abs() > 0.05 && axle.abs() > 1.5 * body,
        "axle tilt {axle:.3} rad, body {body:.3} rad"
    );
    assert!(
        l.compression() != r.compression(),
        "Axle_Suspension shows each side's travel"
    );

    let mut rb = settled(&d10(v1_tuned(1.15, 0.3))[0], Engine::Depot);
    rb.lead();
    launch(&mut rb, 30.0 / 3.6);
    let free = vec![0.0; rb.wheels().len()];
    for _ in 0..300 {
        let torque = 8000.0 * (30.0 / 3.6 - rb.forward_speed());
        rb.step(DT, torque, &free, 0.3, &flat);
    }
    let (_, _, bank) = rb.heading_pitch_bank();
    let body = bank.to_radians().abs();
    let axle = tilt(&rb.wheels()[0], &rb.wheels()[1]).abs();
    assert!(body > 0.001, "the body leans: {body} rad");
    assert!(
        axle < 0.1 * body,
        "axle tilt {axle:.4} rad, body {body:.4} rad"
    );
}

/// The edge cases of `D-10`: a wheel dropped 10 cm off an edge comes back without a swing larger
/// than the drop, and a 30 cm rise at speed never takes the travel past `BUMP`.
#[test]
fn a_drop_and_a_big_rise_stay_within_the_travel() {
    let def = &d10(v1_solo_4x2())[0];
    let mut rb = settled(def, Engine::Depot);
    launch(&mut rb, 30.0 / 3.6);
    let free = vec![0.0; rb.wheels().len()];
    let drop = ramp(6.0, -0.10, 0.0);
    let mut travel = Vec::new();
    for _ in 0..180 {
        rb.step(DT, 0.0, &free, 0.0, &drop);
        travel.push(rb.wheels()[0].compression());
    }
    let end = *travel.last().unwrap();
    let swing = travel.iter().fold(0.0f32, |m, s| m.max((s - end).abs()));
    assert!(
        swing < 0.10,
        "the side swung {swing:.3} m after a 0.10 m drop"
    );

    let mut rb = settled(def, Engine::Depot);
    launch(&mut rb, 50.0 / 3.6);
    let rise = ramp(6.0, 0.30, 1.0);
    for _ in 0..180 {
        rb.step(DT, 0.0, &free, 0.0, &rise);
        for w in rb.wheels() {
            let s = w.compression();
            assert!(s.is_finite() && (-DROOP..=BUMP).contains(&s), "travel {s}");
        }
    }
}

/// T8-4 (SC-005): after the step, rolling on, the body and the axles are still within 3 s.
#[test]
fn it_settles_after_a_step() {
    let def = &d10(v1_solo_4x2())[0];
    let mut rb = settled(def, Engine::Depot);
    rb.lead();
    launch(&mut rb, 50.0 / 3.6);
    let free = vec![0.0; rb.wheels().len()];
    let step = ramp(6.0, 0.05, 0.0);
    // past both axles' step, then 3 s
    for _ in 0..(60 + 180) {
        let torque = 8000.0 * (50.0 / 3.6 - rb.forward_speed());
        rb.step(DT, torque, &free, 0.0, &step);
    }
    let mut z = Vec::new();
    let mut s = Vec::new();
    for _ in 0..60 {
        let torque = 8000.0 * (50.0 / 3.6 - rb.forward_speed());
        rb.step(DT, torque, &free, 0.0, &step);
        z.push(rb.position().z as f32);
        s.push(
            rb.wheels()
                .iter()
                .map(|w| w.compression())
                .collect::<Vec<_>>(),
        );
    }
    let range = |xs: &mut dyn Iterator<Item = f32>| {
        let v: Vec<f32> = xs.collect();
        v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
    };
    assert!(range(&mut z.into_iter()) < 0.001, "the body still moves");
    for i in 0..rb.wheels().len() {
        assert!(
            range(&mut s.iter().map(|s| s[i])) < 0.001,
            "side {i} still moves"
        );
    }
}

/// T8-7 (SC-008): V1, V5 and V9 stand at the same pose at 20 to 300 frames a second, through
/// half-second frames and paused ones.
#[test]
fn any_frame_rate_stands_alike() {
    for defs in [
        d10(v1_solo_4x2()),
        d10(v5_articulated_8x2()),
        d10(v9_minibus_4x2()),
    ] {
        let stand = |frames: &[f32]| {
            let mut bodies: Vec<RigidBody> = defs
                .iter()
                .map(|d| RigidBody::for_engine(d, &[], Engine::Depot))
                .collect();
            bodies[0].lead();
            let joints = support::model::build(&defs, Engine::Depot).1;
            let refs: Vec<&Vehicle> = defs.iter().collect();
            support_rest_loads(&mut bodies, &joints, &refs);
            place_train(&mut bodies, &joints, DVec3::ZERO, &vec![0.0; defs.len()]);
            let brakes: Vec<Vec<f32>> = bodies
                .iter()
                .map(|b| vec![5000.0; b.wheels().len()])
                .collect();
            for &dt in frames {
                let inputs: Vec<BodyInputs> = brakes
                    .iter()
                    .enumerate()
                    .map(|(i, b)| BodyInputs {
                        brake: b,
                        steer: (i == 0).then_some(0.0),
                        air: i == 0,
                    })
                    .collect();
                step_train(&mut bodies, &joints, dt, 0.0, &inputs, &flat);
            }
            bodies
        };
        let reference = stand(&vec![DT; 600]);
        let mut odd = vec![1.0 / 20.0; 100];
        odd.extend([0.5, 0.0, 0.5, 0.0]);
        odd.extend(vec![1.0 / 300.0; 1500]);
        let other = stand(&odd);
        for (a, b) in reference.iter().zip(&other) {
            for (wa, wb) in a.wheels().iter().zip(b.wheels()) {
                assert!(wb.compression().is_finite());
                assert!(
                    (wa.compression() - wb.compression()).abs() < 0.002,
                    "{} m at 60 fps, {} m after odd frames",
                    wa.compression(),
                    wb.compression()
                );
            }
        }
    }
}

/// T8-3 / T028 (edge cases): an axle whose estimate falls out of range is held to 2.5 t, and a
/// `[momentofintertia]` below the axles' share is floored; neither panics and the bus stands.
#[test]
fn out_of_range_files_are_held_to_their_limits() {
    let mut def = d10(v1_solo_4x2()).remove(0);
    for a in def.axles.iter_mut() {
        a.max_force = 1000.0;
    }
    // below the axles' share of pitch (about 26 t m²) and roll (about 4.6 t m²)
    def.moment_of_inertia = [20.0, 3.0, 400.0];
    let rb = settled(&def, Engine::Depot);
    assert_eq!(
        rb.wheels()[2].unsprung(),
        1250.0,
        "a driven axle held to 2.5 t"
    );
    for w in rb.wheels() {
        assert!(w.compression().is_finite(), "travel {}", w.compression());
    }
    assert!(rb.position().z.is_finite());
}

/// T8-5 (SC-006): in a 2.5 m/s² stop from 50 km/h and in a bend at 0.3 g no tyre's load drops
/// to zero (the stop's length and the bend's radius against the closed forms are the
/// conformance checks of `physics_model_depot.rs`).
#[test]
fn no_tyre_lifts_in_a_stop_or_a_bend() {
    let def = &d10(v1_tuned(1.15, 0.3))[0];
    let mut rb = settled(def, Engine::Depot);
    rb.lead();
    launch(&mut rb, 50.0 / 3.6);
    let r = rb.wheels()[0].radius();
    // the brakes held at 2.5 m/s² by the driver's foot
    let mut torque = rb.mass() * 2.5 * r / 4.0;
    let v0 = rb.forward_speed();
    let mut frames = 0;
    let mut least = f32::MAX;
    while rb.forward_speed() > 1.0 && frames < 900 {
        let before = rb.forward_speed();
        rb.step(DT, 0.0, &[torque; 4], 0.0, &flat);
        torque = (torque + 200.0 * (2.5 - (before - rb.forward_speed()) / DT)).max(0.0);
        least = rb.wheels().iter().fold(least, |m, w| m.min(w.load()));
        frames += 1;
    }
    let decel = (v0 - rb.forward_speed()) / (frames as f32 * DT);
    assert!((2.0..3.0).contains(&decel), "stopped at {decel:.2} m/s²");
    assert!(least > 0.0, "a tyre lifted in the stop");

    let mut rb = settled(def, Engine::Depot);
    rb.lead();
    let v = 30.0 / 3.6;
    launch(&mut rb, v);
    let free = vec![0.0; rb.wheels().len()];
    let mut least = f32::MAX;
    let mut lateral = 0.0f32;
    for i in 0..300 {
        let torque = 8000.0 * (v - rb.forward_speed());
        rb.step(DT, torque, &free, 0.55, &flat);
        if i > 120 {
            least = rb.wheels().iter().fold(least, |m, w| m.min(w.load()));
            lateral = lateral.max((rb.omega().z * rb.forward_speed()).abs());
        }
    }
    assert!(lateral > 0.3 * 9.81, "the bend reached {lateral:.2} m/s²");
    assert!(least > 0.0, "a tyre lifted in the bend");
}

/// D-10 (FR-009): a tyre asked for more than `achse_maxforce` (a laden bus braking hard in a
/// bend loads its outer front tyre past its rated force) still holds its side of the axle on the
/// road: the strut gives way to its stop and the axle does not sink into the road. The load the
/// tyre rules receive stays capped at `achse_maxforce`.
#[test]
fn a_tyre_past_its_rated_force_keeps_the_axle_on_the_road() {
    let mut def = d10(v1_tuned(1.8, 0.35)).remove(0);
    let mut rb = settled(&def, Engine::Depot);
    // the front struts rated at 1.3 times their rest load: a hard stop in a bend asks more
    let rated = 1.3 * rb.wheels()[0].rest_load() / 1000.0;
    def.axles[0].max_force = rated;
    let mut rb = settled(&def, Engine::Depot);
    rb.lead();
    let v = 35.0 / 3.6;
    launch(&mut rb, v);
    let free = vec![0.0; rb.wheels().len()];
    let brake = rb.mass() * 6.0 * rb.wheels()[0].radius() / 4.0;
    let (mut deepest, mut most) = (0.0f32, 0.0f32);
    for i in 0..300 {
        let t = i as f32 * DT;
        let (torque, brakes) = if t < 2.0 {
            (8000.0 * (v - rb.forward_speed()), free.clone())
        } else {
            (0.0, vec![brake; 4])
        };
        let steer = 0.3 * (t / 1.5).min(1.0);
        rb.step(DT, torque, &brakes, steer, &flat);
        if rb.forward_speed() < 1.0 {
            break;
        }
        for w in &rb.wheels()[..2] {
            // how far the road stands over the axle's place: the tyre's deflection less its
            // static one
            deepest = deepest.max(w.touch().unwrap_or(0.0) - w.compression());
            most = most.max(w.load());
        }
    }
    assert!(
        most >= 0.99 * rated * 1000.0,
        "the stop asked {most:.0} N of a tyre rated {rated:.1} kN: not past its rating"
    );
    assert!(
        most <= rated * 1000.0 + 1.0,
        "load {most:.0} N past the cap"
    );
    assert!(deepest < 0.05, "the axle sank {deepest:.3} m into the road");
}
