//! Inside a vehicle a `[matl_envmap]` surface (the instruments' glass, a pole) mirrors its
//! photo lit by the light that reaches in there, as the sky probe's reflection already is: a
//! black plate with a light photo deep inside the box bus, tied to its volume, mirrors far
//! darker than the same plate in the open, beside it in the same frame. (Lit by the open
//! day's light, the instruments' glass under a dashboard lay as a milky veil over the
//! gauges.)

#[path = "support/box_bus.rs"]
mod box_bus;
#[path = "support/sky_plates.rs"]
mod sky_plates;

use box_bus::BoxBus;
use glam::{DVec3, Mat4, Vec3};
use omsi_render::{bake_vehicle_sky, AlphaMode, MaterialExtra};
use omsi_texture::Image;
use sky_plates::{brightness, camera, overcast, plate, renderer, APART, HALF, SIZE};
use std::sync::Arc;

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn an_envmap_deep_inside_mirrors_the_light_inside_not_the_open_day() {
    let mut r = renderer();
    let mut scene = r.new_scene();
    let volume = Arc::new(bake_vehicle_sky(&BoxBus::city().blocking_set()).expect("bake"));
    let ty = r.register_vehicle_sky(&mut scene, 1, volume);
    let rec = r.add_vehicle_sky_record(&mut scene, ty).unwrap();
    let left = DVec3::new(-APART * 0.5, 0.0, 0.0);
    r.set_vehicle_sky_pose(&mut scene, rec, left, Mat4::IDENTITY);
    let black = r.add_texture(&mut scene, &Image::solid([12, 12, 12, 255]), false);
    let photo = r.add_texture(&mut scene, &Image::solid([200, 200, 200, 255]), false);
    let glass = r.add_material_extra(
        &mut scene,
        Some(black),
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
        None,
        None,
        None,
        Some((photo, 0.5)),
        [0.0; 3],
        MaterialExtra::default(),
    );
    let plain = r.add_texture(&mut scene, &Image::solid([12, 12, 12, 255]), false);
    let plain = r.add_material_extra(
        &mut scene,
        Some(plain),
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
        None,
        None,
        None,
        None,
        [0.0; 3],
        MaterialExtra::default(),
    );
    // on a seat in the middle of the saloon, and a plain black plate beside each
    let seat = Vec3::new(0.8, 0.0, 0.92);
    let beside = Vec3::new(-0.8, 0.0, 0.92);
    for (side, record) in [(left, Some(rec)), (-left, None)] {
        for (p, m) in [(seat, glass), (beside, plain)] {
            let mesh = r.add_mesh(&mut scene, &plate(p, HALF));
            let inst = r.add_instance(&mut scene, mesh, side, Mat4::IDENTITY, vec![m]);
            r.set_sky_record(&mut scene, inst, record);
        }
    }
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &overcast())
        .unwrap();
    let at = |p: Vec3, side: DVec3| brightness(&img, p + side.as_vec3());
    let inside = at(seat, left) - at(beside, left);
    let open = at(seat, -left) - at(beside, -left);
    eprintln!("reflection inside {inside}, in the open {open}");
    assert!(open > 20.0, "the open plate mirrors its photo: {open}");
    assert!(
        inside < open * 0.6,
        "inside {inside} mirrors less than in the open {open}"
    );
}
