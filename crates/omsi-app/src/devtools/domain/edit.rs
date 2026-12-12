//! Changing a script variable from the inspector: the value being typed ([`Edit`]), the
//! command it becomes, and the commands that wait for the start of the next frame
//! ([`Pending`]). A command is the protocol's own (`omsi-devtools-proto`) and passes its
//! shape check before it waits; the game applies it, at one point of the frame.

use super::inspect::Target;
use super::text::CommandNote;
use omsi_devtools_proto::{validate_command, Command, VarValue, MAX_TEXT};

/// The longest number the field takes.
pub const NUMBER_MAX: usize = 32;

/// A value being typed into a line of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// A string variable's text (else a numeric variable's value).
    pub text_var: bool,
    /// The variable's place in its list.
    pub index: usize,
    pub name: String,
    /// What has been typed.
    pub text: String,
    /// What the field held when it opened (the value as the panel writes it).
    pub initial: String,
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

    /// Take the typed `text` (no control characters; a number up to [`NUMBER_MAX`]
    /// characters, a string up to the protocol's limit).
    pub fn type_text(&mut self, text: &str) {
        let most = if self.text_var { MAX_TEXT } else { NUMBER_MAX };
        let room = most.saturating_sub(self.text.chars().count());
        self.text
            .extend(text.chars().filter(|c| !c.is_control()).take(room));
    }

    /// The command that sets the variable to what was typed, or why there is none.
    pub fn command(&self) -> Result<Command, CommandNote> {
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
        Command::ReloadSounds => "reload sounds".to_string(),
        Command::Subscribe { names } => format!("subscribe to {} names", names.len()),
    }
}
