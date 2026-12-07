//! The volumes on the GPU (research R-7, R-8): one storage buffer of words with every
//! registered type's cells and one record per vehicle using them, and the record each draw
//! entry belongs to (a second, per-entry table beside the instances' parameters, which stay
//! as Vanilla+ reads them).
//!
//! Buffer layout (32-bit words):
//!
//! ```text
//! [0] records' offset R0   [1] record count   [2] cell words   [3] 0
//! [4 .. 4 + cell words]    the types' cells, `CELL_WORDS` words each (`pack_cell`), x fastest
//! [R0 .. R0 + 20 n]        records, 20 words each:
//!                            0..11  world (render-origin relative) to grid coordinates:
//!                                   three rows of (x, y, z, w), f32 bits; a cell's centre
//!                                   lies at its index + 0.5
//!                            12     dims: x | y << 11 | z << 22 (0 for a free record)
//!                            13     the first cell's word
//!                            14     light thrown back per unit of sun irradiance (f32)
//!                            15     light thrown back per unit of mean sky irradiance (f32)
//!                            16..18 where the sun on the vehicle is looked up: above its
//!                                   roof (render-origin relative, f32)
//!                            19     how far each of the volume's moving parts stands open,
//!                                   8 bits each (0..255), part 0 lowest
//! ```

use crate::lighting::vehicle_sky::domain::{SkyVolume, MARGIN, MAX_PARTS};
use glam::{DVec3, Mat4, Vec3};
use std::sync::Arc;

/// Words of a record.
pub const RECORD_WORDS: usize = 20;
/// Words before the cells.
pub const HEADER_WORDS: usize = 4;
/// "No record" in the per-entry table.
pub const NO_RECORD: u32 = u32::MAX;
/// How strongly a vehicle's inside is shown darkened, as a power of the baked share (header
/// word 3): 0.15, about a seventh of its stops. At the full share a seat in a city bus under
/// an overcast sky stood at an eighth of the street's light, the bus as if under a closed roof
/// by day, and at half its stops the inside still looked far darker than photographs of real
/// buses in the game (Zane, 2026-12-07, who found 0.15 matched them); the eye in a saloon is
/// adapted to it, not to the street outside (`OMSI_VEHICLE_SKY_STRENGTH`).
pub const DARKENING: f32 = 0.15;

/// The strength the shaders show the volumes at.
fn darkening() -> f32 {
    crate::gpu::debug()
        .vehicle_sky_strength
        .map_or(DARKENING, |k| k.clamp(0.0, 1.0))
}

/// A registered volume and the records using it.
struct TypeSlot {
    key: u64,
    volume: Arc<SkyVolume>,
    users: u32,
    /// Its first cell's word, at the last packing.
    offset: u32,
}

/// One vehicle body using a volume.
#[derive(Clone, Copy)]
struct Record {
    ty: usize,
    origin: DVec3,
    rotation: Mat4,
    /// How far each of the volume's moving parts stands open (0..1), in `SkyVolume::parts`
    /// order.
    open: [f32; MAX_PARTS],
}

/// See the module documentation.
#[derive(Default)]
pub struct VehicleSkyStore {
    types: Vec<Option<TypeSlot>>,
    records: Vec<Option<Record>>,
    /// The cells changed since the last packing (a type came or went).
    cells_dirty: bool,
}

impl VehicleSkyStore {
    /// The type registered under `key`, if any.
    pub fn type_of(&self, key: u64) -> Option<usize> {
        self.types
            .iter()
            .position(|t| t.as_ref().is_some_and(|t| t.key == key))
    }

    /// Register a volume under `key` (the type and its resolved textures); the type already
    /// registered under it when there is one.
    pub fn register(&mut self, key: u64, volume: Arc<SkyVolume>) -> usize {
        if let Some(t) = self.type_of(key) {
            return t;
        }
        let slot = TypeSlot {
            key,
            volume,
            users: 0,
            offset: 0,
        };
        self.cells_dirty = true;
        match self.types.iter().position(Option::is_none) {
            Some(i) => {
                self.types[i] = Some(slot);
                i
            }
            None => {
                self.types.push(Some(slot));
                self.types.len() - 1
            }
        }
    }

    /// A new record of type `ty` (its pose set by `set_pose`).
    pub fn add_record(&mut self, ty: usize) -> Option<u32> {
        let t = self.types.get_mut(ty)?.as_mut()?;
        t.users += 1;
        let r = Record {
            ty,
            origin: DVec3::ZERO,
            rotation: Mat4::IDENTITY,
            open: [0.0; MAX_PARTS],
        };
        Some(match self.records.iter().position(Option::is_none) {
            Some(i) => {
                self.records[i] = Some(r);
                i as u32
            }
            None => {
                self.records.push(Some(r));
                self.records.len() as u32 - 1
            }
        })
    }

    /// Where the body of record `rec` is: its origin (world) and rotation.
    pub fn set_pose(&mut self, rec: u32, origin: DVec3, rotation: Mat4) {
        if let Some(Some(r)) = self.records.get_mut(rec as usize) {
            r.origin = origin;
            r.rotation = rotation;
        }
    }

