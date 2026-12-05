//! The clouds' shade map (sky/cloud_shade.rs): when it is drawn again, and what it does to the
//! Enhanced picture - the sun reaches the scenery through the gaps in the clouds and not
//! through the clouds, wherever the camera stands.

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::testing::internals::sky::cloud_shade::{
    ShadeInputs, ShadeState, CLOUD_LAYER_BASE, CLOUD_LAYER_DEPTH,
};
use omsi_render::testing::internals::sky::{cloud_base, cloud_layer_of};
use omsi_render::{AlphaMode, Camera, Lighting, RenderOptions, Renderer, Scene, ShadingPath};
use omsi_texture::Image;

fn inputs() -> ShadeInputs {
    ShadeInputs {
        light: Vec3::new(0.3, 0.2, 0.9).normalize(),
        cover: 0.55,
        offset: Vec2::ZERO,
        base: CLOUD_LAYER_BASE,
        top: CLOUD_LAYER_BASE + CLOUD_LAYER_DEPTH,
        camera: DVec3::new(12_000.0, 34_000.0, 5.0),
        camera_z: 5.0,
        cell_strengths: [0.0; 8],
    }
}

#[test]
fn the_map_is_drawn_once_and_again_only_when_what_it_shows_changes() {
    let mut state = ShadeState::default();
    let now = inputs();
    assert!(state.due(&now), "nothing drawn yet");
    state.drawn(&now, 0.6);
    assert!(!state.due(&now));
    // a few metres of driving, a tenth of a degree of sun, a hair of cover: not worth a draw
    let mut near = now;
    near.camera.x += 30.0;
    near.light = Vec3::new(0.3, 0.2, 0.9).normalize() + Vec3::new(0.001, 0.0, 0.0);
    near.light = near.light.normalize();
    near.cover += 0.002;
    assert!(!state.due(&near));
    // the sun moved a degree, the cover moved, the camera went an eighth of the map
    let mut sun = now;
    sun.light = Vec3::new(0.3, 0.25, 0.9).normalize();
    assert!(state.due(&sun));
    let mut cover = now;
    cover.cover = 0.6;
    assert!(state.due(&cover));
    let mut away = now;
    away.camera.x += 2_000.0;
    assert!(state.due(&away));
    // the clouds drifting by a kilometre
    let mut drift = now;
    drift.offset = Vec2::new(0.5, 0.0);
    assert!(state.due(&drift));
    // no clouds, or the sun under the horizon: nothing to draw, nothing to read
    let mut clear = now;
    clear.cover = 0.0;
    assert!(!state.due(&clear));
    assert_eq!(state.uniform(&clear).0[3], 0.0);
    let mut night = now;
    night.light = Vec3::new(0.3, 0.2, -0.1).normalize();
    assert!(!state.due(&night));
    assert_eq!(state.uniform(&night).0[3], 0.0);
}

#[test]
fn the_map_slides_with_the_drift_between_two_draws() {
    let mut state = ShadeState::default();
    let now = inputs();
    state.drawn(&now, 0.6);
    let (shade, layer) = state.uniform(&now);
    assert_eq!(shade[3], 1.0);
    assert!((shade[2] - 0.6).abs() < 1e-6, "the border's mean");
    assert_eq!(
        (layer[0], layer[1]),
        (CLOUD_LAYER_BASE, CLOUD_LAYER_BASE + CLOUD_LAYER_DEPTH)
    );
    assert_eq!((layer[2], layer[3]), (0.0, 0.0));
    let mut later = now;
    later.offset = Vec2::new(0.1, -0.2);
    let (_, layer) = state.uniform(&later);
    assert!((layer[2] - 250.0).abs() < 1e-3 && (layer[3] + 500.0).abs() < 1e-3);
}

#[test]
fn the_shadow_edge_widens_with_the_height_it_falls_from() {
    let low = ShadeInputs {
        base: 270.0,
        top: 700.0,
        ..inputs()
    };
    let high = inputs();
    assert!(low.blur_sigma() < high.blur_sigma());
    assert!(low.blur_sigma() >= 0.5);
}

fn luma(p: &[u8]) -> f32 {
    0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
}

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

