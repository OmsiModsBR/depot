//! The vehicle sky bake (spec 009): what a vehicle's glass, body and openings let of the sky
//! into each cell round and inside it, and the enclosure model of the light its inside throws
//! back, on the synthetic box bus of `support/box_bus.rs`.

#[path = "support/box_bus.rs"]
mod box_bus;

use box_bus::{BoxBus, Panes, BAND, FLOOR, HALF_WIDTH, LENGTH, ROOF, SCREEN};
use glam::{Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::testing::vehicle_sky::{
    pack_cell, unpack_cell, Cell, VehicleSkyStore, CELL_WORDS, MAX_CELLS,
};
use omsi_render::{bake_vehicle_sky, BakeError, BlockingSet, BlockingSlot, SkyVolume, SlotClass};
use std::sync::Arc;

/// The cell holding `p` (vehicle frame).
/// Cell `i` of the volume, unpacked.
fn cell_word(vol: &SkyVolume, i: usize) -> Cell {
    unpack_cell(std::array::from_fn(|k| vol.cells[i * CELL_WORDS + k]))
}

fn cell_at(vol: &SkyVolume, p: Vec3) -> Cell {
    let g = ((p - vol.origin) / vol.cell).floor();
    let [nx, ny, nz] = vol.dims;
    let (x, y, z) = (g.x as u32, g.y as u32, g.z as u32);
    assert!(x < nx && y < ny && z < nz, "{p} outside the grid");
    cell_word(vol, (x + nx * (y + ny * z)) as usize)
}

fn bake(bus: &BoxBus) -> SkyVolume {
    bake_vehicle_sky(&bus.blocking_set()).expect("bake")
}

/// Mid-saloon, a seated passenger's head height, on the centre line.
const SALOON: Vec3 = Vec3::new(0.0, 0.0, 1.6);

#[test]
fn the_inside_of_a_glazed_box_sees_part_of_the_sky_and_outside_sees_it_all() {
    let vol = bake(&BoxBus::default());
    let inside = cell_at(&vol, SALOON);
    assert!(inside.v > 0.05 && inside.v < 0.6, "inside {inside:?}");
    // above the roof the whole upper half is open, and part of the lower (nothing below
    // the bus counts)
    let above = cell_at(&vol, Vec3::new(0.0, 0.0, ROOF + 0.3));
    assert!(above.v > 0.55, "above {above:?}");
    assert!(above.m.z > 0.1, "above opens upwards {above:?}");
    // inside the shell, with the glass closed
    assert!(inside.enclosure > 0.95, "{inside:?}");
    assert!(above.enclosure < 0.6, "{above:?}");
    // the inside's open directions lie towards the windows, sideways, and not downwards
    assert!(inside.m.z.abs() < 0.1, "{inside:?}");
}

#[test]
fn opaque_glass_leaves_the_inside_dark() {
    let vol = bake(&BoxBus {
        side: Panes::Opaque,
        windscreen: Panes::Opaque,
        ..Default::default()
    });
    let inside = cell_at(&vol, SALOON);
    assert!(inside.v < 0.01, "{inside:?}");
}

#[test]
fn without_a_roof_the_inside_sees_far_more_sky() {
    let closed = cell_at(&bake(&BoxBus::default()), SALOON);
    let open = cell_at(
        &bake(&BoxBus {
            roof: false,
            ..Default::default()
        }),
        SALOON,
    );
    assert!(open.v > closed.v + 0.15, "open {open:?} closed {closed:?}");
    assert!(
        open.m.z > closed.m.z + 0.1,
        "open {open:?} closed {closed:?}"
    );
}

#[test]
fn under_a_seat_is_darker_than_over_it() {
    let vol = bake(&BoxBus::default());
    // the first seat on the right: y from -l + 1 to -l + 1.45, cushion at 0.85 m
    let y = -LENGTH * 0.5 + 1.2;
    let under = cell_at(&vol, Vec3::new(0.8, y, FLOOR + 0.15));
    let over = cell_at(&vol, Vec3::new(0.8, y, 1.3));
    assert!(under.v < over.v * 0.7, "under {under:?} over {over:?}");
}

#[test]
fn a_graded_pane_lets_more_through_where_its_alpha_is_lower() {
    let vol = bake(&BoxBus {
        side: Panes::Graded {
            front: 0.1,
            back: 0.9,
        },
        windscreen: Panes::Opaque,
        seats: false,
        ..Default::default()
    });
    let z = (BAND.0 + BAND.1) * 0.5;
    let x = HALF_WIDTH - 0.3;
    let front = cell_at(&vol, Vec3::new(x, LENGTH * 0.5 - 1.2, z));
    let back = cell_at(&vol, Vec3::new(x, -LENGTH * 0.5 + 1.2, z));
    assert!(front.v > back.v * 1.5, "front {front:?} back {back:?}");
}

#[test]
fn a_light_tint_lets_more_through_than_black_of_the_same_alpha() {
    let with = |tint| {
        bake(&BoxBus {
            side: Panes::Glass { alpha: 0.8, tint },
            windscreen: Panes::Glass { alpha: 0.8, tint },
            ..Default::default()
        })
    };
    let light = cell_at(&with([230, 230, 230]), SALOON);
    let black = cell_at(&with([0, 0, 0]), SALOON);
    assert!(light.v > black.v * 1.5, "light {light:?} black {black:?}");
}

#[test]
fn a_body_cut_out_by_its_transparency_map_lets_the_sky_in_at_the_openings_only() {
    let vol = bake(&BoxBus {
        cut_out_sides: true,
        windscreen: Panes::Opaque,
        seats: false,
        ..Default::default()
    });
    let x = HALF_WIDTH - 0.15;
    let z = (BAND.0 + BAND.1) * 0.5;
    // the side's map: three windows along it with posts at its thirds; u = 0 at the back
    let l = LENGTH;
    let at = |u: f32| Vec3::new(x, -l * 0.5 + u * l, z);
    let window = cell_at(&vol, at(1.0 / 6.0));
    let post = cell_at(&vol, at(1.0 / 3.0));
    let below = cell_at(&vol, Vec3::new(x, -l * 0.5 + l / 6.0, FLOOR + 0.3));
    assert!(window.v > 0.2, "window {window:?}");
    assert!(window.v > post.v + 0.05, "window {window:?} post {post:?}");
    assert!(
        window.v > below.v + 0.1,
        "window {window:?} below {below:?}"
    );
    // closed with glass counting closed? there is no glass: the openings are open
    assert!(window.enclosure < 0.9, "{window:?}");
}

#[test]
fn the_open_end_at_a_coupling_face_counts_as_the_neighbours_inside() {
    let open = BoxBus {
        open_back: true,
        ..Default::default()
    };
    let coupled = BoxBus {
        open_back: true,
        coupled: true,
        ..Default::default()
    };
    let near_end = Vec3::new(0.0, -LENGTH * 0.5 + 0.5, 1.6);
    let o = cell_at(&bake(&open), near_end);
    let c = cell_at(&bake(&coupled), near_end);
    assert!(c.v < o.v - 0.05, "coupled {c:?} open {o:?}");
    // seen from the joint the neighbour is about as bright as this section's own inside
    let inside = cell_at(&bake(&coupled), SALOON);
    assert!(c.v > inside.v * 0.5, "coupled end {c:?} saloon {inside:?}");
    // and it is the inside: closed round
    assert!(c.enclosure > 0.95, "{c:?}");
}

#[test]
fn past_the_coupling_face_the_bellows_see_the_neighbours_inside_not_the_open_sky() {
    let coupled = BoxBus {
        open_back: true,
        coupled: true,
        ..Default::default()
    };
    let vol = bake(&coupled);
    let at_face = cell_at(&vol, Vec3::new(0.0, -LENGTH * 0.5 + 0.1, 1.6));
    // (the bellows reach past the face into where the neighbour stands)
    let past = cell_at(&vol, Vec3::new(0.0, -LENGTH * 0.5 - 0.3, 1.6));
    assert!(
        past.v <= at_face.v + 0.05,
        "past {past:?} at the face {at_face:?}"
    );
    assert!(past.enclosure > 0.9, "{past:?}");
}

#[test]
fn a_cell_inside_a_closed_solid_takes_its_neighbours_light() {
    // a seat cushion 5 cm thick has no room for a cell; a 0.6 m box does
    let mut set = BoxBus {
        seats: false,
        ..Default::default()
    }
    .blocking_set();
    let block = BlockingSlot {
        class: SlotClass::Solid,
        albedo: Some(Vec3::splat(0.2)),
    };
    let (lo, hi) = (Vec3::new(-0.3, -0.3, 1.0), Vec3::new(0.3, 0.3, 1.6));
    let quad = |a: Vec3, b: Vec3, c: Vec3| MeshData {
        positions: vec![a, b, c, a + c - b],
        normals: vec![(b - a).cross(c - a).normalize(); 4],
        uvs: vec![Vec2::ZERO; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: true,
    };
    let p = |x: f32, y: f32, z: f32| {
        Vec3::new(
            if x > 0.0 { hi.x } else { lo.x },
            if y > 0.0 { hi.y } else { lo.y },
            if z > 0.0 { hi.z } else { lo.z },
        )
    };
    for m in [
        quad(p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.)),
        quad(p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.)),
        quad(p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.)),
        quad(p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.)),
        quad(p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.)),
        quad(p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.)),
    ] {
        set.add_mesh(&m, Mat4::IDENTITY, &[Some(block.clone())]);
    }
    let vol = bake_vehicle_sky(&set).unwrap();
    let centre = cell_at(&vol, Vec3::new(0.0, 0.0, 1.3));
    assert!(
        centre.v > 0.03,
        "the solid's centre took its neighbours' light: {centre:?}"
    );
}

