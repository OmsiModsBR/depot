//! Whether scripts compiled again can take the place of the running ones (developer mode's
//! script reload, for a vehicle type's program and a scenery object type's alike).

use omsi_script::Program;

/// Why scripts compiled again cannot take the place of the running ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptReloadError {
    /// The files have errors the running program does not have (each as the log writes it).
    Errors(Vec<String>),
    /// The variables are not the same ones in the same order (a varlist changed): the
    /// running objects' values would not fit. What differs first.
    Variables(String),
}

impl std::fmt::Display for ScriptReloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScriptReloadError::Errors(e) => match e.len() {
                0 => write!(f, "script error"),
                1 => write!(f, "{}", e[0]),
                n => write!(f, "{} (and {} more)", e[0], n - 1),
            },
            ScriptReloadError::Variables(what) => {
                write!(
                    f,
                    "the variable lists changed ({what}); load the object again"
                )
            }
        }
    }
}

/// Where two lists of names first differ, for [`ScriptReloadError::Variables`].
fn first_difference(kind: &str, old: &[String], new: &[String]) -> Option<String> {
    if old == new {
        return None;
    }
    Some(match old.iter().zip(new).position(|(a, b)| a != b) {
        Some(i) => format!("{kind} {}: {} became {}", i + 1, old[i], new[i]),
        None => format!("{} {kind}s became {}", old.len(), new.len()),
    })
}

/// `new`, the same files compiled again, when it can take the place of the running program
/// `old`: no error `old` does not have, and the same variables in the same order, so that
/// every running object's values keep their meaning. Nothing is changed:
/// [`super::ProgramSlot`]'s `replace` puts the result in use.
pub fn program_fits(old: &Program, new: Program) -> Result<Program, ScriptReloadError> {
    // (an error the running program has may have moved to another line; one more of the
    // same in the same file is a new one)
    let mut had: Vec<&omsi_script::ScriptError> = old.errors.iter().collect();
    let mut errors = Vec::new();
    for e in &new.errors {
        match had
            .iter()
            .position(|o| o.file == e.file && o.message == e.message)
        {
            Some(i) => {
                had.swap_remove(i);
            }
            None => errors.push(e.to_string()),
        }
    }
    if !errors.is_empty() {
        return Err(ScriptReloadError::Errors(errors));
    }
    if let Some(what) = first_difference("variable", &old.var_names, &new.var_names)
        .or_else(|| first_difference("string variable", &old.str_var_names, &new.str_var_names))
    {
        return Err(ScriptReloadError::Variables(what));
    }
    Ok(new)
}
