//! A storm's cells as the Enhanced sky draws them (spec 006): the cells that can be drawn,
//! grown as the sky grows them, packed into the sky's uniform two `vec4` a cell
//! (`sky_light.wgsl` `storm_cell`), and what they do to the light over the camera.

use crate::lighting::{storm_visibility, StormCellLight, StormLight};
use glam::{Vec2, Vec3};

/// At most this many cells reach the sky shader.
pub const STORM_CELLS: usize = 8;

/// How much of the sky's light on the scene a storm takes away where its cells' bases cover
/// all the sky (`StormCells::sky_light`): their dark undersides still give off some of it.
pub const STORM_SKY_DIM: f32 = 0.75;

/// One cell the sky can draw, in the renderer's frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DrawnCell {
    /// Its axis, m from the camera (world x and y).
    pub centre: Vec2,
    pub base_radius: f32,
    /// Its top, m over the render origin.
    pub top: f32,
    /// The anvil's radius, never below the base's.
    pub anvil_radius: f32,
    /// Downwind, a unit vector (zero when the weather gave none).
    pub lean: Vec2,
    /// How grown it is (0..1).
    pub strength: f32,
}

impl DrawnCell {
    /// `c` in the frame of a render origin `origin_z` m above the map's height zero, if the
    /// sky can draw it: grown at all, a base and a top, every number finite.
    fn of(c: &StormCellLight, origin_z: f64) -> Option<Self> {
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
        let drawable = numbers.iter().all(|v| v.is_finite())
            && c.strength > 0.0
            && c.base_radius > 1.0
            && c.top > 0.0;
        drawable.then(|| Self {
            centre: Vec2::from(c.centre),
            base_radius: c.base_radius,
            top: (c.top as f64 - origin_z) as f32,
            anvil_radius: c.anvil_radius.max(c.base_radius),
            lean: Vec2::from(c.lean).normalize_or_zero(),
            strength: c.strength.min(1.0),
        })
    }

    /// How grown it is drawn (0..1): a young cell is lower and narrower (`storm_cell` grows
    /// it the same way).
    fn growth(&self) -> f32 {
        let t = (self.strength / 0.7).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Its base's radius as drawn (m).
    fn grown_radius(&self) -> f32 {
        self.base_radius * (0.6 + 0.4 * self.growth())
    }

    /// How much of what lies behind it it covers (0..1): a young cell thinly, one far off
    /// once the haze has nearly taken its colour (`cell_sigma` thins it the same way).
    fn opacity(&self) -> f32 {
        let haze = (storm_visibility(self.centre.length()) / 0.3).clamp(0.0, 1.0);
        (self.strength / 0.3).clamp(0.0, 1.0) * haze
    }
}

/// The cells of a storm the sky draws this frame, nearest first: none when the storm is not
/// drawn, and none the sky could not draw (no strength, no size, a number not finite).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StormCells {
    cells: [DrawnCell; STORM_CELLS],
    count: usize,
}

impl StormCells {
    /// The cells of `storm` for a render origin `origin_z` m above the map's height zero.
    pub fn of(storm: Option<&StormLight>, origin_z: f64) -> Self {
        let mut out = Self::default();
        let cells = storm.filter(|s| s.drawn).map(StormLight::cells);
        for c in cells
            .unwrap_or_default()
            .iter()
            .filter_map(|c| DrawnCell::of(c, origin_z))
            .take(STORM_CELLS)
        {
            out.cells[out.count] = c;
            out.count += 1;
        }
        out
    }

    /// The cells, nearest first.
    pub fn as_slice(&self) -> &[DrawnCell] {
        &self.cells[..self.count]
    }

