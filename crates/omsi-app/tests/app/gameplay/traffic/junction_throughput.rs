//! How long the cars lose at a busy junction without lights: four approaches fed with cars
//! (straight on, left and right), each car's time to the far side of the junction against
//! its time on an empty junction.

use super::junction_scenarios::*;

fn via(w: &World, d: usize, kind: usize) -> Vec<usize> {
    let x = &w.x;
    let to = match kind {
        0 => d,
        1 => (d + 3) % 4,
        _ => (d + 1) % 4,
    };
    let path = match kind {
        0 => x.junction[d],
        1 => x.left[d].unwrap(),
        _ => x.right[d].unwrap(),
    };
    vec![x.approach[d], path, x.exit[to], x.beyond[to]]
}

/// Seconds from the start of the approach to the exit, for car `seed` going `kind` from `d`
/// on an empty junction.
fn free_time(d: usize, kind: usize, seed: u64) -> f32 {
    let mut w = World::new(
        Layout {
            turns: true,
            ..Default::default()
        },
        Vec::new(),
    );
    let id = w.car(w.x.approach[d], 0.0, 12.0, seed, false);
    let r = via(&w, d, kind);
    w.route(id, r);
    let mut t = 0.0;
    while !w.through(id) && t < 60.0 {
        w.tick();
        t += DT;
    }
    t
}

/// (mean lost time, the 5 % worst, cars through, cars still waiting) for cars arriving
/// every `period` seconds on each approach for `secs` seconds.
pub(super) fn lost_time(period: f32, secs: f32, seed: u64) -> (f32, f32, usize, usize) {
    let mut w = World::new(
        Layout {
            turns: true,
            ..Default::default()
        },
        Vec::new(),
    );
    let mut rng = 0x1234_5678_9abc_def1u64 ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = [0.0f32, period * 0.25, period * 0.5, period * 0.75];
    let mut cars: Vec<(u64, f32, usize, usize, u64)> = Vec::new();
    let mut done: Vec<f32> = Vec::new();
    let mut t = 0.0f32;
    while t < secs {
        for d in 0..4 {
            if t >= next[d] {
                let lane = w.x.approach[d];
                let free =
                    !w.t.cars
                        .iter()
                        .any(|c| c.state.lane == lane && c.state.s < 20.0);
                if free {
                    rng ^= rng << 13;
                    rng ^= rng >> 7;
                    rng ^= rng << 17;
                    let kind = (rng % 3) as usize;
                    let seed = rng >> 8 | 1;
                    let id = w.car(lane, 0.0, 12.0, seed, false);
                    let r = via(&w, d, kind);
                    w.route(id, r);
                    cars.push((id, t, d, kind, seed));
                    next[d] += period;
                }
            }
        }
        w.tick();
        t += DT;
        cars.retain(|&(id, t0, d, kind, seed)| {
            if w.through(id) {
                done.push(t - t0 - free_time(d, kind, seed));
                false
            } else {
                true
            }
        });
    }
    // (the cars still waiting count with what they lost so far)
    for &(_, t0, d, kind, seed) in &cars {
        done.push(t - t0 - free_time(d, kind, seed));
    }
    done.sort_by(f32::total_cmp);
    let mean = done.iter().sum::<f32>() / done.len().max(1) as f32;
    let p95 = done[(done.len() * 95 / 100).min(done.len() - 1)];
    (mean, p95, done.len() - cars.len(), cars.len())
}

/// A car arriving every 10 s on each approach (a busy junction near its capacity): what the
/// cars lose stays under 23 s on average and 65 s for the 5 % worst (26 s and 80 s while a
/// driver kept a claim on his way only after 45 s at the line and his patience grew over 40 s).
#[test]
fn a_busy_junction_without_lights_keeps_moving() {
    let (mut m, mut p) = (0.0, 0.0);
    for seed in 0..6 {
        let (mean, p95, _, _) = lost_time(10.0, 240.0, seed);
        m += mean / 6.0;
        p += p95 / 6.0;
    }
    assert!(
        m < 23.0 && p < 65.0,
        "lost {m:.1} s on average, {p:.1} s for the 5 % worst"
    );
}

/// The lost time at three loads and of each pair of cars meeting at the junction, printed
/// (`cargo test ... junction_ -- --ignored --nocapture`).
#[test]
#[ignore]
fn junction_lost_time_report() {
    for period in [15.0, 10.0, 7.0] {
        let (mut m, mut p, mut n, mut l) = (0.0, 0.0, 0, 0);
        for seed in 0..6 {
            let (mean, p95, through, left) = lost_time(period, 240.0, seed);
            m += mean / 6.0;
            p += p95 / 6.0;
            n += through;
            l += left;
        }
        eprintln!("period {period:>4} s: lost mean {m:5.1} s, p95 {p:5.1} s, through {n}, left waiting {l}");
    }
}

/// Lost time of the second of two cars reaching the junction together from directions `a`
/// and `b` going `ka` and `kb`, and of the first.
pub(super) fn pair_loss(a: usize, ka: usize, b: usize, kb: usize, lag: f32) -> (f32, f32) {
    let mut w = World::new(
        Layout {
            turns: true,
            ..Default::default()
        },
        Vec::new(),
    );
    let (sa, sb) = (0x51u64 << 8 | 1, 0x77u64 << 8 | 1);
    let ia = w.car(w.x.approach[a], 0.0, 12.0, sa, false);
    let r = via(&w, a, ka);
    w.route(ia, r);
    let mut t = 0.0;
    let mut ib = None;
    let (mut ta, mut tb) = (None, None);
    while t < 90.0 && (ta.is_none() || tb.is_none()) {
        if ib.is_none() && t >= lag {
            let id = w.car(w.x.approach[b], 0.0, 12.0, sb, false);
            let r = via(&w, b, kb);
            w.route(id, r);
            ib = Some(id);
        }
        w.tick();
        t += DT;
        if ta.is_none() && w.through(ia) {
            ta = Some(t);
        }
        if let Some(id) = ib {
            if tb.is_none() && w.through(id) {
                tb = Some(t - lag);
            }
        }
    }
    (
        ta.unwrap_or(99.0) - free_time(a, ka, sa),
        tb.unwrap_or(99.0) - free_time(b, kb, sb),
    )
}

#[test]
#[ignore]
fn junction_pair_report() {
    for k in 0..3 {
        eprintln!(
            "free from south kind {k}: {:.1} s",
            free_time(0, k, 0x51 << 8 | 1)
        );
    }
    let names = ["straight", "left", "right"];
    for (a, b) in [(0, 1), (0, 3), (0, 2)] {
        for ka in 0..3 {
            for kb in 0..3 {
                for lag in [0.0, 1.0, 2.0] {
                    let (la, lb) = pair_loss(a, ka, b, kb, lag);
                    if la > 0.3 || lb > 0.3 {
                        eprintln!(
                            "dir {a} {} vs dir {b} {} lag {lag}: lost {la:.1} / {lb:.1} s",
                            names[ka], names[kb]
                        );
                    }
                }
            }
        }
    }
}
