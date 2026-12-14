//! `D-10` (spec 008, phase 4): the strut laws by `achse_suspension`. An air side stands at its
//! design travel with its nominal pressure and moves only as the scripts' `Axle_Springfactor`
//! and the load ask, a leaf side has its friction, a mixed side splits its load between steel and
//! air, and a side without an entry keeps the linear law.

mod support;

use glam::DVec3;
use omsi_sim::physics::{Engine, Payload, RigidBody, RigidWheel, SuspensionLaw};
use omsi_vehicle::{SuspensionType, Vehicle};
use support::ground::flat;
use support::model;
use support::vehicles::{v1_typed, v4_biarticulated};

const DT: f32 = 1.0 / 60.0;
const G: f32 = 9.81;

/// A body of `def` put down at the origin and held by its brakes for `secs` seconds.
fn settled(def: &Vehicle, secs: f32) -> RigidBody {
    let mut rb = RigidBody::for_engine(def, &[], Engine::Depot);
    rb.place(DVec3::ZERO, 0.0);
    hold(&mut rb, secs);
    rb
}

fn hold(rb: &mut RigidBody, secs: f32) {
    let held = vec![5000.0; rb.wheels().len()];
    for _ in 0..(secs / DT) as usize {
        rb.step(DT, 0.0, &held, 0.0, &flat);
    }
}

fn set_factor(rb: &mut RigidBody, sf: f32) {
    for w in rb.wheels_mut() {
        w.set_spring_factor(sf);
    }
}

/// The strut's load at rest (N): the side's share of the empty vehicle less its own weight.
fn p0(w: &RigidWheel) -> f32 {
    w.rest_load() - w.unsprung() * G
}

/// A payload of `kg` at the centre of gravity, put on over `secs` seconds and then held.
fn load(rb: &mut RigidBody, kg: f32, secs: f32) {
    let start = rb.payload();
    let n = (secs / DT) as usize;
    let held = vec![5000.0; rb.wheels().len()];
    let centre = rb.cog();
    for i in 1..=n {
        let kg = start + (kg - start) * i as f32 / n as f32;
        rb.set_payload(Payload {
            kg,
            centre,
            spread: glam::Vec3::ZERO,
        });
        rb.step(DT, 0.0, &held, 0.0, &flat);
    }
}

/// T8-8 (SC-011): an air bus at its nominal pressure stands with every strut at the design
/// travel, 0.118 m, whatever its springs' stiffness.
#[test]
fn an_air_bus_stands_at_the_design_travel() {
    for hz in [0.9, 1.15, 1.8] {
        let rb = settled(&v1_typed(Some(SuspensionType::Air), hz, None)[0], 10.0);
        for w in rb.wheels() {
            assert!(
                (w.compression() - 0.118).abs() < 0.005,
                "{hz} Hz: strut at {} m",
                w.compression()
            );
        }
    }
}

/// T8-9 (SC-012, FR-021): kneeling to a factor of 0.55 drops each side by `0.45 · P0 / k` and
/// a factor of 1 brings it back to the design travel; 3 t more sink the bus by their weight over
/// the springs, and the engine does not lift it.
#[test]
fn the_factor_kneels_and_a_load_sinks_without_levelling() {
    let def = &v1_typed(Some(SuspensionType::Air), 1.15, None)[0];
    let mut rb = settled(def, 10.0);
    let before: Vec<f32> = rb.wheels().iter().map(|w| w.compression()).collect();
    set_factor(&mut rb, 0.55);
    hold(&mut rb, 10.0);
    for (w, s0) in rb.wheels().iter().zip(&before) {
        let want = 0.45 * p0(w) / w.spring();
        let got = w.compression() - s0;
        assert!(
            (got - want).abs() < 0.05 * want,
            "dropped {got} m, want {want} m"
        );
    }
    set_factor(&mut rb, 1.0);
    hold(&mut rb, 10.0);
    for w in rb.wheels() {
        assert!(
            (w.compression() - 0.118).abs() < 0.005,
            "back at {}",
            w.compression()
        );
    }
    // the springs carry the 3 t together: their extra force is its weight
    load(&mut rb, 3000.0, 3.0);
    hold(&mut rb, 10.0);
    let extra: f32 = rb
        .wheels()
        .iter()
        .map(|w| w.spring() * (w.compression() - 0.118))
        .sum();
    let want = 3000.0 * G;
    assert!(
        (extra - want).abs() < 0.05 * want,
        "springs carry {extra} N, want {want} N"
    );
    hold(&mut rb, 20.0);
    assert!(
        rb.wheels().iter().all(|w| w.compression() > 0.118 + 0.01),
        "the engine levelled the bus"
    );
}

