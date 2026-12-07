//! What the sky light inside a vehicle is made of: the blocking set a vehicle type hands to
//! the bake, the volume the bake makes of it and the enclosure model of the light its inside
//! throws back.

use glam::{Mat4, Vec2, Vec3};
use omsi_geometry::MeshData;
use std::sync::Arc;

/// Changes whenever the bake's output for the same input changes (the disk cache's key).
pub const BAKE_VERSION: u32 = 4;
/// The side of a cell (m): seat rows, the space under the seats and the window band apart.
pub const CELL: f32 = 0.2;
/// How far the grid reaches past the vehicle's blocking geometry on every side (m).
pub const MARGIN: f32 = 0.5;
/// The most cells one volume may have; a bigger vehicle gets bigger cells.
pub const MAX_CELLS: usize = 65_536;
/// Rays cast from each cell.
pub const RAYS: usize = 96;
/// Sun directions the sunlight let in is tabled for (vehicle frame, the whole sphere).
pub const SUN_DIRS: usize = 64;
/// Moving parts (doors, windows) a volume keeps the opening of (four bytes of a word).
pub const MAX_PARTS: usize = 4;
/// Moving parts the bake weighs, keeping the `MAX_PARTS` that let the most sky in (part
/// numbers 1 to 31: one bit each of a word, 0 the fixed body).
pub const MAX_CANDIDATES: usize = 31;
/// The reflectance the enclosure model never goes past (a white box would bounce forever).
pub const MAX_REFLECTANCE: f32 = 0.9;

/// A small CPU copy of a texture: RGBA8, row-major, top-left origin, repeated outside 0..1
/// as a vehicle's textures are.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl SkyImage {
    /// The texel under `uv` (nearest, repeated); `[0, 0, 0, 1]` for an empty image.
    pub fn texel(&self, uv: Vec2) -> [u8; 4] {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 || self.rgba.len() < w * h * 4 {
            return [0, 0, 0, 255];
        }
        let fx = uv.x - uv.x.floor();
        let fy = uv.y - uv.y.floor();
        let x = ((fx * w as f32) as usize).min(w - 1);
        let y = ((fy * h as f32) as usize).min(h - 1);
        let k = (y * w + x) * 4;
        [
            self.rgba[k],
            self.rgba[k + 1],
            self.rgba[k + 2],
            self.rgba[k + 3],
        ]
    }

    /// The texel's alpha (0..1).
    pub fn alpha(&self, uv: Vec2) -> f32 {
        self.texel(uv)[3] as f32 / 255.0
    }

    /// The texel's colour, decoded from sRGB to linear.
    pub fn linear_rgb(&self, uv: Vec2) -> Vec3 {
        let t = self.texel(uv);
        Vec3::new(srgb(t[0]), srgb(t[1]), srgb(t[2]))
    }

    /// The mean of the texels' linear colours.
    pub fn mean_linear_rgb(&self) -> Vec3 {
        let n = (self.width as usize * self.height as usize).min(self.rgba.len() / 4);
        if n == 0 {
            return Vec3::ZERO;
        }
        let sum = self.rgba.chunks_exact(4).take(n).fold(Vec3::ZERO, |s, p| {
            s + Vec3::new(srgb(p[0]), srgb(p[1]), srgb(p[2]))
        });
        sum / n as f32
    }

    /// The image thinned to at most `side` texels a side, each texel the mean of the block
    /// it stands for.
    pub fn thinned(width: u32, height: u32, rgba: &[u8], side: u32) -> SkyImage {
        let (w, h) = (width.max(1) as usize, height.max(1) as usize);
        if rgba.len() < w * h * 4 {
            return SkyImage {
                width: 0,
                height: 0,
                rgba: Vec::new(),
            };
        }
        let (nw, nh) = (w.min(side as usize).max(1), h.min(side as usize).max(1));
        let mut out = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
            for x in 0..nw {
                let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
                let mut s = [0u32; 4];
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let k = (sy * w + sx) * 4;
                        for c in 0..4 {
                            s[c] += rgba[k + c] as u32;
                        }
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                let o = (y * nw + x) * 4;
                for c in 0..4 {
                    out[o + c] = (s[c] / n) as u8;
                }
            }
        }
        SkyImage {
            width: nw as u32,
            height: nh as u32,
            rgba: out,
        }
    }
}