    /// The sky uniform's `storm` and `storm_info`: per cell `a` = centre x, y, base radius,
    /// top and `b` = anvil radius, lean x, y, strength; x how many cells, y `1 - sky_light`
    /// (how much of the sky's light on the scene they take away).
    pub fn uniform(&self, sky_light: f32) -> ([[f32; 4]; 2 * STORM_CELLS], [f32; 4]) {
        let mut packed = [[0.0; 4]; 2 * STORM_CELLS];
        for (pair, c) in packed.chunks_exact_mut(2).zip(self.as_slice()) {
            pair[0] = [c.centre.x, c.centre.y, c.base_radius, c.top];
            pair[1] = [c.anvil_radius, c.lean.x, c.lean.y, c.strength];
        }
        (packed, [self.count as f32, 1.0 - sky_light, 0.0, 0.0])
    }

    /// How grown each cell is, by its place (0 where there is none): what the shade map
    /// is drawn again for.
    pub fn strengths(&self) -> [f32; STORM_CELLS] {
        std::array::from_fn(|i| self.as_slice().get(i).map_or(0.0, |c| c.strength))
    }

    /// The share of the sky's light on a surface facing up that the cells' bases cover, seen
    /// from a camera `camera_z` m over the render origin under a layer base `base` m over it
    /// (0..1): each base a disc of its grown radius at the base's height (the view factor of
    /// a parallel disc, exact: the light a horizontal surface gets from it against the whole
    /// sky's), as opaque as the sky draws it; the bases' overlaps are not taken out. A camera
    /// above the base is taken 50 m under it.
    pub fn sky_cover(&self, camera_z: f32, base: f32) -> f32 {
        let h = (base - camera_z).max(50.0) as f64;
        let cover: f32 = self
            .as_slice()
            .iter()
            .map(|c| {
                let d = c.centre.length() as f64;
                disc_view_factor(h, d, c.grown_radius() as f64) * c.opacity()
            })
            .sum();
        cover.min(1.0)
    }

    /// How much of the sky's light on the scene is left under the cells (0..1).
    pub fn sky_light(&self, camera_z: f32, base: f32) -> f32 {
        storm_sky_light(self.sky_cover(camera_z, base))
    }

    /// How much of the sun gets through the cells on its way to the camera (0..1): their
    /// columns as the sky draws them (their heaps left out), for a camera `camera_z` m and a
    /// layer base `base` m over the render origin. The sun's glare and the exposure follow
    /// it, as they follow the heaps' shade over the camera; the anvils are left out.
    pub fn sun_transmittance(&self, sun: Vec3, camera_z: f32, base: f32) -> f32 {
        let s = sun.normalize_or_zero();
        let flat = s.truncate().length_squared();
        if s.z <= 0.0 || flat < 1e-8 {
            return 1.0;
        }
        let mut through = 1.0;
        for c in self.as_slice() {
            let radius = c.grown_radius() * 0.85;
            let top = base + (c.top - base).max(0.0) * (0.35 + 0.65 * c.growth()) * 0.95;
            // where the sun's ray passes nearest the cell's axis, kept between its base and top
            let t_lo = ((base - camera_z) / s.z).max(0.0);
            let t_hi = ((top - camera_z) / s.z).max(0.0);
            if t_hi <= t_lo {
                continue;
            }
            let t = (c.centre.dot(s.truncate()) / flat).clamp(t_lo, t_hi);
            let miss = (s.truncate() * t - c.centre).length();
            let edge = ((miss - 0.7 * radius) / (0.3 * radius)).clamp(0.0, 1.0);
            let cover = (1.0 - edge * edge * (3.0 - 2.0 * edge)) * c.opacity();
            through *= 1.0 - cover;
        }
        through
    }
}

/// What the sky cube shows of `storm`: whether its cells are drawn at all. The cube is drawn
/// afresh when this changes (the setting, or a storm that begins or ends), not when the cells
/// only move or grow.
pub fn storm_drawn(storm: Option<&StormLight>) -> bool {
    storm.is_some_and(|s| s.drawn)
}

/// How much of the sky's light on the scene is left under a storm whose cells' bases cover
/// `cover` of it (`StormCells::sky_cover`).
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
