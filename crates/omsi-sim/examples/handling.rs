//! How a bus handles on the rigid body, from its own `.bus` file: a steering step at a
//! steady speed on a flat road, and the body settling after the wheel is straightened.
//!
//! `cargo run --release -p omsi-sim --example handling -- <file.bus>... [--kmh 50] [--steer 0.25] [--bench]`
//!
//! Per bus it prints what the numbers of its file make of it: the yaw rate against the one
//! the steering geometry asks for (1.00 = the bus follows its wheels), the time to 90 % of
//! it, the side slip at the centre of gravity, the body roll in the bend (peak and steady),
//! the roll frequency and how many swings the body makes before it is still again.
//!
//! With `--bench` it times the physics instead: per bus, under the engine its file asks for,
//! the bus in a double lane change at 60 km/h (0.5 Hz, the steering asking 0.8 g) and ten
//! loose copies pushed sideways at 30 km/h, 60 simulated seconds; it prints the wall time of
//! a frame's physics, median and 99th percentile.

use glam::{DVec3, Vec3};
use omsi_sim::physics::{Engine, GroundProbe, RigidBody};
use omsi_vehicle::Vehicle;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn flat(_x: f64, _y: f64, _t: f64) -> GroundProbe {
    GroundProbe {
        below: Some(0.0),
        above: None,
    }
}

/// The drive torque that holds `rb` near `v` m/s.
fn hold(rb: &RigidBody, v: f32) -> f32 {
    let r = rb
        .wheels()
        .iter()
        .find(|w| w.driven())
        .map_or(0.5, |w| w.radius());
    ((v - rb.forward_speed()) * rb.mass() * 2.0 + rb.rolling_resistance()) * r
}

/// `--bench`: the wall time of a frame's physics for the bus of `def` and ten loose copies.
fn bench(f: &Path, def: &Vehicle) {
    let engine = if def.depot_physics {
        Engine::Depot
    } else {
        Engine::Classic
    };
    let dt = 1.0 / 60.0;
    let place = |x: f64, v: f32, across: f32| {
        let mut rb = RigidBody::for_engine(def, &[], engine);
        rb.place(DVec3::new(x, 0.0, 0.0), 0.0);
        let brakes = vec![0.0; rb.wheels().len()];
        for _ in 0..120 {
            rb.step(dt, 0.0, &brakes, 0.0, &flat);
        }
        rb.set_velocity(rb.orientation().mul_vec3(Vec3::new(across, v, 0.0)));
        for w in rb.wheels_mut() {
            w.set_spin(v / w.radius());
        }
        rb
    };
    let v = 60.0 / 3.6;
    let mut bus = place(0.0, v, 0.0);
    let mut loose: Vec<RigidBody> = (1..=10)
        .map(|i| place(10.0 * i as f64, 30.0 / 3.6, 1.0))
        .collect();
    let amplitude = (0.8 * 9.81 / (v * v * def.inv_min_turn_radius.max(1e-3))).min(1.0);
    let brakes = vec![0.0; bus.wheels().len()];
    let frames = (60.0 / dt) as usize;
    let mut times = Vec::with_capacity(frames);
    for i in 0..frames {
        let t = (i as f32 * dt) % 4.0;
        let steer = if t < 2.0 {
            amplitude * (std::f32::consts::PI * t).sin()
        } else {
            0.0
        };
        let start = Instant::now();
        let m = hold(&bus, v);
        bus.step(dt, m, &brakes, steer, &flat);
        for rb in loose.iter_mut() {
            let b = vec![0.0; rb.wheels().len()];
            rb.step(dt, 0.0, &b, 0.0, &flat);
        }
        times.push(start.elapsed().as_secs_f64() * 1e6);
    }
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
    println!(
        "{:<34} {:>8?} {:>10.1} {:>10.1}",
        f.file_name().unwrap_or_default().to_string_lossy(),
        engine,
        at(0.5),
        at(0.99)
    );
}