fn srgb(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// How a material slot stops the sky, from how it casts the sun's shadow (`shadow_caster`).
#[derive(Debug, Clone, PartialEq)]
pub enum SlotClass {
    /// Blocks every ray.
    Solid,
    /// Blocks where the coverage alpha at the ray's hit is at least one half. Without an
    /// image (no texture, or one that could not be read) it blocks everywhere, as the shadow
    /// pass's fallback does.
    CutOut { coverage: Option<Arc<SkyImage>> },
    /// Lets through `1 - a (1 - lum(tint))` at the ray's hit: `a` the alpha image's alpha
    /// (1 without one) times the material's alpha, `tint` the tint image's colour (black
    /// without one, so an unreadable pane passes `1 - material alpha`) times the material's
    /// colour.
    Glass {
        tint: Option<Arc<SkyImage>>,
        alpha: Option<Arc<SkyImage>>,
        colour: [f32; 4],
    },
}

/// One material slot of a mesh, as the bake sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockingSlot {
    pub class: SlotClass,
    /// The slot's mean diffuse reflectance (linear rgb, texture mean times material colour);
    /// None when its texture could not be read: then it is left out of the reflectance
    /// average, never given a made-up value.
    pub albedo: Option<Vec3>,
}

/// A coupling face of an articulated section: the plane `y = y` of the vehicle frame,
/// open towards `+y` (`front`) or `-y`, through which the section sees into its neighbour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CouplingFace {
    pub y: f32,
    pub front: bool,
}

/// What blocks the sky round one vehicle type (one section of an articulated vehicle), in the
/// vehicle's frame at rest: the triangles of the slots that cast a sun shadow.
#[derive(Debug, Clone, Default)]
pub struct BlockingSet {
    pub(crate) mesh: MeshData,
    /// Per triangle, its slot in `slots`.
    pub(crate) tri_slot: Vec<u32>,
    /// Per triangle, the moving part it belongs to (0: none, else 1..=MAX_CANDIDATES).
    pub(crate) tri_part: Vec<u8>,
    pub(crate) slots: Vec<BlockingSlot>,
    pub(crate) coupling: Vec<CouplingFace>,
}

impl BlockingSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a mesh placed by `transform` (vehicle frame); `slots[k]` is how its material slot
    /// `k` blocks, None for a slot that casts nothing. Triangles with a coordinate that is no
    /// number, or of no area, are left out.
    pub fn add_mesh(&mut self, mesh: &MeshData, transform: Mat4, slots: &[Option<BlockingSlot>]) {
        self.add_moving_mesh(mesh, transform, slots, 0);
    }

    /// The same, for a mesh of moving part `part` (1..=`MAX_CANDIDATES`; 0 none: a part out
    /// of that range stays where it is): placed as it stands closed, and the bake weighs how
    /// much more sky the inside sees with the part out of the way.
    pub fn add_moving_mesh(
        &mut self,
        mesh: &MeshData,
        transform: Mat4,
        slots: &[Option<BlockingSlot>],
        part: u8,
    ) {
        let part = if (part as usize) <= MAX_CANDIDATES {
            part
        } else {
            0
        };
        let normal_xf = transform.inverse().transpose();
        let mut slot_index: Vec<Option<u32>> = Vec::with_capacity(slots.len());
        for s in slots {
            slot_index.push(s.as_ref().map(|s| {
                self.slots.push(s.clone());
                self.slots.len() as u32 - 1
            }));
        }
        let range_first = self.mesh.indices.len() as u32;
        for &(first, count, slot) in &mesh.ranges {
            let Some(Some(si)) = slot_index.get(slot as usize).copied() else {
                continue;
            };
            let start = first as usize;
            let end = start.saturating_add(count as usize).min(mesh.indices.len());
            for tri in mesh
                .indices
                .get(start..end)
                .unwrap_or_default()
                .chunks_exact(3)
            {
                let Some(p) = tri
                    .iter()
                    .map(|&i| {
                        mesh.positions
                            .get(i as usize)
                            .map(|p| transform.transform_point3(*p))
                    })
                    .collect::<Option<Vec<Vec3>>>()
                else {
                    continue;
                };
                if !p.iter().all(|v| v.is_finite())
                    || (p[1] - p[0]).cross(p[2] - p[0]).length_squared() < 1e-12
                {
                    continue;
                }
                for (k, &i) in tri.iter().enumerate() {
                    let n = mesh
                        .normals
                        .get(i as usize)
                        .map(|n| normal_xf.transform_vector3(*n).normalize_or_zero())
                        .unwrap_or(Vec3::ZERO);
                    let uv = mesh.uvs.get(i as usize).copied().unwrap_or(Vec2::ZERO);
                    self.mesh.indices.push(self.mesh.positions.len() as u32);
                    self.mesh.positions.push(p[k]);
                    self.mesh.normals.push(n);
                    self.mesh.uvs.push(uv);
                }
                self.tri_slot.push(si);
                self.tri_part.push(part);
            }
        }
        let end = self.mesh.indices.len() as u32;
        if end > range_first {
            self.mesh.ranges.push((range_first, end - range_first, 0));
        }
    }

    /// The section is coupled to another at this face.
    pub fn add_coupling(&mut self, face: CouplingFace) {
        self.coupling.push(face);
    }

    /// Triangles in the set.
    pub fn triangles(&self) -> usize {
        self.tri_slot.len()
    }
}

