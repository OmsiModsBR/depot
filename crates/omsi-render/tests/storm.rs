//! A storm's cells in the Enhanced sky (spec 006, p2): a cell 25 km away rises above 20
//! degrees with a base darker than a `Cumulus 3` heap's and a sunlit side brighter than its
//! shaded one (T017, SC-001, SC-002); a storm that is not drawn leaves the sky as it was
//! (T018, FR-021); the phones' reduced shaders leave the cells out (T023); under its base a
//! cell's rain shaft stands grey against the sky beside it (T034, FR-008).

#[path = "common/cloud_floor.rs"]
mod cloud_floor;

use glam::{DVec3, Vec3};
use omsi_render::{Camera, Lighting, ShadingPath, StormCellLight, StormLight};

const W: u32 = 320;
const H: u32 = 180;
const FOV: f32 = 60.0;
const PITCH: f32 = 12.0;

fn camera() -> Camera {
    Camera {
        position: DVec3::new(0.0, 0.0, 2.0),
        yaw: 0.0,
        pitch: PITCH,
        roll: 0.0,
        fov_deg: FOV,
        near: 0.3,
        far: 4000.0,
    }
}

/// The sun 40 degrees up behind the camera, a little to its left.
fn sun() -> Vec3 {
    let up = 40f32.to_radians();
    Vec3::new(-0.5 * up.cos(), -0.866 * up.cos(), up.sin()).normalize()
}

/// `Cumulus 3` under a base of 1400 m, with `storm`.
fn cumulus_3(storm: Option<StormLight>) -> Lighting {
    Lighting {
        path: ShadingPath::Hdr,
        shadows: true,
        sun_intensity: 1.0,
        sun_dir: sun(),
        fog_density: 0.0,
        cloud_density: 0.75,
        cloud_height: 1400.0,
        storm,
        ..Default::default()
    }
}

/// One mature cell 25 km straight ahead, its anvil leaning to the right.
fn one_cell(drawn: bool, strength: f32) -> StormLight {
    let mut storm = StormLight {
        count: 1,
        drawn,
        ..Default::default()
    };
    storm.cells[0] = StormCellLight {
        centre: [0.0, 25_000.0],
        base_radius: 4000.0,
        top: 11_000.0,
        anvil_radius: 9000.0,
        lean: [1.0, 0.0],
        strength,
    };
    storm
}

/// Where pixel (x, y) looks: (azimuth, elevation) in degrees, azimuth to the right.
fn look(x: u32, y: u32) -> (f32, f32) {
    let t = (FOV.to_radians() * 0.5).tan();
    let nx = (2.0 * (x as f32 + 0.5) / W as f32 - 1.0) * t * W as f32 / H as f32;
    let ny = (1.0 - 2.0 * (y as f32 + 0.5) / H as f32) * t;
    let (sp, cp) = PITCH.to_radians().sin_cos();
    let d = Vec3::new(nx, cp - ny * sp, sp + ny * cp).normalize();
    (d.x.atan2(d.y).to_degrees(), d.z.asin().to_degrees())
}

/// The luminance of a pixel (0..1, linear).
fn luminance(px: &[u8]) -> f32 {
    let lin = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(px[0]) + 0.7152 * lin(px[1]) + 0.0722 * lin(px[2])
}

/// The mean luminance of the pixels whose direction `keep` takes.
fn mean_where(img: &[u8], keep: impl Fn(u32, u32, f32, f32) -> bool) -> Option<f32> {
    let (mut sum, mut n) = (0.0, 0);
    for y in 0..H {
        for x in 0..W {
            let (az, el) = look(x, y);
            if keep(x, y, az, el) {
                let i = ((y * W + x) * 4) as usize;
                sum += luminance(&img[i..i + 4]);
                n += 1;
            }
        }
    }
    (n > 0).then(|| sum / n as f32)
}

fn pixel(img: &[u8], x: u32, y: u32) -> &[u8] {
    let i = ((y * W + x) * 4) as usize;
    &img[i..i + 4]
}