#[test]
fn broken_input_gives_no_volume_and_no_panic() {
    assert_eq!(bake_vehicle_sky(&BlockingSet::new()), Err(BakeError::Empty));
    let mut set = BlockingSet::new();
    let nan = MeshData {
        positions: vec![
            Vec3::NAN,
            Vec3::X,
            Vec3::Y,
            Vec3::ZERO,
            Vec3::X,
            Vec3::X * 2.0,
        ],
        normals: vec![],
        uvs: vec![],
        indices: vec![0, 1, 2, 3, 4, 5, 0, 1, 99],
        ranges: vec![(0, 9, 0), (0, 3, 7)],
        one_sided: true,
    };
    let slot = BlockingSlot {
        class: SlotClass::Solid,
        albedo: None,
    };
    set.add_mesh(&nan, Mat4::IDENTITY, &[Some(slot)]);
    assert_eq!(set.triangles(), 0);
    assert_eq!(bake_vehicle_sky(&set), Err(BakeError::Empty));
    // an unreadable pane: glass without images passes 1 - its material alpha
    let mut bus = BoxBus {
        seats: false,
        ..Default::default()
    }
    .blocking_set();
    let blind = BlockingSlot {
        class: SlotClass::Glass {
            tint: None,
            alpha: None,
            colour: [1.0, 1.0, 1.0, 0.5],
        },
        albedo: None,
    };
    let screen = MeshData {
        positions: vec![
            Vec3::new(-1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 2.0),
        ],
        normals: vec![],
        uvs: vec![],
        indices: vec![0, 1, 2],
        ranges: vec![(0, 3, 0)],
        one_sided: true,
    };
    bus.add_mesh(&screen, Mat4::IDENTITY, &[Some(blind)]);
    assert!(bake_vehicle_sky(&bus).is_ok());
}

