//! A storm's cells (spec 006, T004): placed by the seed and the time alone, as many as the
//! cover says, within the sizes of the data model, and never popping up or away. Their rain
//! (T031, T032): only under their shafts, smoothly across the edge, read everywhere through
//! one seam.

use omsi_content::weather::Weather;
use omsi_render::storm_visibility;
use openomsi_game::testing::storm::*;
use openomsi_game::testing::weather_setup::{downwind, precip_here, StormHere};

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

/// A storm raining `precip` (kind, 0-255) with its first cell fully grown and standing over
/// the point the result's camera is at (its shaft's foot, the drift zero); the cell.
fn under_a_grown_cell(precip: [f32; 2]) -> (Weather, Storm, f64, [f64; 2], StormCell) {
    let w = Weather {
        precip: vec![precip[0], precip[1], 0.0, 0.0, 0.0],
        ..storm_weather(Some(1))
    };
    let seed = seed_of(&w);
    let time = (0..2000)
        .map(|k| 3.0 * DAY + k as f64 * 60.0)
        .find(|&t| cell(seed, 0, t, 900.0).strength(t) == 1.0)
        .expect("the cell grows up within a day");
    let mut s = Storm::default();
    s.advance(&w, time, 0.0);
    let c = s.cells[0];
    let wind = downwind(&w);
    let lean = w.clouds.1 as f64 * SHAFT_LEAN;
    let camera = [c.centre[0] + wind[0] * lean, c.centre[1] + wind[1] * lean];
    (w, s, time, camera, c)
}

/// T031 (FR-017): "the weather's precipitation strength at a cell's core, falling to zero
/// at the edge of its rain shaft (smoothly over the outer quarter of its radius), and none
/// away from the cells", the shaft 0.6 x the base radius.
#[test]
fn the_rain_falls_in_the_core_and_stops_at_the_shafts_edge() {
    let (w, s, time, camera, c) = under_a_grown_cell([1.0, 255.0]);
    let r = c.shaft_radius() as f64;
    assert!((r - 0.6 * c.base_radius as f64).abs() < 0.01, "{r}");
    let at = |dx: f64| s.precip_share(time, [camera[0] + dx, camera[1]], [0.0; 2], downwind(&w));
    assert_eq!(at(0.0), 1.0);
    // (the core: the inner part of the radius, short of the edge's width)
    assert_eq!(at(r - SHAFT_EDGE as f64 - 1.0), 1.0);
    assert_eq!(at(r), 0.0);
    assert_eq!(at(r + 500.0), 0.0);
    assert_eq!(at(-r - 3000.0), 0.0);
    assert!((0.1..0.9).contains(&at(r - 0.5 * SHAFT_EDGE as f64)));
    // the drift carries the shaft with the cell
    let drifted = s.precip_share(time, camera, [1.0, 0.0], downwind(&w));
    assert!(drifted < 1.0, "{drifted}");
}

/// T031 (SC-009): never more than 5 % of the full strength per 50 m across the edge, for
/// every shaft size.
#[test]
fn the_rain_never_changes_by_more_than_five_percent_in_fifty_metres() {
    for base in [3000.0f32, 4500.0, 6000.0] {
        let r = base * SHAFT_RADIUS;
        let mut d = 0.0;
        while d < r + 100.0 {
            let step = (shaft_rain(r, d) - shaft_rain(r, d + 50.0)).abs();
            assert!(step <= 0.05, "radius {r}, {d} m: {step}");
            d += 10.0;
        }
        assert_eq!(shaft_rain(r, 0.0), 1.0);
        assert_eq!(shaft_rain(r, r), 0.0);
    }
    // and so along a walk out of a real cell
    let (w, s, time, camera, c) = under_a_grown_cell([1.0, 255.0]);
    let mut was = 1.0;
    for k in 1..=(c.shaft_radius() / 50.0) as usize + 4 {
        let p = [camera[0], camera[1] + k as f64 * 50.0];
        let now = s.precip_share(time, p, [0.0; 2], downwind(&w));
        assert!((now - was).abs() <= 0.05, "{} m: {was} -> {now}", k * 50);
        was = now;
    }
    assert_eq!(was, 0.0);
}

