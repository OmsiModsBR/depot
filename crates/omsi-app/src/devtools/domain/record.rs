//! The run record of a game in developer mode: what the inspector reads of the chosen
//! object, written as JSON Lines (`omsi-devtools-record`) while the Record button is on.

use super::inspect::{Sample, Target};
use omsi_devtools_proto::{Snapshot, VarValue};
use omsi_devtools_record::RunRecord;
use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

/// A record being written.
pub struct Recording {
    pub(in crate::devtools) record: RunRecord<BufWriter<File>>,
    /// The record's file.
    pub path: PathBuf,
    /// The object the last line written was of (none: no line yet).
    pub(in crate::devtools) target: Option<Target>,
    /// That object's every value has been written since its line.
    pub(in crate::devtools) whole: bool,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("path", &self.path)
            .finish()
    }
}

impl Recording {
    /// The file's name, as the panel shows it.
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }
}

/// The snapshot of the frame `frame` (the simulation `sim_s` seconds in) from the reading
/// `sample` taken at `now`: the values that changed in this reading, or with `all` every
/// one of them (the first snapshot of an object). Numbers first, then the strings.
pub fn snapshot(sample: &Sample, frame: u64, sim_s: f64, now: f64, all: bool) -> Snapshot {
    let mut vars = Vec::new();
    for (i, v) in sample.values.iter().enumerate() {
        if all || sample.changed_at.get(i) == Some(&now) {
            if let Some(name) = sample.names.get(i) {
                vars.push((name.clone(), VarValue::Float(*v)));
            }
        }
    }
    for (i, (name, text)) in sample.strings.iter().enumerate() {
        if all || sample.str_changed_at.get(i) == Some(&now) {
            vars.push((name.clone(), VarValue::Text(text.clone())));
        }
    }
    Snapshot {
        frame,
        sim_time_s: sim_s,
        vars,
        events: Vec::new(),
        physics: None,
    }
}
