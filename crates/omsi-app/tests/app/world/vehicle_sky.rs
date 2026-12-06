//! The vehicles' sky volume bakes (spec 009 phase 2): they run on the background pool, so
//! asking for ten new types holds up no frame (SC-005); each key is baked once; a failed bake
//! is remembered and not tried again (FR-009).

use glam::Vec3;
use omsi_render::{BounceModel, SkyVolume};
use openomsi_game::testing::vehicle_sky::SkyBakes;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn volume() -> Arc<SkyVolume> {
    Arc::new(SkyVolume {
        origin: Vec3::ZERO,
        cell: 0.2,
        dims: [1, 1, 1],
        cells: vec![0, 0],
        bounce: BounceModel::none(),
    })
}

/// Collect until `keys` are all in, or give up after ten seconds.
fn wait_for(bakes: &mut SkyBakes, keys: impl Iterator<Item = u64> + Clone) {
    let until = Instant::now() + Duration::from_secs(10);
    while keys.clone().any(|k| bakes.result(k).is_none()) {
        assert!(Instant::now() < until, "the bakes never came in");
        std::thread::sleep(Duration::from_millis(10));
        bakes.collect();
    }
}

#[test]
fn ten_new_types_bake_without_holding_up_the_frame() {
    let mut bakes = SkyBakes::default();
    let started = Instant::now();
    for k in 0..10u64 {
        bakes.start_with(k, || {
            std::thread::sleep(Duration::from_millis(200));
            Some(volume())
        });
    }
    // asking took no part of the two seconds the bakes take
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "{:?}",
        started.elapsed()
    );
    assert!((0..10).all(|k| bakes.running(k) && bakes.result(k).is_none()));
    wait_for(&mut bakes, 0..10);
    assert!((0..10).all(|k| !bakes.running(k) && bakes.result(k).is_some_and(|v| v.is_some())));
}

#[test]
fn a_type_is_baked_once_however_often_it_is_asked_for() {
    let mut bakes = SkyBakes::default();
    let runs = Arc::new(AtomicUsize::new(0));
    for _ in 0..5 {
        let runs = runs.clone();
        bakes.start_with(7, move || {
            runs.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(50));
            Some(volume())
        });
    }
    wait_for(&mut bakes, std::iter::once(7));
    let runs2 = runs.clone();
    bakes.start_with(7, move || {
        runs2.fetch_add(1, Ordering::SeqCst);
        None
    });
    std::thread::sleep(Duration::from_millis(100));
    bakes.collect();
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

#[test]
fn a_failed_bake_is_remembered_and_not_tried_again() {
    let mut bakes = SkyBakes::default();
    let runs = Arc::new(AtomicUsize::new(0));
    let r = runs.clone();
    bakes.start_with(3, move || {
        r.fetch_add(1, Ordering::SeqCst);
        None
    });
    wait_for(&mut bakes, std::iter::once(3));
    assert_eq!(bakes.result(3), Some(None));
    let r = runs.clone();
    bakes.start_with(3, move || {
        r.fetch_add(1, Ordering::SeqCst);
        Some(volume())
    });
    std::thread::sleep(Duration::from_millis(100));
    bakes.collect();
    assert_eq!(bakes.result(3), Some(None));
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
