//! The field of the storm's shade tests (`storm_shade.rs`, `storm_shade_fallback.rs`): a grey
//! field 20 km across under the camera 1 km up, and one storm cell where a test puts it.
#![allow(dead_code)]

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{
    AlphaMode, Camera, Lighting, RenderOptions, Renderer, Scene, ShadingPath, StormCellLight,
    StormLight,
};
use omsi_texture::Image;

pub const SIZE: u32 = 48;

pub fn renderer() -> Renderer {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    pollster::block_on(Renderer::new_with(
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
    .expect("test renderer")
}

/// A grey field 20 km across at the ground.
pub fn field(renderer: &mut Renderer) -> Scene {
    let mut scene = renderer.new_scene();
    let sky = renderer.add_texture(&mut scene, &Image::solid([90, 140, 220, 255]), false);
    renderer.set_sky_textures(&mut scene, [sky, sky, sky]);
    let grey = renderer.add_material(&mut scene, None, AlphaMode::Opaque, [0.5; 4], false);
    let floor = MeshData {
        positions: vec![
            Vec3::new(-10_000.0, -10_000.0, 0.0),
            Vec3::new(10_000.0, -10_000.0, 0.0),
            Vec3::new(10_000.0, 10_000.0, 0.0),
            Vec3::new(-10_000.0, 10_000.0, 0.0),
        ],
        normals: vec![Vec3::Z; 4],
        uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    };
    let mesh = renderer.add_mesh(&mut scene, &floor);
    renderer.add_surface_instance(&mut scene, mesh, DVec3::ZERO, Mat4::IDENTITY, vec![grey]);
    scene
}

/// The camera 1 km over the field, looking straight down.
pub fn camera() -> Camera {
    Camera {
        position: DVec3::new(0.0, 0.0, 1000.0),
        yaw: 0.0,
        pitch: -89.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 1.0,
        far: 20_000.0,
    }
}

/// A mature cell standing at `centre` (m from the camera), its anvil leaning along `lean`.
pub fn cell_at(centre: [f32; 2], lean: [f32; 2]) -> StormLight {
    let mut storm = StormLight {
        count: 1,
        drawn: true,
        ..Default::default()
    };
    storm.cells[0] = StormCellLight {
        centre,
        base_radius: 4500.0,
        top: 11_000.0,
        anvil_radius: 9000.0,
        lean,
        strength: 1.0,
    };
    storm
}

/// No cloud layer, a base at 1400 m, the light from `sun` (the moon's from `moon` by night).
pub fn lighting(sun: Vec3, storm: Option<StormLight>) -> Lighting {
    Lighting {
        path: ShadingPath::Hdr,
        shadows: false,
        fog_density: 0.0,
        sun_intensity: 1.0,
        sun_dir: sun,
        cloud_density: 0.0,
        cloud_height: 1400.0,
        storm,
        ..Default::default()
    }
}

/// The mean light of the middle of the picture, linear (the picture's sRGB undone).
pub fn light(img: &[u8]) -> f32 {
    let lin = |v: u8| (v as f32 / 255.0).powf(2.2);
    let mut sum = 0.0;
    let mut n = 0;
    for y in SIZE / 4..SIZE * 3 / 4 {
        for x in SIZE / 4..SIZE * 3 / 4 {
            let p = &img[((y * SIZE + x) * 4) as usize..];
            sum += 0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2]);
            n += 1;
        }
    }
    sum / n as f32
}

/// The sun 64 degrees up, and the way from the ground towards it per metre of height.
pub fn high_sun() -> Vec3 {
    Vec3::new(0.3, 0.2, 0.9).normalize()
}

/// Where the sun's way from the camera's field passes 6 km up: a cell standing there shades it.
pub fn under_the_sun(sun: Vec3, height: f32) -> [f32; 2] {
    let s = sun.truncate() / sun.z * height;
    [s.x, s.y]
}
