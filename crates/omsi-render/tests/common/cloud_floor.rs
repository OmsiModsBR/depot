//! The scene of the cloud benches: a grey floor 4 km wide under a plain blue sky, drawn by
//! a renderer with no anti-aliasing and no ambient occlusion (the clouds' cost alone).

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, RenderOptions, Renderer, Scene, ShadingPath};
use omsi_texture::Image;

/// The renderer and its scene (needs a graphics adapter).
pub fn cloud_floor() -> (Renderer, Scene) {
    cloud_floor_on(ShadingPath::Hdr)
}

/// `cloud_floor` with the renderer built for the graphics path `path`.
pub fn cloud_floor_on(path: ShadingPath) -> (Renderer, Scene) {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let renderer = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao: false,
            fxaa: false,
            render_scale: 1.0,
            path,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    let mut scene = renderer.new_scene();
    let sky = renderer.add_texture(&mut scene, &Image::solid([90, 140, 220, 255]), false);
    renderer.set_sky_textures(&mut scene, [sky, sky, sky]);
    let grey = renderer.add_material(&mut scene, None, AlphaMode::Opaque, [0.5; 4], false);
    let floor = MeshData {
        positions: vec![
            Vec3::new(-2000.0, -2000.0, 0.0),
            Vec3::new(2000.0, -2000.0, 0.0),
            Vec3::new(2000.0, 2000.0, 0.0),
            Vec3::new(-2000.0, 2000.0, 0.0),
        ],
        normals: vec![Vec3::Z; 4],
        uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    };
    let mesh = renderer.add_mesh(&mut scene, &floor);
    renderer.add_surface_instance(&mut scene, mesh, DVec3::ZERO, Mat4::IDENTITY, vec![grey]);
    (renderer, scene)
}
