//! Enhanced lights what lies inside a vehicle with the sky its glass lets in (spec 009): under
//! a seat less than on the seat, both less than the open ground (SC-004), and an instance
//! without a record is lit as before (FR-009).
//!
//! The scene, from straight above: the same grey plates twice, at the points of the box bus
//! of `support/box_bus.rs` - once tied to a record of the bus's baked volume, once with none.
//! The bus itself is not drawn (its volume is what lights the plates), so both stand under
//! the same open sky in the picture and are compared within one frame.

#[path = "support/box_bus.rs"]
mod box_bus;
#[path = "support/sky_plates.rs"]
mod sky_plates;

use box_bus::{BoxBus, FLOOR, LENGTH, ROOF};
use glam::{DVec3, Mat4, Vec3};
use omsi_render::AlphaMode;
use sky_plates::{brightness, camera, overcast, plate, plates, renderer, SIZE};

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn under_a_seat_is_darker_than_on_it_and_both_darker_than_outside() {
    let bus = BoxBus::default();
    let y = -LENGTH * 0.5 + 1.2;
    let got = plates(
        &bus,
        &[
            Vec3::new(0.8, y, FLOOR + 0.02),
            Vec3::new(0.8, y + 0.8 * 2.0, 0.92),
        ],
        &overcast(),
    );
    let (under, _) = got[0];
    let (seat, open_b) = got[1];
    assert!(under < seat, "under {under} seat {seat}");
    assert!(seat < open_b * 0.8, "seat {seat} open {open_b}");
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn without_a_record_a_plate_is_lit_as_before() {
    // the same plate tied to no record on both sides: the picture is symmetric
    let mut r = renderer();
    let mut scene = r.new_scene();
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    for x in [-3.0, 3.0] {
        let mesh = r.add_mesh(&mut scene, &plate(Vec3::ZERO, 0.3));
        r.add_instance(
            &mut scene,
            mesh,
            DVec3::new(x, 0.0, 0.0),
            Mat4::IDENTITY,
            vec![grey],
        );
    }
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &overcast())
        .unwrap();
    let (a, b) = (
        brightness(&img, Vec3::new(-3.0, 0.0, 0.0)),
        brightness(&img, Vec3::new(3.0, 0.0, 0.0)),
    );
    assert!((a - b).abs() <= 1.0 && a > 20.0, "{a} {b}");
}

/// The box bus's volume in a scene with one record at `at`, and a grey material.
fn bus_scene(r: &mut omsi_render::Renderer, at: DVec3) -> (omsi_render::Scene, u32, usize) {
    let mut scene = r.new_scene();
    let volume = std::sync::Arc::new(
        omsi_render::bake_vehicle_sky(&BoxBus::default().blocking_set()).unwrap(),
    );
    let ty = r.register_vehicle_sky(&mut scene, 1, volume);
    let rec = r.add_vehicle_sky_record(&mut scene, ty).unwrap();
    r.set_vehicle_sky_pose(&mut scene, rec, at, Mat4::IDENTITY);
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    (scene, rec, grey)
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_roof_in_the_open_keeps_its_brightness() {
    // SC-003: the outer paint in the open is lit as without the volume (within 3 %)
    let mut r = renderer();
    let left = DVec3::new(-3.0, 0.0, 0.0);
    let (mut scene, rec, grey) = bus_scene(&mut r, left);
    let top = Vec3::new(0.0, 0.0, ROOF + 0.01);
    for (side, record) in [(left, Some(rec)), (-left, None)] {
        let mesh = r.add_mesh(&mut scene, &plate(top, 0.3));
        let inst = r.add_instance(&mut scene, mesh, side, Mat4::IDENTITY, vec![grey]);
        r.set_sky_record(&mut scene, inst, record);
    }
    let img = r
        .render_to_image(
            &mut scene,
            SIZE,
            SIZE,
            &camera(),
            &omsi_render::Lighting::default(),
        )
        .unwrap();
    let with = brightness(&img, top + left.as_vec3());
    let without = brightness(&img, top - left.as_vec3());
    assert!(without > 20.0, "the roof is lit: {without}");
    assert!(
        (with - without).abs() <= without * 0.03,
        "with {with} without {without}"
    );
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn an_interior_lamp_lights_the_saloon_as_before() {
    // FR-006: at night, a saloon lamp over a plate lights it the same with the volume and
    // without
    let mut r = renderer();
    let left = DVec3::new(-3.0, 0.0, 0.0);
    let (mut scene, rec, grey) = bus_scene(&mut r, left);
    let floor = Vec3::new(0.0, 0.0, FLOOR + 0.02);
    let first = r.alloc_interior_lights(&mut scene, 2);
    for (k, (side, record)) in [(left, Some(rec)), (-left, None)].into_iter().enumerate() {
        r.set_interior_light(
            &mut scene,
            first + k as u32,
            omsi_render::PointLight {
                position: side + DVec3::new(0.0, 0.0, 2.9),
                radius: 6.0,
                color: [1.0, 1.0, 1.0],
                intensity: 1.0,
                core: 2.0,
                ..Default::default()
            },
        );
        let mesh = r.add_mesh(&mut scene, &plate(floor, 0.3));
        let inst = r.add_instance(&mut scene, mesh, side, Mat4::IDENTITY, vec![grey]);
        r.set_sky_record(&mut scene, inst, record);
        r.set_interior_lamps(&mut scene, inst, first + k as u32, 1);
    }
    let night = omsi_render::Lighting {
        sun_dir: Vec3::new(0.0, 0.3, -1.0).normalize(),
        sun_intensity: 0.0,
        night: 1.0,
        ..overcast()
    };
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &night)
        .unwrap();
    let with = brightness(&img, floor + left.as_vec3());
    let without = brightness(&img, floor - left.as_vec3());
    assert!(without > 20.0, "the lamp lights the plate: {without}");
    assert!(
        (with - without).abs() <= 2.0,
        "with {with} without {without}"
    );
}