#[test]
fn a_big_vehicle_gets_bigger_cells_within_the_limit() {
    let set = BoxBus {
        seats: false,
        ..Default::default()
    }
    .blocking_set();
    // stretch it to a 60 m train
    let mut long = BlockingSet::new();
    let _ = &set;
    let slot = BlockingSlot {
        class: SlotClass::Solid,
        albedo: None,
    };
    let wall = MeshData {
        positions: vec![
            Vec3::new(-1.5, -30.0, 0.0),
            Vec3::new(1.5, 30.0, 0.0),
            Vec3::new(1.5, 30.0, 4.0),
        ],
        normals: vec![],
        uvs: vec![],
        indices: vec![0, 1, 2],
        ranges: vec![(0, 3, 0)],
        one_sided: true,
    };
    long.add_mesh(&wall, Mat4::IDENTITY, &[Some(slot)]);
    let vol = bake_vehicle_sky(&long).unwrap();
    assert!(vol.cells.len() <= MAX_CELLS * CELL_WORDS);
    assert!(vol.cell > 0.2);
}

#[test]
fn a_white_inside_throws_back_more_than_a_dark_one_and_a_low_sun_by_the_windows_more_than_a_high_one(
) {
    let white = bake(&BoxBus {
        inside: [240, 240, 240],
        ..Default::default()
    });
    let dark = bake(&BoxBus {
        inside: [30, 30, 30],
        ..Default::default()
    });
    let side_sun = Vec3::new(1.0, 0.0, 0.4).normalize();
    let (ws, wk) = white.bounce.coefficients(side_sun);
    let (ds, dk) = dark.bounce.coefficients(side_sun);
    assert!(
        ws > ds * 2.0 && wk > dk * 2.0,
        "white {ws} {wk} dark {ds} {dk}"
    );
    assert!(white.bounce.a_in > 30.0, "{:?}", white.bounce.a_in);
    let (high, _) = white.bounce.coefficients(Vec3::Z);
    assert!(ws > high * 2.0, "side {ws} overhead {high}");
}