/// T8-10 (SC-013): under a small load, below the leaves' breakaway, a leaf bus gives way less
/// than its springs alone would (the friction stiffens the pack), and after a large one is taken
/// off again it stands higher on its leaves by about `F_c / (k + F_c / β)` (what is left of
/// half the width `2 · F_c` of its loop once the friction has turned round with the travel).
#[test]
fn leaves_stick_below_breakaway_and_keep_a_loop() {
    let def = &v1_typed(Some(SuspensionType::Leaf), 1.8, None)[0];
    let mut rb = settled(def, 10.0);
    let s0: Vec<f32> = rb.wheels().iter().map(|w| w.compression()).collect();
    load(&mut rb, 200.0, 2.0);
    hold(&mut rb, 3.0);
    let rest: f32 = rb.wheels().iter().map(|w| w.rest_load()).sum();
    for (w, s) in rb.wheels().iter().zip(&s0) {
        // the springs alone would give way by the side's share of the load over their rate
        let springs = 200.0 * G * w.rest_load() / rest / w.spring();
        let moved = (w.compression() - s).abs();
        assert!(
            moved < 0.9 * springs,
            "moved {moved} m, the springs alone {springs} m"
        );
    }
    load(&mut rb, 3000.0, 3.0);
    hold(&mut rb, 3.0);
    load(&mut rb, 0.0, 3.0);
    hold(&mut rb, 5.0);
    for (w, s) in rb.wheels().iter().zip(&s0) {
        // the leaves hold it down by their friction on the way back up; the friction turns
        // round over 10 mm as the travel comes back, which takes off part of it
        let f_c = 0.05 * p0(w);
        let want = f_c / (w.spring() + f_c / 0.010);
        let got = w.compression() - s;
        assert!(
            (got - want).abs() < 0.2 * want,
            "stays {got} m down, want {want} m"
        );
    }
}

/// T8-11 (SC-014, superseded by spec 010 FR-007/FR-018, T10-8): an axle without an entry runs
/// as air, frame for frame, at the file's design travel; coil springs keep the linear law.
#[test]
fn no_entry_is_air_and_coil_the_linear_law() {
    let plain = &v1_typed(None, 1.15, Some(0.08))[0];
    let air = &v1_typed(Some(SuspensionType::Air), 1.15, Some(0.08))[0];
    let (a, b) = (settled(plain, 5.0), settled(air, 5.0));
    for (wa, wb) in a.wheels().iter().zip(b.wheels()) {
        assert_eq!(wa.compression().to_bits(), wb.compression().to_bits());
        assert_eq!(wa.law(), SuspensionLaw::Air);
        assert_eq!(wa.design_travel(), 0.08);
    }
    let coil = settled(&v1_typed(Some(SuspensionType::Coil), 1.8, None)[0], 5.0);
    for w in coil.wheels() {
        assert_eq!(w.law(), SuspensionLaw::Linear);
        assert_eq!(
            w.design_travel(),
            0.0,
            "a design travel only acts on air and mixed"
        );
    }
}

/// T8-12 (SC-015): `[depot_design_travel]` puts an air bus's struts at that travel.
#[test]
fn the_files_design_travel_is_where_an_air_bus_stands() {
    for t0 in [0.08, 0.15] {
        let rb = settled(
            &v1_typed(Some(SuspensionType::Air), 1.15, Some(t0))[0],
            10.0,
        );
        for w in rb.wheels() {
            assert!(
                (w.compression() - t0).abs() < 0.005,
                "{t0}: at {}",
                w.compression()
            );
        }
    }
}

