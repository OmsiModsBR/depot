//! A storm's cells (spec 006, T004): placed by the seed and the time alone, as many as the
//! cover says, within the sizes of the data model, and never popping up or away.

use omsi_content::weather::Weather;
use omsi_render::storm_visibility;
use openomsi_game::testing::storm::*;

fn storm_weather(cover: Option<u8>) -> Weather {
    Weather {
        path: "Weather/Gewitter.owt".into(),
        clouds: ("Cumulonimbus".into(), 900.0),
        storm_cover: cover,
        wind: (240.0, 12.0),
        ..Default::default()
    }
}

const DAY: f64 = 86_400.0;

#[test]
fn placement_is_the_same_every_time() {
    let seed = seed_of(&storm_weather(None));
    for slot in 0..MAX_CELLS {
        for t in [0.0, 1234.5, 3.0 * DAY + 17.0] {
            assert_eq!(cell(seed, slot, t, 900.0), cell(seed, slot, t, 900.0));
        }
    }
    let mut a = Storm::default();
    let mut b = Storm::default();
    a.advance(&storm_weather(Some(3)), 5.0 * DAY, 0.0);
    b.advance(&storm_weather(Some(3)), 5.0 * DAY, 0.0);
    assert_eq!(a, b);
    // (another weather, another storm)
    let mut other = storm_weather(Some(3));
    other.path = "Weather/Other.owt".into();
    assert_ne!(seed_of(&other), a.seed);
}

#[test]
fn the_cover_says_how_many_cells_the_square_has() {
    for seed in 0..200u32 {
        assert_eq!(cell_count(seed, 0), 0);
        assert_eq!(cell_count(seed, 1), 1);
        assert!((2..=3).contains(&cell_count(seed, 2)));
        assert!((4..=6).contains(&cell_count(seed, 3)));
        assert!((4..=6).contains(&cell_count(seed, 4)));
    }
    let mut s = Storm::default();
    s.advance(&storm_weather(Some(1)), DAY, 0.0);
    assert_eq!((s.cover, s.count), (1, 1));
    // a file says nothing: a broken storm
    s.advance(&storm_weather(None), DAY + 1.0, 1.0);
    assert_eq!(s.cover, 3);
    // no storm, no cells
    let mut fair = storm_weather(Some(4));
    fair.clouds.0 = "Cumulus 3".into();
    let mut s = Storm::default();
    s.advance(&fair, DAY, 0.0);
    assert_eq!((s.cover, s.count), (0, 0));
}

#[test]
fn the_cells_keep_to_the_sizes_and_their_square() {
    for seed in [1u32, 77, 4_000_000_001] {
        for slot in 0..MAX_CELLS {
            for k in 0..40 {
                let c = cell(seed, slot, k as f64 * 977.0 + 3.0 * DAY, 900.0);
                // "base radius 3000-6000"
                assert!((3000.0..=6000.0).contains(&c.base_radius), "{c:?}");
                // "top 8000-12000 m above the map's height zero ... never below base + 3000"
                assert!((8000.0..=12_000.0).contains(&c.top), "{c:?}");
                // "anvil radius 1.5-3 x base radius"
                let k = c.anvil_radius / c.base_radius;
                assert!((1.5..=3.0).contains(&k), "{c:?}");
                assert!((1800.0..=3600.0).contains(&c.life), "{c:?}");
                for v in c.centre {
                    assert!((0.0..STORM_TILE).contains(&v), "{c:?}");
                }
            }
        }
    }
    // a base high up lifts the top with it
    assert_eq!(cell(1, 0, DAY, 9500.0).top, 12_500.0);
}

#[test]
fn a_cell_grows_and_dissolves_smoothly() {
    let c = StormCell {
        born: 1000.0,
        life: 2000.0,
        ..Default::default()
    };
    // "smoothstep up over the first 20 %, 1, smoothstep down over the last 25 %"
    assert_eq!(c.strength(999.0), 0.0);
    assert_eq!(c.strength(1000.0), 0.0);
    assert!((c.strength(1200.0) - 0.5).abs() < 1e-3);
    assert_eq!(c.strength(1400.0), 1.0);
    assert_eq!(c.strength(2500.0), 1.0);
    assert!((c.strength(2750.0) - 0.5).abs() < 1e-3);
    assert_eq!(c.strength(3000.0), 0.0);
}

#[test]
fn no_cell_near_the_camera_jumps_from_one_frame_to_the_next() {
    // (FR-012: an hour and a half of game time at 60 frames a second, the camera driving
    // along at 20 m/s and the clouds drifting, the cover dropping halfway)
    let mut w = storm_weather(Some(4));
    let mut s = Storm::default();
    let dt = 1.0 / 60.0;
    let mut drift = [0.0f64; 2];
    let mut before: Vec<(StormCell, f32)> = Vec::new();
    let mut seen = 0;
    for frame in 0..(90 * 60 * 60) {
        let t = 7.0 * DAY + frame as f64 * dt;
        if frame == 45 * 60 * 60 {
            w.storm_cover = Some(1);
        }
        drift[0] += 0.004 * dt;
        drift[1] -= 0.002 * dt;
        s.advance(&w, t, dt as f32);
        let camera = [frame as f64 * dt * 20.0, 300.0];
        let mut near = [NearCell::default(); MAX_CELLS];
        let n = s.cells_near(t, camera, drift, NEAR, &mut near);
        assert!(n <= MAX_CELLS);
        for pair in near[..n].windows(2) {
            assert!(pair[0].distance <= pair[1].distance);
        }
        // (as the sky shows them: a far cell sinks into the haze)
        let now: Vec<(StormCell, f32)> = near[..n]
            .iter()
            .map(|c| (c.cell, c.strength * storm_visibility(c.distance as f32)))
            .collect();
        // every cell seen now was there before with nearly the same strength, or comes in
        // from (nearly) nothing, and every cell gone left at (nearly) nothing
        if frame == 0 {
            // (the storm a session starts in stands there already)
            before = now;
            continue;
        }
        for (c, k) in &now {
            let was = before.iter().find(|(b, _)| b == c).map_or(0.0, |b| b.1);
            assert!((k - was).abs() <= 0.02, "frame {frame}: {was} -> {k}");
        }
        for (c, k) in &before {
            if !now.iter().any(|(n, _)| n == c) {
                assert!(*k <= 0.02, "frame {frame}: {c:?} left at {k}");
            }
        }
        seen = seen.max(n);
        before = now;
    }
    assert!(seen >= 1);
}

#[test]
fn the_storm_goes_on_over_midnight_and_the_new_year() {
    let a = storm_time(2026, 365, DAY - 1.0);
    assert_eq!(storm_time(2027, 1, 0.0) - a, 1.0);
    assert_eq!(storm_time(2026, 100, 0.0) + DAY, storm_time(2026, 101, 0.0));
}
