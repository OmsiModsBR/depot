//! A vehicle's open door lets the sky in (spec 009, FR-016): two copies of the box bus with a
//! door leaf as a moving part, one with the door shut and one with it open, a plate on the
//! floor by the door in each, in one frame: by the open door the plate is lighter, at the far
//! end of the saloon about as dark as with the door shut.

#[path = "support/box_bus.rs"]
mod box_bus;
#[path = "support/sky_plates.rs"]
mod sky_plates;

use box_bus::{BoxBus, DOOR, FLOOR, HALF_WIDTH};
use glam::{DVec3, Mat4, Vec3};
use omsi_render::{bake_vehicle_sky, AlphaMode};
use sky_plates::{brightness, camera, overcast, plate, renderer, APART, HALF, SIZE};
use std::sync::Arc;

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn an_open_door_lights_the_floor_by_it() {
    let mut r = renderer();
    let mut scene = r.new_scene();
    let bus = BoxBus {
        moving_parts: true,
        ..Default::default()
    };
    let volume = Arc::new(bake_vehicle_sky(&bus.blocking_set()).expect("bake"));
    let ty = r.register_vehicle_sky(&mut scene, 1, volume);
    let shut = r.add_vehicle_sky_record(&mut scene, ty).unwrap();
    let open = r.add_vehicle_sky_record(&mut scene, ty).unwrap();
    assert_eq!(r.vehicle_sky_parts(&scene, open), &[1, 2]);
    let left = DVec3::new(-APART * 0.5, 0.0, 0.0);
    r.set_vehicle_sky_pose(&mut scene, shut, left, Mat4::IDENTITY);
    r.set_vehicle_sky_pose(&mut scene, open, -left, Mat4::IDENTITY);
    r.set_vehicle_sky_open(&mut scene, open, [1.0, 0.0, 0.0, 0.0]);
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    let by_door = Vec3::new(
        HALF_WIDTH - HALF - 0.1,
        (DOOR.0 + DOOR.1) * 0.5,
        FLOOR + 0.02,
    );
    let far = Vec3::new(HALF_WIDTH - HALF - 0.1, -3.2, FLOOR + 0.02);
    for (side, rec) in [(left, shut), (-left, open)] {
        for p in [by_door, far] {
            let mesh = r.add_mesh(&mut scene, &plate(p, HALF));
            let inst = r.add_instance(&mut scene, mesh, side, Mat4::IDENTITY, vec![grey]);
            r.set_sky_record(&mut scene, inst, Some(rec));
        }
    }
    let sky = omsi_render::Lighting {
        sun_intensity: 0.0,
        ..overcast()
    };
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &sky)
        .unwrap();
    let at = |p: Vec3, side: DVec3| brightness(&img, p + side.as_vec3());
    let (door_shut, door_open) = (at(by_door, left), at(by_door, -left));
    let (far_shut, far_open) = (at(far, left), at(far, -left));
    eprintln!("by the door {door_shut} -> {door_open}, far end {far_shut} -> {far_open}");
    assert!(
        door_open > door_shut * 1.2 + 2.0,
        "by the door shut {door_shut} open {door_open}"
    );
    assert!(
        far_open - far_shut < (door_open - door_shut) * 0.5,
        "far end shut {far_shut} open {far_open}"
    );
}
