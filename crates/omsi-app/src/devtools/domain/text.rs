//! The tools' messages as values: what the badge, the panel's title, its record note and its
//! status line say, with what they say it of (a file, a command, a count). The draw code
//! writes each in the interface's language from these values; `Display` gives the English
//! that the log and the run record use. No message is made into text and read back.

use super::edit::{command_text, Outcome};
use omsi_devtools_proto::{Command, CommandError};
use std::fmt;

/// What kind of object the inspector shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The player's vehicle.
    Player,
    /// A vehicle the player placed or left.
    Placed,
    /// A vehicle of the AI traffic.
    Traffic,
    /// A scenery object with scripts.
    Object,
}

impl Kind {
    /// The kind in English (and the interface's text to translate).
    pub fn english(self) -> &'static str {
        match self {
            Kind::Player => "Player's vehicle",
            Kind::Placed => "Placed vehicle",
            Kind::Traffic => "AI vehicle",
            Kind::Object => "Object",
        }
    }
}

/// An object as the panel and the record name it: its kind, and its own name (its folder
/// and file, as they are; empty when it has none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title {
    pub kind: Kind,
    pub name: String,
}

impl Title {
    /// The player's vehicle, before any object was listed.
    pub fn player() -> Title {
        Title {
            kind: Kind::Player,
            name: String::new(),
        }
    }
}

impl fmt::Display for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.name.is_empty() {
            f.write_str(self.kind.english())
        } else {
            write!(f, "{}: {}", self.kind.english(), self.name)
        }
    }
}

/// The badge: the run is in developer mode, a command changed it, a record is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Badge {
    pub changed: bool,
    pub recording: bool,
}

impl fmt::Display for Badge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(BADGE)?;
        if self.changed {
            write!(f, " \u{b7} {CHANGED}")?;
        }
        if self.recording {
            write!(f, " \u{b7} {REC}")?;
        }
        Ok(())
    }
}

/// The badge's first part, and the panel's heading.
pub const BADGE: &str = "Developer mode";
/// The badge's part once a command changed the simulation in this run.
pub const CHANGED: &str = "changed";
/// The badge's part while a run record is written.
pub const REC: &str = "REC";

/// What the panel says of the run record, at the right of its heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordNote {
    /// The record being written, to this file.
    Recording { file: String },
    /// The record ended and was kept in this file.
    Saved { file: String },
    /// The record reached its size limit and ended.
    Full { file: String },
    /// There is no folder to write a record to.
    NoFolder,
    /// The record's file could not be made.
    NotStarted,
    /// A line could not be written: the record ended.
    WriteFailed,
}

impl fmt::Display for RecordNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RecordNote::Recording { file } => write!(f, "Recording to {file}"),
            RecordNote::Saved { file } => write!(f, "Saved {file}"),
            RecordNote::Full { file } => write!(f, "{file} is full (50 MB)"),
            RecordNote::NoFolder => f.write_str("No folder to record to"),
            RecordNote::NotStarted => f.write_str("The record could not be started"),
            RecordNote::WriteFailed => f.write_str("The record stopped: it could not be written"),
        }
    }
}

/// What the status line says of the last command.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandNote {
    /// The command waits for the start of the next frame.
    Waiting(Command),
    /// What was typed is no number.
    NotANumber(String),
    /// The command does not pass the protocol's shape check.
    NotValid(CommandError),
    /// The game would not do the command, and says why: the script compiler's own text (a
    /// file and a line of the content), shown as it is.
    Refused { command: Command, why: String },
    /// The game made the command and says what it did (a reload: at which frame, and what
    /// it reloaded), shown as it is.
    Said { command: Command, text: String },
    /// A file value is none the physics takes: what `omsi_vehicle::edit::FileKey::check`
    /// says (the file's keyword and the range), shown as it is.
    FileValue(String),
    /// The file's changed values were written into this file (its folder and name).
    FileSaved { file: String },
    /// The file's changed values were not written, and why.
    FileNotSaved { why: String },
    /// "Look through it" while the player walks: the walk keeps the camera.
    NotOnFoot,
    /// The game took the command up at the start of frame `frame`.
    Done {
        command: Command,
        outcome: Outcome,
        frame: u64,
    },
}

impl fmt::Display for CommandNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandNote::Waiting(c) => write!(f, "{}: at the next frame's start", command_text(c)),
            CommandNote::NotANumber(text) => write!(f, "\"{text}\" is not a number"),
            CommandNote::NotValid(e) => write!(f, "{e}"),
            CommandNote::Refused { command, why } => write!(f, "{}: {why}", command_text(command)),
            CommandNote::Said { command, text } => write!(f, "{}: {text}", command_text(command)),
            CommandNote::FileValue(why) => f.write_str(why),
            CommandNote::FileSaved { file } => write!(f, "Saved {file}"),
            CommandNote::FileNotSaved { why } => write!(f, "Not saved: {why}"),
            CommandNote::NotOnFoot => f.write_str("Not on foot: back in the vehicle first"),
            CommandNote::Done {
                command,
                outcome,
                frame,
            } => {
                let c = command_text(command);
                match outcome {
                    Outcome::Applied => write!(f, "{c} at frame {frame}"),
                    Outcome::UnknownName => write!(f, "{c}: no such variable"),
                    Outcome::Gone => write!(f, "{c}: the object is gone"),
                    Outcome::Unsupported => write!(f, "{c}: not done from here"),
                    Outcome::Invalid => write!(f, "{c}: not a value a variable takes"),
                    Outcome::Refused => write!(f, "{c}: refused"),
                }
            }
        }
    }
}

/// The panel's status line: the commands applied in this run and the last one's fate.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub applied: u64,
    pub note: Option<CommandNote>,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.applied, &self.note) {
            (0, None) => f.write_str("Click a value to change it"),
            (0, Some(note)) => write!(f, "{note}"),
            (n, None) => write!(f, "Commands applied: {n} \u{b7} {NOT_ONE_TO_ONE}"),
            (n, Some(note)) => write!(
                f,
                "Commands applied: {n} \u{b7} {NOT_ONE_TO_ONE} \u{b7} {note}"
            ),
        }
    }
}

/// What the status line adds once a command changed the simulation.
pub const NOT_ONE_TO_ONE: &str = "not a 1:1 run";
