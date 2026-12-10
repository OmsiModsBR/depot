//! A type's definition (its `.bus` file as read) in a slot another can take the place of,
//! between two frames: the developer mode's file values (`omsi_vehicle::edit`) change a
//! running vehicle this way. Read through `Deref`, it is the `Vehicle` it holds, so the
//! game reads `ty.def` as it always did; a game that never replaces one reads the very
//! definition it loaded.

use omsi_vehicle::Vehicle;
use std::sync::OnceLock;

/// A type's definition. It reads as the [`Vehicle`] in use; [`DefSlot::replace`] puts
/// another in its place. The definitions it held before stay alive as long as the slot, so
/// a reference taken before a replacement stays good (the frame that took it finishes with
/// the values it began with).
pub struct DefSlot {
    def: Vehicle,
    /// The definition that took this one's place.
    next: OnceLock<Box<DefSlot>>,
}

impl DefSlot {
    pub fn new(def: Vehicle) -> Self {
        Self {
            def,
            next: OnceLock::new(),
        }
    }

    /// The link that holds the definition in use.
    fn latest(&self) -> &DefSlot {
        let mut slot = self;
        while let Some(next) = slot.next.get() {
            slot = next;
        }
        slot
    }

    /// Put `def` in use from now on, for every holder of the type. The caller calls
    /// between two frames, and rebuilds what was made of the definition before (a rigid
    /// body: `VehicleInstance::refit_rigid_body`).
    pub fn replace(&self, def: Vehicle) {
        let mut link = Box::new(DefSlot::new(def));
        while let Err(back) = self.latest().next.set(link) {
            link = back;
        }
    }

    /// How many times the definition was replaced.
    pub fn replaced(&self) -> usize {
        let mut n = 0;
        let mut slot = self;
        while let Some(next) = slot.next.get() {
            slot = next;
            n += 1;
        }
        n
    }

    /// The definition in use, to change in place, for whoever holds the type alone.
    fn latest_mut(&mut self) -> &mut Vehicle {
        if self.next.get().is_some() {
            return self.next.get_mut().expect("just seen").latest_mut();
        }
        &mut self.def
    }
}

impl std::ops::Deref for DefSlot {
    type Target = Vehicle;
    fn deref(&self) -> &Vehicle {
        &self.latest().def
    }
}

impl std::ops::DerefMut for DefSlot {
    fn deref_mut(&mut self) -> &mut Vehicle {
        self.latest_mut()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replaced_definition_is_read_and_an_old_reference_stays_good() {
        let slot = DefSlot::new(Vehicle {
            mass: 10.0,
            ..Default::default()
        });
        let before: &Vehicle = &slot;
        slot.replace(Vehicle {
            mass: 12.0,
            ..Default::default()
        });
        assert_eq!(before.mass, 10.0);
        assert_eq!(slot.mass, 12.0);
        slot.replace(Vehicle {
            mass: 14.0,
            ..Default::default()
        });
        assert_eq!(slot.mass, 14.0);
        assert_eq!(slot.replaced(), 2);
    }

    #[test]
    fn a_change_in_place_reaches_the_definition_in_use() {
        let mut slot = DefSlot::new(Vehicle::default());
        slot.replace(Vehicle {
            mass: 3.0,
            ..Default::default()
        });
        slot.mass = 5.0;
        assert_eq!(slot.mass, 5.0);
    }
}