/// A grey field 20 km across at the ground, and the camera 1 km over it looking down.
fn field(renderer: &mut Renderer) -> Scene {
    let mut scene = renderer.new_scene();
    let sky = renderer.add_texture(&mut scene, &Image::solid([90, 140, 220, 255]), false);
    renderer.set_sky_textures(&mut scene, [sky, sky, sky]);
    let grey = renderer.add_material(
        &mut scene,
        None,
        AlphaMode::Opaque,
        [0.5, 0.5, 0.5, 1.0],
        false,
    );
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

fn render(renderer: &mut Renderer, scene: &mut Scene, cover: f32, offset: [f32; 2]) -> Vec<f32> {
    render_with(renderer, scene, cover, offset, 0.0, 0.0)
}

fn render_with(
    renderer: &mut Renderer,
    scene: &mut Scene,
    cover: f32,
    offset: [f32; 2],
    overcast: f32,
    rain: f32,
) -> Vec<f32> {
    render_night_or_day(renderer, scene, cover, offset, overcast, rain, false)
}

/// By night: the sun well down, a full moon high.
fn render_night(renderer: &mut Renderer, scene: &mut Scene, cover: f32, overcast: f32) -> Vec<f32> {
    render_night_or_day(renderer, scene, cover, [0.0, 0.0], overcast, 0.0, true)
}

fn render_night_or_day(
    renderer: &mut Renderer,
    scene: &mut Scene,
    cover: f32,
    offset: [f32; 2],
    overcast: f32,
    rain: f32,
    night: bool,
) -> Vec<f32> {
    const SIZE: u32 = 48;
    let camera = Camera {
        position: DVec3::new(0.0, 0.0, 1000.0),
        yaw: 0.0,
        pitch: -89.0,
        roll: 0.0,
        fov_deg: 100.0,
        near: 1.0,
        far: 20_000.0,
    };
    let lighting = Lighting {
        path: ShadingPath::Hdr,
        shadows: false,
        fog_density: 0.0,
        sun_intensity: 1.0,
        sun_dir: if night {
            Vec3::new(0.3, 0.2, -0.5).normalize()
        } else {
            Vec3::new(0.3, 0.2, 0.9).normalize()
        },
        moon_dir: Vec3::new(0.3, 0.2, 0.9).normalize(),
        moon_illum: if night { 1.0 } else { 0.0 },
        cloud_density: cover,
        cloud_offset: offset,
        overcast,
        rain,
        ..Default::default()
    };
    let img = renderer
        .render_to_image(scene, SIZE, SIZE, &camera, &lighting)
        .unwrap();
    img.chunks(4).map(luma).collect()
}

fn spread(l: &[f32]) -> (f32, f32) {
    let lo = l.iter().cloned().fold(f32::MAX, f32::min);
    let hi = l.iter().cloned().fold(0.0, f32::max);
    (lo, hi)
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_sun_reaches_the_field_through_the_gaps_in_the_clouds() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    // a clear sky lights the field evenly
    let clear = render(&mut renderer, &mut scene, 0.0, [0.0, 0.0]);
    let (lo, hi) = spread(&clear);
    assert!(hi > 30.0, "the field is lit: {hi}");
    assert!(hi / lo < 1.15, "an even field: {lo}..{hi}");
    // clouds put lit patches and shaded ones side by side: under the camera's own cloud the
    // picture is no darker everywhere (the sun used to be taken from the whole scene)
    let cloudy = render(&mut renderer, &mut scene, 0.55, [0.0, 0.0]);
    let (lo, hi) = spread(&cloudy);
    assert!(hi / lo > 1.5, "lit and shaded patches: {lo}..{hi}");
    assert!(hi > 0.8 * spread(&clear).1, "the gaps keep the sun: {hi}");
}

/// The few heaps of `Cumulus 1` (cover 0.35) and the scattered ones of `Cumulus 2` (0.55) shade
/// the ground under them as the sky shows them, and more cover shades more of it.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn few_clouds_shade_the_ground_too_and_more_clouds_more_of_it() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let shaded = |l: &[f32]| {
        let hi = spread(l).1;
        l.iter().filter(|v| **v < 0.7 * hi).count() as f32 / l.len() as f32
    };
    let few = render(&mut renderer, &mut scene, 0.35, [0.0, 0.0]);
    let (lo, hi) = spread(&few);
    eprintln!("Cumulus 1: {lo}..{hi}, {} shaded", shaded(&few));
    assert!(lo < 0.7 * hi, "a few clouds shade nothing: {lo}..{hi}");
    let scattered = shaded(&render(&mut renderer, &mut scene, 0.55, [0.0, 0.0]));
    let broken = shaded(&render(&mut renderer, &mut scene, 0.75, [0.0, 0.0]));
    eprintln!("shaded: scattered {scattered}, broken {broken}");
    assert!(
        scattered > shaded(&few) + 0.05,
        "{scattered} against {}",
        shaded(&few)
    );
    assert!(broken > scattered + 0.2, "{broken} against {scattered}");
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_shade_moves_with_the_clouds_and_stays_put_without_them() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let a = render(&mut renderer, &mut scene, 0.55, [0.0, 0.0]);
    let again = render(&mut renderer, &mut scene, 0.55, [0.0, 0.0]);
    assert_eq!(a, again, "the same sky, the same picture");
    // a drift of 100 m (0.04 of 2500 m): the pattern shifts a little, it does not jump
    let drifted = render(&mut renderer, &mut scene, 0.55, [0.04, 0.0]);
    let diff: f32 = a
        .iter()
        .zip(&drifted)
        .map(|(x, y)| (x - y).abs())
        .sum::<f32>()
        / a.len() as f32;
    let mean: f32 = a.iter().sum::<f32>() / a.len() as f32;
    assert!(diff > 0.0 && diff < 0.5 * mean, "moved by {diff} of {mean}");
}

