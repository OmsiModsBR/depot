//! Enhanced's sky occlusion map (spec 009, US3, SC-008): under an overcast sky the pavement in
//! a bus shelter (a roof, a back wall and two side panels) is darker than the open pavement
//! beside it, half a stop with the contact occlusion on, and still darker with it off (the
//! map goes with the shadows setting, not with the ambient occlusion's). In one frame: the
//! ground under the roof against a patch of the open ground whose albedo is the ground's
//! times 2^-0.5 (the tone curve keeps the order).

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, Camera, Lighting, RenderOptions, RenderPhase, Renderer, ShadingPath};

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

/// The brightness at each metre along a two-sided ground (as the map's terrain is) rising
/// `rise` metres a metre, seen from above under an overcast sky.
fn ramp(rise: f32) -> Vec<f32> {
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
    // a terrain-like grid, 1 m cells, both sides seen, z = rise * y
    let n = 41usize;
    let mut ground = MeshData::default();
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (i as f32 - 20.0, j as f32 - 20.0);
            ground.positions.push(Vec3::new(x, y, rise * y));
            ground.normals.push(Vec3::new(0.0, -rise, 1.0).normalize());
            ground.uvs.push(Vec2::ZERO);
        }
    }
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = (j * n + i) as u32;
            let (b, c) = (a + 1, a + n as u32);
            ground
                .indices
                .extend_from_slice(&[a, c + 1, c, a, b, c + 1]);
        }
    }
    ground.ranges.push((0, ground.indices.len() as u32, 0));
    let m = r.add_mesh(&mut scene, &ground);
    let i = r.add_instance(&mut scene, m, DVec3::ZERO, Mat4::IDENTITY, vec![grey]);
    scene.instances[i].render_phase = RenderPhase::Terrain;
    let sky = Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        fog_density: 0.0,
        overcast: 1.0,
        sun_intensity: 0.0,
        ..Default::default()
    };
    let cam = Camera {
        position: DVec3::new(0.0, -12.0, 3.0),
        yaw: 0.0,
        pitch: -10.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 200.0,
    };
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &cam, &sky)
        .unwrap();
    // every quarter metre over 14 m of the ramp in front of the camera
    (0..56)
        .map(|k| {
            let y = -5.0 + k as f32 * 0.25;
            let at = Vec3::new(0.0, y, rise * y);
            let clip = cam.view_proj(1.0, DVec3::ZERO) * at.extend(1.0);
            let x = ((clip.x / clip.w * 0.5 + 0.5) * SIZE as f32) as u32;
            let y = ((0.5 - clip.y / clip.w * 0.5) * SIZE as f32) as u32;
            assert!(x < SIZE && y < SIZE, "a point off the picture");
            img[((y * SIZE + x) * 4 + 1) as usize] as f32
        })
        .collect()
}

/// The open ground of a ramp has the whole sky over it: no band of shade across it where the
/// sky grid's layers cross the slope (the terrain, drawn from both sides, once stood in the
/// map's undersides too, and the grid's points under it marched the sky from inside the
/// ground: dark stripes, a metre of height apart, stepped along the grid's columns).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_ramp_of_open_ground_has_no_bands_of_shade() {
    let levels = ramp(0.3);
    let (lo, hi) = levels
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    assert!(hi - lo <= 3.0, "brightness along the ramp: {levels:?}");
}

