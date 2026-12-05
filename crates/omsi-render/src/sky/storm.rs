//! A storm's cells as the Enhanced sky draws them (spec 006): packed into the sky's uniform,
//! two `vec4` a cell (`sky_light.wgsl` `storm_cell`).

use crate::lighting::{storm_visibility, StormCellLight, StormLight};
use glam::Vec3;

/// At most this many cells reach the sky shader.
pub const STORM_CELLS: usize = 8;

/// The cells of `storm` in the sky uniform's layout, for a render origin `origin_z` m above the
/// map's height zero: per cell `a` = centre x, y (m from the camera), base radius, top (m over
/// the render origin) and `b` = anvil radius, lean x, y, strength; and how many there are
/// (none when the storm is not drawn). Cells that could not be drawn (no strength, no size,
/// a number that is not finite) are left out, so the shader never sees one.
pub fn storm_uniform(
    storm: Option<&StormLight>,
    origin_z: f64,
) -> ([[f32; 4]; 2 * STORM_CELLS], [f32; 4]) {
    let mut cells = [[0.0; 4]; 2 * STORM_CELLS];
    let mut n = 0;
    for c in storm
        .filter(|s| s.drawn)
        .map(StormLight::cells)
        .unwrap_or_default()
        .iter()
        .filter(|c| drawable(c))
        .take(STORM_CELLS)
    {
        let top = (c.top as f64 - origin_z) as f32;
        let lean = glam::Vec2::from(c.lean).normalize_or_zero();
        cells[2 * n] = [c.centre[0], c.centre[1], c.base_radius, top];
        cells[2 * n + 1] = [
            c.anvil_radius.max(c.base_radius),
            lean.x,
            lean.y,
            c.strength.min(1.0),
        ];
        n += 1;
    }
    (cells, [n as f32, 0.0, 0.0, 0.0])
}

/// Whether the sky can draw `c`: grown at all, a base and a top, every number finite.
fn drawable(c: &StormCellLight) -> bool {
    let numbers = [
        c.centre[0],
        c.centre[1],
        c.base_radius,
        c.top,
        c.anvil_radius,
        c.lean[0],
        c.lean[1],
        c.strength,
    ];
    numbers.iter().all(|v| v.is_finite()) && c.strength > 0.0 && c.base_radius > 1.0 && c.top > 0.0
}

/// What the sky cube shows of `storm`: whether its cells are drawn at all. The cube is drawn
/// afresh when this changes (the setting, or a storm that begins or ends), not when the cells
/// only move or grow.
pub fn storm_drawn(storm: Option<&StormLight>) -> bool {
    storm.is_some_and(|s| s.drawn)
}

/// How grown a cell of strength `s` is drawn (0..1): a young cell is lower and narrower
/// (`sky_light.wgsl` `storm_cell`, which grows it the same way).
fn growth(s: f32) -> f32 {
    let t = (s / 0.7).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of the sky's light on the scene a storm takes away where its cells' bases cover
/// all the sky (`storm_sky_light`): their dark undersides still give off some of it.
pub const STORM_SKY_DIM: f32 = 0.75;

/// The share of the sky's light on a surface facing up that a storm's cells' bases cover,
/// seen from a camera `camera_z` m over the render origin under a layer base `base` m over it
/// (0..1): each base a disc of its grown radius at the base's height (the view factor of a
/// parallel disc, exact: the light a horizontal surface gets from it against the whole sky's),
/// thinned as the sky thins a young cell or one in the haze; the bases' overlaps are not
/// taken out. A camera above the base is taken 50 m under it.
pub fn storm_sky_cover(storm: Option<&StormLight>, camera_z: f32, base: f32) -> f32 {
    let (cells, info) = storm_uniform(storm, 0.0);
    let h = (base - camera_z).max(50.0) as f64;
    let mut cover = 0.0;
    for cell in cells.chunks(2).take(info[0] as usize) {
        let (a, b) = (cell[0], cell[1]);
        let d = glam::Vec2::new(a[0], a[1]).length();
        let r = (a[2] * (0.6 + 0.4 * growth(b[3]))) as f64;
        let seen = (b[3] / 0.3).clamp(0.0, 1.0) * haze_cover(storm_visibility(d));
        cover += disc_view_factor(h, d as f64, r) * seen;
    }
    cover.min(1.0)
}

/// How much of the sky's light on the scene is left under `cover` (`storm_sky_cover`).
pub fn storm_sky_light(cover: f32) -> f32 {
    1.0 - STORM_SKY_DIM * cover.clamp(0.0, 1.0)
}

/// The view factor from a small horizontal surface to a horizontal disc of radius `r`, `h`
/// over it and `d` off to the side (all m): the share of the light from the whole sky above
/// that would come from the disc's part of it.
fn disc_view_factor(h: f64, d: f64, r: f64) -> f32 {
    let (h2, d2, r2) = (h * h, d * d, r * r);
    let root = ((h2 + d2 + r2).powi(2) - 4.0 * r2 * d2).max(1e-9).sqrt();
    (0.5 * (1.0 - (h2 + d2 - r2) / root)).clamp(0.0, 1.0) as f32
}

/// How much a cell `visibility` out of the haze (`storm_visibility`) still covers what lies
/// behind it: all of it until the haze has nearly taken its colour (`sky_light.wgsl`
/// `cell_haze`, which thins it the same way).
fn haze_cover(visibility: f32) -> f32 {
    (visibility / 0.3).clamp(0.0, 1.0)
}

/// How much of the sun gets through a storm's cells on its way to the camera (0..1): the
/// cells' columns as the sky draws them (`storm_uniform`'s cells, their heaps left out), for a
/// camera `camera_z` m and a layer base `base` m over the render origin, which stands
/// `origin_z` m above the map's height zero. The sun's glare and the exposure follow it, as
/// they follow the heaps' shade over the camera; the anvils are left out.
pub fn storm_sun_transmittance(
    storm: Option<&StormLight>,
    sun: Vec3,
    camera_z: f32,
    base: f32,
    origin_z: f64,
) -> f32 {
    let (cells, info) = storm_uniform(storm, origin_z);
    let s = sun.normalize_or_zero();
    let flat = s.truncate().length_squared();
    if s.z <= 0.0 || flat < 1e-8 {
        return 1.0;
    }
    let mut through = 1.0;
    for cell in cells.chunks(2).take(info[0] as usize) {
        let (a, b) = (cell[0], cell[1]);
        let g = growth(b[3]);
        let radius = a[2] * (0.6 + 0.4 * g) * 0.85;
        let top = base + (a[3] - base).max(0.0) * (0.35 + 0.65 * g) * 0.95;
        // where the sun's ray passes nearest the cell's axis, kept between its base and top
        let centre = glam::Vec2::new(a[0], a[1]);
        let t_lo = ((base - camera_z) / s.z).max(0.0);
        let t_hi = ((top - camera_z) / s.z).max(0.0);
        if t_hi <= t_lo {
            continue;
        }
        let t = (centre.dot(s.truncate()) / flat).clamp(t_lo, t_hi);
        let miss = (s.truncate() * t - centre).length();
        let edge = ((miss - 0.7 * radius) / (0.3 * radius)).clamp(0.0, 1.0);
        let cover = (1.0 - edge * edge * (3.0 - 2.0 * edge))
            * (b[3] / 0.3).clamp(0.0, 1.0)
            * haze_cover(storm_visibility(centre.length()));
        through *= 1.0 - cover;
    }
    through
}
