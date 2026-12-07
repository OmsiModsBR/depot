//! The plates of the vehicle sky picture tests: grey plates at points of the box bus, once
//! tied to a record of its baked volume and once with none, seen from straight above.
#![allow(dead_code)]

use super::box_bus::BoxBus;
use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{
    bake_vehicle_sky, AlphaMode, Camera, Lighting, RenderOptions, Renderer, Scene, ShadingPath,
};
use std::sync::Arc;

pub const SIZE: u32 = 256;
/// Half the side of every plate: all one size, so the glow round them spills alike.
pub const HALF: f32 = 0.3;
/// The two copies of the bus stand this far apart (m, along x).
pub const APART: f64 = 6.0;

pub fn renderer() -> Renderer {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            path: ShadingPath::Hdr,
            msaa: 1,
            ssao: false,
            fxaa: false,
            shadow_size: 1024,
            render_scale: 1.0,
            ..Default::default()
        },
    ))
    .expect("test renderer")
}

pub fn camera() -> Camera {
    Camera {
        position: DVec3::new(0.0, 0.0, 30.0),
        yaw: 0.0,
        pitch: -90.0,
        roll: 0.0,
        fov_deg: 22.0,
        near: 0.1,
        far: 100.0,
    }
}

pub fn plate(c: Vec3, half: f32) -> MeshData {
    MeshData {
        positions: vec![
            c + Vec3::new(-half, -half, 0.0),
            c + Vec3::new(half, -half, 0.0),
            c + Vec3::new(half, half, 0.0),
            c + Vec3::new(-half, half, 0.0),
        ],
        normals: vec![Vec3::Z; 4],
        uvs: vec![Vec2::ZERO; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    }
}

/// The mean green over a few pixels round a world point.
pub fn brightness(img: &[u8], at: Vec3) -> f32 {
    let clip = camera().view_proj(1.0, DVec3::ZERO) * at.extend(1.0);
    let x = ((clip.x / clip.w * 0.5 + 0.5) * SIZE as f32) as i32;
    let y = ((0.5 - clip.y / clip.w * 0.5) * SIZE as f32) as i32;
    let mut sum = 0.0;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (px, py) = ((x + dx) as u32, (y + dy) as u32);
            sum += img[((py * SIZE + px) * 4 + 1) as usize] as f32;
        }
    }
    sum / 9.0
}

pub fn overcast() -> Lighting {
    Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        fog_density: 0.0,
        overcast: 1.0,
        sun_dir: Vec3::new(0.3, 0.2, 1.0).normalize(),
        ..Default::default()
    }
}

/// The plates at `points` (bus frame), once with the bus's record (at x = -APART / 2) and once
/// without (at +APART / 2); their brightness in that order, as pairs.
pub fn plates(bus: &BoxBus, points: &[Vec3], lighting: &Lighting) -> Vec<(f32, f32)> {
    let (with, without, _) = ladder(bus, points, &[], lighting, false);
    with.into_iter().zip(without).collect()
}

/// [`plates`], plus a ladder of reference plates with no record and `shares` of the grey's
/// albedo, in a row of their own beside the bus (so a plate inside can be placed between
/// two shares of the open light in the same frame, whatever the picture's tone curve).
///
/// `roof`: a board over each plate tied to the record, between it and the sun and off the
/// camera's line to it, shades it from the sun as the bus's roof would (the bus itself is not
/// drawn).
pub fn ladder(
    bus: &BoxBus,
    points: &[Vec3],
    shares: &[f32],
    lighting: &Lighting,
    roof: bool,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    ladder_drawn(bus, points, shares, lighting, roof, false)
}

/// The same, drawn as a mirror is (into a texture, with the plain shading).
#[allow(dead_code)]
pub fn ladder_in_mirror(
    bus: &BoxBus,
    points: &[Vec3],
    shares: &[f32],
    lighting: &Lighting,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    ladder_drawn(bus, points, shares, lighting, true, true)
}

fn ladder_drawn(
    bus: &BoxBus,
    points: &[Vec3],
    shares: &[f32],
    lighting: &Lighting,
    roof: bool,
    mirror: bool,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let mut r = renderer();
    let mut scene: Scene = r.new_scene();
    let volume = Arc::new(bake_vehicle_sky(&bus.blocking_set()).expect("bake"));
    let ty = r.register_vehicle_sky(&mut scene, 1, volume);
    let rec = r.add_vehicle_sky_record(&mut scene, ty).unwrap();
    let left = DVec3::new(-APART * 0.5, 0.0, 0.0);
    r.set_vehicle_sky_pose(&mut scene, rec, left, Mat4::IDENTITY);
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    for (side, record) in [(left, Some(rec)), (-left, None)] {
        for p in points {
            let mesh = r.add_mesh(&mut scene, &plate(*p, HALF));
            let inst = r.add_instance(&mut scene, mesh, side, Mat4::IDENTITY, vec![grey]);
            r.set_sky_record(&mut scene, inst, record);
        }
    }
    if roof {
        let s = lighting.sun_dir.normalize();
        for p in points {
            // 4 m above the plate along the sun, wider than the plate
            let at = *p + s / s.z * 4.0;
            let mesh = r.add_mesh(&mut scene, &plate(at, 0.6));
            r.add_instance(&mut scene, mesh, left, Mat4::IDENTITY, vec![grey]);
        }
    }
    let rungs: Vec<Vec3> = (0..shares.len()).map(|k| rung(k, shares.len())).collect();
    for (at, share) in rungs.iter().zip(shares) {
        let g = 0.5 * share;
        let m = r.add_material(&mut scene, None, AlphaMode::Opaque, [g, g, g, 1.0], false);
        let mesh = r.add_mesh(&mut scene, &plate(Vec3::ZERO, HALF));
        r.add_instance(&mut scene, mesh, at.as_dvec3(), Mat4::IDENTITY, vec![m]);
    }
    let img = if mirror {
        let tex = r.add_render_texture(&mut scene, SIZE, SIZE);
        r.render_to_texture(&mut scene, tex, &camera(), lighting, 1.0);
        r.read_texture(&scene.textures[tex].texture, wgpu::TextureAspect::All)
            .unwrap()
    } else {
        r.render_to_image(&mut scene, SIZE, SIZE, &camera(), lighting)
            .unwrap()
    };
    let at = |offset: DVec3| -> Vec<f32> {
        points
            .iter()
            .map(|p| brightness(&img, *p + offset.as_vec3()))
            .collect()
    };
    let refs = rungs.iter().map(|p| brightness(&img, *p)).collect();
    (at(left), at(-left), refs)
}

/// Where rung `k` of `n` of the reference ladder stands: in the middle, between the bus's two
/// copies, along y.
fn rung(k: usize, n: usize) -> Vec3 {
    Vec3::new(0.0, (k as f32 - (n as f32 - 1.0) * 0.5) * 1.2, 0.0)
}
