//! Tests moved out of `src/sky/clouds.rs`.

use omsi_render::testing::internals::sky::clouds::*;

#[test]
fn noise_tiles_and_spans_its_range() {
    // the lattices repeat: one period on, the same value
    let a = worley([0.3 * 8.0, 0.7 * 8.0, 4.0], 8.0);
    let b = worley([0.3 * 8.0 + 8.0, 0.7 * 8.0, 4.0], 8.0);
    assert!((a - b).abs() < 1e-5);
    let a = value_noise([1.3, 2.7, 0.5], 4.0);
    let b = value_noise([5.3, 2.7, 0.5], 4.0);
    assert!((a - b).abs() < 1e-5);
    let shape = shape_map();
    assert_eq!(shape.len(), SHAPE_SIZE.trailing_zeros() as usize + 1);
    let r: Vec<u8> = shape[0].chunks(4).map(|p| p[0]).collect();
    let (lo, hi) = (
        r.iter().min().copied().unwrap_or(0),
        r.iter().max().copied().unwrap_or(0),
    );
    assert!(hi - lo > 120, "shape R spans {lo}..{hi}");
}

use glam::{DVec3, Vec3};
use omsi_render::{Camera, Lighting, RenderOptions, Renderer, ShadingPath};
use omsi_texture::Image;

fn sky_picture(
    renderer: &mut Renderer,
    scene: &mut omsi_render::Scene,
    z: f64,
    pitch: f32,
    cloud_height: f32,
    cover: f32,
) -> Vec<u8> {
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, z),
        yaw: 0.0,
        pitch,
        roll: 0.0,
        fov_deg: 90.0,
        near: 1.0,
        far: 20_000.0,
    };
    let lighting = Lighting {
        path: ShadingPath::Hdr,
        shadows: false,
        fog_density: 0.0,
        sun_dir: Vec3::new(0.3, 0.2, 0.9).normalize(),
        cloud_density: cover,
        cloud_height,
        ..Default::default()
    };
    renderer
        .render_to_image(scene, 32, 32, &camera, &lighting)
        .unwrap()
}

/// Clouds a camera is over or inside are drawn too, round it and under it (FR-005).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_camera_over_or_inside_the_layer_sees_clouds_round_it_and_below() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut renderer = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao: false,
            fxaa: false,
            render_scale: 1.0,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    let mut scene = renderer.new_scene();
    let sky = renderer.add_texture(&mut scene, &Image::solid([90, 140, 220, 255]), false);
    renderer.set_sky_textures(&mut scene, [sky, sky, sky]);
    let differs = |a: &[u8], b: &[u8]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| (*x as f32 - *y as f32).abs())
            .sum::<f32>()
            / a.len() as f32
    };
    // base 300 m; over the layer (600 m) looking down, and inside it (500 m) looking along
    // (and just under it, where the clouds are marched for the pixel, not read from the cube)
    for (z, pitch) in [(600.0, -45.0), (500.0, 0.0), (260.0, 60.0), (150.0, 60.0)] {
        let clear = sky_picture(&mut renderer, &mut scene, z, pitch, 300.0, 0.0);
        let cloudy = sky_picture(&mut renderer, &mut scene, z, pitch, 300.0, 0.75);
        assert!(
            differs(&clear, &cloudy) > 2.0,
            "clouds are drawn from z {z}, pitch {pitch}"
        );
    }
}

/// A player's screenshot (`render_scene_to_image`) shows the window's picture and leaves
/// what the eye has adapted to alone: taking one used to set the exposure to the light at
/// once, so the picture on screen jumped in brightness right after (a notice was shown at
/// that moment).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_screenshot_does_not_reset_the_exposure_of_the_window() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut renderer = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao: false,
            fxaa: false,
            render_scale: 1.0,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    let mut scene = renderer.new_scene();
    let sky = renderer.add_texture(&mut scene, &Image::solid([90, 140, 220, 255]), false);
    renderer.set_sky_textures(&mut scene, [sky, sky, sky]);
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, 10.0),
        yaw: 0.0,
        pitch: 10.0,
        roll: 0.0,
        fov_deg: 90.0,
        near: 1.0,
        far: 20_000.0,
    };
    let light = |sun_z: f32| Lighting {
        path: ShadingPath::Hdr,
        shadows: false,
        fog_density: 0.0,
        sun_dir: Vec3::new(0.3, 0.2, sun_z).normalize(),
        ..Default::default()
    };
    // the window has adapted to the night; the light is now day, and the screenshot is taken
    renderer
        .render_to_image(&mut scene, 32, 32, &camera, &light(-0.5))
        .unwrap();
    let night = renderer.adaptation.exposure.expect("adapted");
    renderer
        .render_scene_to_image(&mut scene, 32, 32, &camera, &light(0.9))
        .unwrap();
    assert_eq!(
        renderer.adaptation.exposure,
        Some(night),
        "the screenshot leaves the adaptation alone"
    );
    // a picture on its own still sets it where the light puts it
    renderer
        .render_to_image(&mut scene, 32, 32, &camera, &light(0.9))
        .unwrap();
    assert!(renderer.adaptation.exposure != Some(night));
}

/// A constant `name` of the shader source `wgsl` (`const NAME: f32 = value;`).
fn wgsl_const(wgsl: &str, name: &str) -> f64 {
    let head = format!("const {name}: f32 = ");
    let at = wgsl.find(&head).expect(name) + head.len();
    wgsl[at..wgsl[at..].find(';').unwrap() + at]
        .parse()
        .unwrap()
}

#[test]
fn the_drift_wraps_round_where_every_moving_cloud_pattern_repeats() {
    let wgsl = include_str!("../src/shaders/sky/sky_light.wgsl");
    let shape = wgsl_const(wgsl, "CLOUD_SHAPE_PERIOD");
    let detail = wgsl_const(wgsl, "CLOUD_DETAIL_PERIOD");
    assert!(
        wgsl.contains("camera.clouds.yz * 2500.0 * 1.3"),
        "the billows' drift changed"
    );
    let field = omsi_render::testing::internals::CLOUD_FIELD_TILE as f64;
    let whole = |x: f64| (x - x.round()).abs() < 1e-6;
    let p = omsi_render::clouds::DRIFT_PERIOD;
    for (what, n) in [
        ("cloud field", p / field),
        ("shape map", p / shape),
        ("billows", p * 1.3 / detail),
        ("offset units", p / 2500.0),
    ] {
        assert!(whole(n), "{what}: {n} periods in the drift's wrap");
    }
}
