//! The compiled scripts of a vehicle type, and the one place they can be exchanged for a
//! newer build of the same files while vehicles of the type are running (developer mode's
//! script reload). Without a reload it is the program the type was loaded with.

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
