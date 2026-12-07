//! A storm's thunder (spec 006, T043): each flash is heard after its distance over the speed
//! of sound, a far one quieter and duller than a near one, a crack within a kilometre and a
//! rumble beyond; at most 16 wait, the soonest dropped for a new one; nothing is heard
//! without sound, with the clouds off, while the clock stands or after it jumps. The sound
//! itself is made by Depot's code, the same every time.

use omsi_content::weather::Weather;
use openomsi_game::testing::lightning::*;
use openomsi_game::testing::storm::*;
use openomsi_game::testing::thunder::*;
use openomsi_game::testing::thunder_sound::*;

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

fn flash(kind: FlashKind, height: f32) -> Flash {
    Flash {
        slot: 0,
        kind,
        offset: [0.0; 2],
        height,
        start: 100.0,
        length: 0.3,
        strokes: 2,
        strength: 1.0,
        seed: 7,
    }
}

/// SC-008: heard within 0.1 s of its distance over 343 m/s; a bolt from the nearest point
/// of its channel, a flash in the cloud from where it is.
#[test]
fn a_thunder_is_due_its_distance_over_the_speed_of_sound_after_its_flash() {
    let bolt = Thunder::of(&flash(FlashKind::ToGround, 0.0), [0.0, 3430.0], 2.0, 900.0);
    assert!((bolt.distance - 3430.0).abs() < 1.0, "{}", bolt.distance);
    assert!((bolt.due - 110.0).abs() < 0.1, "{}", bolt.due);
    let glow = Thunder::of(
        &flash(FlashKind::InCloud, 1000.0),
        [3000.0, 4000.0],
        0.0,
        900.0,
    );
    let d = 5000f64.hypot(1000.0);
    assert!((glow.due - (100.0 + d / 343.0)).abs() < 0.1, "{}", glow.due);
}

#[test]
fn a_far_thunder_is_quieter_and_duller_than_a_near_one() {
    let f = flash(FlashKind::ToGround, 0.0);
    let near = Thunder::of(&f, [2000.0, 0.0], 2.0, 900.0);
    let far = Thunder::of(&f, [10_000.0, 0.0], 2.0, 900.0);
    assert!(far.gain() < near.gain(), "{} {}", far.gain(), near.gain());
    assert!(far.lowpass_hz() < near.lowpass_hz());
    // (a flash in the cloud is softer than a bolt as far)
    let glow = Thunder::of(&flash(FlashKind::InCloud, 0.0), [2000.0, 0.0], 0.0, 900.0);
    assert!(glow.gain() < near.gain());
}

#[test]
fn a_crack_within_a_kilometre_a_rumble_beyond() {
    let f = flash(FlashKind::ToGround, 0.0);
    assert!(Thunder::of(&f, [500.0, 0.0], 2.0, 900.0).is_crack());
    assert!(!Thunder::of(&f, [3000.0, 0.0], 2.0, 900.0).is_crack());
}

fn due_at(due: f64) -> Thunder {
    Thunder {
        due,
        distance: 2000.0,
        strength: 1.0,
        to_ground: true,
        seed: 0,
    }
}

fn all_of(q: &mut ThunderQueue) -> Vec<f64> {
    let mut dues = Vec::new();
    q.take_due(f64::INFINITY, |t| dues.push(t.due));
    dues
}

#[test]
fn a_full_queue_drops_the_soonest_for_a_new_thunder() {
    let mut q = ThunderQueue::default();
    for k in [5, 3, 9, 0, 12, 1, 15, 7, 2, 11, 4, 14, 6, 13, 8, 10, 16] {
        q.push(due_at(k as f64));
    }
    let dues = all_of(&mut q);
    assert_eq!(dues, (1..=16).map(|k| k as f64).collect::<Vec<_>>());
}

#[test]
fn only_the_thunders_due_leave_the_queue() {
    let mut q = ThunderQueue::default();
    for k in 0..4 {
        q.push(due_at(k as f64));
    }
    let mut heard = Vec::new();
    q.take_due(1.5, |t| heard.push(t.due));
    assert_eq!(heard, vec![0.0, 1.0]);
    assert_eq!(all_of(&mut q), vec![2.0, 3.0]);
}