/// How far two pictures differ (mean absolute difference per channel, 0..255).
fn differs(a: &[u8], b: &[u8]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (*x as f32 - *y as f32).abs())
        .sum::<f32>()
        / a.len() as f32
}

/// T017 (SC-001, SC-002): from 25 km a cell stands above 20 degrees, its base is darker than
/// a `Cumulus 3` heap's base under the same sun and the same exposure, and the side towards
/// the sun is brighter than the other.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_cell_25_km_away_towers_dark_based_and_sunlit_on_one_side() {
    let (mut renderer, mut scene) = cloud_floor::cloud_floor();
    let cam = camera();
    // the heaps alone, metered; then, at the same exposure, a clear sky with and without the
    // cell (the heaps in front of it would hide much of it)
    let heaps = renderer
        .render_to_image(&mut scene, W, H, &cam, &cumulus_3(None))
        .unwrap();
    let mut held = |storm| {
        let lighting = Lighting {
            cloud_density: 0.0,
            ..cumulus_3(storm)
        };
        renderer
            .render_image_with(&mut scene, W, H, &cam, &lighting, None, false)
            .unwrap()
    };
    let clear = held(None);
    let storm = held(Some(one_cell(true, 1.0)));
    // where the cell is: what the storm's picture changed
    let cell = |x: u32, y: u32| {
        let (a, b) = (pixel(&clear, x, y), pixel(&storm, x, y));
        (0..3).any(|c| (a[c] as i32 - b[c] as i32).abs() > 12)
    };
    let top = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| look(x, y).0.abs() < 3.0 && cell(x, y))
        .map(|(x, y)| look(x, y).1)
        .fold(f32::MIN, f32::max);
    eprintln!("the cell's top at {top:.1} degrees");
    assert!(top > 20.0, "the cell's top stands at {top:.1} degrees");
    // its base: the lowest degree and a half of the cell, round its axis
    let base = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| look(x, y).0.abs() < 3.0 && look(x, y).1 > 0.5 && cell(x, y))
        .map(|(x, y)| look(x, y).1)
        .fold(f32::MAX, f32::min);
    let cell_base = mean_where(&storm, |x, y, az, el| {
        az.abs() < 6.0 && el >= base && el < base + 1.5 && cell(x, y)
    })
    .expect("the cell's base");
    // the heaps' bases: the heaps' darkest quarter, where their bases are seen from below
    let mut heap: Vec<f32> = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (az, el) = look(x, y);
            let px = pixel(&heaps, x, y);
            // (grey: a heap, not the blue sky between them)
            el > 2.0 && az.abs() > 20.0 && (px[2] as f32) < px[0] as f32 * 1.15 + 6.0
        })
        .map(|(x, y)| luminance(pixel(&heaps, x, y)))
        .collect();
    heap.sort_by(f32::total_cmp);
    assert!(heap.len() > 50, "heaps in the picture: {}", heap.len());
    let heap_base = heap[..heap.len() / 4].iter().sum::<f32>() / (heap.len() / 4) as f32;
    eprintln!("base {cell_base:.4}, a heap's base {heap_base:.4} (from {base:.1} degrees)");
    assert!(
        cell_base < heap_base,
        "the cell's base {cell_base:.4} is darker than a heap's {heap_base:.4}"
    );
    // the sun is to the left behind the camera: the cell's left side is the brighter
    let side = |lo: f32, hi: f32| {
        mean_where(&storm, |x, y, az, el| {
            az > lo && az < hi && (10.0..16.0).contains(&el) && cell(x, y)
        })
        .expect("a side of the cell")
    };
    let (left, right) = (side(-9.0, -3.0), side(3.0, 9.0));
    eprintln!("left {left:.4}, right {right:.4}");
    assert!(left > right, "sunlit {left:.4} against shaded {right:.4}");
}

