//! Enhanced's sky occlusion map (spec 009, US3, SC-008): under an overcast sky the pavement in
//! a bus shelter (a roof, a back wall and two side panels) is darker than the open pavement
//! beside it, half a stop with the contact occlusion on, and still darker with it off (the
//! map goes with the shadows setting, not with the ambient occlusion's). In one frame: the
//! ground under the roof against a patch of the open ground whose albedo is the ground's
//! times 2^-0.5 (the tone curve keeps the order).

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
    let cam = camera();
    let clip = cam.view_proj(1.0, DVec3::ZERO) * at.extend(1.0);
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

/// The shelter drawn with the contact occlusion `ssao`: the brightness under its roof, of the
/// patch half a stop down and of the open pavement.
fn shelter(ssao: bool) -> (f32, f32, f32) {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut r = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            path: ShadingPath::Hdr,
            msaa: 1,
            ssao,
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
    let k = 0.5 * std::f32::consts::FRAC_1_SQRT_2;
    let patch = r.add_material(&mut scene, None, AlphaMode::Opaque, [k, k, k, 1.0], false);
    for (mesh, mat) in [
        (quad(Vec3::ZERO, Vec2::splat(40.0), true), grey),
        // the shelter: a roof 2.5 m up, 4 m by 2 m, a back wall and two side panels
        (
            quad(Vec3::new(0.0, 0.0, 2.5), Vec2::new(2.0, 1.0), false),
            grey,
        ),
        (
            wall(Vec3::new(-2.0, 1.0, 0.0), Vec3::new(2.0, 1.0, 0.0), 2.5),
            grey,
        ),
        (
            wall(Vec3::new(-2.0, -1.0, 0.0), Vec3::new(-2.0, 1.0, 0.0), 2.5),
            grey,
        ),
        (
            wall(Vec3::new(2.0, -1.0, 0.0), Vec3::new(2.0, 1.0, 0.0), 2.5),
            grey,
        ),
        // the reference patch on the open pavement beside it
        (
            quad(Vec3::new(4.0, 0.0, 0.01), Vec2::splat(0.6), true),
            patch,
        ),
    ] {
        let m = r.add_mesh(&mut scene, &mesh);
        r.add_instance(&mut scene, m, DVec3::ZERO, Mat4::IDENTITY, vec![mat]);
    }
    let sky = Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        fog_density: 0.0,
        overcast: 1.0,
        sun_intensity: 0.0,
        ..Default::default()
    };
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &sky)
        .unwrap();
    let under = brightness(&img, Vec3::new(0.0, 0.3, 0.0));
    let patch = brightness(&img, Vec3::new(4.0, 0.0, 0.01));
    let open = brightness(&img, Vec3::new(-4.0, 0.0, 0.0));
    assert!(
        patch < open,
        "the ladder reads in order: patch {patch}, open {open}"
    );
    (under, patch, open)
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_pavement_under_a_shelter_roof_is_half_a_stop_darker_than_the_open() {
    let (under, patch, open) = shelter(true);
    assert!(
        under <= patch,
        "under the roof {under}, half a stop down {patch}, open {open}"
    );
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn without_the_ambient_occlusion_the_shelter_still_shades_the_pavement() {
    let (under, patch, open) = shelter(false);
    assert!(
        under < open - 0.5 * (open - patch),
        "under the roof {under}, half a stop down {patch}, open {open}"
    );
}
