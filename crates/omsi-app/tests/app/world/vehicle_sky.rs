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
        // one cell of four words (visibility, direction, moving parts, clear-glass visibility)
        cells: vec![0; 4],
        bounce: BounceModel::none(),
        parts: Vec::new(),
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

/// A fresh folder of its own for one test.
fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("vehicle-sky-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_cached_volume_is_read_back_and_a_changed_file_gives_another_key() {
    use openomsi_game::testing::vehicle_sky::cache::{disk_key, read, write};
    let dir = scratch("hit");
    let texture = dir.join("glass.png");
    std::fs::write(&texture, b"one").unwrap();
    let files = vec![texture.clone()];
    let key = disk_key(&files);
    assert!(read(&dir, key).is_none(), "nothing kept yet");
    write(&dir.join("cache"), key, &volume());
    assert_eq!(read(&dir.join("cache"), key).as_ref(), Some(&*volume()));
    // the texture is repainted: another key, so the old volume is not taken for it
    std::fs::write(&texture, b"another").unwrap();
    let changed = disk_key(&files);
    assert_ne!(changed, key);
    assert!(read(&dir.join("cache"), changed).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_cache_file_is_deleted_and_nothing_panics() {
    use openomsi_game::testing::vehicle_sky::cache::{read, write};
    let dir = scratch("damaged");
    write(&dir, 5, &volume());
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let mut bytes = std::fs::read(&file).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0xff;
    std::fs::write(&file, &bytes).unwrap();
    assert!(read(&dir, 5).is_none());
    assert!(
        !file.exists(),
        "the damaged file is gone, to be baked again"
    );
    // a cache folder that cannot be made: logged, no panic
    let blocked = dir.join("blocked");
    std::fs::write(&blocked, b"a file where the folder should be").unwrap();
    write(&blocked, 6, &volume());
    assert!(read(&blocked, 6).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A mesh animated by `variable`: a turn about a vertical hinge at `hinge` (a door leaf), or
/// a slide along y (a window), with an `[animparent]` when given.
fn animated(
    variable: &str,
    kind: omsi_model::AnimKind,
    hinge: Vec3,
    parent: Option<&str>,
    ident: Option<&str>,
) -> omsi_model::MeshDef {
    use omsi_model::{AnimOrigin, Animation};
    omsi_model::MeshDef {
        anim_parent: parent.map(str::to_string),
        mesh_ident: ident.map(str::to_string),
        animations: vec![Animation {
            origins: vec![
                AnimOrigin::Trans(hinge.to_array()),
                // the x axis turned up (doors) or along the side (windows)
                if kind == omsi_model::AnimKind::Rot {
                    AnimOrigin::RotY(-90.0)
                } else {
                    AnimOrigin::RotZ(90.0)
                },
            ],
            kind: Some(kind),
            variable: variable.to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn doors_and_windows_are_grouped_by_what_moves_them_and_their_opening_follows_them() {
    use glam::Mat4;
    use omsi_model::AnimKind;
    use omsi_sim::MeshAnimator;
    use openomsi_game::testing::vehicle_sky::moving_parts;
    let defs = [
        // 0 the body, 1-2 the two leaves of door 0, 3 a ticket printer on leaf 1,
        // 4 a window, 5 a static mesh
        omsi_model::MeshDef::default(),
        animated(
            "door_0",
            AnimKind::Rot,
            Vec3::new(1.25, 1.0, 0.4),
            None,
            Some("leaf"),
        ),
        animated(
            "door_0",
            AnimKind::Rot,
            Vec3::new(1.25, 2.0, 0.4),
            None,
            None,
        ),
        omsi_model::MeshDef {
            anim_parent: Some("leaf".into()),
            ..Default::default()
        },
        animated(
            "window_3",
            AnimKind::Trans,
            Vec3::new(-1.25, -2.0, 1.6),
            None,
            None,
        ),
        omsi_model::MeshDef::default(),
    ];
    let vars = ["door_0", "window_3"];
    let mut anims: Vec<MeshAnimator> = defs
        .iter()
        .map(|d| {
            MeshAnimator::new(d, Mat4::IDENTITY, |n| {
                vars.iter().position(|v| *v == n).map(|i| i as _)
            })
        })
        .collect();
    let refs: Vec<&omsi_model::MeshDef> = defs.iter().collect();
    omsi_sim::anim::link_parents(&mut anims, &refs);
    let boxes = vec![
        (Vec3::new(-1.25, -4.0, 0.4), Vec3::new(1.25, 4.0, 3.2)),
        (Vec3::new(1.2, 1.0, 0.4), Vec3::new(1.25, 1.6, 2.6)),
        (Vec3::new(1.2, 1.4, 0.4), Vec3::new(1.25, 2.0, 2.6)),
        (Vec3::new(1.1, 1.2, 1.0), Vec3::new(1.2, 1.4, 1.3)),
        (Vec3::new(-1.25, -2.0, 1.6), Vec3::new(-1.24, -1.2, 2.4)),
        (Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.1, 0.1, 0.1)),
    ];
    let rest = omsi_sim::anim::rest_transforms(&anims);
    let (part_of, parts) = moving_parts(&anims, &boxes, &[0, 1, 2, 3, 4, 5], &rest);
    // the door (with what rides on it) is one part and the biggest, the window the other
    assert_eq!(parts.parts.len(), 2);
    assert_eq!(
        [1, 2, 3, 4].map(|m| part_of.get(&m).copied()),
        [Some(1), Some(1), Some(1), Some(2)]
    );
    assert!(!part_of.contains_key(&0) && !part_of.contains_key(&5));
    // at rest both stand shut
    assert_eq!(parts.opening(1, &rest), 0.0);
    assert_eq!(parts.opening(2, &rest), 0.0);
    // the door's leaves swung right round, the window slid by its width: open
    let mut drive = |values: [f32; 2]| {
        let mut t: Vec<Mat4> = anims.iter_mut().map(|a| a.update(0.0, &values)).collect();
        omsi_sim::anim::apply_parents(&anims, &mut t);
        t
    };
    let open = drive([90.0, 0.8]);
    assert!(parts.opening(1, &open) > 0.8, "{}", parts.opening(1, &open));
    assert!(parts.opening(2, &open) > 0.8, "{}", parts.opening(2, &open));
    // half way: about half
    let half = drive([30.0, 0.3]);
    let (d, w) = (parts.opening(1, &half), parts.opening(2, &half));
    assert!(d > 0.2 && d < 0.8, "door {d}");
    assert!(w > 0.2 && w < 0.6, "window {w}");
    // a part the volume does not hold is shut
    assert_eq!(parts.opening(9, &open), 0.0);
}