/// T018 (FR-021): a storm that is not drawn shows the overcast sky the weather side set,
/// as no storm does; and a storm with no grown cell leaves today's sky as it is.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_storm_not_drawn_leaves_the_sky_as_it_was() {
    let (mut renderer, mut scene) = cloud_floor::cloud_floor();
    let cam = camera();
    let overcast = |storm| Lighting {
        cloud_density: 1.0,
        overcast: 1.0,
        ..cumulus_3(storm)
    };
    let mut picture = |l: &Lighting| renderer.render_to_image(&mut scene, W, H, &cam, l).unwrap();
    let plain = picture(&overcast(None));
    let not_drawn = picture(&overcast(Some(one_cell(false, 1.0))));
    let d = differs(&plain, &not_drawn);
    assert!(d < 0.5, "a storm not drawn: the overcast sky ({d:.2})");
    let today = picture(&cumulus_3(None));
    let ungrown = picture(&cumulus_3(Some(one_cell(true, 0.0))));
    let d = differs(&today, &ungrown);
    assert!(d < 0.5, "no grown cell: today's sky ({d:.2})");
    // (and a grown one does change it)
    let grown = picture(&cumulus_3(Some(one_cell(true, 1.0))));
    assert!(differs(&today, &grown) > 1.0, "a grown cell is drawn");
}

/// T034 (FR-008): under the base of a cell 12 km away its rain shaft stands to the ground,
/// darker and greyer than the sky beside it, at the same exposure; with no storm the column
/// is the sky's.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn a_cells_rain_shaft_is_greyer_than_the_sky_beside_it() {
    let (mut renderer, mut scene) = cloud_floor::cloud_floor();
    let cam = camera();
    let clear_sky = |storm| Lighting {
        cloud_density: 0.0,
        ..cumulus_3(storm)
    };
    let clear = renderer
        .render_to_image(&mut scene, W, H, &cam, &clear_sky(None))
        .unwrap();
    let mut cell = one_cell(true, 1.0);
    cell.cells[0].centre = [0.0, 12_000.0];
    let storm = renderer
        .render_image_with(&mut scene, W, H, &cam, &clear_sky(Some(cell)), None, false)
        .unwrap();
    // (the base, 1400 m up, stands 6.7 degrees over the horizon 12 km off; the shaft is
    // 2.4 km wide each side of its axis, 11 degrees)
    let low = |el: f32| (0.5..5.5).contains(&el);
    let column = |az: f32| az.abs() < 4.0;
    let beside = |az: f32| (25.0..32.0).contains(&az.abs());
    let mean = |img: &[u8], at: &dyn Fn(f32) -> bool| {
        mean_where(img, |_, _, az, el| at(az) && low(el)).unwrap()
    };
    // how blue (blue against red) the column is
    let blue = |img: &[u8]| {
        let (mut r, mut b) = (0.0, 0.0);
        for y in 0..H {
            for x in 0..W {
                let (az, el) = look(x, y);
                if column(az) && low(el) {
                    r += pixel(img, x, y)[0] as f32;
                    b += pixel(img, x, y)[2] as f32;
                }
            }
        }
        b / r.max(1.0)
    };
    let (shaft, side) = (mean(&storm, &column), mean(&storm, &beside));
    let (sky, sky_side) = (mean(&clear, &column), mean(&clear, &beside));
    let (grey, open) = (blue(&storm), blue(&clear));
    eprintln!(
        "shaft {shaft:.4} (blue/red {grey:.3}), beside {side:.4}; \
         no storm {sky:.4} (blue/red {open:.3}), beside {sky_side:.4}"
    );
    assert!(
        (sky - sky_side).abs() < 0.1 * sky,
        "the clear sky is even: {sky} {sky_side}"
    );
    assert!(
        shaft < 0.8 * side,
        "the shaft {shaft} against the sky beside it {side}"
    );
    assert!(
        grey < open - 0.05,
        "the shaft is grey: blue/red {grey} against the sky's {open}"
    );
}

/// The rain shafts the sky draws are those the game rains in: the shader's constants are
/// the renderer's.
#[test]
fn the_sky_draws_the_shafts_the_game_rains_in() {
    let src = omsi_render::testing::sky_shader_source();
    for (name, v) in [
        ("SHAFT_RADIUS", omsi_render::STORM_SHAFT_RADIUS),
        ("SHAFT_LEAN", omsi_render::STORM_SHAFT_LEAN),
        ("SHAFT_EDGE", omsi_render::STORM_SHAFT_EDGE),
    ] {
        let line = format!("const {name}: f32 = {v:?};");
        assert!(src.contains(&line), "{line}");
    }
}

