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

/// A value being typed into a line of the panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    /// A string variable's text (else a numeric variable's value).
    pub text_var: bool,
    /// The variable's place in its list.
    pub index: usize,
    pub name: String,
    /// What has been typed.
    pub text: String,
    /// Where the next typed character goes: a place among `text`'s characters (0 is before
    /// the first, `text`'s length is after the last).
    pub cursor: usize,
    /// What the field held when it opened (the value as the panel writes it).
    pub initial: String,
    /// A number of the player's vehicle's file (else a variable's value).
    pub file: Option<FileField>,
    /// The weight, in kg, of the Load page (a number that is no variable and no file value).
    pub load: bool,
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
    /// Nothing was typed: the field holds what it opened with. Sending it would write the
    /// value as the panel shortens it, so there is nothing to send.
    pub fn untouched(&self) -> bool {
        self.text == self.initial
    }

    /// Take the typed `text` at the cursor (no control characters; a number up to
    /// [`NUMBER_MAX`] characters, a string up to the protocol's limit).
    pub fn type_text(&mut self, text: &str) {
        let most = if self.text_var { MAX_TEXT } else { NUMBER_MAX };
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

    /// The command that sets the variable to what was typed, or why there is none.
    pub fn command(&self) -> Result<Command, CommandNote> {
        if let Some(field) = &self.file {
            let number = parse_number(&self.text)
                .ok_or_else(|| CommandNote::NotANumber(self.text.clone()))?;
            let mut values = field.values.clone();
            if let Some(slot) = values.get_mut(field.part) {
                *slot = number;
            }
            // (the physics' own limits: a mass, a wheel of no size)
            field.key.check(&values).map_err(CommandNote::FileValue)?;
            let command = Command::SetFileValue {
                key: field.key.name(),
                values,
            };
            validate_command(&command, 0).map_err(CommandNote::NotValid)?;
            return Ok(command);
        }
        let value = if self.text_var {
            VarValue::Text(self.text.clone())
        } else {
            VarValue::Float(
                parse_number(&self.text)
                    .ok_or_else(|| CommandNote::NotANumber(self.text.clone()))?,
            )
        };
        let command = Command::SetVariable {
            name: self.name.clone(),
            value,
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
    match command {
        Command::SetVariable { name, value } => match value {
            VarValue::Float(v) => format!("{name} = {}", super::inspect::value_text(*v)),
            VarValue::Text(t) => format!("{name} = \"{t}\""),
        },
        Command::Reload { file_index } => format!("reload file {file_index}"),
        Command::ReloadScripts => "reload scripts".to_string(),
        Command::SetFileValue { key, values } => {
            let numbers: Vec<String> = values
                .iter()
                .map(|v| omsi_vehicle::edit::value_text(*v))
                .collect();
            format!("{key} = {}", numbers.join(" "))
        }
        Command::RevertFileValues => "file values put back".to_string(),
        Command::Subscribe { names } => format!("subscribe to {} names", names.len()),
    }
}
