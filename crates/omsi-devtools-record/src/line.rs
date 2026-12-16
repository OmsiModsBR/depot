//! The lines of a run record: one JSON object each, its kind in `t`. [`Line`] is the
//! layout: the writer writes it and the reader reads it, so that the two cannot drift
//! apart.

use omsi_devtools_proto::{Command, Event, EventKind, Hello, PhysicsSnapshot, Snapshot, VarValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The last line of a record that reached its cap.
pub const TRUNCATED_LINE: &str = "{\"t\":\"truncated\"}\n";

/// A line of a run record, as it is written and read back. `t` comes first, so that a line
/// says what it is where it starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Line {
    /// The first line: the protocol and the build the game said in its hello, and when the
    /// record started (RFC 3339, UTC).
    Run {
        protocol: u32,
        build: String,
        started: String,
    },
    /// A record of a run the tool had changed before the record began: `commands` were
    /// applied by the frame `frame`, none of them a line of this record.
    Changed { frame: u64, commands: u64 },
    /// The object the snapshots after it are of (`name`, as the tools show it).
    Obj { frame: u64, name: String },
    /// A snapshot: the variables that changed, by name, and the physics when it has it.
    Snap {
        frame: u64,
        sim_s: f64,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        vars: BTreeMap<Arc<str>, VarLine>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        phys: Option<PhysicsSnapshot>,
    },
    /// A macro, trigger or toggle that fired, with the frame it fired in.
    Ev {
        frame: u64,
        kind: EventKind,
        name: String,
    },
    /// A marker: a moment worth finding again (a hard braking, a stop reached, one marked
    /// by hand), of the kind `kind` (`hard_brake`, `manual`...), with what it says beyond
    /// its kind.
    Mark {
        frame: u64,
        sim_s: f64,
        kind: String,
        note: String,
    },
    /// A command the game applied at `frame`.
    Cmd { frame: u64, cmd: CmdLine },
    /// The last line of a record that reached the limit.
    Truncated,
}

/// A variable's value in a line: a text or a number. A number that is none (not finite)
/// is `null`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum VarLine {
    Text(String),
    Number(Option<f64>),
}

impl From<&VarValue> for VarLine {
    fn from(value: &VarValue) -> Self {
        match value {
            VarValue::Float(x) => VarLine::Number(x.is_finite().then(|| f64::from(*x))),
            VarValue::Text(text) => VarLine::Text(text.clone()),
        }
    }
}

impl From<&VarLine> for VarValue {
    fn from(value: &VarLine) -> Self {
        match value {
            VarLine::Number(x) => VarValue::Float(x.map_or(f32::NAN, |x| x as f32)),
            VarLine::Text(text) => VarValue::Text(text.clone()),
        }
    }
}

/// A command in its line: `{"set":<name>,"value":<value>}`, `{"subscribe":[<names>]}`,
/// `{"reload":<file index>}`, `{"reload":"scripts"}`, `{"reload":"sounds"}`,
/// `{"file_value":<key>,"values":[...]}` or `{"revert":"file_values"}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CmdLine {
    Set {
        set: String,
        value: VarLine,
    },
    Subscribe {
        subscribe: Vec<String>,
    },
    Reload {
        reload: ReloadLine,
    },
    FileValue {
        file_value: String,
        values: Vec<f32>,
    },
    Revert {
        revert: String,
    },
    /// The weights in the vehicle's cabin from here on: `[x, y, z, kg]` each.
    Cargo {
        cargo: Vec<[f32; 4]>,
    },
}

/// What a `reload` command reloads: a file of the vehicle's by its index, or what a name
/// says (`scripts`, `sounds`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ReloadLine {
    File(u32),
    Named(String),
}

impl From<&Command> for CmdLine {
    fn from(command: &Command) -> Self {
        match command {
            Command::Subscribe { names } => CmdLine::Subscribe {
                subscribe: names.clone(),
            },
            Command::SetVariable { name, value } => CmdLine::Set {
                set: name.clone(),
                value: value.into(),
            },
            Command::Reload { file_index } => CmdLine::Reload {
                reload: ReloadLine::File(*file_index),
            },
            Command::ReloadScripts => CmdLine::Reload {
                reload: ReloadLine::Named("scripts".into()),
            },
            Command::ReloadSounds => CmdLine::Reload {
                reload: ReloadLine::Named("sounds".into()),
            },
            Command::SetFileValue { key, values } => CmdLine::FileValue {
                file_value: key.clone(),
                values: values.clone(),
            },
            Command::RevertFileValues => CmdLine::Revert {
                revert: "file_values".into(),
            },
            Command::SetCargo { weights } => CmdLine::Cargo {
                cargo: weights.clone(),
            },
        }
    }
}

