//! A storm's lightning (spec 006, T036): when and where its cells flash is a pure function of
//! the storm's seed and the time; a grown cell flashes 2-6 times a minute on average, none
//! while it is under half grown; a flash lasts 0.1-0.5 s and flickers 1-3 times; flashes go
//! to the ground and stay in the cloud.

use omsi_content::weather::Weather;
use openomsi_game::testing::lightning::*;
use openomsi_game::testing::storm::*;

const DAY: f64 = 86_400.0;

fn storm_weather() -> Weather {
    Weather {
        path: "Weather/Gewitter.owt".into(),
        clouds: ("Cumulonimbus".into(), 900.0),
        storm_cover: Some(4),
        wind: (240.0, 12.0),
        ..Default::default()
    }
}

/// A grown cell: (seed, its slot's cell, a time it is fully grown).
fn grown_cell(slot: usize) -> (u32, StormCell, f64) {
    let seed = seed_of(&storm_weather());
    let t = (0..4000)
        .map(|k| 3.0 * DAY + k as f64 * 60.0)
        .find(|&t| cell(seed, slot, t, 900.0).strength(t) == 1.0)
        .expect("grown within a few days");
    (seed, cell(seed, slot, t, 900.0), t)
}

#[test]
fn the_flashes_are_the_same_every_time() {
    let (seed, c, t) = grown_cell(0);
    let w = (t / WINDOW) as i64;
    for k in 0..200 {
        assert_eq!(
            flash_in(seed, 0, &c, 900.0, 1.0, w + k),
            flash_in(seed, 0, &c, 900.0, 1.0, w + k)
        );
    }
    let mut a = Storm::default();
    a.advance(&storm_weather(), t, 0.0);
    let camera = [c.centre[0], c.centre[1]];
    let mut seen = 0;
    for k in 0..600 {
        let now = t + k as f64 * 0.05;
        assert_eq!(
            a.flash_now(now, camera, [0.0; 2]),
            a.flash_now(now, camera, [0.0; 2])
        );
        seen += a.flash_now(now, camera, [0.0; 2]).is_some() as u32;
    }
    assert!(
        seen > 0,
        "a storm of six cells flashes within half a minute"
    );
}

/// FR-013: a few flashes a minute for a grown cell (2-6 on average over an hour), none while
/// it is under half grown.
#[test]
fn a_grown_cell_flashes_two_to_six_times_a_minute() {
    for slot in 0..4 {
        let (seed, c, t) = grown_cell(slot);
        // (the cell held grown for the hour: halfway through a long life)
        let held = StormCell {
            born: t - 5.0e6,
            life: 1.0e7,
            ..c
        };
        let w0 = (t / WINDOW) as i64;
        let windows = (3600.0 / WINDOW) as i64;
        let n = (0..windows)
            .filter(|k| flash_in(seed, slot, &held, 900.0, 1.0, w0 + k).is_some())
            .count();
        let per_minute = n as f64 / 60.0;
        assert!(
            (2.0..=6.0).contains(&per_minute),
            "slot {slot}: {per_minute:.2} a minute"
        );
    }
    // a young cell, or one dissolving, does not flash
    let (seed, c, _) = grown_cell(0);
    let w = (c.born / WINDOW) as i64;
    let growing = (c.life as f64 * 0.2 * 0.5 / WINDOW) as i64;
    for k in 0..growing {
        if let Some(f) = flash_in(seed, 0, &c, 900.0, 1.0, w + k) {
            assert!(c.strength(f.start) >= MIN_STRENGTH, "{f:?}");
        }
    }
    let (_, c, t) = grown_cell(1);
    let w = (t / WINDOW) as i64;
    assert!((0..500).all(|k| flash_in(seed, 1, &c, 900.0, 0.4, w + k).is_none()));
}

/// FR-013: a flash lasts 0.1-0.5 s, flickers 1-3 times, goes to the ground or stays in the
/// cloud, and stands in its cell.
#[test]
fn a_flash_flickers_briefly_in_its_cell_or_under_it() {
    let (seed, c, t) = grown_cell(2);
    let held = StormCell {
        born: t - 5.0e6,
        life: 1.0e7,
        ..c
    };
    let w0 = (t / WINDOW) as i64;
    let flashes: Vec<Flash> = (0..5000)
        .filter_map(|k| flash_in(seed, 2, &held, 900.0, 1.0, w0 + k))
        .collect();
    assert!(flashes.len() > 100);
    let mut kinds = [0; 2];
    let mut strokes = [0; 4];
    for f in &flashes {
        assert!((0.1..=0.5).contains(&f.length), "{f:?}");
        assert!((1..=3).contains(&f.strokes), "{f:?}");
        strokes[f.strokes as usize] += 1;
        let from_axis = f.offset[0].hypot(f.offset[1]);
        match f.kind {
            FlashKind::InCloud => {
                kinds[0] += 1;
                assert!(from_axis <= held.base_radius as f64, "{f:?}");
                assert!(f.height > 900.0 && f.height < held.top, "{f:?}");
            }
            FlashKind::ToGround => {
                kinds[1] += 1;
                assert!(from_axis <= held.shaft_radius() as f64, "{f:?}");
                assert_eq!(f.height, 0.0);
            }
        }
        // its light: lit inside its length, dark outside, as bright as it gets at its start
        assert_eq!(f.brightness(f.start - 0.01), 0.0);
        assert_eq!(f.brightness(f.start + f.length as f64 + 0.01), 0.0);
        assert!((f.brightness(f.start) - 1.0).abs() < 1e-6);
        assert!(f.lit(f.start + 0.01));
    }
    assert!(kinds[0] > 0 && kinds[1] > 0, "{kinds:?}");
    assert!(
        strokes[1] > 0 && strokes[2] > 0 && strokes[3] > 0,
        "{strokes:?}"
    );
    // a flash of three strokes flickers: darker between its strokes than at the next one
    let f = flashes.iter().find(|f| f.strokes == 3).unwrap();
    let second = f.start + f.length as f64 * 0.8 / 3.0;
    assert!(f.brightness(second - 0.005) < f.brightness(second + 0.001));
}

/// The brightest flash lit now is the one the camera gets; none between flashes, none far
/// beyond the cells' reach.
#[test]
fn the_flash_now_is_one_lit_now() {
    let (_, c, t) = grown_cell(0);
    let mut s = Storm::default();
    s.advance(&storm_weather(), t, 0.0);
    let camera = [c.centre[0], c.centre[1]];
    let mut lit = 0;
    for k in 0..2400 {
        let now = t + k as f64 * 0.025;
        if let Some(f) = s.flash_now(now, camera, [0.0; 2]) {
            assert!(f.flash.lit(now));
            assert!(f.level > 0.0 && f.level <= 1.0);
            assert!(f.distance > 0.0 && f.distance < NEAR + 10_000.0);
            lit += 1;
        }
    }
    // (lit a few per cent of the time, not always)
    assert!(lit > 0 && lit < 2400 / 4, "{lit} of 2400");
    // the flashes begun over a minute: each once
    let mut starts = Vec::new();
    s.flashes_between(t, t + 60.0, camera, [0.0; 2], |f| {
        starts.push((f.slot, f.start))
    });
    let mut unique = starts.clone();
    unique.dedup();
    assert_eq!(starts, unique);
    assert!(!starts.is_empty());
    assert!(starts.iter().all(|(_, at)| (t..t + 60.0).contains(at)));
}