/// The brightness at each half metre across the top of a 15 cm slab (a top facing up and a
/// bottom facing down, as a car park's or a pavement's model has them) that stands 2 m over
/// lowered ground, or (`bottom` false) of its top alone, seen from above under an overcast
/// sky.
fn slab(bottom: bool) -> Vec<f32> {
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
    // (the camera at 1.6 m puts the grid's layers at -0.5 m and 0.5 m: the AO reads the top
    // 0.3 m over it, at 0.1 m, between them, and the layer at -0.5 m lies under the bottom)
    let top = -0.2;
    let mut meshes = vec![
        quad(Vec3::new(0.0, 0.0, -2.2), Vec2::splat(40.0), true),
        quad(Vec3::new(0.0, 0.0, top), Vec2::splat(15.0), true),
    ];
    if bottom {
        let mut under = quad(Vec3::new(0.0, 0.0, top - 0.15), Vec2::splat(15.0), true);
        under.normals = vec![-Vec3::Z; 4];
        for t in under.indices.chunks_exact_mut(3) {
            t.swap(1, 2);
        }
        meshes.push(under);
    }
    for mesh in meshes {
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
    let cam = camera();
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &cam, &sky)
        .unwrap();
    (0..16)
        .map(|k| brightness(&img, Vec3::new(0.0, -5.0 + k as f32 * 0.5, top)))
        .collect()
}

/// A slab's top has the whole sky over it, bottom or not: the AO reads no point of the sky
/// grid from under the slab (which sees the sky only sideways, under the slab's edge) - a
/// black patch on a car park's asphalt laid over lowered ground.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_top_of_a_thin_slab_is_lit_like_an_open_one() {
    let open = slab(false);
    let thin = slab(true);
    for (a, b) in open.iter().zip(&thin) {
        assert!(
            b >= &(a - 3.0),
            "top alone {open:?}, with a bottom {thin:?}"
        );
    }
}

/// The brightness of the ground at each metre across the strip under a canopy 6 m up (a tree's
/// crown, two-sided, 7 m by 6 m) seen from a camera `height` metres over the ground, or
/// (`canopy` false) of the open ground there, under an overcast sky.
fn under_canopy(canopy: bool, height: f64) -> Vec<f32> {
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
    let ground = r.add_mesh(&mut scene, &quad(Vec3::ZERO, Vec2::splat(30.0), false));
    let i = r.add_instance(&mut scene, ground, DVec3::ZERO, Mat4::IDENTITY, vec![grey]);
    scene.instances[i].render_phase = RenderPhase::Terrain;
    if canopy {
        let crown = quad(Vec3::new(2.5, 6.0, 6.0), Vec2::new(3.5, 3.0), false);
        let m = r.add_mesh(&mut scene, &crown);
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
    // (the ground under the canopy seen past its near edge, from low and from high)
    let cam = Camera {
        position: DVec3::new(2.0, -8.0, height),
        yaw: 0.0,
        pitch: -(height / 14.0).atan().to_degrees() as f32,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 200.0,
    };
    let img = r
        .render_to_image(&mut scene, SIZE, SIZE, &cam, &sky)
        .unwrap();
    (0..6)
        .map(|k| {
            let at = Vec3::new(k as f32, 6.0, 0.0);
            let clip = cam.view_proj(1.0, DVec3::ZERO) * at.extend(1.0);
            let x = ((clip.x / clip.w * 0.5 + 0.5) * SIZE as f32) as u32;
            let y = ((0.5 - clip.y / clip.w * 0.5) * SIZE as f32) as u32;
            assert!(x < SIZE && y < SIZE, "a point off the picture");
            img[((y * SIZE + x) * 4 + 1) as usize] as f32
        })
        .collect()
}

/// The shade under a canopy stays as the camera rises: the ground under it is as dark seen
/// from 2 m as from 22 m over it (the sky grid's layers once went from 8 m under the camera
/// up, and from higher the ground lay under them: its sky was read off the lowest layer, up
/// beside the canopy, and the shade under a tree vanished as the camera rose).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_shade_under_a_canopy_does_not_vanish_as_the_camera_rises() {
    let open = under_canopy(false, 2.0);
    let low = under_canopy(true, 2.0);
    let high = under_canopy(true, 22.0);
    for ((o, l), h) in open.iter().zip(&low).zip(&high) {
        assert!(l < &(o - 10.0), "open {open:?}, from low {low:?}");
        assert!((h - l).abs() <= 4.0, "from low {low:?}, from high {high:?}");
    }
}