    /// The moving parts record `rec`'s volume holds the opening of (`SkyVolume::parts`).
    pub fn parts(&self, rec: u32) -> &[u8] {
        self.records
            .get(rec as usize)
            .and_then(|r| r.as_ref())
            .and_then(|r| self.types.get(r.ty)?.as_ref())
            .map_or(&[], |t| &t.volume.parts)
    }

    /// How far each of record `rec`'s moving parts stands open (0 closed, 1 fully), in the
    /// order of `parts(rec)`.
    pub fn set_open(&mut self, rec: u32, open: [f32; MAX_PARTS]) {
        if let Some(Some(r)) = self.records.get_mut(rec as usize) {
            r.open = open.map(|o| {
                if o.is_finite() {
                    o.clamp(0.0, 1.0)
                } else {
                    0.0
                }
            });
        }
    }

    /// Let record `rec` go; its type goes with its last record.
    pub fn remove_record(&mut self, rec: u32) {
        let Some(r) = self.records.get_mut(rec as usize).and_then(Option::take) else {
            return;
        };
        if let Some(Some(t)) = self.types.get_mut(r.ty) {
            t.users = t.users.saturating_sub(1);
            if t.users == 0 {
                self.types[r.ty] = None;
                self.cells_dirty = true;
            }
        }
        while self.records.last().is_some_and(Option::is_none) {
            self.records.pop();
        }
    }

    /// Registered types and live records.
    pub fn counts(&self) -> (usize, usize) {
        (
            self.types.iter().flatten().count(),
            self.records.iter().flatten().count(),
        )
    }

    /// Whether the cells must be written again (then `pack_all`, else `pack_records`).
    pub fn cells_dirty(&self) -> bool {
        self.cells_dirty
    }

    /// The whole buffer: header, every type's cells and the records.
    pub fn pack_all(&mut self, ro: DVec3, sun: Vec3) -> Vec<u32> {
        let mut words = vec![0u32; HEADER_WORDS];
        for t in self.types.iter_mut().flatten() {
            t.offset = words.len() as u32;
            words.extend_from_slice(&t.volume.cells);
        }
        let cell_words = (words.len() - HEADER_WORDS) as u32;
        words[0] = words.len() as u32;
        words[1] = self.records.len() as u32;
        words[2] = cell_words;
        words[3] = darkening().to_bits();
        words.extend(self.pack_records(ro, sun));
        self.cells_dirty = false;
        words
    }

    /// Word where the records start (valid after `pack_all`).
    pub fn records_offset(&self) -> usize {
        HEADER_WORDS
            + self
                .types
                .iter()
                .flatten()
                .map(|t| t.volume.cells.len())
                .sum::<usize>()
    }

    /// The header's first two words and the records, as they are now (`sun`: towards the
    /// sun, world).
    pub fn pack_records(&self, ro: DVec3, sun: Vec3) -> Vec<u32> {
        let mut words = Vec::with_capacity(self.records.len() * RECORD_WORDS);
        for r in &self.records {
            let Some((r, t)) = r.and_then(|r| self.types.get(r.ty)?.as_ref().map(|t| (r, t)))
            else {
                words.extend([0u32; RECORD_WORDS]);
                continue;
            };
            words.extend(record_words(&r, t, ro, sun));
        }
        words
    }
}

fn record_words(r: &Record, t: &TypeSlot, ro: DVec3, sun: Vec3) -> [u32; RECORD_WORDS] {
    let v = &t.volume;
    let o = (r.origin - ro).as_vec3();
    let mut w = [0u32; RECORD_WORDS];
    for a in 0..3 {
        // row a of the rotation's transpose: the body's axis a in the world
        let axis = r.rotation.col(a).truncate();
        let row = [
            axis.x / v.cell,
            axis.y / v.cell,
            axis.z / v.cell,
            (-axis.dot(o) - v.origin[a]) / v.cell,
        ];
        for (k, x) in row.iter().enumerate() {
            w[a * 4 + k] = x.to_bits();
        }
    }
    w[12] = v.dims[0] | v.dims[1] << 11 | v.dims[2] << 22;
    w[13] = t.offset;
    let sun_local = r
        .rotation
        .transpose()
        .transform_vector3(sun)
        .normalize_or_zero();
    let (cs, ck) = if sun_local == Vec3::ZERO {
        (0.0, v.bounce.coefficients(Vec3::Z).1)
    } else {
        v.bounce.coefficients(sun_local)
    };
    w[14] = cs.to_bits();
    w[15] = ck.to_bits();
    let size = Vec3::new(v.dims[0] as f32, v.dims[1] as f32, v.dims[2] as f32) * v.cell;
    let top = v.origin + Vec3::new(size.x * 0.5, size.y * 0.5, size.z - MARGIN + 0.3);
    let probe = o + r.rotation.transform_vector3(top);
    w[16] = probe.x.to_bits();
    w[17] = probe.y.to_bits();
    w[18] = probe.z.to_bits();
    w[19] = r
        .open
        .iter()
        .enumerate()
        .map(|(k, o)| ((o * 255.0).round() as u32) << (8 * k))
        .sum();
    w
}
