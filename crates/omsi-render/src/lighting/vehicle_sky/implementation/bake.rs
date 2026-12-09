//! The bake (research R-2 to R-6): rays from every cell of a grid round the vehicle against
//! its blocking set, through the triangle tree; the glass they cross dims them by what each
//! pane lets through at the point they cross it, a cut-out slot stops them where its alpha
//! test passes. Cells inside a closed solid take their open neighbours' values; the faces of
//! the coupling planes lead into the neighbouring section; the inside's reflectance and the
//! sunlight its windows let in make the enclosure model of the light thrown back.

use crate::lighting::vehicle_sky::domain::{
    fibonacci, pack_cell, sun_direction, BakeError, BlockingSet, BounceModel, Cell, SkyVolume,
    SlotClass, CELL, MARGIN, MAX_CANDIDATES, MAX_CELLS, MAX_PARTS, MAX_REFLECTANCE, RAYS, SUN_DIRS,
};
use glam::{Quat, Vec2, Vec3};
use omsi_geometry::TriTree;
use rayon::prelude::*;

/// How far inside its coupling face a cell past it is traced from (m).
const JOINT_SIDE: f32 = 0.01;
/// Two panes closer than this along a ray are one pane modelled twice (its inner and outer
/// face): it dims the ray once.
const SAME_PANE: f32 = 0.002;
/// How far off a face its two sides are sampled, in cells (a cell away: the blend
/// between cells does not reach through the face).
const SIDE: f32 = 1.0;
/// A side at least this enclosed (glass counted closed) is the vehicle's inside.
const INSIDE_ENCLOSURE: f32 = 0.85;
/// Rounds of filling the cells inside solids from their neighbours.
const FILL_ROUNDS: usize = 24;
/// A moving part is kept only when opening it lets in at least this much sky, summed over
/// the inside cells (in cells' worth of open sky).
const MIN_PART_GAIN: f32 = 0.05;

/// What one ray met.
#[derive(Debug, Clone, Copy)]
struct Ray {
    /// The share of the sky it lets through (0 when stopped).
    transmission: f32,
    /// It crossed a pane.
    glass: bool,
    /// It left through a coupling face.
    joint: bool,
    /// Nothing opaque stops it: it would see the sky with every pane clear.
    open: bool,
    /// The nearest triangle that stops or dims it: (distance, triangle, seen from behind).
    nearest: Option<(f32, usize, bool)>,
    /// Per moving part (part number - 1), what the ray's transmission gains with that part
    /// out of the way, the others closed.
    gain: [f32; MAX_CANDIDATES],
}

/// What a ray crossed before the fixed geometry, if any, stopped it.
#[derive(Default)]
struct Crossed {
    /// Panes: (distance, transmission, part).
    panes: Vec<(f32, f32, u8)>,
    /// Bit `p` set: an opaque face of moving part `p` lies in the way.
    opaque_parts: u32,
}

impl Crossed {
    /// The transmission through the panes, leaving out those of part `skip` (0 skips none).
    fn through(&self, skip: u8) -> f32 {
        let mut transmission = 1.0;
        let mut last = f32::NEG_INFINITY;
        for &(t, tr, part) in &self.panes {
            if skip != 0 && part == skip {
                continue;
            }
            if t - last > SAME_PANE {
                transmission *= tr;
            }
            last = t;
        }
        transmission
    }
}

/// The raw values of a cell before packing.
#[derive(Debug, Clone, Copy, Default)]
struct Raw {
    v: f32,
    m: Vec3,
    z2: f32,
    enclosure: f32,
    /// Per moving part (part number - 1), what `v` gains with the part open.
    dv: [f32; MAX_CANDIDATES],
    /// The open share with every pane clear (and through the coupling faces).
    vo: f32,
    voj: f32,
    /// Through the coupling faces: the share, the mean direction and the zonal term,
    /// waiting for the neighbour's inside visibility.
    vj: f32,
    mj: Vec3,
    z2j: f32,
    solid: bool,
}

struct Tracer<'a> {
    set: &'a BlockingSet,
    tree: TriTree,
    /// The grid's box.
    lo: Vec3,
    hi: Vec3,
    /// The blocking geometry's box (the coupling faces' cross-section).
    body_lo: Vec3,
    body_hi: Vec3,
}

