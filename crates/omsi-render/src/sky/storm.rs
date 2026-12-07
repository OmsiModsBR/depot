//! A storm's cells as the Enhanced sky draws them (spec 006): the cells that can be drawn,
//! grown as the sky grows them, packed into the sky's uniform two `vec4` a cell
//! (`sky_light.wgsl` `storm_cell`), and what they do to the light over the camera.

use crate::lighting::{storm_visibility, StormCellLight, StormLight};
use crate::sky::air::{shape_sample, SHAPE_CPU};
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
    /// (how much of the sky's light on the scene they take away), z `bolt_points` (how many
    /// points of the flash's bolt the sky draws, `FlashUniform::points`).
    pub fn uniform(
        &self,
        sky_light: f32,
        bolt_points: usize,
    ) -> ([[f32; 4]; 2 * STORM_CELLS], [f32; 4]) {
        let mut packed = [[0.0; 4]; 2 * STORM_CELLS];
        for (pair, c) in packed.chunks_exact_mut(2).zip(self.as_slice()) {
            pair[0] = [c.centre.x, c.centre.y, c.base_radius, c.top];
            pair[1] = [c.anvil_radius, c.lean.x, c.lean.y, c.strength];
        }
        (
            packed,
            [self.count as f32, 1.0 - sky_light, bolt_points as f32, 0.0],
        )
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

    /// How much of the sun gets through the cells on its way to the camera (0..1): the cells
    /// as the sky draws them (`cell_sigma`: the column narrowing upwards, the anvil spread
    /// out downwind, the lobed outline from the shape map's copy `shape`), their heaps and
    /// billows taken at their mean, so an edge is softened by as much as they push it, for a
    /// camera `camera_z` m and a layer base `base` m over the render origin. The sun's glare
    /// and the exposure follow it, as they follow the heaps' shade over the camera: the sun
    /// is hidden where the sky shows a cell in front of it, its anvil and its lobes included.
    pub fn sun_transmittance(&self, sun: Vec3, camera_z: f32, base: f32, shape: &[u8]) -> f32 {
        let s = sun.normalize_or_zero();
        let flat = s.truncate();
        if s.z <= 0.0 || flat.length_squared() < 1e-8 {
            return 1.0;
        }
        let shape = (shape.len() >= SHAPE_CPU * SHAPE_CPU * 4).then_some(shape);
        let mut through = 1.0;
        for (i, c) in self.as_slice().iter().enumerate() {
            through *= (-c.depth_along(i, s, camera_z, base, shape)).exp();
            if through < 1e-4 {
                return 0.0;
            }
        }
        through
    }
}

/// The sky shader's cell (sky_light.wgsl): its extinction (1/m), its lobes' period and
/// depth, its heaps' period and how far they and the billows push its edge, the width of
/// its soft edge (all m).
const CELL_SIGMA: f32 = 0.02;
const CELL_LOBE_PERIOD: f32 = 36_000.0;
const CELL_LOBE_DEPTH: f32 = 0.3;
const CELL_HEAP_PERIOD: f32 = 6500.0;
const CELL_HEAPS: f32 = 1100.0 + 450.0;
const CELL_EDGE: f32 = 350.0;
/// Steps along the sun's way through one cell.
const SUN_STEPS: usize = 32;

impl DrawnCell {
    /// Its top as drawn (m over the render origin, over a base `base`).
    fn drawn_top(&self, base: f32) -> f32 {
        base + (self.top - base).max(0.0) * (0.35 + 0.65 * self.growth())
    }

    /// The radius of its column and of its cloud (the anvil's, higher up) at height fraction
    /// `h`, and where that cloud's centre stands (`cell_radius`, `cell_centre`).
    fn outline(&self, h: f32) -> (f32, f32, Vec2) {
        let r = self.grown_radius();
        let anvil_r = r * 0.75 + (self.anvil_radius.max(r * 0.75) - r * 0.75) * self.growth();
        let rc = r * (1.0 - 0.25 * smooth(0.25, 0.75, h));
        let ry = rc + (anvil_r - rc) * smooth(0.8, 0.92, h);
        (rc, ry, self.centre + self.lean * (ry - rc) * 0.8)
    }

    /// The optical depth of cell `i` (its place, which keys its lobes) along the sun's way
    /// `s` from a camera `camera_z` m up, under a layer base `base`.
    fn depth_along(
        &self,
        i: usize,
        s: Vec3,
        camera_z: f32,
        base: f32,
        shape: Option<&[u8]>,
    ) -> f32 {
        let top = self.drawn_top(base);
        if top <= base + 100.0 {
            return 0.0;
        }
        let t_lo = ((base - camera_z) / s.z).max(0.0);
        let t_hi = ((top - camera_z) / s.z).max(0.0);
        // (and only where the way passes within the cell's reach of its axis)
        let reach = self.outline(1.0).1.max(self.grown_radius()) * (1.0 + CELL_LOBE_DEPTH)
            + CELL_HEAPS
            + self.lean.length() * self.anvil_radius;
        let flat = s.truncate();
        let a = flat.length_squared();
        let b = flat.dot(-self.centre);
        let disc = b * b - a * (self.centre.length_squared() - reach * reach);
        if disc <= 0.0 {
            return 0.0;
        }
        let root = disc.sqrt();
        let (t0, t1) = (((-b - root) / a).max(t_lo), ((-b + root) / a).min(t_hi));
        if t1 <= t0 {
            return 0.0;
        }
        let key = Vec2::new(i as f32 * 0.37, i as f32 * 0.61) * CELL_HEAP_PERIOD;
        let fade = smooth(0.0, 0.3, self.strength) * self.opacity_haze();
        let ds = (t1 - t0) / SUN_STEPS as f32;
        let mut od = 0.0;
        for k in 0..SUN_STEPS {
            let t = t0 + (k as f32 + 0.5) * ds;
            let p = flat * t;
            let z = camera_z + s.z * t;
            let h = (z - base) / (top - base);
            let (rc, ry, centre) = self.outline(h);
            let from_axis = (p - centre).length();
            let anvil = smooth(0.8, 0.92, h);
            let crown = 1.0 - smooth(0.25, 0.6, (p - self.centre).length() / self.grown_radius());
            let cap = 0.95 + 0.05 * crown;
            if h >= cap {
                continue;
            }
            let lobe = shape.map_or(0.31, |m| {
                let w = (p - self.centre + key) / CELL_LOBE_PERIOD;
                shape_sample(m, w.x, w.y)[2]
            });
            let edge = ry * (1.0 + (lobe - 0.31) * 2.5 * CELL_LOBE_DEPTH) - from_axis;
            // (the heaps and billows push the edge out and in by up to `CELL_HEAPS`: their
            // mean edge, softened by that much)
            let soft = CELL_EDGE + CELL_HEAPS * (1.0 - 0.7 * anvil);
            let mut m = smooth(-0.5 * soft, 0.5 * soft, edge);
            m *= ((z - base) / 150.0).clamp(0.0, 1.0)
                * (1.0 - ((h - cap + 0.03) / 0.03).clamp(0.0, 1.0));
            m *= 1.0 - 0.8 * anvil * ((from_axis - rc) / (ry - rc).max(1.0)).clamp(0.0, 1.0);
            od += m * CELL_SIGMA * fade * ds;
        }
        od
    }

    /// How much of it stands out of the haze (`cell_sigma`'s `vis` term).
    fn opacity_haze(&self) -> f32 {
        (storm_visibility(self.centre.length()) / 0.3).clamp(0.0, 1.0)
    }
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