/// A storm grown over the camera: the storm, the camera, a time.
fn storm_over_camera() -> (Storm, [f64; 3], f64) {
    let w = storm_weather();
    let seed = seed_of(&w);
    let t = (0..4000)
        .map(|k| 3.0 * DAY + k as f64 * 60.0)
        .find(|&t| cell(seed, 0, t, 900.0).strength(t) == 1.0)
        .expect("grown within a few days");
    let mut storm = Storm::default();
    storm.advance(&w, t, 0.0);
    let c = cell(seed, 0, t, 900.0);
    (storm, [c.centre[0], c.centre[1], 2.0], t)
}

/// What is heard over two minutes of game time in steps of `step` s, `audible` or not.
fn heard(step: f64, audible: bool) -> Vec<Thunder> {
    let (storm, camera, t) = storm_over_camera();
    let mut q = ThunderQueue::default();
    let mut out = Vec::new();
    let mut now = t;
    while now < t + 120.0 {
        q.listen(&storm, now, camera, [0.0; 2], audible);
        q.take_due(now, |th| out.push(th));
        now += step;
    }
    out
}

#[test]
fn a_storm_overhead_thunders_the_same_every_time() {
    let a = heard(0.5, true);
    assert!(a.len() >= 2, "{} thunders in two minutes", a.len());
    assert_eq!(a, heard(0.5, true));
    // (a frame's step does not change which are heard)
    let b = heard(0.1, true);
    assert_eq!(
        a.iter().map(|t| t.seed).collect::<Vec<_>>(),
        b.iter().map(|t| t.seed).collect::<Vec<_>>()
    );
    assert!(a.windows(2).all(|p| p[0].due <= p[1].due));
}

/// FR-016: without sound or with the clouds off nothing is heard.
#[test]
fn nothing_is_heard_when_not_audible() {
    assert!(heard(0.5, false).is_empty());
    // (turned off with thunders waiting, they are dropped)
    let (storm, camera, t) = storm_over_camera();
    let mut q = ThunderQueue::default();
    for k in 0..240 {
        q.listen(&storm, t + k as f64 * 0.5, camera, [0.0; 2], true);
    }
    q.listen(&storm, t + 120.5, camera, [0.0; 2], false);
    assert!(all_of(&mut q).is_empty());
}

/// While the clock stands (a pause) nothing new comes; after a jump of the clock the flashes
/// jumped over are not heard.
#[test]
fn nothing_is_heard_while_the_clock_stands_or_over_a_jump() {
    let (storm, camera, t) = storm_over_camera();
    let mut q = ThunderQueue::default();
    q.listen(&storm, t, camera, [0.0; 2], true);
    for _ in 0..100 {
        q.listen(&storm, t, camera, [0.0; 2], true);
    }
    assert!(all_of(&mut q).is_empty());
    q.listen(&storm, t + 600.0, camera, [0.0; 2], true);
    assert!(all_of(&mut q).is_empty());
}

#[test]
fn the_thunder_sound_is_the_same_every_time_and_ends_on_silence() {
    for crack in [false, true] {
        let a = thunder_clip(crack, 0);
        assert_eq!(a.samples, thunder_clip(crack, 0).samples);
        assert_ne!(a.samples, thunder_clip(crack, 1).samples);
        assert_eq!((a.sample_rate, a.channels), (RATE, 1));
        let peak = a.samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
        let full = i16::MAX as f32;
        assert!((peak as f32 / full - 0.9).abs() < 0.02, "peak {peak}");
        assert!(a.samples.last().unwrap().unsigned_abs() < 10);
        let seconds = a.samples.len() as f32 / RATE as f32;
        assert!((6.0..=10.0).contains(&seconds), "{seconds} s");
    }
}

/// A crack's start is sharp (much in the high tones), a rumble's is not.
#[test]
fn a_crack_starts_sharper_than_a_rumble() {
    // (the share of the change from sample to sample in the level, over the first 0.3 s)
    let sharpness = |crack: bool| {
        let c = thunder_clip(crack, 0);
        let n = (0.3 * RATE as f32) as usize;
        let s: Vec<f32> = c.samples[..n].iter().map(|&x| x as f32).collect();
        let level: f32 = s.iter().map(|x| x.abs()).sum();
        let change: f32 = s.windows(2).map(|p| (p[1] - p[0]).abs()).sum();
        change / level.max(1.0)
    };
    assert!(
        sharpness(true) > 3.0 * sharpness(false),
        "{} {}",
        sharpness(true),
        sharpness(false)
    );
}
