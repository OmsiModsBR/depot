//! The Events page: the triggers asked of the chosen vehicle with the macros their blocks
//! ran, and the macros its `{frame}` blocks start or stop running, as the game took them
//! from the vehicle's trace at the start of each frame ([`EventLog`]). The latest are
//! kept; the page shows them newest first.

use super::inspect::Target;
use std::collections::VecDeque;
use std::sync::Arc;

/// The most events the page keeps; older ones leave as newer ones come.
pub const EVENTS_KEPT: usize = 200;

/// A trigger asked of the chosen vehicle, as the game takes it from the vehicle's trace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// The trigger's name as it was asked for.
    pub name: String,
    /// The vehicle's scripts have a block for it, and it ran.
    pub ran: bool,
    /// The macros its block ran, in order, each with how deep it was called (1: by the
    /// trigger's block itself). The names are the program's own, shared.
    pub macros: Vec<(Arc<str>, u8)>,
    /// How many more macros it ran than the trace kept.
    pub more: u32,
}

impl From<(String, bool)> for Asked {
    fn from((name, ran): (String, bool)) -> Asked {
        Asked {
            name,
            ran,
            ..Asked::default()
        }
    }
}

/// What happened, in an event of the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind {
    /// A trigger was asked of the vehicle; `ran`: its scripts have a block for it, and it
    /// ran, with the macros it ran (and how many more than are kept).
    Trigger {
        ran: bool,
        macros: Vec<(Arc<str>, u8)>,
        more: u32,
    },
    /// The `{frame}` blocks ran the macro in this frame and had not in the frame before
    /// (`started`), or the other way round.
    FrameMacro { started: bool },
}

/// An event of the chosen vehicle's scripts.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptEvent {
    /// The frame at whose start the game took it from the vehicle (it was asked for
    /// between the start of the frame before and that moment).
    pub frame: u64,
    /// The simulation's time then, in seconds.
    pub time_s: f64,
    /// The trigger's or the macro's name.
    pub name: String,
    pub kind: EventKind,
}

/// The events kept for the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventLog {
    events: VecDeque<ScriptEvent>,
    /// How many events came since the log was last emptied (those that left included).
    pub seen: u64,
    /// The macros the `{frame}` blocks ran when they were last taken (none: not taken yet
    /// since the log was emptied).
    frame_macros: Option<Vec<Arc<str>>>,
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

    /// The macros the `{frame}` blocks ran since the last take, taken at the start of the
    /// frame `frame` (the simulation's time `time_s`), the blocks having run `frames`
    /// times: an event for each macro that runs now and did not (the first time, every
    /// macro that runs), and for each that ran and does not now. With no frame run (the
    /// game stands still) nothing is said: the list is of no frame.
    pub fn frame_macros_taken(
        &mut self,
        frame: u64,
        time_s: f64,
        names: Vec<Arc<str>>,
        frames: u32,
    ) {
        if frames == 0 {
            return;
        }
        let before = self.frame_macros.take().unwrap_or_default();
        let started: Vec<Arc<str>> = names
            .iter()
            .filter(|n| !before.contains(n))
            .cloned()
            .collect();
        let stopped: Vec<Arc<str>> = before
            .iter()
            .filter(|n| !names.contains(n))
            .cloned()
            .collect();
        for (name, started) in stopped
            .into_iter()
            .map(|n| (n, false))
            .chain(started.into_iter().map(|n| (n, true)))
        {
            self.push(ScriptEvent {
                frame,
                time_s,
                name: name.to_string(),
                kind: EventKind::FrameMacro { started },
            });
        }
        self.frame_macros = Some(names);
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

/// What a line of the Events page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventLine {
    /// A trigger asked of the vehicle.
    Trigger,
    /// A macro the trigger above it ran, `depth` deep (1: by the trigger's block itself).
    Macro { depth: u8 },
    /// How many more macros the trigger above ran than are shown.
    More,
    /// A macro the `{frame}` blocks run now and did not in the frame before.
    FrameStarted,
    /// A macro the `{frame}` blocks ran and do not now.
    FrameStopped,
}

/// A line of the Events page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventRow {
    /// When: the simulation's time and the frame (empty on a trigger's macro's line).
    pub when: String,
    pub name: String,
    /// False: the vehicle has no block for the trigger (the line is written dim). A
    /// macro's line, and the frame's, are true.
    pub ran: bool,
    pub line: EventLine,
}

impl EventRow {
    /// The lines of `e`: a trigger's, then one per macro it ran (and one for those not
    /// kept); a frame's macro's line.
    pub fn of(e: &ScriptEvent) -> Vec<EventRow> {
        let when = format!("{:.2} s · f{}", e.time_s, e.frame);
        match &e.kind {
            EventKind::Trigger { ran, macros, more } => {
                let mut rows = vec![EventRow {
                    when,
                    name: e.name.clone(),
                    ran: *ran,
                    line: EventLine::Trigger,
                }];
                rows.extend(macros.iter().map(|(name, depth)| EventRow {
                    when: String::new(),
                    name: name.to_string(),
                    ran: true,
                    line: EventLine::Macro { depth: *depth },
                }));
                if *more > 0 {
                    rows.push(EventRow {
                        when: String::new(),
                        name: format!("+{more}"),
                        ran: true,
                        line: EventLine::More,
                    });
                }
                rows
            }
            EventKind::FrameMacro { started } => vec![EventRow {
                when,
                name: e.name.clone(),
                ran: true,
                line: if *started {
                    EventLine::FrameStarted
                } else {
                    EventLine::FrameStopped
                },
            }],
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
