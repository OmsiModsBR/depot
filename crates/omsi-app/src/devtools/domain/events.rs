//! The Events page: the triggers asked of the chosen vehicle, as the game took them from
//! the vehicle's trace at the start of each frame ([`EventLog`]). The latest are kept; the
//! page shows them newest first.

use super::inspect::Target;
use std::collections::VecDeque;

/// The most events the page keeps; older ones leave as newer ones come.
pub const EVENTS_KEPT: usize = 200;

/// A trigger asked of the chosen vehicle.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptEvent {
    /// The frame at whose start the game took it from the vehicle (it was asked for
    /// between the start of the frame before and that moment).
    pub frame: u64,
    /// The simulation's time then, in seconds.
    pub time_s: f64,
    /// The trigger's name as it was asked for.
    pub name: String,
    /// The vehicle's scripts have a block for it, and it ran.
    pub ran: bool,
}

/// The events kept for the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventLog {
    events: VecDeque<ScriptEvent>,
    /// How many events came since the log was last emptied (those that left included).
    pub seen: u64,
}

impl EventLog {
    /// Add `event` as the newest; the oldest leaves when there are more than
    /// [`EVENTS_KEPT`].
    pub fn push(&mut self, event: ScriptEvent) {
        if self.events.len() == EVENTS_KEPT {
            self.events.pop_front();
        }
        self.events.push_back(event);
        self.seen += 1;
    }

    /// Forget everything: the events were another object's.
    pub fn clear(&mut self) {
        *self = EventLog::default();
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// The events kept, newest first.
    pub fn newest_first(&self) -> impl Iterator<Item = &ScriptEvent> {
        self.events.iter().rev()
    }
}

/// A line of the Events page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventRow {
    /// When: the simulation's time and the frame.
    pub when: String,
    pub name: String,
    /// False: the vehicle has no block for the trigger (the line is written dim).
    pub ran: bool,
}

impl EventRow {
    pub fn of(e: &ScriptEvent) -> EventRow {
        EventRow {
            when: format!("{:.2} s · f{}", e.time_s, e.frame),
            name: e.name.clone(),
            ran: e.ran,
        }
    }
}

/// The vehicle left behind with a trace when the player's vehicle is traced and the player
/// now sits in another: `traced` is what the trace was asked for, `traced_uid` the player's
/// vehicle then and `player_uid` the one now (`Player::uid`). The one left stands among the
/// placed vehicles under its own number; its trace must end and its events be dropped.
/// None when the traced vehicle is still the same one.
pub fn left_behind(
    traced: Option<Target>,
    traced_uid: Option<u64>,
    player_uid: Option<u64>,
) -> Option<Target> {
    match (traced, traced_uid) {
        (Some(Target::Player), Some(old)) if player_uid != Some(old) => Some(Target::Placed(old)),
        _ => None,
    }
}
