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

use box_bus::{BoxBus, FLOOR, LENGTH};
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