impl CmdLine {
    /// The command the line is of; none for one this build does not know (a reload or a
    /// revert of another name).
    pub fn command(&self) -> Option<Command> {
        Some(match self {
            CmdLine::Set { set, value } => Command::SetVariable {
                name: set.clone(),
                value: value.into(),
            },
            CmdLine::Subscribe { subscribe } => Command::Subscribe {
                names: subscribe.clone(),
            },
            CmdLine::Reload {
                reload: ReloadLine::File(file_index),
            } => Command::Reload {
                file_index: *file_index,
            },
            CmdLine::Reload {
                reload: ReloadLine::Named(name),
            } => match name.as_str() {
                "scripts" => Command::ReloadScripts,
                "sounds" => Command::ReloadSounds,
                _ => return None,
            },
            CmdLine::FileValue { file_value, values } => Command::SetFileValue {
                key: file_value.clone(),
                values: values.clone(),
            },
            CmdLine::Revert { revert } => match revert.as_str() {
                "file_values" => Command::RevertFileValues,
                _ => return None,
            },
            CmdLine::Cargo { cargo } => Command::SetCargo {
                weights: cargo.clone(),
            },
        })
    }
}

impl Line {
    /// The line as the record writes it, with its line break.
    pub(crate) fn text(&self) -> String {
        // (a line of these types always serializes: their keys are texts)
        let mut text = serde_json::to_string(self).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// The first line of a record: the protocol and the build the game said in its hello, and
/// when the record started.
pub(crate) fn header_line(game: &Hello, started: SystemTime) -> String {
    Line::Run {
        protocol: game.protocol,
        build: game.build.clone(),
        started: rfc3339(started),
    }
    .text()
}

/// A snapshot's line: the variables that changed, by name, and the physics when the
/// snapshot has it. None for a snapshot with neither (its events have lines of their own).
pub(crate) fn snapshot_line(snapshot: &Snapshot) -> Option<String> {
    if snapshot.vars.is_empty() && snapshot.physics.is_none() {
        return None;
    }
    Some(
        Line::Snap {
            frame: snapshot.frame,
            sim_s: snapshot.sim_time_s,
            vars: snapshot
                .vars
                .iter()
                .map(|(name, value)| (name.clone(), value.into()))
                .collect(),
            phys: snapshot.physics.clone(),
        }
        .text(),
    )
}

/// The line that names the object the snapshots after it are of (`name`, as the tools show
/// it), from the frame `frame` on.
pub(crate) fn object_line(frame: u64, name: &str) -> String {
    Line::Obj {
        frame,
        name: name.to_string(),
    }
    .text()
}

/// The line that marks a record of a run the tool had changed before the record began.
pub(crate) fn changed_line(frame: u64, commands: u64) -> String {
    Line::Changed { frame, commands }.text()
}

/// The line of a macro, trigger or toggle that fired, with the frame it fired in.
pub(crate) fn event_line(event: &Event) -> String {
    Line::Ev {
        frame: event.frame,
        kind: event.kind,
        name: event.name.clone(),
    }
    .text()
}

/// The line of a marker of the kind `kind` at the frame `frame` and the simulation's time
/// `sim_s`, with what it says beyond its kind.
pub(crate) fn mark_line(frame: u64, sim_s: f64, kind: &str, note: &str) -> String {
    Line::Mark {
        frame,
        sim_s,
        kind: kind.to_string(),
        note: note.to_string(),
    }
    .text()
}

/// The line of a command the game applied at `frame`.
pub(crate) fn command_line(frame: u64, command: &Command) -> String {
    Line::Cmd {
        frame,
        cmd: command.into(),
    }
    .text()
}

/// `time` as RFC 3339 in UTC, to the second (`2026-11-22T10:15:00Z`); a time before 1970
/// reads as 1970.
pub(crate) fn rfc3339(time: SystemTime) -> String {
    let (y, mo, d, h, mi, s) = civil(time);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// `time` in UTC as year, month, day, hour, minute and second.
pub(crate) fn civil(time: SystemTime) -> (i64, u32, u32, u32, u32, u32) {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rest) = ((secs / 86_400) as i64, (secs % 86_400) as u32);
    // (days since 1970 to a date of the Gregorian calendar, by eras of 400 years that start
    // on 1 March, so that a leap day is the last day of its year)
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day, rest / 3_600, rest % 3_600 / 60, rest % 60)
}
