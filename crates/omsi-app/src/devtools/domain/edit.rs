//! Changing a script variable from the inspector: the value being typed ([`Edit`]), the
//! command it becomes, and the commands that wait for the start of the next frame
//! ([`Pending`]). A command is the protocol's own (`omsi-devtools-proto`) and passes its
//! shape check before it waits; the game applies it, at one point of the frame.

use super::inspect::Target;
use super::text::CommandNote;
use omsi_devtools_proto::{validate_command, Command, VarValue, MAX_TEXT};
use omsi_vehicle::edit::FileKey;

/// The longest number the field takes.
pub const NUMBER_MAX: usize = 32;

/// What a value being typed is of. One at a time, and each page asks only for its own, so
/// a line of one page is never taken for the same line number of another.
#[derive(Clone, Debug, PartialEq)]
pub enum EditTarget {
    /// A numeric variable, by its place in the reading's list.
    Number(usize),
    /// A string variable, by its place in the reading's list.
    Text(usize),
    /// A number of the player's vehicle's file, in the row `row` of the page's list.
    File { row: usize, field: FileField },
    /// A variable a paint scheme sets, by its row on the Setvar page.
    Setvar(usize),
    /// The weight, in kg, of the Cargo page (no variable and no file value: no command).
    CargoKg,
}

/// A value being typed into a line of the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub target: EditTarget,
    /// The variable's or the file value's name (a command names it so).
    pub name: String,
    /// What has been typed.
    pub text: String,
    /// Where the next typed character goes: a place among `text`'s characters (0 is before
    /// the first, `text`'s length is after the last).
    pub cursor: usize,
    /// What the field held when it opened (the value as the panel writes it).
    pub initial: String,
}

/// The number of a file value being typed.
#[derive(Clone, Debug, PartialEq)]
pub struct FileField {
    pub key: FileKey,
    /// Its place among the key's numbers.
    pub part: usize,
    /// The key's numbers when the field opened: the others are sent as they are.
    pub values: Vec<f32>,
}

/// The number `text` stands for: decimal point or comma, spaces around it left out. None
/// when it is no number, or none a variable can hold (not finite).
pub fn parse_number(text: &str) -> Option<f32> {
    text.trim()
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

impl Edit {
    /// A field opened on `target`, named `name`, holding `text` with the cursor at its end.
    pub fn open(target: EditTarget, name: impl Into<String>, text: impl Into<String>) -> Edit {
        let text = text.into();
        Edit {
            target,
            name: name.into(),
            cursor: text.chars().count(),
            initial: text.clone(),
            text,
        }
    }

    /// Nothing was typed: the field holds what it opened with. Sending it would write the
    /// value as the panel shortens it, so there is nothing to send.
    pub fn untouched(&self) -> bool {
        self.text == self.initial
    }

    /// Take the typed `text` at the cursor (no control characters; a number up to
    /// [`NUMBER_MAX`] characters, a string up to the protocol's limit).
    pub fn type_text(&mut self, text: &str) {
        let most = match self.target {
            EditTarget::Text(_) => MAX_TEXT,
            _ => NUMBER_MAX,
        };
        let room = most.saturating_sub(self.text.chars().count());
        let typed: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(room)
            .collect();
        self.cursor = self.cursor.min(self.text.chars().count());
        let at = self.byte_of(self.cursor);
        self.text.insert_str(at, &typed);
        self.cursor += typed.chars().count();
    }

    /// The byte of `text` where character `place` starts.
    fn byte_of(&self, place: usize) -> usize {
        self.text
            .char_indices()
            .nth(place)
            .map_or(self.text.len(), |(b, _)| b)
    }

    /// Backspace: the character before the cursor goes.
    pub fn backspace(&mut self) {
        self.cursor = self.cursor.min(self.text.chars().count());
        if self.cursor > 0 {
            let at = self.byte_of(self.cursor - 1);
            self.text.remove(at);
            self.cursor -= 1;
        }
    }

    /// Delete: the character after the cursor goes.
    pub fn delete_ahead(&mut self) {
        self.cursor = self.cursor.min(self.text.chars().count());
        if self.cursor < self.text.chars().count() {
            let at = self.byte_of(self.cursor);
            self.text.remove(at);
        }
    }

    /// The cursor goes `by` characters (negative: back), and stops at either end.
    pub fn move_cursor(&mut self, by: isize) {
        self.set_cursor(self.cursor.saturating_add_signed(by));
    }

    /// The cursor goes to the place `place` among the characters (or the end, when it is
    /// further).
    pub fn set_cursor(&mut self, place: usize) {
        self.cursor = place.min(self.text.chars().count());
    }

    /// The command that sets the variable or the file value to what was typed, or why there
    /// is none. (The Cargo page's weight is no command: [`EditTarget::CargoKg`] gives none.)
    pub fn command(&self) -> Result<Command, CommandNote> {
        let number =
            || parse_number(&self.text).ok_or_else(|| CommandNote::NotANumber(self.text.clone()));
        let command = match &self.target {
            EditTarget::File { field, .. } => {
                let mut values = field.values.clone();
                if let Some(slot) = values.get_mut(field.part) {
                    *slot = number()?;
                }
                // (the physics' own limits: a mass, a wheel of no size)
                field.key.check(&values).map_err(CommandNote::FileValue)?;
                Command::SetFileValue {
                    key: field.key.name(),
                    values,
                }
            }
            EditTarget::Text(_) => Command::SetVariable {
                name: self.name.clone(),
                value: VarValue::Text(self.text.clone()),
            },
            EditTarget::Number(_) | EditTarget::Setvar(_) => Command::SetVariable {
                name: self.name.clone(),
                value: VarValue::Float(number()?),
            },
            EditTarget::CargoKg => return Err(CommandNote::NotANumber(self.text.clone())),
        };
        // (the protocol's shape check; no file is reloaded from here)
        validate_command(&command, 0).map_err(CommandNote::NotValid)?;
        Ok(command)
    }
}

/// A command that waits for the start of the next frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    /// The object it is for.
    pub target: Target,
    /// That object as the panel, the log and the record name it.
    pub label: String,
    /// The coupled part whose file a file value is of (0: the front part's, the vehicle's
    /// own; the others have no file value to change).
    pub part: usize,
    pub command: Command,
}

/// What became of a command at the start of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Applied,
    /// The object has no variable of that name.
    UnknownName,
    /// The object is not there any more.
    Gone,
    /// Not a command the inspector sends.
    Unsupported,
    /// The command does not pass the protocol's shape check (a number that is not finite,
    /// a text too long or with control characters, a name that is none).
    Invalid,
    /// The game would not do it, and left everything as it was (the status line says why).
    Refused,
}

/// A command as the panel's status line and the log write it.
pub fn command_text(command: &Command) -> String {
    command.text(super::inspect::value_text)
}