#[test]
fn the_exposure_makes_up_a_quarter_of_a_clouds_shade() {
    use omsi_render::testing::internals::sky::atmosphere::exposure_for;
    use omsi_render::testing::internals::sky::CLOUD_SHADE_ADAPT;
    assert_eq!(CLOUD_SHADE_ADAPT, 0.25);
    // the sun is 80 % of the light on a clear day; under a heap it is gone but for 5 %
    let (e_sun, e_rest, through) = (0.8f32, 0.2f32, 0.05f32);
    let full = exposure_for(e_sun + e_rest).ln();
    let shaded = exposure_for(e_sun * through + e_rest).ln();
    let exposure = (full + (shaded - full) * CLOUD_SHADE_ADAPT).exp() / full.exp();
    // the picture under the heap, against the clear one: the light that is left, as exposed
    let stops_darker = -((e_sun * through + e_rest) * exposure).log2();
    assert!(
        (1.5..1.9).contains(&stops_darker),
        "{stops_darker:.2} stops darker under the cloud"
    );
}

/// The scene shader on a device with no slot for the map is a valid module that does not read it.
#[test]
fn the_scene_shader_without_the_map_slot_is_valid_and_leaves_binding_21_out() {
    use omsi_render::testing::internals::enhanced::scene_shader::without_cloud_shade;
    use wgpu::naga;
    let text = omsi_render::testing::internals::scene_own_text(ShadingPath::Hdr);
    assert!(text.contains("t_cloud_shade"), "the map is read by default");
    let src = omsi_render::testing::internals::scene_shader_text(true, &without_cloud_shade(text));
    assert!(!src.contains("t_cloud_shade"));
    let module = naga::front::wgsl::parse_str(&src).unwrap();
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .unwrap();
    assert!(!module.global_variables.iter().any(|(_, g)| g
        .binding
        .as_ref()
        .is_some_and(|b| b.group == 0 && b.binding == 21)));
}

#[test]
fn the_layer_stands_where_the_weather_puts_it_and_falls_back_to_the_default() {
    // a low ceiling is drawn at its own height, with no floor, and a high one too
    assert_eq!(cloud_base(270.0), 270.0);
    assert_eq!(cloud_base(3000.0), 3000.0);
    // no number, a negative one or no number at all: the fair-day layer
    for none in [0.0, -5.0, f32::NAN, f32::INFINITY] {
        assert_eq!(cloud_base(none), CLOUD_LAYER_BASE, "{none}");
    }
    // the layer is 1400 m deep, in the frame of a render origin 100 m up
    let (base, top) = cloud_layer_of(270.0, 100.0);
    assert_eq!((base, top), (170.0, 170.0 + CLOUD_LAYER_DEPTH));
}

#[test]
fn the_map_is_drawn_again_when_the_layer_moves() {
    let mut state = ShadeState::default();
    let now = inputs();
    state.drawn(&now, 0.6);
    let (b, t) = cloud_layer_of(300.0, 0.0);
    let low = ShadeInputs {
        base: b,
        top: t,
        ..now
    };
    assert!(state.due(&low));
    // half a metre is not worth a draw
    let mut nudged = now;
    nudged.base += 0.5;
    nudged.top += 0.5;
    assert!(!state.due(&nudged));
}