/// T023: the phones' reduced sky shader leaves the cells out and still validates.
#[test]
fn the_reduced_sky_shader_leaves_the_cells_out() {
    let lean = omsi_render::testing::internals::lean_sky(omsi_render::testing::sky_shader_source());
    assert!(lean.contains("let cells = no_cloud();"));
    assert!(!lean.contains("= storm_cells("));
    let module = naga::front::wgsl::parse_str(&lean).expect("the reduced sky parses");
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .expect("the reduced sky validates");
}

/// T019: the cells reach the sky shader packed, with their tops over the render origin; a
/// storm not drawn sends none, and a cell the shader could not draw is left out.
#[test]
fn the_cells_are_packed_for_the_sky_and_bad_ones_left_out() {
    use omsi_render::testing::internals::StormCells;
    let uniform =
        |storm: Option<&StormLight>, origin_z| StormCells::of(storm, origin_z).uniform(0.75);
    let mut storm = one_cell(true, 1.0);
    let (cells, info) = uniform(Some(&storm), 500.0);
    assert_eq!(info, [1.0, 0.25, 0.0, 0.0]);
    assert_eq!(cells[0], [0.0, 25_000.0, 4000.0, 10_500.0]);
    assert_eq!(cells[1], [9000.0, 1.0, 0.0, 1.0]);
    assert_eq!(uniform(None, 0.0).1[0], 0.0);
    assert_eq!(uniform(Some(&one_cell(false, 1.0)), 0.0).1[0], 0.0);
    // (no strength, no size, a number that is not finite: none of them)
    storm.count = 4;
    storm.cells[1] = StormCellLight {
        strength: 0.0,
        ..storm.cells[0]
    };
    storm.cells[2] = StormCellLight {
        base_radius: 0.0,
        ..storm.cells[0]
    };
    storm.cells[3] = StormCellLight {
        top: f32::NAN,
        ..storm.cells[0]
    };
    let (cells, info) = uniform(Some(&storm), 0.0);
    assert_eq!(info[0], 1.0);
    assert!(cells.iter().flatten().all(|v| v.is_finite()));
}

/// The sun behind a cell is hidden from the camera (its glare and the exposure follow),
/// behind its edge and its anvil too, and a sun on the other side is not.
#[test]
fn a_cell_in_front_of_the_sun_hides_it() {
    use omsi_render::testing::internals::StormCells;
    let storm = one_cell(true, 1.0);
    let through = |storm: Option<&StormLight>, sun| {
        StormCells::of(storm, 0.0).sun_transmittance(sun, 2.0, 1400.0, &[])
    };
    let behind = Vec3::new(0.0, 0.97, 0.24);
    let hidden = through(Some(&storm), behind);
    assert!(hidden < 0.01, "behind the cell: {hidden}");
    assert_eq!(through(Some(&storm), sun()), 1.0);
    assert_eq!(through(None, behind), 1.0);
    // (over the top of the cell, high up, the sun shines)
    assert_eq!(through(Some(&storm), Vec3::new(0.0, 0.3, 0.95)), 1.0);
    // the sky draws the cell out to its edge and its anvil out downwind: a sun behind either
    // is hidden as well (its glare came back over a cell drawn in front of it)
    let edge = Vec3::new(0.144, 1.0, 0.12).normalize();
    let hidden = through(Some(&storm), edge);
    assert!(hidden < 0.05, "behind the column's edge: {hidden}");
    let anvil = Vec3::new(0.36, 1.0, 0.392).normalize();
    let hidden = through(Some(&storm), anvil);
    assert!(hidden < 0.05, "behind the anvil: {hidden}");
    // (and the anvil leans one way only: the same sun on the upwind side shines)
    let upwind = Vec3::new(-0.36, 1.0, 0.392).normalize();
    let open = through(Some(&storm), upwind);
    assert!(open > 0.95, "upwind of the anvil: {open}");
}
