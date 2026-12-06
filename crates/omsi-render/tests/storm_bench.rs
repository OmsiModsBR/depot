//! The cost of the storm clouds (spec 006, T001, SC-005) on the software rasteriser
//! (lavapipe): Enhanced at 640 x 360 with shadows, the camera 2 m above the ground looking
//! 5 degrees up, 32 pictures after 3 to warm up (the sky cube is redrawn over 32 frames, as
//! in the game). Prints the milliseconds a picture for `Cumulus 3`, the yardstick of the
//! +5 % gate, then the storm as the game draws it (cells in view over `Cumulus 2`'s heaps)
//! and not drawn (the `Overcast 1` sky), and the cells while a bolt is lit in front of the
//! nearer one (T042: every picture of the run with the flash's glow and bolt). Run with `-- --ignored --nocapture`; the times are
//! CPU-rasteriser times, to be compared with each other and not with a GPU's.

#[path = "common/cloud_floor.rs"]
mod cloud_floor;

use glam::{DVec3, Vec3};
use omsi_render::{Camera, FlashLight, Lighting, ShadingPath, StormCellLight, StormLight};
use std::time::Instant;

#[test]
#[ignore = "benchmark: requires a graphics adapter; run with --ignored --nocapture"]
fn enhanced_frame_time_with_storm_clouds() {
    let (mut renderer, mut scene) = cloud_floor::cloud_floor();
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, 2.0),
        yaw: 0.0,
        pitch: 5.0,
        roll: 0.0,
        fov_deg: 70.0,
        near: 0.3,
        far: 4000.0,
    };
    let cumulus_3 = Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        sun_intensity: 1.0,
        sun_dir: Vec3::new(0.3, 0.2, 0.7).normalize(),
        cloud_density: 0.75,
        cloud_height: 1000.0,
        ..Default::default()
    };
    let mut time = |label: &str, lighting: &Lighting| {
        for _ in 0..3 {
            let _ = renderer.render_to_image(&mut scene, 640, 360, &camera, lighting);
        }
        let frames = 32;
        let start = Instant::now();
        for _ in 0..frames {
            let _ = renderer.render_to_image(&mut scene, 640, 360, &camera, lighting);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        println!("BENCH {label}: {ms:.0} ms a picture");
    };
    time("Cumulus 3", &cumulus_3);
    // two cells in view, 25 km ahead and 40 km off to the right, as the weather side hands
    // them over with the sky between them `Cumulus 2`
    let mut storm = StormLight {
        count: 2,
        drawn: true,
        ..Default::default()
    };
    let cell = StormCellLight {
        centre: [0.0, 25_000.0],
        base_radius: 4000.0,
        top: 11_000.0,
        anvil_radius: 9000.0,
        lean: [1.0, 0.0],
        strength: 1.0,
    };
    storm.cells[0] = cell;
    storm.cells[1] = StormCellLight {
        centre: [30_000.0, 26_000.0],
        base_radius: 5000.0,
        top: 12_000.0,
        ..cell
    };
    let cells = Lighting {
        cloud_density: 0.55,
        storm: Some(storm),
        ..cumulus_3.clone()
    };
    time("Cells in view", &cells);
    // a bolt 20 km ahead, under the nearer cell, lit through every picture
    let point = Vec3::new(0.0, 20_000.0, -2.0);
    let flashing = Lighting {
        storm: Some(StormLight {
            flash: Some(FlashLight {
                dir: Vec3::new(0.0, 20_000.0, 500.0).normalize().to_array(),
                irradiance: 4.0e9 / 20_000f32.powi(2) / 1.0e4,
                point: point.to_array(),
                to_ground: true,
                seed: 7,
            }),
            ..storm
        }),
        ..cells.clone()
    };
    time("Cells and a bolt", &flashing);
    let not_drawn = Lighting {
        cloud_density: 1.0,
        overcast: 1.0,
        storm: Some(StormLight {
            drawn: false,
            ..storm
        }),
        ..cumulus_3.clone()
    };
    time("drawn: false", &not_drawn);
}
