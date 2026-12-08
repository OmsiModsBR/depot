//! Enhanced's ambient occlusion belongs to the place, not to the view: an object standing a few
//! metres in front of a wall lays no dark outline of itself on the wall (that outline is its
//! silhouette from the camera and moved with it), while a fin standing out from the wall
//! still shades it (spec 009, US3).

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{AlphaMode, Camera, Lighting, RenderOptions, Renderer, ShadingPath};

const SIZE: u32 = 96;

fn quad(a: Vec3, u: Vec3, v: Vec3, n: Vec3) -> MeshData {
    MeshData {
        positions: vec![a, a + u, a + u + v, a + v],
        normals: vec![n; 4],
        uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    }
}

/// A wall 6 m ahead, a post 3 m in front of it on the left and on the right a fin standing out
/// a metre from it, drawn with the occlusion `ssao`. The picture as grey levels.
fn render(path: ShadingPath, ssao: bool) -> Vec<i32> {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut renderer = pollster::block_on(Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        RenderOptions {
            msaa: 1,
            ssao,
            fxaa: false,
            render_scale: 1.0,
            ..Default::default()
        },
    ))
    .expect("test renderer");
    let mut scene = renderer.new_scene();
    let paint = renderer.add_material(&mut scene, None, AlphaMode::Opaque, [0.4; 4], false);
    let up = Vec3::new(0.0, 0.0, 14.0);
    for (a, u) in [
        // the wall
        (Vec3::new(-8.0, 6.0, -6.0), Vec3::new(16.0, 0.0, 0.0)),
        // the post far in front of it
        (Vec3::new(-1.65, 3.0, -6.0), Vec3::new(0.3, 0.0, 0.0)),
        // the fin's face
        (Vec3::new(1.35, 5.0, -6.0), Vec3::new(0.3, 0.0, 0.0)),
    ] {
        let mesh = renderer.add_mesh(&mut scene, &quad(a, u, up, -Vec3::Y));
        renderer.add_surface_instance(&mut scene, mesh, DVec3::ZERO, Mat4::IDENTITY, vec![paint]);
    }
    // the fin's sides, so it makes a recess with the wall
    for x in [1.35, 1.65] {
        let mesh = renderer.add_mesh(
            &mut scene,
            &quad(
                Vec3::new(x, 5.0, -6.0),
                Vec3::new(0.0, 1.0, 0.0),
                up,
                Vec3::X * (x - 1.5).signum(),
            ),
        );
        renderer.add_surface_instance(&mut scene, mesh, DVec3::ZERO, Mat4::IDENTITY, vec![paint]);
    }
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, 1.0),
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 90.0,
        near: 0.1,
        far: 100.0,
    };
    let lighting = Lighting {
        path,
        shadows: false,
        fog_density: 0.0,
        // (all the light from the sky, which is what the occlusion darkens)
        overcast: 1.0,
        sun_intensity: 0.0,
        ..Default::default()
    };
    let img = renderer
        .render_to_image(&mut scene, SIZE, SIZE, &camera, &lighting)
        .unwrap();
    img.chunks(4)
        .map(|p| (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3)
        .collect()
}

/// The largest difference between the two pictures in columns `cols` of the middle rows.
fn largest_gap(a: &[i32], b: &[i32], cols: std::ops::Range<u32>) -> i32 {
    let mut gap = 0;
    for y in 24..72 {
        for x in cols.clone() {
            let i = (y * SIZE + x) as usize;
            gap = gap.max((a[i] - b[i]).abs());
        }
    }
    gap
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_post_far_from_the_wall_lays_no_outline_on_it() {
    {
        let path = ShadingPath::Hdr;
        let on = render(path, true);
        let off = render(path, false);
        // the fin shades the wall beside it
        let near = largest_gap(&on, &off, 52..SIZE);
        assert!(near >= 5, "no occlusion beside the fin ({path:?}): {near}");
        // the post 3 m from the wall leaves it as it is
        let far = largest_gap(&on, &off, 0..44);
        assert!(
            far <= 2,
            "the far post's outline darkens the wall ({path:?}): {far}"
        );
    }
}