impl Tracer<'_> {
    fn uv(&self, k: usize, u: f32, v: f32) -> Vec2 {
        let ix = &self.set.mesh.indices[k..k + 3];
        let t = |i: usize| self.set.mesh.uvs[ix[i] as usize];
        t(0) * (1.0 - u - v) + t(1) * u + t(2) * v
    }

    fn normal(&self, k: usize, u: f32, v: f32) -> Vec3 {
        let ix = &self.set.mesh.indices[k..k + 3];
        let n = |i: usize| self.set.mesh.normals[ix[i] as usize];
        let s = n(0) * (1.0 - u - v) + n(1) * u + n(2) * v;
        if s.length_squared() > 1e-12 {
            return s.normalize();
        }
        self.face_normal(k)
    }

    fn face_normal(&self, k: usize) -> Vec3 {
        let ix = &self.set.mesh.indices[k..k + 3];
        let p = |i: usize| self.set.mesh.positions[ix[i] as usize];
        (p(1) - p(0)).cross(p(2) - p(0)).normalize_or_zero()
    }

    /// The share of light a pane at triangle `k` lets through at `uv`.
    fn pane_transmission(class: &SlotClass, uv: Vec2) -> f32 {
        let SlotClass::Glass {
            tint,
            alpha,
            colour,
        } = class
        else {
            return 1.0;
        };
        let a = (alpha.as_ref().map_or(1.0, |img| img.alpha(uv)) * colour[3]).clamp(0.0, 1.0);
        let t = tint.as_ref().map_or(Vec3::ZERO, |img| img.linear_rgb(uv))
            * Vec3::new(colour[0], colour[1], colour[2]);
        let lum = t
            .clamp(Vec3::ZERO, Vec3::ONE)
            .dot(Vec3::new(0.2126, 0.7152, 0.0722));
        (1.0 - a * (1.0 - lum)).clamp(0.0, 1.0)
    }

    /// Whether the slot of triangle `k` is glass.
    fn is_glass(&self, k: usize) -> bool {
        matches!(
            self.set.slots[self.set.tri_slot[k / 3] as usize].class,
            SlotClass::Glass { .. }
        )
    }

    /// How far a ray from `o` along `d` runs inside the grid.
    fn exit(&self, o: Vec3, d: Vec3) -> f32 {
        let mut far = f32::INFINITY;
        for a in 0..3 {
            if d[a].abs() > 1e-9 {
                let t = if d[a] > 0.0 {
                    (self.hi[a] - o[a]) / d[a]
                } else {
                    (self.lo[a] - o[a]) / d[a]
                };
                far = far.min(t);
            }
        }
        far.max(0.0)
    }

    /// Trace a ray. Opaque faces of moving parts do not stop it: it goes on to the fixed
    /// geometry so that what it gains with each part open is known.
    fn trace(&self, o: Vec3, d: Vec3, crossed: &mut Crossed) -> Ray {
        let t_max = self.exit(o, d);
        let mut stopped = false;
        let mut nearest: Option<(f32, usize, bool)> = None;
        crossed.panes.clear();
        crossed.opaque_parts = 0;
        self.tree
            .ray_hits(o, d, t_max, &self.set.mesh, |k, t, u, v| {
                let k = k as usize;
                let class = &self.set.slots[self.set.tri_slot[k / 3] as usize].class;
                let part = self.set.tri_part[k / 3];
                let uv = self.uv(k, u, v);
                let opaque = match class {
                    SlotClass::Solid => true,
                    SlotClass::CutOut { coverage } => {
                        coverage.as_ref().is_none_or(|img| img.alpha(uv) >= 0.5)
                    }
                    SlotClass::Glass { .. } => false,
                };
                if opaque {
                    if part == 0 {
                        stopped = true;
                    } else {
                        crossed.opaque_parts |= 1 << part;
                    }
                } else if matches!(class, SlotClass::Glass { .. }) {
                    crossed
                        .panes
                        .push((t, Self::pane_transmission(class, uv), part));
                } else {
                    // through the hole of a cut-out
                    return false;
                }
                if nearest.is_none_or(|n| t < n.0) {
                    nearest = Some((t, k, d.dot(self.normal(k, u, v)) > 0.0));
                }
                opaque && part == 0
            });
        let glass = !crossed.panes.is_empty();
        if stopped {
            return Ray {
                transmission: 0.0,
                glass,
                joint: false,
                open: false,
                nearest,
                gain: [0.0; MAX_CANDIDATES],
            };
        }
        crossed.panes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let transmission = if crossed.opaque_parts == 0 {
            crossed.through(0)
        } else {
            0.0
        };
        let mut gain = [0.0; MAX_CANDIDATES];
        let mut parts = crossed.opaque_parts;
        for &(_, _, p) in &crossed.panes {
            parts |= 1 << p;
        }
        parts &= !1;
        while parts != 0 {
            let p = parts.trailing_zeros() as u8;
            parts &= parts - 1;
            if crossed.opaque_parts & !(1 << p) == 0 {
                gain[p as usize - 1] = (crossed.through(p) - transmission).max(0.0);
            }
        }
        let joint = self.set.coupling.iter().any(|f| {
            if (f.front && d.y <= 1e-6) || (!f.front && d.y >= -1e-6) {
                return false;
            }
            let t = (f.y - o.y) / d.y;
            if t <= 0.0 || t > t_max {
                return false;
            }
            let p = o + d * t;
            p.x >= self.body_lo.x
                && p.x <= self.body_hi.x
                && p.z >= self.body_lo.z
                && p.z <= self.body_hi.z
        });
        Ray {
            transmission,
            glass,
            joint,
            open: crossed.opaque_parts == 0,
            nearest,
            gain,
        }
    }

    /// A cell past a coupling face (the bellows, the turntable reaching into the neighbour)
    /// is traced from the face: what lies past it is the neighbour's inside, not open air.
    fn this_side(&self, mut p: Vec3) -> Vec3 {
        let across = p.x >= self.body_lo.x
            && p.x <= self.body_hi.x
            && p.z >= self.body_lo.z
            && p.z <= self.body_hi.z;
        if across {
            for f in &self.set.coupling {
                if f.front {
                    p.y = p.y.min(f.y - JOINT_SIDE);
                } else {
                    p.y = p.y.max(f.y + JOINT_SIDE);
                }
            }
        }
        p
    }

    fn cell(&self, centre: Vec3, rot: Quat) -> Raw {
        let centre = self.this_side(centre);
        let mut crossed = Crossed::default();
        let mut raw = Raw::default();
        let (mut open_geo, mut back) = (0usize, 0usize);
        for r in 0..RAYS {
            let d = rot * fibonacci(r, RAYS);
            let ray = self.trace(centre, d, &mut crossed);
            if ray.nearest.is_some_and(|n| n.2) {
                back += 1;
            }
            if ray.open {
                if ray.joint {
                    raw.voj += 1.0;
                } else {
                    raw.vo += 1.0;
                }
            }
            if !ray.joint {
                for (dv, g) in raw.dv.iter_mut().zip(ray.gain) {
                    *dv += g;
                }
            }
            if ray.transmission <= 0.0 {
                continue;
            }
            let p2 = 1.5 * d.z * d.z - 0.5;
            if ray.joint {
                raw.vj += ray.transmission;
                raw.mj += d * ray.transmission;
                raw.z2j += p2 * ray.transmission;
            } else {
                raw.v += ray.transmission;
                raw.m += d * ray.transmission;
                raw.z2 += p2 * ray.transmission;
                if !ray.glass {
                    open_geo += 1;
                }
            }
        }
        let n = RAYS as f32;
        raw.v /= n;
        raw.m /= n;
        raw.z2 /= n;
        raw.vj /= n;
        raw.mj /= n;
        raw.z2j /= n;
        raw.vo /= n;
        raw.voj /= n;
        for dv in &mut raw.dv {
            *dv /= n;
        }
        raw.enclosure = 1.0 - open_geo as f32 / n;
        raw.solid = raw.v <= 0.0 && raw.vj <= 0.0 && back * 5 > RAYS * 3;
        raw
    }
}

