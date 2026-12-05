//! A storm's cells over the scenery (spec 006, p3): a field under a cell gets at most a fifth
//! of the light it gets in the sun and less than under `Overcast 1`, and a field 10 km off in
//! the sun is lit as under a clear sky (T025, SC-003); the sky's light under a cell drops with
//! the share of the sky its base covers (T026, research R-4); a cell 20 km towards a low sun
//! shades the camera's field as fully as one near, and by night the cells take the moonlight
//! (T030).

#[path = "common/storm_field.rs"]
mod storm_field;

use glam::Vec3;
use omsi_render::testing::internals::sky::storm::{storm_sky_light, STORM_SKY_DIM};
use omsi_render::testing::internals::StormCells;
use omsi_render::{Lighting, StormLight};
use storm_field::*;

/// T025 (SC-003): under a cell, a fifth of the sun's light at most and less than under a closed
/// deck; 10 km off, on the cell's far side from the sun, as under a clear sky.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_field_under_a_cell_is_darker_than_under_overcast_and_one_far_off_keeps_the_sun() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let cam = camera();
    let sun = high_sun();
    // the clear field, metered; everything else at its exposure
    let clear = light(
        &renderer
            .render_to_image(&mut scene, SIZE, SIZE, &cam, &lighting(sun, None))
            .unwrap(),
    );
    let mut held = |l: &Lighting| {
        light(
            &renderer
                .render_image_with(&mut scene, SIZE, SIZE, &cam, l, None, false)
                .unwrap(),
        )
    };
    let away = -sun.truncate().normalize();
    let under = held(&lighting(
        sun,
        Some(cell_at(under_the_sun(sun, 6000.0), away.to_array())),
    ));
    let overcast = held(&Lighting {
        cloud_density: 1.0,
        overcast: 1.0,
        ..lighting(sun, None)
    });
    let far = held(&lighting(
        sun,
        Some(cell_at((away * 10_000.0).to_array(), away.to_array())),
    ));
    eprintln!(
        "clear {clear:.4}, under the cell {under:.4}, overcast {overcast:.4}, 10 km off {far:.4}"
    );
    assert!(clear > 0.05, "the field is lit: {clear}");
    assert!(
        under <= clear / 5.0,
        "under the cell {under} against {clear} in the sun"
    );
    assert!(
        under < overcast,
        "under the cell {under} against {overcast} under overcast"
    );
    assert!(
        (far - clear).abs() <= 0.05 * clear,
        "10 km off {far} against {clear} under a clear sky"
    );
}

/// T026 (research R-4): one cell's base overhead covers nearly all the sky's light, the same
/// cell 20 km off nearly none; the sky's light on the scene drops by it.
#[test]
fn the_sky_light_under_a_cell_drops_with_the_sky_its_base_covers() {
    let overhead = cell_at([0.0, 0.0], [1.0, 0.0]);
    let mut four = overhead;
    four.cells[0].base_radius = 4000.0;
    // (the base 1 km over the camera)
    let cover = StormCells::of(Some(&four), 0.0).sky_cover(400.0, 1400.0);
    assert!(cover > 0.9, "overhead: {cover}");
    four.cells[0].centre = [20_000.0, 0.0];
    let far = StormCells::of(Some(&four), 0.0).sky_cover(400.0, 1400.0);
    assert!(far < 0.05, "20 km off: {far}");
    assert_eq!(StormCells::of(None, 0.0).sky_cover(400.0, 1400.0), 0.0);
    let not_drawn = StormLight {
        drawn: false,
        ..overhead
    };
    assert_eq!(
        StormCells::of(Some(&not_drawn), 0.0).sky_cover(400.0, 1400.0),
        0.0
    );
    // (a young cell covers less than a grown one)
    let mut young = overhead;
    young.cells[0].strength = 0.1;
    assert!(StormCells::of(Some(&young), 0.0).sky_cover(400.0, 1400.0) < cover);
    assert_eq!(storm_sky_light(0.0), 1.0);
    assert!((storm_sky_light(cover) - (1.0 - STORM_SKY_DIM * cover)).abs() < 1e-6);
    assert!((storm_sky_light(2.0) - (1.0 - STORM_SKY_DIM)).abs() < 1e-6);
}

/// T030: a cell 20 km towards a sun 10 degrees up shades the camera's field; by night, with
/// the moon high, a cell in its way takes the moonlight off the field.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_cell_shades_the_field_at_low_sun_and_by_moonlight() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let cam = camera();
    let up = 10f32.to_radians();
    let low = Vec3::new(up.cos(), 0.0, up.sin());
    let open = light(
        &renderer
            .render_to_image(&mut scene, SIZE, SIZE, &cam, &lighting(low, None))
            .unwrap(),
    );
    let shaded = light(
        &renderer
            .render_image_with(
                &mut scene,
                SIZE,
                SIZE,
                &cam,
                &lighting(low, Some(cell_at([20_000.0, 0.0], [-1.0, 0.0]))),
                None,
                false,
            )
            .unwrap(),
    );
    // (a low sun lights a field little against the sky: the sun's part is what a cell 8.5 km
    // off along its way, through which its light passes low and kilometres deep, leaves)
    let blocked = light(
        &renderer
            .render_image_with(
                &mut scene,
                SIZE,
                SIZE,
                &cam,
                &lighting(low, Some(cell_at([8500.0, 0.0], [-1.0, 0.0]))),
                None,
                false,
            )
            .unwrap(),
    );
    eprintln!("low sun: open {open:.4}, shaded {shaded:.4}, sun blocked near {blocked:.4}");
    assert!(
        shaded < 0.9 * open,
        "a cell 20 km towards the low sun: {shaded} against {open}"
    );
    assert!(
        (shaded - blocked).abs() < 0.05 * open,
        "the cell 20 km off takes the sun as one near: {shaded} against {blocked}"
    );
    // by night: the sun well down, a full moon high where the sun stood
    let moon = high_sun();
    let night = |storm| Lighting {
        sun_dir: Vec3::new(0.3, 0.2, -0.5).normalize(),
        moon_dir: moon,
        moon_illum: 1.0,
        ..lighting(moon, storm)
    };
    let moonlit = light(
        &renderer
            .render_to_image(&mut scene, SIZE, SIZE, &cam, &night(None))
            .unwrap(),
    );
    let away = -moon.truncate().normalize();
    let dark = light(
        &renderer
            .render_image_with(
                &mut scene,
                SIZE,
                SIZE,
                &cam,
                &night(Some(cell_at(under_the_sun(moon, 6000.0), away.to_array()))),
                None,
                false,
            )
            .unwrap(),
    );
    eprintln!("moonlight: open {moonlit:.5}, under the cell {dark:.5}");
    assert!(moonlit > 0.0, "the moon lights the field");
    assert!(
        dark < 0.5 * moonlit,
        "under the cell by night: {dark} against {moonlit}"
    );
}
