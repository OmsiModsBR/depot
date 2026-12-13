//! The `sky_map` setting (`RenderOptions::sky_map`, `Renderer::set_sky_map`): switched off,
//! Enhanced neither draws nor reads its sky occlusion map, so with the contact occlusion off
//! the pavement under a bus shelter's roof is as bright as the open pavement; switched on
//! again in the running renderer, the shade under the roof comes back as it was.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, Camera, Lighting, RenderOptions, Renderer, ShadingPath};

const SIZE: u32 = 256;

/// A level quad facing up, seen from both sides or (`one_sided`) only from above.
fn quad(c: Vec3, half: Vec2, one_sided: bool) -> MeshData {
    MeshData {
        positions: vec![
            c + Vec3::new(-half.x, -half.y, 0.0),
            c + Vec3::new(half.x, -half.y, 0.0),
            c + Vec3::new(half.x, half.y, 0.0),
            c + Vec3::new(-half.x, half.y, 0.0),
        ],
        normals: vec![Vec3::Z; 4],
        uvs: vec![Vec2::ZERO; 4],
        // (clockwise seen from above: the renderer's front faces, as OMSI's)
        indices: vec![0, 2, 1, 0, 3, 2],
        ranges: vec![(0, 6, 0)],
        one_sided,
    }
}

/// An upright wall from `a` to `b` along the ground, `h` high.
fn wall(a: Vec3, b: Vec3, h: f32) -> MeshData {
    let up = Vec3::Z * h;
    let n = (b - a).cross(Vec3::Z).normalize();
    MeshData {
        positions: vec![a, b, b + up, a + up],
        normals: vec![n; 4],
        uvs: vec![Vec2::ZERO; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    }
}

fn camera() -> Camera {
    Camera {
        position: DVec3::new(0.0, -9.0, 1.6),
        yaw: 0.0,
        pitch: -10.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 200.0,
    }
}

/// The mean green over a few pixels round a world point.
fn brightness(img: &[u8], at: Vec3) -> f32 {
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

/// The shelter under an overcast sky, the contact occlusion off, one picture for each of
/// `switches` (the sky map set on or off before it): the brightness under its roof and of the
/// open pavement beside it.
fn shelter(switches: &[bool]) -> Vec<(f32, f32)> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut r = pollster::block_on(Renderer::new_with(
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
    .expect("test renderer");
    let mut scene = r.new_scene();
    let grey = r.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
    for mesh in [
        quad(Vec3::ZERO, Vec2::splat(40.0), true),
        // the shelter: a roof 2.5 m up, 4 m by 2 m, a back wall and two side panels
        quad(Vec3::new(0.0, 0.0, 2.5), Vec2::new(2.0, 1.0), false),
        wall(Vec3::new(-2.0, 1.0, 0.0), Vec3::new(2.0, 1.0, 0.0), 2.5),
        wall(Vec3::new(-2.0, -1.0, 0.0), Vec3::new(-2.0, 1.0, 0.0), 2.5),
        wall(Vec3::new(2.0, -1.0, 0.0), Vec3::new(2.0, 1.0, 0.0), 2.5),
    ] {
        let m = r.add_mesh(&mut scene, &mesh);
        r.add_instance(&mut scene, m, DVec3::ZERO, Mat4::IDENTITY, vec![grey]);
    }
    let sky = Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        fog_density: 0.0,
        overcast: 1.0,
        sun_intensity: 0.0,
        ..Default::default()
    };
    switches
        .iter()
        .map(|&on| {
            r.set_sky_map(on);
            let img = r
                .render_to_image(&mut scene, SIZE, SIZE, &camera(), &sky)
                .unwrap();
            (
                brightness(&img, Vec3::new(0.0, 0.3, 0.0)),
                brightness(&img, Vec3::new(-4.0, 0.0, 0.0)),
            )
        })
        .collect()
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn switched_off_the_sky_map_leaves_the_shelter_unshaded_and_on_again_shades_it() {
    let pictures = shelter(&[true, false, true]);
    let [(on_under, on_open), (off_under, off_open), (again_under, again_open)] = pictures[..]
    else {
        unreachable!()
    };
    assert!(
        on_under < on_open - 10.0,
        "with the map the roof shades: under {on_under}, open {on_open}"
    );
    assert!(
        (off_under - off_open).abs() <= 2.0,
        "without the map nothing shades: under {off_under}, open {off_open}"
    );
    assert!(
        (again_under - on_under).abs() <= 2.0 && (again_open - on_open).abs() <= 2.0,
        "on again, as before: under {again_under} (was {on_under}), open {again_open}"
    );
}