/// A rotation drawn from cell `i`'s hash, so neighbouring cells do not share their ray
/// directions (no banding once the cells are blended).
fn cell_rotation(i: usize) -> Quat {
    let h = |s: u32| {
        let mut x = (i as u32).wrapping_mul(0x9E37_79B9) ^ s;
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^= x >> 16;
        x as f32 / u32::MAX as f32
    };
    // Shoemake's uniform random rotation
    let (u1, u2, u3) = (h(1), h(2), h(3));
    let tau = std::f32::consts::TAU;
    let (a, b) = ((1.0 - u1).sqrt(), u1.sqrt());
    Quat::from_xyzw(
        a * (tau * u2).sin(),
        a * (tau * u2).cos(),
        b * (tau * u3).sin(),
        b * (tau * u3).cos(),
    )
    .normalize()
}

/// The grid round the box `lo..hi` of the blocking geometry: its corner, cell and size.
pub fn grid_for(lo: Vec3, hi: Vec3) -> (Vec3, f32, [u32; 3]) {
    let (glo, ghi) = (lo - Vec3::splat(MARGIN), hi + Vec3::splat(MARGIN));
    let size = ghi - glo;
    let mut cell = CELL;
    loop {
        let dims = [0, 1, 2].map(|a| ((size[a] / cell).ceil() as u32).max(1));
        if dims.iter().map(|&d| d as usize).product::<usize>() <= MAX_CELLS
            && dims[0] < 2048
            && dims[1] < 2048
            && dims[2] < 1024
        {
            return (glo, cell, dims);
        }
        cell *= 1.05;
    }
}

