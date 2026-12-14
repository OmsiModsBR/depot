use glam::Vec3;
use openomsi_game::testing::head_motion::eye_kick;

const DT: f32 = 1.0 / 60.0;
/// A driver's eye ahead of the centre of gravity, about over the front axle.
const EYE: Vec3 = Vec3::new(-0.6, 4.5, 1.2);

/// The body thrown up by a bump, with the nose lifted (`pitch` > 0) or lowered (< 0).
fn bump(pitch: f32) -> Vec3 {
    eye_kick(
        Vec3::new(0.0, 0.0, 9.81 + 3.0),
        Vec3::new(pitch, 0.0, 0.0),
        EYE,
        DT,
    )
}

#[test]
fn a_bump_under_the_front_wheels_throws_the_drivers_head_more_than_under_the_rear() {
    let front = bump(0.05);
    let rear = bump(-0.05);
    assert!(
        front.z < 0.0,
        "the head sinks when the front climbs: {front}"
    );
    assert!(
        front.z.abs() > rear.z.abs(),
        "front {} vs rear {}",
        front.z,
        rear.z
    );
}

#[test]
fn standing_still_on_level_ground_does_not_move_the_head() {
    let k = eye_kick(Vec3::new(0.0, 0.0, 9.81), Vec3::ZERO, EYE, DT);
    assert!(k.length() < 1e-6, "{k}");
}

#[test]
fn braking_throws_the_head_forward() {
    let k = eye_kick(Vec3::new(0.0, -3.0, 9.81), Vec3::ZERO, EYE, DT);
    assert!(k.y > 0.0, "{k}");
}

#[test]
fn a_bus_starting_to_turn_left_throws_the_head_ahead_of_the_centre_to_the_right() {
    // (a positive turn about the up axis turns left; the eye ahead is swung left with it)
    let k = eye_kick(
        Vec3::new(0.0, 0.0, 9.81),
        Vec3::new(0.0, 0.0, 0.02),
        EYE,
        DT,
    );
    assert!(k.x > 0.0, "{k}");
}

#[test]
fn the_right_side_rising_lifts_an_eye_on_the_right_and_sinks_its_head() {
    // (right-handed: the right side (x > 0) going up is a negative turn about the along axis)
    let k = eye_kick(
        Vec3::new(0.0, 0.0, 9.81),
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(1.0, 0.0, 1.2),
        DT,
    );
    assert!(k.z < 0.0, "{k}");
}
