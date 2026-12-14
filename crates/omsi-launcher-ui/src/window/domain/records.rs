//! What the Developer tab of the Diagnostics page keeps between frames: the run records the
//! game wrote in developer mode, and a copy being made to hand to someone else.

use omsi_devtools_record::Exported;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

/// A run record of the records' folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordFile {
    pub path: PathBuf,
    /// Its file name (`run-20261122-101500.jsonl`).
    pub name: String,
    pub bytes: u64,
}

impl RecordFile {
    /// When the record started, from its name (UTC): `2026-11-22 10:15:00`, or the name
    /// itself when it has no time stamp.
    pub fn started(&self) -> String {
        let stem = self.name.trim_end_matches(".jsonl");
        let stamp = stem.strip_prefix("run-").unwrap_or(stem);
        let digits: Vec<char> = stamp.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 14 || stamp.as_bytes().get(8) != Some(&b'-') {
            return self.name.clone();
        }
        let d: String = digits.iter().collect();
        let mut text = format!(
            "{}-{}-{} {}:{}:{} UTC",
            &d[0..4],
            &d[4..6],
            &d[6..8],
            &d[8..10],
            &d[10..12],
            &d[12..14]
        );
        // (a second session in the same second: `…-101500-2`)
        if let Some(n) = stamp.splitn(3, '-').nth(2) {
            text.push_str(&format!(" ({n})"));
        }
        text
    }
}

/// What became of the last copy asked for: its file, how many lines the redaction changed
/// and how many still hold a private name, or why there is none.
pub type ExportOutcome = Result<Exported, String>;

/// The Developer tab's state.
#[derive(Default)]
pub struct RecordsView {
    /// The records, newest first, as last listed.
    pub(crate) list: Vec<RecordFile>,
    /// Seconds until the folder is listed again (it is while the tab is shown).
    pub(crate) list_due: f32,
    /// A copy being made, and of which record.
    pub(crate) exporting: Option<(String, Receiver<ExportOutcome>)>,
    /// What the last copy came to.
    pub(crate) exported: Option<ExportOutcome>,
}

impl RecordsView {
    /// Whether a copy is being made now.
    pub fn exporting(&self) -> bool {
        self.exporting.is_some()
    }
}