#[test]
fn a_closed_deck_leaves_the_street_a_few_percent_of_the_sun() {
    use omsi_render::testing::internals::sky::air::{wet_cover, CLOSED_DECK_LIGHT};
    use omsi_render::testing::internals::sky::{closed_cover, cloud_sun_transmittance};
    let at = |l: &Lighting| cloud_sun_transmittance(&[], l, Vec3::ZERO, DVec3::ZERO);
    // (an empty shape map: no heaps at all, the open sky)
    let open = Lighting {
        cloud_density: 0.55,
        ..Default::default()
    };
    assert_eq!(at(&open), 1.0);
    // an Overcast cover, and the rain's closed deck over any cloud type
    let overcast = Lighting {
        cloud_density: 1.0,
        overcast: 1.0,
        ..Default::default()
    };
    assert_eq!(closed_cover(&overcast), 1.0);
    assert!(at(&overcast) <= CLOSED_DECK_LIGHT + 1e-6);
    let rain = Lighting {
        cloud_density: 0.55,
        rain: 0.7,
        ..Default::default()
    };
    assert_eq!(wet_cover(&rain), 1.0);
    assert!(at(&rain) <= CLOSED_DECK_LIGHT + 1e-6);
    // a veil alone, or a light rain, closes nothing
    let veil = Lighting {
        cloud_density: 0.0,
        veil: 1.0,
        ..Default::default()
    };
    assert_eq!(closed_cover(&veil), 0.0);
}

/// An Overcast sky and a rain over a cumulus both close the deck: every ground point is in
/// shade, the same all over, and darker than the lit patches of a broken sky (FR-009).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_closed_deck_and_the_rain_shade_every_point() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let broken = spread(&render(&mut renderer, &mut scene, 0.55, [0.0, 0.0])).1;
    let clear = spread(&render(&mut renderer, &mut scene, 0.0, [0.0, 0.0])).1;
    for (cover, overcast, rain) in [(1.0, 1.0, 0.0), (0.55, 0.0, 0.7)] {
        let l = render_with(&mut renderer, &mut scene, cover, [0.0, 0.0], overcast, rain);
        let (lo, hi) = spread(&l);
        eprintln!("closed cover {cover} rain {rain}: {lo}..{hi} (broken {broken}, clear {clear})");
        assert!(hi / lo < 1.25, "an even grey: {lo}..{hi}");
        assert!(
            hi < 0.85 * broken,
            "no sun anywhere: {hi} against the lit patches' {broken}"
        );
    }
}

/// The reduced scene shader of phones (`basic_pipelines`) still drops the sun's soft shadow
/// from the lighting loop, with the clouds' shade read next to it.
#[test]
fn the_basic_scene_shader_drops_the_suns_soft_shadow_and_keeps_the_clouds_shade() {
    use omsi_render::testing::internals::enhanced::scene_shader::lean_scene;
    let text = omsi_render::testing::internals::scene_own_text(ShadingPath::Hdr);
    let lean = lean_scene(text);
    assert!(lean.contains("shadow = 1.0;"));
    assert!(lean.contains("cloud_shade_at(in.world)"));
    assert_eq!(lean.matches("sun_shadow_soft(in.world").count(), 1);
}

/// By night the clouds put the moonlight out where they stand, as they do the sun's (FR-016).
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_moonlight_reaches_the_field_through_the_gaps_in_the_clouds() {
    let mut renderer = renderer();
    let mut scene = field(&mut renderer);
    let clear = spread(&render_night(&mut renderer, &mut scene, 0.0, 0.0));
    let broken = spread(&render_night(&mut renderer, &mut scene, 0.75, 0.0));
    let closed = spread(&render_night(&mut renderer, &mut scene, 1.0, 1.0));
    eprintln!("night: clear {clear:?} broken {broken:?} closed {closed:?}");
    assert!(clear.1 / clear.0 < 1.2, "an even field: {clear:?}");
    assert!(
        broken.1 / broken.0 > 1.25,
        "lit and shaded patches: {broken:?}"
    );
    assert!(
        closed.1 < broken.1,
        "a closed deck keeps no moonlight: {closed:?}"
    );
}