#[test]
fn a_cell_packs_and_unpacks_to_its_resolution() {
    for c in [
        Cell {
            v: 0.0,
            enclosure: 0.0,
            m: Vec3::ZERO,
            z2: -0.5,
            opened: [0.0; 4],
            v_clear: 0.0,
        },
        Cell {
            v: 1.0,
            enclosure: 1.0,
            m: Vec3::new(0.5, -0.5, 0.25),
            z2: 1.0,
            opened: [1.0, 0.0, 0.5, 0.25],
            v_clear: 1.0,
        },
        Cell {
            v: 0.37,
            enclosure: 0.8,
            m: Vec3::new(-0.1, 0.2, 0.05),
            z2: 0.12,
            opened: [0.03, 0.9, 0.0, 1.0],
            v_clear: 0.61,
        },
    ] {
        let u = unpack_cell(pack_cell(c));
        assert!((u.v - c.v).abs() <= 0.5 / 4095.0 + 1e-6, "{c:?} {u:?}");
        assert!(
            (u.enclosure - c.enclosure).abs() <= 0.5 / 255.0 + 1e-6,
            "{c:?} {u:?}"
        );
        assert!((u.z2 - c.z2).abs() <= 0.75 / 4095.0 + 1e-6, "{c:?} {u:?}");
        assert!(
            (u.v_clear - c.v_clear).abs() <= 0.5 / 4095.0 + 1e-6,
            "{c:?} {u:?}"
        );
        for k in 0..4 {
            assert!(
                (u.opened[k] - c.opened[k]).abs() <= 0.5 / 255.0 + 1e-6,
                "{c:?} {u:?}"
            );
        }
        assert!(
            (u.m - c.m).abs().max_element() <= 0.5 / 1022.0 + 1e-6,
            "{c:?} {u:?}"
        );
    }
}

#[test]
fn the_store_lays_out_header_cells_and_records() {
    let vol = Arc::new(bake(&BoxBus {
        seats: false,
        ..Default::default()
    }));
    let mut store = VehicleSkyStore::default();
    let t = store.register(7, vol.clone());
    assert_eq!(store.register(7, vol.clone()), t, "one type per key");
    let a = store.add_record(t).unwrap();
    let b = store.add_record(t).unwrap();
    store.set_pose(
        b,
        glam::DVec3::new(100.0, 0.0, 0.0),
        Mat4::from_rotation_z(0.5),
    );
    let words = store.pack_all(glam::DVec3::new(90.0, 0.0, 0.0), Vec3::Z);
    let r0 = words[0] as usize;
    assert_eq!(words[1], 2);
    assert_eq!(words[2] as usize, vol.cells.len());
    // (the strength the inside is shown darkened at: 0.15 by default)
    assert_eq!(f32::from_bits(words[3]), 0.15);
    assert_eq!(r0, 4 + vol.cells.len());
    assert_eq!(words.len(), r0 + 2 * 20);
    // record b maps its body's origin (10 m from the render origin) to the grid corner's
    // offset from the body origin, in cells
    let rec = &words[r0 + 20..r0 + 40];
    let row = |a: usize| {
        Vec3::new(
            f32::from_bits(rec[a * 4]),
            f32::from_bits(rec[a * 4 + 1]),
            f32::from_bits(rec[a * 4 + 2]),
        )
    };
    let w = |a: usize| f32::from_bits(rec[a * 4 + 3]);
    let p = Vec3::new(10.0, 0.0, 0.0);
    let g = Vec3::new(
        row(0).dot(p) + w(0),
        row(1).dot(p) + w(1),
        row(2).dot(p) + w(2),
    );
    assert!((g - (-vol.origin / vol.cell)).length() < 1e-3, "{g}");
    assert_eq!(rec[12] & 2047, vol.dims[0]);
    assert_eq!(rec[13], 4);
    // removing the last record of a type takes its cells out
    store.remove_record(a);
    assert!(!store.cells_dirty());
    store.remove_record(b);
    assert!(store.cells_dirty());
    let words = store.pack_all(glam::DVec3::ZERO, Vec3::Z);
    assert_eq!(words, vec![4, 0, 0, 0.15f32.to_bits()]);
}

