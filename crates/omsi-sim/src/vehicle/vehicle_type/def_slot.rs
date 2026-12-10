//! A type's definition (its `.bus` file as read) in a slot another can take the place of,
//! between two frames: the developer mode's file values (`omsi_vehicle::edit`) change a
//! running vehicle this way. Read through `Deref`, it is the `Vehicle` it holds, so the
//! game reads `ty.def` as it always did; a game that never replaces one reads the very
//! definition it loaded, at the cost of one atomic load a read.

use omsi_vehicle::Vehicle;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// How many times a type's definition can be replaced in a run. The definitions replaced
/// stay alive with the slot (a reference taken before a replacement stays good), so the
/// history is bounded: past it, [`DefSlot::replace`] refuses and the vehicle is loaded
/// again to go on.
pub const DEF_REPLACEMENTS_MOST: usize = 512;

/// A type's definition. It reads as the [`Vehicle`] in use; [`DefSlot::replace`] puts
/// another in its place. A read is one load whatever the history: the definitions that
/// took the first one's place are kept in a list made at the first replacement, and the
/// number of them says which is in use.
pub struct DefSlot {
    def: Vehicle,
    /// The definitions that took the first one's place, in order (made when needed).
    later: OnceLock<Box<[OnceLock<Vehicle>]>>,
    /// How many of `later` were put in use: the last of them is the one in use.
    replaced: AtomicUsize,
}

impl DefSlot {
    pub fn new(def: Vehicle) -> Self {
        Self {
            def,
            later: OnceLock::new(),
            replaced: AtomicUsize::new(0),
        }
    }

    /// Put `def` in use from now on, for every holder of the type; `def` back, and nothing
    /// changed, once the slot has held [`DEF_REPLACEMENTS_MOST`] replacements. The caller
    /// calls between two frames, from one thread, and rebuilds what was made of the
    /// definition before (a rigid body: `VehicleInstance::refit_rigid_body`).
    pub fn replace(&self, def: Vehicle) -> Result<(), Vehicle> {
        let n = self.replaced.load(Ordering::Acquire);
        let later = self.later.get_or_init(|| {
            (0..DEF_REPLACEMENTS_MOST)
                .map(|_| OnceLock::new())
                .collect()
        });
        let Some(slot) = later.get(n) else {
            return Err(def);
        };
        slot.set(def)?;
        self.replaced.store(n + 1, Ordering::Release);
        Ok(())
    }

    /// How many times the definition was replaced.
    pub fn replaced(&self) -> usize {
        self.replaced.load(Ordering::Acquire)
    }
}

impl std::ops::Deref for DefSlot {
    type Target = Vehicle;
    fn deref(&self) -> &Vehicle {
        match self.replaced.load(Ordering::Acquire) {
            0 => &self.def,
            n => self
                .later
                .get()
                .and_then(|l| l.get(n - 1))
                .and_then(|d| d.get())
                .unwrap_or(&self.def),
        }
    }
}

impl std::ops::DerefMut for DefSlot {
    /// The definition in use, to change in place, for whoever holds the type alone.
    fn deref_mut(&mut self) -> &mut Vehicle {
        match *self.replaced.get_mut() {
            0 => &mut self.def,
            n => match self
                .later
                .get_mut()
                .and_then(|l| l.get_mut(n - 1))
                .and_then(|d| d.get_mut())
            {
                Some(d) => d,
                None => &mut self.def,
            },
        }
    }
}

impl From<Vehicle> for DefSlot {
    fn from(def: Vehicle) -> Self {
        Self::new(def)
    }
}

impl Default for DefSlot {
    fn default() -> Self {
        Self::new(Vehicle::default())
    }
}

impl AsRef<Vehicle> for DefSlot {
    fn as_ref(&self) -> &Vehicle {
        self
    }
}

impl std::fmt::Debug for DefSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}
