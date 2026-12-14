//! The cost of Enhanced's sky occlusion map (spec 009, US3, research R-13) on the software
//! rasteriser (lavapipe): a street of 48 houses and 24 shelters round the camera, Enhanced at
//! 640 x 360 with shadows and AO, 32 pictures after 3 to warm up, the camera walking 0.5 m a
//! picture (the map is drawn anew every 8 pictures, as when driving at 15 m/s at 30 fps).
//! Run with `-- --ignored --nocapture`: it times the street with the map and again with it
//! switched off (`Renderer::set_sky_map`); the times are CPU-rasteriser times, not a GPU's.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, Camera, Lighting, RenderOptions, Renderer, ShadingPath};
use std::time::Instant;

/// A face from four corners, counter-clockwise seen from where it faces turned round into
/// the renderer's clockwise front faces.
fn face(c: [Vec3; 4]) -> (Vec<Vec3>, Vec<Vec3>, Vec<u32>) {
    let n = (c[1] - c[0]).cross(c[2] - c[0]).normalize();
    (c.to_vec(), vec![n; 4], vec![0, 2, 1, 0, 3, 2])
}

/// A closed box without a floor, one-sided, from its footprint centre, half size and height.
fn house(at: Vec3, half: Vec2, h: f32) -> MeshData {
    let (x0, x1, y0, y1) = (at.x - half.x, at.x + half.x, at.y - half.y, at.y + half.y);
    let (z0, z1) = (at.z, at.z + h);
    let faces = [
        [
            Vec3::new(x0, y0, z1),
            Vec3::new(x1, y0, z1),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
        ],
        [
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y0, z1),
            Vec3::new(x0, y0, z1),
        ],
        [
            Vec3::new(x1, y1, z0),
            Vec3::new(x0, y1, z0),
            Vec3::new(x0, y1, z1),
            Vec3::new(x1, y1, z1),
        ],
        [
            Vec3::new(x0, y1, z0),
            Vec3::new(x0, y0, z0),
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y1, z1),
        ],
        [
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x1, y0, z1),
        ],
    ];
    let mut mesh = MeshData {
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        ranges: Vec::new(),
        one_sided: true,
    };
    for f in faces {
        let (p, n, i) = face(f);
        let base = mesh.positions.len() as u32;
        mesh.positions.extend(p);
        mesh.normals.extend(n);
        mesh.uvs.extend([Vec2::ZERO; 4]);
        mesh.indices.extend(i.into_iter().map(|k| k + base));
    }
    mesh.ranges = vec![(0, mesh.indices.len() as u32, 0)];
    mesh
}

#[test]
#[ignore = "benchmark: requires a graphics adapter; run with --ignored --nocapture"]
fn enhanced_frame_time_with_the_sky_map() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut r = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            path: ShadingPath::Hdr,
            msaa: 1,
            ssao: true,
            fxaa: false,
            shadow_size: 1024,
            render_scale: 1.0,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    let mut scene = r.new_scene();
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    let mut add = |r: &mut Renderer, mesh: MeshData| {
        let m = r.add_mesh(&mut scene, &mesh);
        r.add_instance(&mut scene, m, DVec3::ZERO, Mat4::IDENTITY, vec![grey]);
    };
    add(
        &mut r,
        house(Vec3::new(0.0, 0.0, -1.0), Vec2::splat(200.0), 1.0),
    );
    for k in 0..24 {
        let y = k as f32 * 12.0 - 140.0;
        for side in [-1.0f32, 1.0] {
            add(
                &mut r,
                house(Vec3::new(side * 14.0, y, 0.0), Vec2::new(5.0, 5.0), 10.0),
            );
        }
        // a shelter's roof on its posts at the kerb
        add(
            &mut r,
            house(Vec3::new(-7.0, y + 6.0, 2.4), Vec2::new(2.0, 1.0), 0.1),
        );
    }
    let lighting = Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        sun_intensity: 1.0,
        sun_dir: Vec3::new(0.3, 0.2, 0.7).normalize(),
        ..Default::default()
    };
    let camera = |k: usize| Camera {
        position: DVec3::new(-3.0, -120.0 + k as f64 * 0.5, 1.7),
        yaw: 0.0,
        pitch: -5.0,
        roll: 0.0,
        fov_deg: 70.0,
        near: 0.3,
        far: 2000.0,
    };
    for on in [true, false] {
        r.set_sky_map(on);
        for k in 0..3 {
            let _ = r.render_to_image(&mut scene, 640, 360, &camera(k), &lighting);
        }
        let frames = 32;
        let start = Instant::now();
        for k in 0..frames {
            let _ = r.render_to_image(&mut scene, 640, 360, &camera(3 + k), &lighting);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        let map = if on { "with" } else { "without" };
        println!("BENCH {map} the sky map: {ms:.1} ms a picture");
    }
}
