//! The vehicles' sky volumes on disk (spec 009, FR-014): one file per volume in
//! `<depot user dir>/cache/vehicle-sky/`, named by a key made of every file the bake reads -
//! each file's path, size and time of last change - and the bake's version. A vehicle met in
//! an earlier session then costs a file read instead of a bake; a changed model, mesh or
//! texture gives another key and is baked afresh. A file that does not read back is deleted
//! and baked again; nothing here panics.

use omsi_render::{volume_from_bytes, volume_to_bytes, SkyVolume, BAKE_VERSION};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// Where the volumes are kept (None: no user folder).
pub fn cache_dir() -> Option<PathBuf> {
    omsi_cfg::paths::data_dir().map(|d| d.join("cache").join("vehicle-sky"))
}

/// The key of a volume baked from `files`: their paths, sizes and times of last change (a
/// file that cannot be read counts as missing), and the bake version.
pub fn disk_key(files: &[PathBuf]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    BAKE_VERSION.hash(&mut h);
    for f in files {
        f.hash(&mut h);
        match std::fs::metadata(f) {
            Ok(m) => {
                m.len().hash(&mut h);
                m.modified().ok().hash(&mut h);
            }
            Err(_) => "missing".hash(&mut h),
        }
    }
    h.finish()
}

fn file_of(dir: &Path, key: u64) -> PathBuf {
    dir.join(format!("{key:016x}.vsky"))
}

/// The volume kept under `key`, if there is a good one; a file that does not read back is
/// deleted (logged).
pub fn read(dir: &Path, key: u64) -> Option<SkyVolume> {
    let path = file_of(dir, key);
    let bytes = std::fs::read(&path).ok()?;
    match volume_from_bytes(&bytes, key) {
        Ok(v) => Some(v),
        Err(e) => {
            log::warn!("vehicle sky cache: {}: {e}; baked again", path.display());
            if let Err(e) = std::fs::remove_file(&path) {
                log::warn!("vehicle sky cache: {}: {e}", path.display());
            }
            None
        }
    }
}

/// Keep `volume` under `key` (written beside and then moved into place, so a reader never
/// sees half a file); a failure is logged and the game goes on.
pub fn write(dir: &Path, key: u64, volume: &SkyVolume) {
    let path = file_of(dir, key);
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let result = std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&tmp, volume_to_bytes(volume, key)))
        .and_then(|_| std::fs::rename(&tmp, &path));
    if let Err(e) = result {
        log::warn!("vehicle sky cache: {}: {e}", path.display());
        let _ = std::fs::remove_file(&tmp);
    }
}