/// The light a vehicle's inside throws back, per type (research R-6).
#[derive(Debug, Clone, PartialEq)]
pub struct BounceModel {
    /// Mean diffuse reflectance of the inside surfaces, 0..MAX_REFLECTANCE.
    pub rho: f32,
    /// Area of the inside surfaces (m²).
    pub a_in: f32,
    /// Mean sky visibility of the inside surfaces.
    pub sky_in: f32,
    /// Per sun direction (`sun_direction(k)`, vehicle frame), the sunlight let in per unit
    /// of sun irradiance (m²).
    pub sun_in: Vec<f32>,
}

impl BounceModel {
    /// No inside at all: nothing thrown back.
    pub fn none() -> Self {
        BounceModel {
            rho: 0.0,
            a_in: 0.0,
            sky_in: 0.0,
            sun_in: vec![0.0; SUN_DIRS],
        }
    }

    /// `rho / (1 - rho)`, the interreflection gain of the enclosure.
    pub fn gain(&self) -> f32 {
        let r = self.rho.clamp(0.0, MAX_REFLECTANCE);
        r / (1.0 - r)
    }

    /// The irradiance thrown back on the inside per unit of sun irradiance, the sun coming
    /// from `sun` (vehicle frame, unit), and per unit of mean sky irradiance.
    pub fn coefficients(&self, sun: Vec3) -> (f32, f32) {
        if self.a_in <= 1e-6 {
            return (0.0, 0.0);
        }
        // the four nearest tabled directions, weighted by how near they are
        let mut best = [(f32::MIN, 0usize); 4];
        for k in 0..self.sun_in.len() {
            let d = sun_direction(k).dot(sun);
            if d > best[3].0 {
                best[3] = (d, k);
                best.sort_by(|a, b| b.0.total_cmp(&a.0));
            }
        }
        let (mut g, mut w) = (0.0, 0.0);
        for (d, k) in best {
            if d <= f32::MIN {
                continue;
            }
            let wk = (24.0 * (d - 1.0)).exp().max(1e-12);
            g += wk * self.sun_in[k];
            w += wk;
        }
        let g = if w > 0.0 { g / w } else { 0.0 };
        (self.gain() * g / self.a_in, self.gain() * self.sky_in)
    }
}

/// Tabled sun direction `k` of `SUN_DIRS` (a spherical Fibonacci set).
pub fn sun_direction(k: usize) -> Vec3 {
    fibonacci(k, SUN_DIRS)
}

/// Point `i` of `n` of a spherical Fibonacci set (unit vectors spread evenly).
pub fn fibonacci(i: usize, n: usize) -> Vec3 {
    let golden = std::f32::consts::PI * (3.0 - 5.0f32.sqrt());
    let z = 1.0 - (2.0 * i as f32 + 1.0) / n as f32;
    let r = (1.0 - z * z).max(0.0).sqrt();
    let phi = golden * i as f32;
    Vec3::new(r * phi.cos(), r * phi.sin(), z)
}

/// The baked sky visibility round one vehicle type (research R-1, R-2).
#[derive(Debug, Clone, PartialEq)]
pub struct SkyVolume {
    /// Corner of the grid (vehicle frame).
    pub origin: Vec3,
    /// Side of a cell (m).
    pub cell: f32,
    pub dims: [u32; 3],
    /// [`CELL_WORDS`] packed words per cell (`pack_cell`), x fastest, then y, then z.
    pub cells: Vec<u32>,
    pub bounce: BounceModel,
    /// The moving parts the cells hold the opening of, in the order of `Cell::opened`: the
    /// part numbers given to `BlockingSet::add_moving_mesh`.
    pub parts: Vec<u8>,
}