/// T031 (FR-017, FR-019): the camera's precipitation under a storm, rain and snow (`TSSN`);
/// every other weather keeps it map-wide, as a storm does where nobody stands under it.
#[test]
fn the_precipitation_here_comes_from_the_shafts_under_a_storm_only() {
    for (kind, rate) in [(1.0, 255.0), (2.0, 128.0)] {
        let (w, s, time, camera, c) = under_a_grown_cell([kind, rate]);
        let here = |camera| {
            Some(StormHere {
                storm: &s,
                time,
                camera,
                drift: [0.0; 2],
            })
        };
        let full = (kind as i32, rate / 255.0);
        assert_eq!(precip_here(&w, here(camera)), full);
        let away = [camera[0] + c.shaft_radius() as f64 + 100.0, camera[1]];
        // (nothing falls there, of no kind: neither the falling rain nor the scripts' rain)
        assert_eq!(precip_here(&w, here(away)), (0, 0.0));
        assert_eq!(precip_here(&w, None), full);
        // another weather over the same storm: map-wide
        let mut rain = w.clone();
        rain.clouds.0 = "Overcast 1".into();
        assert_eq!(precip_here(&rain, here(away)), full);
    }
    // no precipitation in the weather, none under the cell
    let (w, s, time, camera, _) = under_a_grown_cell([0.0, 255.0]);
    let here = StormHere {
        storm: &s,
        time,
        camera,
        drift: [0.0; 2],
    };
    assert_eq!(precip_here(&w, Some(here)), (0, 0.0));
}

/// T032 (FR-018, FR-020): every reader of the precipitation (the falling rain and snow, the
/// drops on the glass, the rain's sound, the condensation, the lamps' cones, the roads'
/// wetness) takes it from `precip_here`: the weather's own is read nowhere else.
#[test]
fn the_weathers_own_precipitation_is_read_only_through_precip_here() {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                // (a Windows checkout has CRLF line ends: the body is found by "\n}\n")
                out.push((
                    p.display().to_string(),
                    std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n"),
                ));
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let readers: Vec<_> = files
        .iter()
        .filter(|(_, text)| text.contains("precip_of("))
        .collect();
    assert_eq!(
        readers.len(),
        1,
        "{:?}",
        readers.iter().map(|r| &r.0).collect::<Vec<_>>()
    );
    assert!(readers[0].0.ends_with("weather_setup.rs"));
    // (its definition, and the one call in `precip_here`)
    let text = &readers[0].1;
    assert_eq!(text.matches("precip_of(").count(), 2);
    let here = &text[text.find("fn precip_here(").unwrap()..];
    let body = &here[..here.find("\n}\n").unwrap()];
    assert!(
        body.contains("precip_of("),
        "precip_of is read outside precip_here"
    );
}

/// A storm set by hand stands over the camera at once: slot 0's cell grown over it, raining
/// on it, wherever the camera is and however far the clouds drifted; it then lives out its
/// life where it stands, and the slot's own cells give way to it without one popping up.
#[test]
fn a_storm_set_by_hand_stands_grown_over_the_camera() {
    let w = Weather {
        precip: vec![1.0, 200.0, 0.0, 0.0, 0.0],
        ..storm_weather(Some(2))
    };
    let time = 4.0 * DAY + 1234.0;
    let camera = [-81_234.5, 250_321.0];
    let drift = [3.7, -12.2];
    let mut s = Storm::default();
    s.advance(&w, time, 0.0);
    assert!(!s.is_anchored());
    s.anchor_over(time, camera, drift);
    assert!(s.is_anchored());
    let mut near = [NearCell::default(); MAX_CELLS];
    let n = s.cells_near(time, camera, drift, NEAR, &mut near);
    assert!(n >= 1);
    assert_eq!(near[0].slot, 0);
    assert!(
        near[0].distance < 1.0,
        "over the camera: {}",
        near[0].distance
    );
    assert_eq!(near[0].strength, 1.0, "grown at once");
    let lean = w.clouds.1 as f64 * SHAFT_LEAN;
    let wind = downwind(&w);
    let foot = [camera[0] + wind[0] * lean, camera[1] + wind[1] * lean];
    assert_eq!(s.precip_share(time, foot, drift, wind), 1.0);
    // it stays, grown, as the storm goes on (the same weather), drifting with the clouds
    let a = s.cells[0];
    let mut t = time;
    let mut last = 1.0;
    while t < a.born + a.life as f64 + 2.0 * 3600.0 {
        t += 1.0;
        s.advance(&w, t, 1.0);
        let strength = s.cells[0].strength(t);
        if t < a.born + 0.75 * a.life as f64 {
            assert_eq!(s.cells[0], a, "slot 0 keeps the cell over the camera");
            assert_eq!(strength, 1.0);
        }
        assert!(
            (strength - last).abs() < 0.02,
            "slot 0 never jumps: {last} -> {strength} at {t}"
        );
        last = strength;
    }
    assert_ne!(s.cells[0], a, "the slot's next cell came, elsewhere");
    // another weather: the storm is not over the camera until it is set there again
    let mut other = w.clone();
    other.path = "Weather/Other.owt".into();
    s.advance(&other, t + 10.0, 10.0);
    assert!(!s.is_anchored());
    // a weather without a storm: nothing to set
    let mut fair = w.clone();
    fair.clouds.0 = "Cumulus 2".into();
    let mut f = Storm::default();
    f.advance(&fair, time, 0.0);
    f.anchor_over(time, camera, drift);
    assert!(!f.is_anchored());
}
