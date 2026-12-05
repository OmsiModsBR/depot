//! A storm's cell on a device with no slot for the clouds' shade map (spec 005's fallback,
//! spec 006 T029): a cell in the sun's way over the camera takes the sun from the whole scene,
//! and one 10 km off on its far side leaves it. (Its own test binary: the switch that leaves
//! the map out is read once, when the first renderer opens.)

#[path = "common/storm_field.rs"]
mod storm_field;

use storm_field::*;

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn without_the_shade_map_a_cell_over_the_camera_takes_the_sun_from_the_scene() {
    std::env::set_var("OMSI_NO_CLOUD_SHADE", "1");
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let cam = camera();
    let sun = high_sun();
    let clear = light(
        &renderer
            .render_to_image(&mut scene, SIZE, SIZE, &cam, &lighting(sun, None))
            .unwrap(),
    );
    let mut held = |l| {
        light(
            &renderer
                .render_image_with(&mut scene, SIZE, SIZE, &cam, &l, None, false)
                .unwrap(),
        )
    };
    let away = -sun.truncate().normalize();
    let under = held(lighting(
        sun,
        Some(cell_at(under_the_sun(sun, 6000.0), away.to_array())),
    ));
    let far = held(lighting(
        sun,
        Some(cell_at((away * 10_000.0).to_array(), away.to_array())),
    ));
    eprintln!("no map: clear {clear:.4}, under the cell {under:.4}, 10 km off {far:.4}");
    assert!(
        under <= clear / 5.0,
        "under the cell {under} against {clear}"
    );
    assert!(
        (far - clear).abs() <= 0.05 * clear,
        "10 km off {far} against {clear}"
    );
}
