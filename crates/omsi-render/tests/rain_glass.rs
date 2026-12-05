//! A pane's film of water (`[alphascale] Rain_Window_…`) stays on the glass at any distance and
//! from any angle, in Vanilla+ and Enhanced: the drops too small or too far to draw one by one
//! give way to their average, which greys the pane as the film's texture does in the original.
//! (They used to fade out over the first fifteen metres, and a pane seen along its face lost
//! them as soon as they shrank below a pixel: the side windows and an articulated bus's rear
//! section looked dry in the rain while the windscreen in front of the camera was wet.)
//!
//! The scene: a black board with a wet pane hung in front of it, seen straight on from far
//! away and from close by along its face; the board's brightness behind the pane is read with
//! and without the pane.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{
    AlphaMode, Camera, Lighting, MaterialExtra, RenderOptions, Renderer, ShadingPath,
};

const SIZE: u32 = 64;

fn renderer() -> Renderer {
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

/// A vertical square `side` metres across, facing -Y (towards a camera looking along +Y).
fn square(side: f32) -> MeshData {
    let h = side / 2.0;
    MeshData {
        positions: vec![
            Vec3::new(-h, 0.0, -h),
            Vec3::new(h, 0.0, -h),
            Vec3::new(h, 0.0, h),
            Vec3::new(-h, 0.0, h),
        ],
        normals: vec![-Vec3::Y; 4],
        uvs: vec![Vec2::new(0.0, 1.0), Vec2::ONE, Vec2::X, Vec2::ZERO],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    }
}

/// How the pane is seen: its distance from the eye, the turn of the pane about the vertical
/// (0 straight on, towards 90 along its face) and the field of view.
#[derive(Clone, Copy)]
struct View {
    distance: f64,
    turn_deg: f32,
    fov_deg: f32,
}

/// The mean green over the middle of the picture, with or without the wet pane.
fn middle(renderer: &mut Renderer, path: ShadingPath, view: View, pane: bool) -> f32 {
    let mut scene = renderer.new_scene();
    let black = renderer.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.02, 0.02, 0.02, 1.0],
        false,
    );
    let board = renderer.add_mesh(&mut scene, &square(60.0));
    renderer.add_instance(
        &mut scene,
        board,
        DVec3::new(0.0, view.distance + 3.0, 0.0),
        Mat4::IDENTITY,
        vec![black],
    );
    if pane {
        let film = renderer.add_material_extra(
            &mut scene,
            None,
            AlphaMode::Blend,
            [1.0, 1.0, 1.0, 0.07],
            false,
            None,
            None,
            None,
            None,
            [0.0; 3],
            MaterialExtra {
                rain_film: true,
                no_z_write: true,
                ..MaterialExtra::default()
            },
        );
        let glass = renderer.add_mesh(&mut scene, &square(8.0));
        renderer.add_instance(
            &mut scene,
            glass,
            DVec3::new(0.0, view.distance, 0.0),
            Mat4::from_rotation_z(view.turn_deg.to_radians()),
            vec![film],
        );
    }
    let camera = Camera {
        position: DVec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: view.fov_deg,
        near: 0.1,
        far: 500.0,
    };
    let lighting = Lighting {
        path,
        shadows: false,
        fog_density: 0.0,
        rain: 1.0,
        ..Default::default()
    };
    let img = renderer
        .render_to_image(&mut scene, SIZE, SIZE, &camera, &lighting)
        .unwrap();
    let (mut sum, mut n) = (0.0, 0.0);
    for y in SIZE / 2 - 6..SIZE / 2 + 6 {
        for x in SIZE / 2 - 6..SIZE / 2 + 6 {
            sum += img[((y * SIZE + x) * 4 + 1) as usize] as f32;
            n += 1.0;
        }
    }
    sum / n
}

/// How much the wet pane lightens the black board behind it.
fn wet_gain(renderer: &mut Renderer, path: ShadingPath, view: View) -> (f32, f32) {
    let dry = middle(renderer, path, view, false);
    let wet = middle(renderer, path, view, true);
    (dry, wet)
}

const FAR: View = View {
    distance: 30.0,
    turn_deg: 0.0,
    fov_deg: 8.0,
};
const ALONG: View = View {
    distance: 6.0,
    turn_deg: 80.0,
    fov_deg: 20.0,
};

fn assert_wet(path: ShadingPath, view: View, what: &str) {
    let mut renderer = renderer();
    let (dry, wet) = wet_gain(&mut renderer, path, view);
    eprintln!("{path:?} {what}: board {dry}, behind the wet pane {wet}");
    assert!(
        wet > dry + 10.0,
        "{path:?}: a wet pane {what} shows no rain: {wet} against the dry board's {dry}"
    );
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn vanilla_plus_a_far_pane_stays_wet() {
    assert_wet(ShadingPath::Linear, FAR, "30 m away");
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn enhanced_a_far_pane_stays_wet() {
    assert_wet(ShadingPath::Hdr, FAR, "30 m away");
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn vanilla_plus_a_pane_seen_along_its_face_stays_wet() {
    assert_wet(ShadingPath::Linear, ALONG, "seen along its face");
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn enhanced_a_pane_seen_along_its_face_stays_wet() {
    assert_wet(ShadingPath::Hdr, ALONG, "seen along its face");
}
