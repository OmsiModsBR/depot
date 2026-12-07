//! Inside the box bus under an overcast sky, against grey plates in the open of a known share
//! of the inside plate's albedo, all in one frame (the tone curve keeps their order): with
//! 80 % side glass a seat in the middle of a bus in service gets between 5 % and 25 % of the open
//! light (SC-001), shown at the default strength, 0.15 of its stops: between 64 % and 81 %,
//! as dark in a mirror as in the picture, and a light windscreen lets in more than dark side
//! glass (SC-010).

#[path = "support/box_bus.rs"]
mod box_bus;
#[path = "support/sky_plates.rs"]
mod sky_plates;

use box_bus::{BoxBus, Panes, LENGTH};
use glam::Vec3;
use omsi_render::Lighting;
use sky_plates::{ladder, ladder_in_mirror, overcast, plates};

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_seat_in_the_middle_under_an_overcast_sky_gets_a_fraction_of_the_open_light() {
    let seat = Vec3::new(0.8, 0.0, 0.92);
    let (inside, _, refs) = ladder(
        &BoxBus::city(),
        &[seat],
        &[0.05f32.powf(0.15), 0.25f32.powf(0.15)],
        &overcast(),
        true,
    );
    let (low, high) = (refs[0], refs[1]);
    assert!(low < high, "the ladder reads in order: {refs:?}");
    assert!(
        (low..=high).contains(&inside[0]),
        "seat {} between 5 % ({low}) and 25 % ({high}) at 0.15 of the stops",
        inside[0]
    );
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_mirror_shows_the_saloon_as_dark_as_the_picture_does() {
    // (a mirror is drawn plainly: the plain shading reads the same volume; its own picture
    // draws no sun shadow map - in the game the window's picture has drawn it - so the sun is
    // left out)
    let seat = Vec3::new(0.8, 0.0, 0.92);
    let sky = Lighting {
        sun_intensity: 0.0,
        ..overcast()
    };
    let (inside, outside, refs) =
        ladder_in_mirror(&BoxBus::city(), &[seat], &[0.05f32.powf(0.15), 0.9], &sky);
    assert!(refs[0] < refs[1], "the ladder reads in order: {refs:?}");
    assert!(
        inside[0] < refs[1] && inside[0] < outside[0],
        "seat in the mirror {} under 90 % ({}) and the open copy {}",
        inside[0],
        refs[1],
        outside[0]
    );
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn darker_side_glass_lets_in_less_than_a_light_windscreen() {
    let bus = BoxBus {
        side: Panes::Glass {
            alpha: 0.8,
            tint: [20, 20, 20],
        },
        windscreen: Panes::Glass {
            alpha: 0.1,
            tint: [40, 40, 40],
        },
        seats: false,
        ..Default::default()
    };
    let got = plates(
        &bus,
        &[
            Vec3::new(0.0, LENGTH * 0.5 - 0.6, 1.0),
            Vec3::new(0.0, -LENGTH * 0.5 + 1.5, 1.0),
        ],
        &overcast(),
    );
    assert!(got[0].0 > got[1].0 + 3.0, "{got:?}");
}
