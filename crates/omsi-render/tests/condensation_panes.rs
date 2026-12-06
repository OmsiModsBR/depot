//! Enhanced: the condensation in the player's bus mists the panes its model covers with a rain
//! film (`[alphascale] Rain_Window_...`), on every section of the vehicle, and nothing else.
//! It used to mist any glass surface by where it lay in the leading section's box: the hub caps
//! by the box's flanks were misted, the rear section of an articulated bus was not, and a
//! curved windscreen showed a straight edge where it crossed the box's front band.
//!
//! The scene: the player's bus seen from in front (its box round the camera's view, facing the
//! camera), a black board behind. Left, a plain glass pane at the windscreen's place; right, a
//! rain film of the player's vehicle on a dry day (its `[alphascale]` at 0), outside the
//! leading section's box as a rear section's window is. The middle of each is read with the
//! condensation on and off.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{
    AlphaMode, Camera, Lighting, MaterialExtra, RenderOptions, Renderer, ShadingPath,
};

const SIZE: u32 = 96;
/// The panes' distance from the camera (m) and their centres across (m).
const AT: f32 = 4.0;
const GLASS_X: f32 = -1.0;
const FILM_X: f32 = 3.0;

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

fn camera() -> Camera {
    Camera {
        position: DVec3::new(1.0, 0.0, 1.5),
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 70.0,
        near: 0.1,
        far: 200.0,
    }
}

/// Mean green round the world point.
fn brightness(img: &[u8], at: Vec3) -> f32 {
    let clip = camera().view_proj(1.0, DVec3::ZERO) * at.extend(1.0);
    let x = ((clip.x / clip.w * 0.5 + 0.5) * SIZE as f32) as i32;
    let y = ((0.5 - clip.y / clip.w * 0.5) * SIZE as f32) as i32;
    let mut sum = 0.0;
    for dy in -2..=2 {
        for dx in -2..=2 {
            let (px, py) = ((x + dx) as u32, (y + dy) as u32);
            sum += img[((py * SIZE + px) * 4 + 1) as usize] as f32;
        }
    }
    sum / 25.0
}

/// The middle of the plain glass and of the dry rain film; `film_shown` puts the film in
/// view and the glass behind the board, else the other way round.
fn panes(renderer: &mut Renderer, misted: bool, film_shown: bool) -> (f32, f32) {
    let mut scene = renderer.new_scene();
    let black = renderer.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.02, 0.02, 0.02, 1.0],
        false,
    );
    let board = renderer.add_mesh(&mut scene, &square(80.0));
    renderer.add_instance(
        &mut scene,
        board,
        DVec3::new(0.0, 30.0, 0.0),
        Mat4::IDENTITY,
        vec![black],
    );
    let pane = renderer.add_mesh(&mut scene, &square(1.4));
    let glass = renderer.add_material_extra(
        &mut scene,
        None,
        AlphaMode::Blend,
        [0.5, 0.5, 0.5, 0.15],
        false,
        None,
        None,
        None,
        None,
        [0.0; 3],
        MaterialExtra {
            glass: true,
            no_z_write: true,
            ..MaterialExtra::default()
        },
    );
    let glass_at = if film_shown { 40.0 } else { AT as f64 };
    let g = renderer.add_instance(
        &mut scene,
        pane,
        DVec3::new(GLASS_X as f64, glass_at, 1.5),
        Mat4::IDENTITY,
        vec![glass],
    );
    renderer.set_player(&mut scene, g, false);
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
    let film_at = if film_shown { AT as f64 } else { 40.0 };
    let f = renderer.add_instance(
        &mut scene,
        pane,
        DVec3::new(FILM_X as f64, film_at, 1.5),
        Mat4::IDENTITY,
        vec![film],
    );
    // (a dry day: the film's [alphascale] is 0)
    renderer.set_params(&mut scene, f, &[0.0], true, &[[0.0; 2]]);
    renderer.set_player(&mut scene, f, true);
    let lighting = Lighting {
        path: ShadingPath::Hdr,
        shadows: false,
        fog_density: 0.0,
        // the leading section: 2.5 m wide, 12 m long, facing the camera (heading 180), its
        // front at the panes
        inside: Some((
            DVec3::new(0.0, AT as f64 + 6.0, 0.0),
            180.0,
            [2.5, 12.0, 3.2, 0.0, 0.0, 1.6],
        )),
        condensation: if misted {
            [3.0, 3.0, 3.0, 0.0]
        } else {
            [0.0; 4]
        },
        ..Default::default()
    };
    let img = renderer
        .render_to_image(&mut scene, SIZE, SIZE, &camera(), &lighting)
        .unwrap();
    (
        brightness(&img, Vec3::new(GLASS_X, AT, 1.5)),
        brightness(&img, Vec3::new(FILM_X, AT, 1.5)),
    )
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn condensation_mists_the_rain_film_panes_only() {
    let mut renderer = renderer();
    // (one pane at a time, the other far behind the board: a misted pane changes the
    // picture's exposure)
    let (glass_clear, _) = panes(&mut renderer, false, false);
    let (glass_misted, _) = panes(&mut renderer, true, false);
    let (_, film_clear) = panes(&mut renderer, false, true);
    let (_, film_misted) = panes(&mut renderer, true, true);
    eprintln!("glass {glass_clear} -> {glass_misted}, rain film {film_clear} -> {film_misted}");
    assert!(
        (glass_misted - glass_clear).abs() < 2.0,
        "a glass surface without a rain film is misted: {glass_clear} -> {glass_misted}"
    );
    assert!(
        film_misted > film_clear + 10.0,
        "the player's rain-film pane outside the leading section's box stays clear: \
         {film_clear} -> {film_misted}"
    );
}