/// The shader's lookup, on the CPU: the share a face of normal `n` gets at `p` (read a cell
/// off the face, blended between the eight nearest cells), and the enclosure there.
fn open_share(vol: &SkyVolume, p: Vec3, n: Vec3) -> (f32, f32) {
    let g = (p - vol.origin) / vol.cell + n - Vec3::splat(0.5);
    let max = Vec3::new(
        vol.dims[0] as f32 - 1.0,
        vol.dims[1] as f32 - 1.0,
        vol.dims[2] as f32 - 1.0,
    );
    let gc = g.clamp(Vec3::ZERO, max);
    let b = gc.floor();
    let f = gc - b;
    let mut sum = Cell::default();
    for c in 0..8u32 {
        let o = Vec3::new((c & 1) as f32, ((c >> 1) & 1) as f32, ((c >> 2) & 1) as f32);
        let q = (b + o).min(max);
        let w = (if o.x > 0.0 { f.x } else { 1.0 - f.x })
            * (if o.y > 0.0 { f.y } else { 1.0 - f.y })
            * (if o.z > 0.0 { f.z } else { 1.0 - f.z });
        let i = q.x as u32 + vol.dims[0] * (q.y as u32 + vol.dims[1] * q.z as u32);
        let cell = cell_word(vol, i as usize);
        sum.v += w * cell.v;
        sum.enclosure += w * cell.enclosure;
        sum.m += w * cell.m;
        sum.z2 += w * cell.z2;
    }
    let p2 = 1.5 * n.z * n.z - 0.5;
    let share = sum.v + 2.0 * sum.m.dot(n) + 1.25 * sum.z2 * p2;
    (share.clamp(0.0, 1.0), sum.enclosure)
}

/// The share of the sky a face looking up at `p` sees in the default box bus without seats, cosine
/// weighted, worked out straight from the box's planes: the reference the bake must match.
fn box_share(p: Vec3) -> f32 {
    let lin = |c: f32| ((c / 255.0 + 0.055) / 1.055).powf(2.4);
    let pane = |a: f32| 1.0 - a * (1.0 - lin(40.0));
    let (side, screen) = (pane(0.2), pane(0.1));
    let (w, l) = (HALF_WIDTH, LENGTH * 0.5);
    let n = 200usize;
    let mut sum = 0.0;
    for i in 0..n {
        for j in 0..n {
            // cosine-weighted directions over the upper half, on a stratified grid
            let (u, v) = ((i as f32 + 0.5) / n as f32, (j as f32 + 0.5) / n as f32);
            let (r, phi) = (u.sqrt(), std::f32::consts::TAU * v);
            let d = Vec3::new(r * phi.cos(), r * phi.sin(), (1.0 - u).sqrt());
            let tx = if d.x.abs() > 1e-6 {
                (w - p.x * d.x.signum()) / d.x.abs()
            } else {
                f32::MAX
            };
            let ty = if d.y.abs() > 1e-6 {
                (l - p.y * d.y.signum()) / d.y.abs()
            } else {
                f32::MAX
            };
            let tz = (ROOF - p.z) / d.z;
            let t = tx.min(ty);
            if tz < t {
                continue; // the roof
            }
            let z = p.z + d.z * t;
            sum += if tx < ty {
                if (BAND.0..=BAND.1).contains(&z) {
                    side
                } else {
                    0.0
                }
            } else if d.y > 0.0 && z >= SCREEN {
                screen
            } else {
                0.0
            };
        }
    }
    sum / (n * n) as f32
}

