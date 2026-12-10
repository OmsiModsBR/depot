//! The compiled scripts of a vehicle type, and the one place they can be exchanged for a
//! newer build of the same files while vehicles of the type are running (developer mode's
//! script reload). Without a reload it is the program the type was loaded with. A scenery
//! object type holds its program in one as well.

use omsi_script::Program;
use std::sync::{Arc, OnceLock};

/// A type's program. It reads as the [`Program`] in use; [`ProgramSlot::replace`] puts
/// another in its place. The programs it held before stay alive as long as the slot, so a
/// reference taken before a replacement stays good.
pub struct ProgramSlot {
    program: Arc<Program>,
    /// The program that took this one's place.
    next: OnceLock<Box<ProgramSlot>>,
}

impl ProgramSlot {
    pub fn new(program: Arc<Program>) -> Self {
        Self {
            program,
            next: OnceLock::new(),
        }
    }

    /// The link that holds the program in use.
    fn latest(&self) -> &ProgramSlot {
        let mut slot = self;
        while let Some(next) = slot.next.get() {
            slot = next;
        }
        slot
    }

    /// The program in use, shared (not a copy of the program: the name keeps `program.clone()`
    /// meaning what it meant when the field was the `Arc` itself).
    #[allow(clippy::should_implement_trait)]
    pub fn clone(&self) -> Arc<Program> {
        self.latest().program.clone()
    }

    /// Put `program` in use from now on. The caller has checked that it fits the running
    /// vehicles (see `VehicleType::recompiled_scripts`) and calls between two frames.
    pub fn replace(&self, program: Arc<Program>) {
        let mut link = Box::new(ProgramSlot::new(program));
        while let Err(back) = self.latest().next.set(link) {
            link = back;
        }
    }

    /// The program in use, to change in place (a copy of it when it is shared), for whoever
    /// holds the type alone, as `Arc::make_mut` on the field did.
    pub fn make_mut(&mut self) -> &mut Program {
        if self.next.get().is_some() {
            return self.next.get_mut().expect("just seen").make_mut();
        }
        Arc::make_mut(&mut self.program)
    }

    /// Every program the slot held, the first one first and the one in use last: an object
    /// made from the slot before a replacement may still run an older one.
    pub fn generations(&self) -> Vec<Arc<Program>> {
        let mut all = vec![self.program.clone()];
        let mut slot = self;
        while let Some(next) = slot.next.get() {
            slot = next;
            all.push(slot.program.clone());
        }
        all
    }

    /// How many times the program was replaced.
    pub fn replaced(&self) -> usize {
        let mut n = 0;
        let mut slot = self;
        while let Some(next) = slot.next.get() {
            slot = next;
            n += 1;
        }
        n
    }
}

impl std::ops::Deref for ProgramSlot {
    type Target = Program;
    fn deref(&self) -> &Program {
        &self.latest().program
    }
}

impl From<Arc<Program>> for ProgramSlot {
    fn from(program: Arc<Program>) -> Self {
        Self::new(program)
    }
}

impl From<Program> for ProgramSlot {
    fn from(program: Program) -> Self {
        Self::new(Arc::new(program))
    }
}

impl AsRef<Program> for ProgramSlot {
    fn as_ref(&self) -> &Program {
        self
    }
}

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
/// [`ProgramSlot::replace`] puts the result in use.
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