/// Bake the volume of a blocking set (see the module documentation).
pub fn bake(set: &BlockingSet) -> Result<SkyVolume, BakeError> {
    if set.triangles() == 0 {
        return Err(BakeError::Empty);
    }
    let (lo, hi) = set.mesh.positions.iter().fold(
        (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
        |(a, b), p| (a.min(*p), b.max(*p)),
    );
    if !(lo.is_finite() && hi.is_finite()) || (hi - lo).max_element() > 1000.0 {
        return Err(BakeError::Degenerate);
    }
    let (origin, cell, dims) = grid_for(lo, hi);
    let tracer = Tracer {
        set,
        tree: TriTree::build(&set.mesh),
        lo: origin,
        hi: origin + Vec3::new(dims[0] as f32, dims[1] as f32, dims[2] as f32) * cell,
        body_lo: lo,
        body_hi: hi,
    };
    let [nx, ny, nz] = dims.map(|d| d as usize);
    let centre = |i: usize| {
        let (x, y, z) = (i % nx, (i / nx) % ny, i / (nx * ny));
        origin + (Vec3::new(x as f32, y as f32, z as f32) + Vec3::splat(0.5)) * cell
    };
    let mut raw: Vec<Raw> = (0..nx * ny * nz)
        .into_par_iter()
        .map(|i| tracer.cell(centre(i), cell_rotation(i)))
        .collect();
    fill_solids(&mut raw, dims);
    let grid = Grid {
        raw: &raw,
        origin,
        cell,
        dims,
    };
    let (inside, bounce_parts) = inside_faces(&tracer, &grid);
    // the neighbouring section's inside visibility stands in for what lies beyond a
    // coupling face; the section's own is taken for it: s = a + s b
    let s = if bounce_parts.area > 0.0 {
        let (a, b) = (
            bounce_parts.v / bounce_parts.area,
            bounce_parts.vj / bounce_parts.area,
        );
        (a / (1.0 - b).max(1e-3)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for r in raw.iter_mut() {
        r.v = (r.v + s * r.vj).min(1.0);
        r.vo = (r.vo + s * r.voj).clamp(r.v, 1.0);
        r.m += r.mj * s;
        r.z2 += r.z2j * s;
    }
    let bounce = BounceModel {
        rho: if bounce_parts.rho_area > 0.0 {
            (bounce_parts.rho / bounce_parts.rho_area).clamp(0.0, MAX_REFLECTANCE)
        } else {
            0.0
        },
        a_in: bounce_parts.area,
        sky_in: s,
        sun_in: sun_let_in(&tracer, &inside),
    };
    let parts = kept_parts(&raw);
    let cells = raw
        .iter()
        .flat_map(|r| {
            let mut opened = [0.0; MAX_PARTS];
            for (o, &p) in opened.iter_mut().zip(&parts) {
                *o = r.dv[p as usize - 1];
            }
            pack_cell(Cell {
                v: r.v,
                enclosure: r.enclosure,
                m: r.m,
                z2: r.z2,
                opened,
                v_clear: r.vo,
            })
        })
        .collect();
    Ok(SkyVolume {
        origin,
        cell,
        dims,
        cells,
        bounce,
        parts,
    })
}

/// The moving parts whose opening lets the most sky into the inside (at most `MAX_PARTS`,
/// those that let in at least `MIN_PART_GAIN`), the most first; ties to the lower number.
fn kept_parts(raw: &[Raw]) -> Vec<u8> {
    let mut total = [0.0f32; MAX_CANDIDATES];
    for r in raw.iter().filter(|r| r.enclosure >= INSIDE_ENCLOSURE) {
        for (t, dv) in total.iter_mut().zip(r.dv) {
            *t += dv;
        }
    }
    let mut order: Vec<usize> = (0..MAX_CANDIDATES)
        .filter(|&k| total[k] >= MIN_PART_GAIN)
        .collect();
    order.sort_by(|&a, &b| total[b].total_cmp(&total[a]).then(a.cmp(&b)));
    order.truncate(MAX_PARTS);
    order.into_iter().map(|k| k as u8 + 1).collect()
}

/// Cells inside a closed solid take the mean of their neighbours outside one, round by
/// round, so the blend between cells at a surface does not pull in the solid's darkness.
fn fill_solids(raw: &mut [Raw], dims: [u32; 3]) {
    let [nx, ny, nz] = dims.map(|d| d as i64);
    let idx = |x: i64, y: i64, z: i64| (x + nx * (y + ny * z)) as usize;
    for _ in 0..FILL_ROUNDS {
        let mut changed = Vec::new();
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let i = idx(x, y, z);
                    if !raw[i].solid {
                        continue;
                    }
                    let mut sum = Raw::default();
                    let mut n = 0.0;
                    for (dx, dy, dz) in [
                        (1, 0, 0),
                        (-1, 0, 0),
                        (0, 1, 0),
                        (0, -1, 0),
                        (0, 0, 1),
                        (0, 0, -1),
                    ] {
                        let (a, b, c) = (x + dx, y + dy, z + dz);
                        if a < 0 || b < 0 || c < 0 || a >= nx || b >= ny || c >= nz {
                            continue;
                        }
                        let o = raw[idx(a, b, c)];
                        if o.solid {
                            continue;
                        }
                        sum.v += o.v;
                        sum.m += o.m;
                        sum.z2 += o.z2;
                        sum.enclosure += o.enclosure;
                        sum.vj += o.vj;
                        sum.vo += o.vo;
                        sum.voj += o.voj;
                        sum.mj += o.mj;
                        sum.z2j += o.z2j;
                        for (s, o) in sum.dv.iter_mut().zip(o.dv) {
                            *s += o;
                        }
                        n += 1.0;
                    }
                    if n > 0.0 {
                        changed.push((
                            i,
                            Raw {
                                v: sum.v / n,
                                m: sum.m / n,
                                z2: sum.z2 / n,
                                enclosure: sum.enclosure / n,
                                vj: sum.vj / n,
                                vo: sum.vo / n,
                                voj: sum.voj / n,
                                mj: sum.mj / n,
                                z2j: sum.z2j / n,
                                dv: sum.dv.map(|s| s / n),
                                solid: false,
                            },
                        ));
                    }
                }
            }
        }
        if changed.is_empty() {
            break;
        }
        for (i, r) in changed {
            raw[i] = r;
        }
    }
}

