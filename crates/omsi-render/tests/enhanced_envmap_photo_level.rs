//! The brightness of a `[matl_envmap]` photo is how bright the reflection is in the Enhanced
//! picture, as in the vanilla one: a model's dark photo (a black window band's
//! `envmap_escuro` at 0.4) mirrors dark, not the bright sky. (The photo used to be only a
//! tint of the sky probe: its own brightness was thrown away, and a black band with a dark
//! photo mirrored the sky nearly as light as the grey paint beside it.)

use glam::{DVec3, Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{
    AlphaMode, Camera, Lighting, MaterialExtra, RenderOptions, Renderer, ShadingPath,
};
use omsi_texture::Image;

const WIDTH: u32 = 128;
const HEIGHT: u32 = 32;

/// The boards, left to right: grey paint without an envmap, black without one, black with a
/// dark photo at 0.4 (the window band) and black with a light photo at 0.4.
struct Boards {
    grey: f32,
    black: f32,
    dark_photo: f32,
    light_photo: f32,
}

/// Mean green over the centre of each of four boards side by side in one picture (one
/// exposure for all).
fn boards(renderer: &mut Renderer) -> Boards {
    let mut scene = renderer.new_scene();
    let sky = renderer.add_texture(&mut scene, &Image::solid([90, 140, 220, 255]), false);
    renderer.set_sky_textures(&mut scene, [sky, sky, sky]);
    let grey = renderer.add_texture(&mut scene, &Image::solid([117, 117, 117, 255]), false);
    let black = renderer.add_texture(&mut scene, &Image::solid([12, 12, 12, 255]), false);
    // (the mean colours of the Caio Millennium V's envmap_escuro.bmp and of a light photo)
    let dark = renderer.add_texture(&mut scene, &Image::solid([32, 34, 40, 255]), false);
    let light = renderer.add_texture(&mut scene, &Image::solid([200, 200, 200, 255]), false);
    let board = MeshData {
        positions: vec![
            Vec3::new(-0.4, 0.0, -0.4),
            Vec3::new(0.4, 0.0, -0.4),
            Vec3::new(0.4, 0.0, 0.4),
            Vec3::new(-0.4, 0.0, 0.4),
        ],
        normals: vec![-Vec3::Y; 4],
        uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: false,
    };
    let mesh = renderer.add_mesh(&mut scene, &board);
    let looks = [
        (grey, None),
        (black, None),
        (black, Some((dark, 0.4))),
        (black, Some((light, 0.4))),
    ];
    for (i, (texture, envmap)) in looks.into_iter().enumerate() {
        let paint = renderer.add_material_extra(
            &mut scene,
            Some(texture),
            AlphaMode::Opaque,
            [0.5, 0.5, 0.5, 1.0],
            false,
            None,
            None,
            None,
            envmap,
            [0.0; 3],
            MaterialExtra::default(),
        );
        renderer.add_surface_instance(
            &mut scene,
            mesh,
            DVec3::new(-1.5 + i as f64, 3.0, 0.0),
            Mat4::IDENTITY,
            vec![paint],
        );
    }
    let camera = Camera {
        position: DVec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 20.0,
        near: 0.1,
        far: 100.0,
    };
    let lighting = Lighting {
        path: ShadingPath::Hdr,
        shadows: false,
        fog_density: 0.0,
        ..Default::default()
    };
    let img = renderer
        .render_to_image(&mut scene, WIDTH, HEIGHT, &camera, &lighting)
        .unwrap();
    // each board's centre on the screen, by the same projection
    let half_w = (20f64.to_radians() / 2.0).tan() * WIDTH as f64 / HEIGHT as f64;
    let y = HEIGHT / 2;
    let [grey, black, dark_photo, light_photo] = std::array::from_fn(|i| {
        let x = -1.5 + i as f64;
        let px = ((0.5 + x / 3.0 / half_w / 2.0) * WIDTH as f64) as u32;
        let greens: Vec<f32> = (y - 2..y + 2)
            .flat_map(|py| (px - 2..px + 2).map(move |qx| (qx, py)))
            .map(|(qx, py)| img[((py * WIDTH + qx) * 4 + 1) as usize] as f32)
            .collect();
        greens.iter().sum::<f32>() / greens.len() as f32
    });
    Boards {
        grey,
        black,
        dark_photo,
        light_photo,
    }
}

#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_dark_envmap_photo_mirrors_dark() {
    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let mut renderer = pollster::block_on(Renderer::new_with(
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
    .expect("test renderer");
    let b = boards(&mut renderer);
    eprintln!(
        "grey paint {}, black {}, black + dark photo {}, black + light photo {}",
        b.grey, b.black, b.dark_photo, b.light_photo
    );
    let dark = b.dark_photo - b.black;
    let light = b.light_photo - b.black;
    assert!(
        light > 20.0,
        "a light photo at 0.4 hardly shows: {light} over plain black"
    );
    assert!(
        dark < light * 0.4,
        "a dark photo mirrors nearly as much as a light one: {dark} against {light}"
    );
    // (it mirrored the sky at nearly twice the brightness of the grey paint beside it)
    assert!(
        b.dark_photo < b.grey,
        "black with a dark photo is lighter than grey paint: {} against {}",
        b.dark_photo,
        b.grey
    );
}