fn main() {
    let mut files: Vec<PathBuf> = Vec::new();
    let (mut kmh, mut steer) = (50.0f32, 0.25f32);
    let mut timing = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--kmh" => kmh = args.next().and_then(|v| v.parse().ok()).unwrap_or(kmh),
            "--steer" => steer = args.next().and_then(|v| v.parse().ok()).unwrap_or(steer),
            "--bench" => timing = true,
            _ => files.push(a.into()),
        }
    }
    if timing {
        println!(
            "{:<34} {:>8} {:>10} {:>10}",
            "bus", "engine", "median µs", "p99 µs"
        );
        for f in files {
            match Vehicle::load(&f) {
                Ok(def) => bench(&f, &def),
                Err(e) => eprintln!("{}: {e}", f.display()),
            }
        }
        return;
    }
    println!(
        "{:<34} {:>6} {:>7} {:>7} {:>7} {:>7} {:>7} {:>6} {:>6}",
        "bus", "yaw/k", "t90 s", "slip°", "roll°", "peak°", "roll Hz", "swings", "settle"
    );
    for f in files {
        let def = match Vehicle::load(&f) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("{}: {e}", f.display());
                continue;
            }
        };
        let mut rb = RigidBody::from_definition(&def, &[]);
        rb.place(DVec3::ZERO, 0.0);
        let dt = 1.0 / 60.0;
        let brakes = vec![0.0; rb.wheels().len()];
        let v_target = kmh / 3.6;
        // settle standing, then roll at the speed
        for _ in 0..120 {
            rb.step(dt, 0.0, &brakes, 0.0, &flat);
        }
        rb.set_velocity(rb.orientation().mul_vec3(Vec3::Y) * v_target);
        for w in rb.wheels_mut() {
            w.set_spin(v_target / w.radius());
        }
        let r_drive = rb
            .wheels()
            .iter()
            .find(|w| w.driven())
            .map(|w| w.radius())
            .unwrap_or(0.5);
        let hold_speed = |rb: &RigidBody| -> f32 {
            ((v_target - rb.forward_speed()) * rb.mass() * 2.0
                + rb.rolling_resistance()
                + 0.36 * rb.forward_speed().powi(2) * (rb.mass() / 2200.0).clamp(2.0, 8.5))
                * r_drive
        };
        for _ in 0..180 {
            let m = hold_speed(&rb);
            rb.step(dt, m, &brakes, 0.0, &flat);
        }
        // the step: the steering geometry's own yaw rate is v * curvature
        let kappa = steer * def.inv_min_turn_radius;
        let (mut t90, mut yaw_ss, mut slip_ss, mut roll_ss, mut roll_peak) =
            (None, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let secs = 8.0;
        let n = (secs / dt) as usize;
        let mut yaw_trace = Vec::with_capacity(n);
        for i in 0..n {
            let m = hold_speed(&rb);
            rb.step(dt, m, &brakes, steer, &flat);
            let yaw = rb.omega().z.abs();
            yaw_trace.push(yaw);
            let (_, _, bank) = rb.heading_pitch_bank();
            roll_peak = roll_peak.max(bank.abs());
            if i + 60 >= n {
                let v_body = rb.orientation().inverse().mul_vec3(rb.velocity());
                yaw_ss += yaw / 60.0;
                // side slip where the bus turns about (the rear axle line): zero when it
                // follows its wheels, the drift angle when it does not
                let x_at = v_body.x - rb.omega().z * (def.rot_pnt_long - rb.cog().y);
                slip_ss += x_at.atan2(v_body.y).to_degrees().abs() / 60.0;
                roll_ss += bank.abs() / 60.0;
            }
        }
        for (i, y) in yaw_trace.iter().enumerate() {
            if t90.is_none() && *y >= 0.9 * yaw_ss {
                t90 = Some(i as f32 * dt);
            }
        }
        let v = rb.forward_speed();
        let ratio = yaw_ss / (v * kappa).max(1e-6);
        // straighten the wheel: how the body comes back
        let mut rolls = Vec::new();
        for _ in 0..(6.0 / dt) as usize {
            let m = hold_speed(&rb);
            rb.step(dt, m, &brakes, 0.0, &flat);
            rolls.push(rb.heading_pitch_bank().2);
        }
        let mean = rolls[rolls.len() - 60..].iter().sum::<f32>() / 60.0;
        let mut crossings = Vec::new();
        for i in 1..rolls.len() {
            if (rolls[i - 1] - mean).signum() != (rolls[i] - mean).signum() {
                crossings.push(i as f32 * dt);
            }
        }
        let freq = if crossings.len() >= 3 {
            (crossings.len() - 1) as f32
                / 2.0
                / (crossings[crossings.len() - 1] - crossings[0]).max(1e-3)
        } else {
            0.0
        };
        let settle = rolls
            .iter()
            .rposition(|r| (r - mean).abs() > 0.05)
            .map(|i| i as f32 * dt)
            .unwrap_or(0.0);
        let name = format!(
            "{}/{}",
            f.parent()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            f.file_name().unwrap().to_string_lossy()
        );
        println!(
            "{:<34} {:>6.2} {:>7.2} {:>7.2} {:>7.2} {:>7.2} {:>7.2} {:>6} {:>5.1}s",
            name.chars().take(34).collect::<String>(),
            ratio,
            t90.unwrap_or(f32::NAN),
            slip_ss,
            roll_ss,
            roll_peak,
            freq,
            crossings.len() / 2,
            settle
        );
    }
}
