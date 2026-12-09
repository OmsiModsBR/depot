//! Where the player's bus is put down at an entry point (`gameplay::spawn`).

use glam::DVec3;
use openomsi_game::testing::spawn::recorded_entry_height;

#[test]
fn a_recorded_height_with_ground_under_it_is_taken() {
    // an entry point under a bridge: its object came out on the deck, 6 m up
    let object = DVec3::new(10.0, 20.0, 46.0);
    let recorded = DVec3::new(10.2, 20.1, 40.0);
    let z = recorded_entry_height(object, recorded, |near| (near == 40.0).then_some(40.0));
    assert_eq!(z, Some(40.0));
}

#[test]
fn a_recorded_height_over_nothing_is_not_taken() {
    // the ground was lowered 3.1 m since the map recorded the entry point (Desafio): the
    // bus put at the record fell onto the ground at the start
    let object = DVec3::new(264.7, 39.3, 36.9);
    let recorded = DVec3::new(264.72, 39.35, 40.0);
    assert_eq!(recorded_entry_height(object, recorded, |_| None), None);
}

#[test]
fn a_record_close_to_the_object_or_elsewhere_is_not_taken() {
    let object = DVec3::new(0.0, 0.0, 30.0);
    let ground = |near: f64| Some(near);
    assert_eq!(
        recorded_entry_height(object, DVec3::new(0.0, 0.0, 31.0), ground),
        None
    );
    assert_eq!(
        recorded_entry_height(object, DVec3::new(5.0, 0.0, 40.0), ground),
        None
    );
}