#[test]
fn the_saloon_share_matches_the_box_worked_out_by_hand() {
    let vol = bake(&BoxBus {
        seats: false,
        ..Default::default()
    });
    for p in [
        Vec3::new(0.0, 0.0, FLOOR),
        Vec3::new(0.0, 0.0, 0.9),
        Vec3::new(0.6, -1.5, 0.9),
        Vec3::new(0.0, 1.5, 1.6),
    ] {
        let (got, enclosure) = open_share(&vol, p, Vec3::Z);
        // the lookup reads a cell off the face
        let want = box_share(p + Vec3::Z * vol.cell);
        assert!(
            (got - want).abs() < 0.04,
            "{p}: baked {got}, by hand {want}"
        );
        assert!(enclosure > 0.9, "{p}: enclosure {enclosure}");
    }
}

#[test]
fn a_seat_in_the_middle_of_a_city_bus_gets_a_small_share_of_the_overcast_sky() {
    // SC-001: the sky share alone, 5 % to 25 % with 80 % side glass (the sky's own zenith
    // brightening only lowers it; the light thrown back inside comes on top)
    let vol = bake(&BoxBus::city());
    let (share, _) = open_share(&vol, Vec3::new(0.8, 0.0, 0.9), Vec3::Z);
    assert!((0.05..=0.25).contains(&share), "seat {share}");
}

#[test]
fn types_come_and_go_and_the_buffer_holds_only_the_live_ones() {
    // T017: twenty types, each with two vehicles; half of them leave
    let vol = Arc::new(bake(&BoxBus {
        seats: false,
        ..Default::default()
    }));
    let mut store = VehicleSkyStore::default();
    let mut recs = Vec::new();
    for key in 0..20u64 {
        let t = store.register(key, vol.clone());
        recs.push((
            key,
            store.add_record(t).unwrap(),
            store.add_record(t).unwrap(),
        ));
    }
    assert_eq!(store.counts(), (20, 40));
    store.pack_all(glam::DVec3::ZERO, Vec3::Z);
    for &(key, a, b) in recs.iter().filter(|r| r.0 % 2 == 0) {
        store.remove_record(a);
        assert!(
            store.type_of(key).is_some(),
            "a type stays while a vehicle uses it"
        );
        store.remove_record(b);
        assert!(
            store.type_of(key).is_none(),
            "a type goes with its last vehicle"
        );
    }
    assert_eq!(store.counts(), (10, 20));
    assert!(store.cells_dirty());
    let words = store.pack_all(glam::DVec3::ZERO, Vec3::Z);
    // the cells of the ten live types only, and records up to the last live one
    assert_eq!(words[2] as usize, 10 * vol.cells.len());
    // (record slots up to the last live one; a freed slot between reads as no volume)
    let live_max = recs
        .iter()
        .filter(|r| r.0 % 2 == 1)
        .map(|r| r.2)
        .max()
        .unwrap();
    assert_eq!(words[1], live_max + 1);
    assert_eq!(
        words.len(),
        words[0] as usize + (live_max as usize + 1) * 20
    );
    let freed = words[0] as usize + recs[0].1 as usize * 20;
    assert_eq!(words[freed + 12], 0, "a freed record has no grid");
    // a type that came back takes a free slot and its records still read their own cells
    let t = store.register(0, vol.clone());
    let rec = store.add_record(t).unwrap();
    let words = store.pack_all(glam::DVec3::ZERO, Vec3::Z);
    let r = words[0] as usize + rec as usize * 20;
    let off = words[r + 13] as usize;
    assert_eq!(&words[off..off + vol.cells.len()], &vol.cells[..]);
    assert_eq!(store.counts(), (11, 21));
}