/// The raw cells, looked up between their centres.
struct Grid<'a> {
    raw: &'a [Raw],
    origin: Vec3,
    cell: f32,
    dims: [u32; 3],
}

impl Grid<'_> {
    fn at(&self, p: Vec3) -> Raw {
        let g = (p - self.origin) / self.cell - Vec3::splat(0.5);
        let max = Vec3::new(
            self.dims[0] as f32 - 1.0,
            self.dims[1] as f32 - 1.0,
            self.dims[2] as f32 - 1.0,
        );
        let g = g.clamp(Vec3::ZERO, max);
        let b = g.floor();
        let f = g - b;
        let mut out = Raw::default();
        for c in 0..8 {
            let o = Vec3::new((c & 1) as f32, ((c >> 1) & 1) as f32, ((c >> 2) & 1) as f32);
            let q = (b + o).min(max);
            let w = (if o.x > 0.0 { f.x } else { 1.0 - f.x })
                * (if o.y > 0.0 { f.y } else { 1.0 - f.y })
                * (if o.z > 0.0 { f.z } else { 1.0 - f.z });
            let i = q.x as usize
                + self.dims[0] as usize * (q.y as usize + self.dims[1] as usize * q.z as usize);
            let r = self.raw[i];
            out.v += r.v * w;
            out.m += r.m * w;
            out.z2 += r.z2 * w;
            out.enclosure += r.enclosure * w;
            out.vj += r.vj * w;
            out.vo += r.vo * w;
            out.voj += r.voj * w;
            out.mj += r.mj * w;
            out.z2j += r.z2j * w;
            for (o, r) in out.dv.iter_mut().zip(r.dv) {
                *o += r * w;
            }
        }
        out
    }
}

