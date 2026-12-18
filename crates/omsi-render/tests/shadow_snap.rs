//! The sun cascades' light boxes move with the camera by whole texels of the maps drawn
//! with them, so that a still shadow edge falls on the same texels from frame to frame.

use omsi_render::testing::internals::passes::shadow::cascade_matrix;
use omsi_render::testing::internals::{glass_map_size, Vec3, SHADOW_CLOSE_MAX, SHADOW_RANGE_CLOSE};

/// Where a fixed world point falls inside a texel of a map `size` texels a side, as the
/// camera moves (0..1 on each axis).
fn texel_phase(m: glam::Mat4, p: Vec3, size: u32) -> glam::Vec2 {
    let c = m.project_point3(p);
    let t = glam::Vec2::new(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) * size as f32;
    t - t.floor()
}

#[test]
fn close_box_moves_by_whole_texels_of_its_maps_at_every_setting() {
    let sun = Vec3::new(0.45, -0.3, 0.84).normalize();
    let point = Vec3::new(3.2, -1.7, 0.4);
    for setting in [1024u32, 2048, 4096] {
        let close = setting.min(SHADOW_CLOSE_MAX);
        let glass = glass_map_size(setting);
        let m0 = cascade_matrix(sun, Vec3::ZERO, SHADOW_RANGE_CLOSE, glass);
        let close0 = texel_phase(m0, point, close);
        let glass0 = texel_phase(m0, point, glass);
        // the camera driving along in steps smaller than a texel (a few mm each)
        for k in 1..400 {
            let cam = Vec3::new(k as f32 * 0.0037, k as f32 * 0.0011, k as f32 * 0.0002);
            let m = cascade_matrix(sun, cam, SHADOW_RANGE_CLOSE, glass);
            for (phase, start, size) in [
                (texel_phase(m, point, close), close0, close),
                (texel_phase(m, point, glass), glass0, glass),
            ] {
                let d = (phase - start).abs();
                let d = d.min(glam::Vec2::ONE - d);
                assert!(
                    d.max_element() < 0.02,
                    "setting {setting}: map of {size} texels moved by {d} of a texel at step {k}"
                );
            }
        }
    }
}
