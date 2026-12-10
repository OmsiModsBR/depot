//! A light glazing lets in more than a dark one by as much as its panes say (FR-015), whatever
//! strength the inside's darkening is shown at: the strength softens only what the body, the
//! seats and the roof hide. Two copies of the box bus in one frame, one with light side glass
//! (lets 80 % through) and one with dark (20 %), a plate on a seat in the middle of each, under
//! an overcast sky: the light bus's plate is far brighter, where a strength taken over the
//! glass as well left the two within a few per cent of each other.

#[path = "support/box_bus.rs"]
mod box_bus;
#[path = "support/sky_plates.rs"]
mod sky_plates;

use box_bus::{BoxBus, Panes};
use glam::{DVec3, Mat4, Vec3};
use omsi_render::{bake_vehicle_sky, AlphaMode, Lighting};
use sky_plates::{brightness, camera, overcast, plate, renderer, APART, HALF, SIZE};
use std::sync::Arc;

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn light_glazing_lets_in_as_much_more_as_its_panes_say() {
    let mut r = renderer();
    let mut scene = r.new_scene();
    let glazed = |alpha: f32| BoxBus {
        side: Panes::Glass {
            alpha,
            tint: [0, 0, 0],
        },
        windscreen: Panes::Glass {
            alpha,
            tint: [0, 0, 0],
        },
        ..BoxBus::city()
    };
    let left = DVec3::new(-APART * 0.5, 0.0, 0.0);
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    let seat = Vec3::new(0.8, 0.0, 0.92);
    for (key, alpha, side) in [(1u64, 0.2f32, left), (2, 0.8, -left)] {
        let volume = Arc::new(bake_vehicle_sky(&glazed(alpha).blocking_set()).expect("bake"));
        let ty = r.register_vehicle_sky(&mut scene, key, volume);
        let rec = r.add_vehicle_sky_record(&mut scene, ty).unwrap();
        r.set_vehicle_sky_pose(&mut scene, rec, side, Mat4::IDENTITY);
        let mesh = r.add_mesh(&mut scene, &plate(seat, HALF));
        let inst = r.add_instance(&mut scene, mesh, side, Mat4::IDENTITY, vec![grey]);
        r.set_sky_record(&mut scene, inst, Some(rec));
    }
    let sky = Lighting {
        sun_intensity: 0.0,
        ..overcast()
    };
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &sky)
        .unwrap();
    let (light, dark) = (
        brightness(&img, seat + left.as_vec3()),
        brightness(&img, seat - left.as_vec3()),
    );
    eprintln!("light glazing {light}, dark {dark}");
    // four times the light through the glass: well over half as bright again on the screen
    assert!(light > dark * 1.5, "light glazing {light}, dark {dark}");
}