/// Sums over the inside faces.
#[derive(Default)]
struct InsideSums {
    area: f32,
    /// Area times the sky visibility of the side facing the inside, and through the joints.
    v: f32,
    vj: f32,
    /// Area times reflectance, and the area whose reflectance is known.
    rho: f32,
    rho_area: f32,
}

/// Which triangles face the vehicle's inside (one side enclosed), and the sums over them.
fn inside_faces(tracer: &Tracer, grid: &Grid) -> (Vec<bool>, InsideSums) {
    let set = tracer.set;
    let mut sums = InsideSums::default();
    let mut inside = vec![false; set.triangles()];
    for (t, flag) in inside.iter_mut().enumerate() {
        let k = t * 3;
        let slot = &set.slots[set.tri_slot[t] as usize];
        if matches!(slot.class, SlotClass::Glass { .. }) {
            continue;
        }
        let ix = &set.mesh.indices[k..k + 3];
        let p = |i: usize| set.mesh.positions[ix[i] as usize];
        let cross = (p(1) - p(0)).cross(p(2) - p(0));
        let area = cross.length() * 0.5;
        let n = cross.normalize_or_zero();
        let c = (p(0) + p(1) + p(2)) / 3.0;
        let (a, b) = (
            grid.at(c + n * SIDE * grid.cell),
            grid.at(c - n * SIDE * grid.cell),
        );
        let side = if a.enclosure >= b.enclosure { a } else { b };
        if side.enclosure < INSIDE_ENCLOSURE {
            continue;
        }
        *flag = true;
        sums.area += area;
        sums.v += area * side.v;
        sums.vj += area * side.vj;
        if let Some(al) = slot.albedo {
            sums.rho += area * al.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            sums.rho_area += area;
        }
    }
    (inside, sums)
}

/// Per tabled sun direction, the sunlight the panes let in onto the inside per unit of sun
/// irradiance (m²): the panes' area seen from the sun times what they let through, where
/// the sun reaches the pane from outside and the light goes on to an inside face.
fn sun_let_in(tracer: &Tracer, inside: &[bool]) -> Vec<f32> {
    let set = tracer.set;
    let glass: Vec<usize> = (0..set.triangles())
        .filter(|&t| tracer.is_glass(t * 3))
        .collect();
    (0..SUN_DIRS)
        .into_par_iter()
        .map(|sk| {
            let s = sun_direction(sk);
            let mut crossed = Crossed::default();
            let mut sum = 0.0;
            for &t in &glass {
                let k = t * 3;
                let ix = &set.mesh.indices[k..k + 3];
                let p = |i: usize| set.mesh.positions[ix[i] as usize];
                let cross = (p(1) - p(0)).cross(p(2) - p(0));
                let area = cross.length() * 0.5;
                let facing = cross.normalize_or_zero().dot(s).abs();
                if facing < 1e-3 {
                    continue;
                }
                let n_samples = ((area / 0.05).ceil() as usize).clamp(1, 32);
                let class = &set.slots[set.tri_slot[t] as usize].class;
                for j in 0..n_samples {
                    // an R2 sequence folded into the triangle
                    let (mut u, mut v) = (
                        (0.5 + 0.754_877_7 * j as f32).fract(),
                        (0.5 + 0.569_840_3 * j as f32).fract(),
                    );
                    if u + v > 1.0 {
                        (u, v) = (1.0 - u, 1.0 - v);
                    }
                    let at = p(0) + (p(1) - p(0)) * u + (p(2) - p(0)) * v;
                    let out = tracer.trace(at + s * 0.005, s, &mut crossed);
                    if out.transmission < 1.0 || out.glass {
                        continue;
                    }
                    let inward = tracer.trace(at - s * 0.005, -s, &mut crossed);
                    let Some((_, hit, _)) = inward.nearest else {
                        continue;
                    };
                    if tracer.is_glass(hit) || !inside[hit / 3] {
                        continue;
                    }
                    let uv = tracer.uv(k, u, v);
                    sum += area / n_samples as f32 * facing * Tracer::pane_transmission(class, uv);
                }
            }
            sum
        })
        .collect()
}
