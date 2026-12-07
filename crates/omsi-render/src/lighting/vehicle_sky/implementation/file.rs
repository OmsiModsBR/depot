//! A baked volume as bytes, for the disk cache: a header (magic, bake version, the key it
//! was baked under), the grid, the bounce model, the moving parts, the cells and a checksum over all of it, in
//! little-endian order. Bytes that do not read back exactly are refused, never patched.

use crate::lighting::vehicle_sky::domain::{
    BounceModel, SkyVolume, BAKE_VERSION, CELL_WORDS, MAX_CANDIDATES, MAX_CELLS, MAX_PARTS,
    SUN_DIRS,
};
use glam::Vec3;

const MAGIC: &[u8; 4] = b"DVSK";

/// Why cached bytes were refused.
#[derive(Debug, Clone, PartialEq)]
pub enum FileError {
    /// Too short, or not a volume file.
    NotAVolume,
    /// Baked by another version of the bake.
    OtherVersion(u32),
    /// Baked under another key (another file's name was reused).
    OtherKey(u64),
    /// The contents do not match their checksum, or their sizes do not add up.
    Damaged,
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FileError::NotAVolume => write!(f, "not a vehicle sky volume"),
            FileError::OtherVersion(v) => write!(f, "baked by bake version {v}"),
            FileError::OtherKey(k) => write!(f, "baked under another key ({k:016x})"),
            FileError::Damaged => write!(f, "damaged"),
        }
    }
}

/// FNV-1a over `bytes` (a checksum against damage, not a guard against tampering).
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `volume`, baked under `key`, as bytes.
pub fn to_bytes(volume: &SkyVolume, key: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(96 + volume.bounce.sun_in.len() * 4 + volume.cells.len() * 4);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&BAKE_VERSION.to_le_bytes());
    out.extend_from_slice(&key.to_le_bytes());
    for f in volume.origin.to_array() {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out.extend_from_slice(&volume.cell.to_le_bytes());
    for d in volume.dims {
        out.extend_from_slice(&d.to_le_bytes());
    }
    let b = &volume.bounce;
    for f in [b.rho, b.a_in, b.sky_in] {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out.extend_from_slice(&(b.sun_in.len() as u32).to_le_bytes());
    for f in &b.sun_in {
        out.extend_from_slice(&f.to_le_bytes());
    }
    out.extend_from_slice(&(volume.parts.len() as u32).to_le_bytes());
    out.extend_from_slice(&volume.parts);
    out.extend_from_slice(&(volume.cells.len() as u32).to_le_bytes());
    for w in &volume.cells {
        out.extend_from_slice(&w.to_le_bytes());
    }
    let sum = checksum(&out);
    out.extend_from_slice(&sum.to_le_bytes());
    out
}

/// A reader over the bytes that fails, rather than panics, past their end.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], FileError> {
        if self.0.len() < N {
            return Err(FileError::Damaged);
        }
        let (a, b) = self.0.split_at(N);
        self.0 = b;
        Ok(a.try_into().expect("split at N"))
    }
    fn u32(&mut self) -> Result<u32, FileError> {
        self.take::<4>().map(u32::from_le_bytes)
    }
    fn f32(&mut self) -> Result<f32, FileError> {
        let v = f32::from_le_bytes(self.take::<4>()?);
        if v.is_finite() {
            Ok(v)
        } else {
            Err(FileError::Damaged)
        }
    }
}

/// The volume in `bytes`, which must have been baked under `key` by this bake version.
pub fn from_bytes(bytes: &[u8], key: u64) -> Result<SkyVolume, FileError> {
    if bytes.len() < 16 || &bytes[..4] != MAGIC {
        return Err(FileError::NotAVolume);
    }
    let (body, sum) = bytes.split_at(bytes.len() - 8);
    let version = u32::from_le_bytes(body[4..8].try_into().expect("4 bytes"));
    if version != BAKE_VERSION {
        return Err(FileError::OtherVersion(version));
    }
    if checksum(body) != u64::from_le_bytes(sum.try_into().expect("8 bytes")) {
        return Err(FileError::Damaged);
    }
    let mut r = Reader(&body[8..]);
    let stored = u64::from_le_bytes(r.take::<8>()?);
    if stored != key {
        return Err(FileError::OtherKey(stored));
    }
    let origin = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
    let cell = r.f32()?;
    let dims = [r.u32()?, r.u32()?, r.u32()?];
    let (rho, a_in, sky_in) = (r.f32()?, r.f32()?, r.f32()?);
    let n_sun = r.u32()? as usize;
    if n_sun != SUN_DIRS {
        return Err(FileError::Damaged);
    }
    let sun_in = (0..n_sun).map(|_| r.f32()).collect::<Result<Vec<_>, _>>()?;
    let n_parts = r.u32()? as usize;
    if n_parts > MAX_PARTS {
        return Err(FileError::Damaged);
    }
    let parts = (0..n_parts)
        .map(|_| r.take::<1>().map(|[p]| p))
        .collect::<Result<Vec<_>, _>>()?;
    if parts.iter().any(|&p| p == 0 || p as usize > MAX_CANDIDATES) {
        return Err(FileError::Damaged);
    }
    let n_cells = r.u32()? as usize;
    let count = dims.iter().map(|&d| d as usize).product::<usize>();
    if cell <= 0.0 || count == 0 || count > MAX_CELLS || n_cells != count * CELL_WORDS {
        return Err(FileError::Damaged);
    }
    let cells = (0..n_cells)
        .map(|_| r.u32())
        .collect::<Result<Vec<_>, _>>()?;
    if !r.0.is_empty() {
        return Err(FileError::Damaged);
    }
    Ok(SkyVolume {
        origin,
        cell,
        dims,
        cells,
        bounce: BounceModel {
            rho,
            a_in,
            sky_in,
            sun_in,
        },
        parts,
    })
}