/// One cell's values: `v` the share of directions open to the sky (glass counting by what
/// it lets through), `enclosure` the share closed when glass counts as closed, `m` the mean
/// of the open directions (`(1/4π) ∫ open ω dω`, length at most one half) and `z2` the mean
/// of the open share times the second Legendre polynomial of the direction's height
/// (`(1/4π) ∫ open P2(ω.z) dω`, -0.5 to 1).
///
/// `v`, `m` and `z2` are the open share projected on the first spherical harmonics plus the
/// zonal one of the second band round the vehicle's up axis: a face of normal `n` sees
/// `v + 2 m·n + 5/4 z2 P2(n.z)` of the sky. Without `z2` a window band round the inside
/// reads up to half as bright again on a face looking up. `opened[k]` is what `v` gains
/// with the volume's moving part `k` open (out of the way). `v_clear` is `v` with every pane
/// clear: `v / v_clear` is how much the glass dims the sky there, which the shader keeps
/// whole while it shows the rest of the darkening at its strength.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cell {
    pub v: f32,
    pub enclosure: f32,
    pub m: Vec3,
    pub z2: f32,
    pub opened: [f32; MAX_PARTS],
    pub v_clear: f32,
}

/// Packed words per cell.
pub const CELL_WORDS: usize = 4;
/// Bits of `m`'s components in a packed cell.
const M_BITS: u32 = 10;
const M_MAX: f32 = ((1 << (M_BITS - 1)) - 1) as f32;
/// Bits of `v`, `enclosure` and `z2`.
const V_MAX: f32 = 4095.0;
const E_MAX: f32 = 255.0;
const Z2_MAX: f32 = 4095.0;

/// A cell as four words: the first `v` in bits 0-11, `enclosure` in 12-19 and `z2` in 20-31
/// (-0.5 to 1); the second `m.x`, `m.y`, `m.z` in 10 bits each (signed, ±0.5 as ±511); the
/// third `opened` in 8 bits each, part 0 lowest; the fourth `v_clear` in bits 0-11.
pub fn pack_cell(c: Cell) -> [u32; CELL_WORDS] {
    let v = (c.v.clamp(0.0, 1.0) * V_MAX).round() as u32;
    let e = (c.enclosure.clamp(0.0, 1.0) * E_MAX).round() as u32;
    let z = ((c.z2.clamp(-0.5, 1.0) + 0.5) / 1.5 * Z2_MAX).round() as u32;
    let q = |x: f32| ((x.clamp(-0.5, 0.5) * 2.0 * M_MAX).round() + M_MAX) as u32;
    [
        v | e << 12 | z << 20,
        q(c.m.x) | q(c.m.y) << M_BITS | q(c.m.z) << (2 * M_BITS),
        c.opened
            .iter()
            .enumerate()
            .map(|(k, o)| ((o.clamp(0.0, 1.0) * 255.0).round() as u32) << (8 * k))
            .sum(),
        (c.v_clear.clamp(0.0, 1.0) * V_MAX).round() as u32,
    ]
}

/// The inverse of [`pack_cell`] (to its resolution; the shader's decoding, for the tests).
#[cfg(feature = "test-support")]
pub fn unpack_cell(w: [u32; CELL_WORDS]) -> Cell {
    let mask = (1 << M_BITS) - 1;
    let dq = |s: u32| (((w[1] >> s) & mask) as f32 - M_MAX) / (2.0 * M_MAX);
    Cell {
        v: (w[0] & 4095) as f32 / V_MAX,
        enclosure: ((w[0] >> 12) & 255) as f32 / E_MAX,
        m: Vec3::new(dq(0), dq(M_BITS), dq(2 * M_BITS)),
        z2: (w[0] >> 20) as f32 / Z2_MAX * 1.5 - 0.5,
        opened: std::array::from_fn(|k| ((w[2] >> (8 * k)) & 255) as f32 / 255.0),
        v_clear: (w[3] & 4095) as f32 / V_MAX,
    }
}

/// Why a type has no volume (logged once, the vehicle is drawn without one).
#[derive(Debug, Clone, PartialEq)]
pub enum BakeError {
    /// Nothing in the type casts a shadow.
    Empty,
    /// The blocking geometry has no finite extent.
    Degenerate,
}

impl std::fmt::Display for BakeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BakeError::Empty => write!(f, "nothing in the vehicle casts a shadow"),
            BakeError::Degenerate => write!(f, "the vehicle's geometry has no finite extent"),
        }
    }
}
