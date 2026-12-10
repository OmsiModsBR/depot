//! The values of the player's vehicle's own file (its `.bus`) the developer mode changes in
//! the running game: the lines the panel writes of them ([`file_rows`]), what has changed
//! against the file ([`changes`]), and the file as it is on the disk ([`FileBase`]), which a
//! revert goes back to and a save writes the changes into (`omsi_vehicle::edit`).
//!
//! A change reaches the running vehicle at the start of the next frame (a command, as a
//! variable's): its type's definition gets the new value (`omsi_sim::DefSlot`) and its body
//! is made again from it where it stands. The file is written only when Save is clicked,
//! after a copy of it is kept, and only with the lines of the changed values changed.

use omsi_vehicle::edit::FileKey;
use omsi_vehicle::Vehicle;
use std::path::PathBuf;

/// The file as it is on the disk: as the game loaded it, or as the last save wrote it. A
/// revert puts it back in the running vehicle; a save writes into it what differs from it.
#[derive(Debug, Clone, PartialEq)]
pub struct FileBase {
    pub path: PathBuf,
    pub def: Vehicle,
}

/// A number of the file the page shows, and the line it is on in the file.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRow {
    pub key: FileKey,
    /// Its place among the key's numbers.
    pub part: usize,
    /// The key's numbers now (the row's is `values[part]`).
    pub values: Vec<f32>,
    /// What the file says, when the running vehicle has another number.
    pub was: Option<f32>,
    /// The file gives the value a line of its own; else the vehicle runs with its default,
    /// and a save cannot write it.
    pub in_file: bool,
}

impl FileRow {
    pub fn value(&self) -> f32 {
        self.values.get(self.part).copied().unwrap_or(0.0)
    }

    /// The row's label: the file's keyword (an axle's value word), and the number's part.
    pub fn label(&self) -> String {
        let part = self.key.parts().get(self.part).copied();
        match (self.key, part) {
            (FileKey::Axle(_, v), _) => v.word().to_string(),
            (k, Some(p)) => format!("[{}] {p}", k.keyword()),
            (k, None) => format!("[{}]", k.keyword()),
        }
    }

    /// The group the row is in: the body's, or an axle's (its number from 1).
    pub fn group(&self) -> Option<usize> {
        match self.key {
            FileKey::Axle(i, _) => Some(i + 1),
            _ => None,
        }
    }
}

/// The file's values the page shows for a vehicle of definition `def`: one row a number,
/// in the file's order of blocks. `base`, the file on the disk when it is `def`'s own file,
/// marks the rows whose number differs from it; `given`, the keys the file gives a line of
/// their own (when known), the rows that are the vehicle's defaults.
pub fn file_rows(
    def: &Vehicle,
    base: Option<&FileBase>,
    keys: &[FileKey],
    given: Option<&[FileKey]>,
) -> Vec<FileRow> {
    let base = base.filter(|b| b.path == def.path).map(|b| &b.def);
    let mut rows = Vec::new();
    for &key in keys {
        let Some(values) = key.get(def) else {
            continue;
        };
        let was = base.and_then(|b| key.get(b));
        for part in 0..values.len() {
            let file = was.as_ref().and_then(|w| w.get(part)).copied();
            rows.push(FileRow {
                key,
                part,
                values: values.clone(),
                was: file.filter(|f| f.to_bits() != values[part].to_bits()),
                in_file: given.is_none_or(|g| g.contains(&key)),
            });
        }
    }
    rows
}

/// The keys whose numbers in `def` differ from the file's (`base`), with `def`'s numbers:
/// what a save writes.
pub fn changes(def: &Vehicle, base: &FileBase, keys: &[FileKey]) -> Vec<(FileKey, Vec<f32>)> {
    if base.path != def.path {
        return Vec::new();
    }
    keys.iter()
        .filter_map(|&k| {
            let now = k.get(def)?;
            let was = k.get(&base.def)?;
            let same = now.len() == was.len()
                && now
                    .iter()
                    .zip(&was)
                    .all(|(a, b)| a.to_bits() == b.to_bits());
            (!same).then_some((k, now))
        })
        .collect()
}

/// The File view of the Physics page in a frame: the chosen vehicle's file values, or why
/// there are none.
#[derive(Clone, Debug, PartialEq)]
pub enum FileView {
    /// The chosen object is not the player's vehicle: only its file is changed here.
    NotPlayers,
    /// The player sits in no vehicle.
    NoVehicle,
    Rows {
        /// The file's folder and name.
        file: String,
        rows: Vec<FileRow>,
        /// How many of the file's values the running vehicle has other numbers for.
        changed: usize,
    },
}