#[test]
fn a_volume_reads_back_from_its_bytes_and_damaged_bytes_are_refused() {
    use omsi_render::{volume_from_bytes, volume_to_bytes, VolumeFileError};
    let vol = bake(&BoxBus {
        moving_parts: true,
        ..Default::default()
    });
    assert!(!vol.parts.is_empty());
    let bytes = volume_to_bytes(&vol, 42);
    assert_eq!(volume_from_bytes(&bytes, 42), Ok(vol.clone()));
    assert_eq!(
        volume_from_bytes(&bytes, 43),
        Err(VolumeFileError::OtherKey(42))
    );
    // one flipped bit anywhere, a cut-off end, or nothing at all: refused, no panic
    for at in [8, 20, bytes.len() / 2, bytes.len() - 1] {
        let mut bad = bytes.clone();
        bad[at] ^= 0x10;
        assert!(volume_from_bytes(&bad, 42).is_err(), "bit at {at}");
    }
    assert_eq!(
        volume_from_bytes(&bytes[..bytes.len() - 100], 42),
        Err(VolumeFileError::Damaged)
    );
    assert_eq!(volume_from_bytes(&[], 42), Err(VolumeFileError::NotAVolume));
    let mut other = bytes.clone();
    other[4] = 99;
    assert!(matches!(
        volume_from_bytes(&other, 42),
        Err(VolumeFileError::OtherVersion(_))
    ));
}

#[test]
fn an_open_door_lets_in_what_the_doorway_does_and_a_part_that_hides_no_sky_is_left_out() {
    let moving = bake(&BoxBus {
        moving_parts: true,
        ..Default::default()
    });
    let closed = bake(&BoxBus::default());
    let doorway = bake(&BoxBus {
        doorway: true,
        ..Default::default()
    });
    // the door lets in the most, then the sliding window; the hatch on the floor nothing
    assert_eq!(moving.parts, vec![1, 2], "{:?}", moving.parts);
    // by the door, on the aisle, at a standing passenger's chest
    let by_door = Vec3::new(0.6, 1.4, 1.3);
    let shut = cell_at(&moving, by_door);
    let open = cell_at(&doorway, by_door);
    // closed, the opaque leaf stops the sky the band's glass let in there
    assert!(shut.v < cell_at(&closed, by_door).v, "{shut:?}");
    assert!(shut.opened[0] > 0.05, "{shut:?}");
    // closed share plus the door's opening: the share with the leaf gone
    assert!(
        (shut.v + shut.opened[0] - open.v).abs() < 0.01,
        "shut {shut:?} doorway {open:?}"
    );
    // the far end of the saloon gains far less from the door
    let far = cell_at(&moving, Vec3::new(0.0, -3.2, 1.3));
    assert!(
        far.opened[0] < shut.opened[0] * 0.5,
        "far {far:?} near {shut:?}"
    );
    // the window, a pane that lets most through, gains only what its glass stopped
    assert!(
        shut.opened[1] > 0.0 && shut.opened[1] < shut.opened[0],
        "{shut:?}"
    );
}

#[test]
fn the_store_carries_each_records_opening() {
    let vol = Arc::new(bake(&BoxBus {
        moving_parts: true,
        ..Default::default()
    }));
    let mut store = VehicleSkyStore::default();
    let t = store.register(1, vol.clone());
    let a = store.add_record(t).unwrap();
    let b = store.add_record(t).unwrap();
    assert_eq!(store.parts(a), &[1, 2]);
    store.set_open(b, [1.0, 0.5, f32::NAN, 2.0]);
    let words = store.pack_all(glam::DVec3::ZERO, Vec3::Z);
    let r0 = words[0] as usize;
    assert_eq!(words[r0 + 19], 0, "a new record stands closed");
    assert_eq!(words[r0 + 20 + 19], 255 | 128 << 8 | 255 << 24);
}

#[test]
fn the_share_with_clear_panes_holds_what_the_glass_takes_off() {
    let dark = cell_at(
        &bake(&BoxBus {
            side: Panes::Glass {
                alpha: 0.8,
                tint: [0, 0, 0],
            },
            ..Default::default()
        }),
        SALOON,
    );
    let light = cell_at(&bake(&BoxBus::default()), SALOON);
    // the same body: the same share with the panes clear
    assert!(
        (dark.v_clear - light.v_clear).abs() < 0.01,
        "{dark:?} {light:?}"
    );
    assert!(
        dark.v < light.v && light.v < light.v_clear,
        "{dark:?} {light:?}"
    );
}