/// T8-13 (FR-023): a mixed bus stands at the design travel, and kneeling drops only the air
/// spring's half of the load: `0.45 · 0.5 · P0 / k`.
#[test]
fn a_mixed_bus_kneels_on_its_air_part_only() {
    let def = &v1_typed(Some(SuspensionType::Mixed), 1.15, None)[0];
    let mut rb = settled(def, 10.0);
    for w in rb.wheels() {
        assert!(
            (w.compression() - 0.118).abs() < 0.005,
            "at {}",
            w.compression()
        );
    }
    set_factor(&mut rb, 0.55);
    hold(&mut rb, 10.0);
    for w in rb.wheels() {
        let want = 0.45 * 0.5 * p0(w) / w.spring();
        let got = w.compression() - 0.118;
        assert!(
            (got - want).abs() < 0.05 * want,
            "dropped {got} m, want {want} m"
        );
    }
}

/// T8-8 (SC-011) for a bi-articulated air bus: the middle section rests on its front joint and
/// carries the rear section's joint behind its only axle, so its axle and the front section's
/// rear axle bear what that joint's load turns about the middle axle. Every strut of the three
/// sections stands at the design travel, the second joint as high as the first.
#[test]
fn a_biarticulated_air_bus_stands_at_the_design_travel() {
    let mut defs = v4_biarticulated();
    for a in defs.iter_mut().flat_map(|d| d.axles.iter_mut()) {
        a.suspension = Some(SuspensionType::Air);
    }
    let bodies = model::settled(&defs, Engine::Depot);
    for (i, body) in bodies.iter().enumerate() {
        for w in body.wheels() {
            assert!(
                (w.compression() - 0.118).abs() < 0.005,
                "section {i}: strut at y {} at {} m",
                w.attach().y,
                w.compression()
            );
        }
    }
}

/// The pitch of a bus after a kick, rolling at 10 m/s: the times (s) at which it crosses its
/// mean, ignoring wobbles under 0.002 deg.
fn pitch_crossings(def: &Vehicle) -> Vec<f32> {
    use support::manoeuvre::hold_speed;
    use support::model::{build, launch, step};
    let defs = vec![def.clone()];
    let (mut b, j) = build(&defs, Engine::Depot);
    launch(&mut b, 10.0);
    let free = vec![vec![0.0; b[0].wheels().len()]];
    for _ in 0..240 {
        let t = hold_speed(&b, 10.0);
        step(&mut b, &j, &free, t, 0.0);
    }
    let om = b[0].omega();
    b[0].set_omega(om + glam::Vec3::new(0.08, 0.0, 0.0));
    let mut xs = Vec::new();
    for _ in 0..300 {
        let t = hold_speed(&b, 10.0);
        step(&mut b, &j, &free, t, 0.0);
        xs.push(b[0].heading_pitch_bank().1);
    }
    let mean = xs[270..].iter().sum::<f32>() / 30.0;
    let mut crossings = Vec::new();
    let mut last = 0.0f32;
    for (i, x) in xs.iter().enumerate() {
        let d = x - mean;
        if d.abs() < 0.002 {
            continue;
        }
        if last != 0.0 && d.signum() != last.signum() {
            crossings.push(i as f32 * DT);
        }
        last = d;
    }
    crossings
}

/// A leaf bus with the calculator's springs (1.8 Hz, a third of critical damping) and a physical
/// pitch inertia pitches after a kick at about the frequency the same springs give without the
/// leaves' friction, and swings at least twice: the friction of a bus's leaf pack damps the
/// pitch, it does not stiffen it.
#[test]
fn a_leaf_bus_pitches_at_its_springs_frequency() {
    let physical = |kind| {
        let mut def = support::vehicles::v1_tuned(1.8, 0.35).remove(0);
        for a in def.axles.iter_mut() {
            a.suspension = kind;
        }
        def.moment_of_inertia = [130.0, 13.0, 128.0];
        def
    };
    let leaf = pitch_crossings(&physical(Some(SuspensionType::Leaf)));
    let plain = pitch_crossings(&physical(None));
    assert!(
        leaf.len() >= 3,
        "the leaf bus stops in {} half swings",
        leaf.len()
    );
    assert!(
        plain.len() >= 3,
        "the plain bus stops in {} half swings",
        plain.len()
    );
    let (f_leaf, f_plain) = (1.0 / (leaf[2] - leaf[0]), 1.0 / (plain[2] - plain[0]));
    assert!(
        f_leaf < 1.25 * f_plain,
        "the leaf bus pitches at {f_leaf} Hz, its springs alone at {f_plain} Hz"
    );
}
