//! The run record of the developer tools (#500).
//!
//! While developer mode watches an object of a game, what is watched can be kept as a file to
//! open later: one JSON object a line (`.jsonl`), one file per recording next to `game.log`.
//! This crate turns the messages of `omsi-devtools-proto` into those lines, stops a file at
//! its cap with a last line that says so, and keeps the last five recordings.
//!
//! It only writes what it is handed: it opens no connection, and nothing calls it unless a
//! game runs in developer mode and its Record button was pressed. The lines:
//!
//! ```text
//! {"t":"run","protocol":2,"build":"0.3.0","started":"2026-11-22T10:15:00Z"}
//! {"t":"changed","frame":5120,"commands":2}
//! {"t":"obj","frame":5120,"name":"Player's vehicle: MAN_SD200/MAN_SD80.bus"}
//! {"t":"snap","frame":5120,"sim_s":85.3,"vars":{"throttle_in":0.8},"phys":{"speed_ms":8.2,...}}
//! {"t":"ev","frame":5118,"kind":"macro","name":"M_door_open"}
//! {"t":"mark","frame":5122,"sim_s":85.4,"kind":"hard_brake","note":"3.4 m/s² at 42 km/h"}
//! {"t":"cmd","frame":5121,"cmd":{"set":"throttle_in","value":1.0}}
//! {"t":"truncated"}
//! ```
//!
//! A record with a `cmd` line is of a run the tool changed: such a run is no 1:1 comparison
//! run.
//!
//! A record handed to someone else is a copy ([`export_redacted`]) whose lines went through
//! a redaction of the computer's private names, in a folder of its own.
//!
//! The launcher's viewer reads a record back ([`read_record`]): each object's values over
//! the simulation's time, and the markers, triggers and commands by time.

mod export;
mod line;
mod read;
mod sessions;
mod writer;

pub use export::{export_redacted, redact_line, Exported, EXPORTS_DIR, EXPORT_SUFFIX};
pub use line::{CmdLine, Line, ReloadLine, VarLine, TRUNCATED_LINE};
pub use read::{
    read_record, read_record_file, Moment, PhysicsSeries, RecordPart, RecordView, Series,
    ValueName, LINE_MOST_BYTES, READ_MOST_BYTES,
};
pub use sessions::{prune, records_in, start_in, RECORD_EXTENSION, RECORD_PREFIX, SESSIONS_KEPT};
pub use writer::{RunRecord, RECORD_CAP_BYTES};
