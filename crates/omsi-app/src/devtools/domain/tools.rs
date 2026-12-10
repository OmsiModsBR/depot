//! The tools' state in a game started in developer mode, and what the overlay draws of
//! them in a frame.

use super::edit::{command_text, Edit, Outcome, Pending};
use super::events::{EventLog, EventRow, ScriptEvent};
use super::inspect::{value_text, Sample, Target, TargetInfo};
use super::markers::{MarkRow, Marker, MarkerKind, MarkerSettings, MARKS_KEPT};
use super::performance::{perf_lines, PerfMeter};
use super::physics::{physics_lines, PhysicsLine, PhysicsReading};
use super::record::Recording;
use super::world::{world_lines, WorldReading};
use omsi_devtools_proto::Command;
use std::sync::Arc;
use winit::keyboard::KeyCode;

/// Why a game has its developer tools or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    /// The game was not started in developer mode: nothing of the tools exists.
    Off,
    On,
}

impl Availability {
    /// `dev`: the game was started with the developer mode's parameter. Nothing else
    /// counts: the tools are the same in every graphics mode, Vanilla's Direct3D 9
    /// renderer included, which draws them as it draws the rest of the interface.
    pub fn of(dev: bool) -> Availability {
        if dev {
            Availability::On
        } else {
            Availability::Off
        }
    }
}

/// The panel's pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The chosen object's numeric variables.
    #[default]
    Variables,
    /// Its string variables.
    Text,
    /// The chosen vehicle's motion as the physics left it.
    Physics,
    /// Where the chosen object stands and what is around it.
    World,
    /// The triggers asked of the chosen vehicle.
    Events,
    /// Where the frames' time goes.
    Perf,
    /// The objects there are to choose from.
    Objects,
    /// The run record's markers: which are written, and those of the record.
    Record,
}

impl Tab {
    pub const ALL: [Tab; 8] = [
        Tab::Variables,
        Tab::Text,
        Tab::Physics,
        Tab::World,
        Tab::Events,
        Tab::Perf,
        Tab::Objects,
        Tab::Record,
    ];
    pub const LABELS: [&'static str; 8] = [
        "Variables",
        "Text",
        "Physics",
        "World",
        "Events",
        "Perf",
        "Objects",
        "Record",
    ];

    pub fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// The developer tools of one run. A game has them only when it was started in developer
/// mode (`DevTools::for_run`).
#[derive(Debug)]
pub struct DevTools {
    /// The inspector's panel is open.
    pub panel: bool,
    pub tab: Tab,
    /// The object whose variables are shown.
    pub target: Target,
    /// The objects to choose from, as last listed.
    pub targets: Vec<TargetInfo>,
    /// Seconds until the list is made again (it is made while the panel shows it).
    pub(in crate::devtools) targets_due: f32,
    /// The chosen object as last listed (its name stays when it leaves the list's reach).
    pub chosen: Option<TargetInfo>,
    /// What the variables' names are filtered by.
    pub filter: String,
    /// The names of the variables pinned to the top of the Variables page (lower case), in
    /// the order they were pinned. They stay for the run, whatever object is chosen: an
    /// object that has a variable of a pinned name shows it first, filter or not.
    pub pinned: Vec<String>,
    /// The filter's field has the keyboard.
    pub filter_focus: bool,
    /// Keys the field took: their release is its too.
    pub(in crate::devtools) taken: std::collections::HashSet<KeyCode>,
    /// A press of the mouse the tools took: its release is theirs too.
    pub(in crate::devtools) pressed: bool,
    /// The chosen object's variables after the last frame's scripts.
    pub sample: Sample,
    /// The chosen vehicle's motion after the last frame, while the Physics page shows it
    /// (none: the page is not shown, or the object is no vehicle).
    pub physics: Option<PhysicsReading>,
    /// The world around the chosen object after the last frame, while the World page shows
    /// it.
    pub world: Option<WorldReading>,
    /// What the frames cost, while the Perf page shows it.
    pub perf: PerfMeter,
    /// The triggers asked of the chosen vehicle, while the Events page shows them.
    pub events: EventLog,
    /// The vehicle the game keeps a trace of the triggers of, for the Events page.
    pub(in crate::devtools) traced: Option<Target>,
    /// The player's vehicle (`Player::uid`) when the trace was put on it: the player's
    /// vehicle is another one after a change of vehicle.
    pub(in crate::devtools) traced_uid: Option<u64>,
    /// The run record, while the Record button is on.
    pub recording: Option<Recording>,
    /// What the panel says of the record last ended or refused (its file, or why not).
    pub record_note: Option<String>,
    /// Which markers the record gets, for the run.
    pub markers: MarkerSettings,
    /// The markers written to the record being written (or the last one), newest last.
    pub marks: std::collections::VecDeque<MarkRow>,
    /// The Mark button was pressed: the game writes a marker by hand to the record.
    pub(in crate::devtools) mark_asked: bool,
    /// The value being typed into a line of the panel; it has the keyboard.
    pub edit: Option<Edit>,
    /// The commands that wait for the start of the next frame.
    pub pending: Vec<Pending>,
    /// How many commands the game applied in this run. With any, the run is no 1:1
    /// comparison run.
    pub applied: u64,
    /// What the panel's status line says of the last command.
    pub command_note: Option<String>,
}

impl Default for DevTools {
    fn default() -> Self {
        DevTools {
            panel: false,
            tab: Tab::default(),
            target: Target::Player,
            targets: Vec::new(),
            targets_due: 0.0,
            chosen: None,
            filter: String::new(),
            pinned: Vec::new(),
            filter_focus: false,
            taken: Default::default(),
            pressed: false,
            sample: Sample::default(),
            physics: None,
            world: None,
            perf: PerfMeter::default(),
            events: EventLog::default(),
            traced: None,
            traced_uid: None,
            recording: None,
            record_note: None,
            markers: MarkerSettings::default(),
            marks: Default::default(),
            mark_asked: false,
            edit: None,
            pending: Vec::new(),
            applied: 0,
            command_note: None,
        }
    }
}

/// The most variables that can be pinned.
pub const PINS_MOST: usize = 32;

/// The longest filter the field takes.
pub const FILTER_MAX: usize = 48;

/// What a key does while the tools are there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAnswer {
    /// The key is the game's.
    Game,
    /// The tools took it.
    Taken,
}

impl DevTools {
    /// The tools of a run with that availability: none unless they are on.
    pub fn for_run(availability: Availability) -> Option<DevTools> {
        (availability == Availability::On).then(DevTools::default)
    }

    /// Apply what a click in the panel asked for.
    pub fn apply(&mut self, event: DevEvent) {
        match event {
            DevEvent::TogglePanel => {
                self.panel = !self.panel;
                // (nothing is read while the panel is closed: the Perf page starts anew)
                self.perf.stop();
                self.filter_focus = false;
                self.edit = None;
                self.targets_due = 0.0;
                // (a record goes on with the panel closed, and needs the readings)
                if !self.panel && self.recording.is_none() {
                    self.sample.clear();
                }
            }
            DevEvent::Tab(i) => {
                self.tab = Tab::ALL.get(i).copied().unwrap_or_default();
                self.filter_focus = false;
                self.edit = None;
                self.targets_due = 0.0;
            }
            DevEvent::Select(target) => {
                // (by the object itself: the list may have been made again since the click)
                if let Some(t) = self.targets.iter().find(|t| t.target == target) {
                    self.target = t.target;
                    self.chosen = Some(t.clone());
                    self.sample.clear();
                    self.tab = Tab::Variables;
                    self.edit = None;
                }
            }
            DevEvent::FocusFilter(on) => {
                self.filter_focus = on && self.panel;
                if self.filter_focus {
                    self.edit = None;
                }
            }
            DevEvent::EditVar(i) => {
                if let (true, Some(name), Some(v)) = (
                    self.panel,
                    self.sample.names.get(i),
                    self.sample.values.get(i),
                ) {
                    self.filter_focus = false;
                    self.edit = Some(Edit {
                        text_var: false,
                        index: i,
                        name: name.clone(),
                        text: value_text(*v),
                        initial: value_text(*v),
                    });
                }
            }
            DevEvent::EditText(i) => {
                if let (true, Some((name, text))) = (self.panel, self.sample.strings.get(i)) {
                    self.filter_focus = false;
                    self.edit = Some(Edit {
                        text_var: true,
                        index: i,
                        name: name.clone(),
                        text: text.clone(),
                        initial: text.clone(),
                    });
                }
            }
            DevEvent::ClearFilter => self.filter.clear(),
            DevEvent::PinVar(i) => {
                if let (true, Some(name)) = (self.panel, self.sample.names.get(i)) {
                    let name = name.to_lowercase();
                    match self.pinned.iter().position(|p| *p == name) {
                        Some(at) => {
                            self.pinned.remove(at);
                        }
                        None if self.pinned.len() < PINS_MOST => self.pinned.push(name),
                        None => {}
                    }
                }
            }
            DevEvent::ReloadScripts => self.ask_reload(),
            DevEvent::ToggleMarker(i) => {
                if let Some(kind) = MarkerKind::WATCHED.get(i) {
                    self.markers.toggle(*kind);
                }
            }
            DevEvent::HardBrake(up) => self.markers.step_hard_brake(up),
            // (the marker is the game's to write: it has the frame and the record)
            DevEvent::Mark => self.mark_asked = self.recording.is_some(),
            // (starting and ending a record is the game's: it opens the file)
            DevEvent::ToggleRecord => {}
        }
    }

    /// The vehicle whose triggers are wanted now: the chosen one, while the panel is open
    /// on the Events page or a run record is written. None otherwise: no trace is kept.
    pub fn wants_trace(&self) -> Option<Target> {
        let wanted = (self.panel && self.tab == Tab::Events) || self.recording.is_some();
        (wanted && !matches!(self.target, Target::Scenery(_))).then_some(self.target)
    }

    /// The game took `asked` (name, whether its block ran) from the traced vehicle at the
    /// start of frame `frame`, the simulation's time being `time_s`.
    pub fn triggers_taken(&mut self, frame: u64, time_s: f64, asked: Vec<(String, bool)>) {
        for (name, ran) in asked {
            self.events.push(ScriptEvent {
                frame,
                time_s,
                name,
                ran,
            });
        }
    }

    /// The markers `found` were written to the record at the frame `frame`, `sim_s`
    /// seconds into the simulation: the Record page lists them.
    pub fn marked(&mut self, found: &[Marker], frame: u64, sim_s: f64) {
        for marker in found {
            if self.marks.len() == MARKS_KEPT {
                self.marks.pop_front();
            }
            self.marks.push_back(MarkRow::of(marker, frame, sim_s));
        }
    }

    /// The reading started afresh (the player sits in another vehicle now): a value being
    /// typed was of a variable of the one before, and is dropped.
    pub fn reading_afresh(&mut self) {
        self.edit = None;
    }

    /// The chosen object is gone (its vehicle was removed, its tile unloaded): the
    /// inspector goes back to the player's vehicle.
    pub fn target_lost(&mut self) {
        self.target = Target::Player;
        self.chosen = None;
        self.sample.clear();
        self.edit = None;
    }

    /// A click outside the fields: they let go of the keyboard, and a value being typed is
    /// dropped. (`keep_filter`: the click was in the filter's field.)
    pub fn unfocus(&mut self, keep_filter: bool) {
        if !keep_filter {
            self.filter_focus = false;
        }
        self.edit = None;
    }

    /// Enter in a value's field: the typed value becomes a command that waits for the start
    /// of the next frame, or the status line says why it is none and the field stays.
    pub fn commit_edit(&mut self) {
        let Some(edit) = self.edit.as_ref() else {
            return;
        };
        // (Enter on a value nobody typed over changes nothing and marks nothing)
        if edit.untouched() {
            self.edit = None;
            return;
        }
        match edit.command() {
            Ok(command) => {
                self.command_note = Some(format!(
                    "{}: at the next frame's start",
                    command_text(&command)
                ));
                self.pending.push(Pending {
                    target: self.target,
                    label: self.title(),
                    command,
                });
                self.edit = None;
            }
            Err(why) => self.command_note = Some(why),
        }
    }

    /// The Reload button: the chosen vehicle's scripts are compiled again at the start of
    /// the next frame. A scenery object's are not reloaded.
    pub fn ask_reload(&mut self) {
        if !self.panel {
            return;
        }
        if matches!(self.target, Target::Scenery(_)) {
            self.command_note = Some("reload scripts: only a vehicle's".to_string());
            return;
        }
        let command = Command::ReloadScripts;
        // (one reload waits at a time)
        if self.pending.iter().any(|p| p.command == command) {
            return;
        }
        self.command_note = Some(format!(
            "{}: at the next frame's start",
            command_text(&command)
        ));
        self.pending.push(Pending {
            target: self.target,
            label: self.title(),
            command,
        });
    }

    /// The game refused `command` and says `why`: the status line says it.
    pub fn command_refused(&mut self, command: &Command, why: &str) {
        self.command_note = Some(format!("{}: {why}", command_text(command)));
    }

    /// The game applied or refused `pending` at the frame `frame`: the count and the status
    /// line follow.
    pub fn command_done(&mut self, pending: &Pending, outcome: Outcome, frame: u64) {
        let text = command_text(&pending.command);
        self.command_note = Some(match outcome {
            Outcome::Applied => {
                self.applied += 1;
                format!("{text} at frame {frame}")
            }
            Outcome::UnknownName => format!("{text}: no such variable"),
            Outcome::Gone => format!("{text}: the object is gone"),
            Outcome::Unsupported => format!("{text}: not done from here"),
            Outcome::Invalid => format!("{text}: not a value a variable takes"),
            Outcome::Refused => format!("{text}: refused"),
        });
    }

    /// Text typed while a field has the keyboard. True when the field took it.
    pub fn type_text(&mut self, text: &str) -> bool {
        if let (true, Some(edit)) = (self.panel, self.edit.as_mut()) {
            edit.type_text(text);
            return true;
        }
        if !(self.panel && self.filter_focus) {
            return false;
        }
        for c in text.chars().filter(|c| !c.is_control()) {
            if self.filter.chars().count() < FILTER_MAX {
                self.filter.push(c);
            }
        }
        true
    }

    /// A key, before the game sees it. While the filter's field has the keyboard every key
    /// is its own (Escape and Enter leave the field, Backspace deletes); otherwise every
    /// key is the game's.
    pub fn key(&mut self, code: KeyCode, pressed: bool) -> KeyAnswer {
        if !pressed {
            return if self.taken.remove(&code) {
                KeyAnswer::Taken
            } else {
                KeyAnswer::Game
            };
        }
        if self.panel && self.edit.is_some() {
            // a value's field has the keyboard: Enter sends it, Escape drops it
            match code {
                KeyCode::ShiftLeft
                | KeyCode::ShiftRight
                | KeyCode::ControlLeft
                | KeyCode::ControlRight
                | KeyCode::AltLeft
                | KeyCode::AltRight => return KeyAnswer::Game,
                KeyCode::Enter | KeyCode::NumpadEnter => self.commit_edit(),
                KeyCode::Escape => self.edit = None,
                KeyCode::Backspace | KeyCode::Delete => {
                    if let Some(edit) = self.edit.as_mut() {
                        edit.text.pop();
                    }
                }
                _ => {}
            }
            self.taken.insert(code);
            return KeyAnswer::Taken;
        }
        if !(self.panel && self.filter_focus) {
            return KeyAnswer::Game;
        }
        match code {
            KeyCode::ShiftLeft
            | KeyCode::ShiftRight
            | KeyCode::ControlLeft
            | KeyCode::ControlRight
            | KeyCode::AltLeft
            | KeyCode::AltRight => return KeyAnswer::Game,
            KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter => self.filter_focus = false,
            KeyCode::Backspace | KeyCode::Delete => {
                self.filter.pop();
            }
            _ => {}
        }
        self.taken.insert(code);
        KeyAnswer::Taken
    }

    /// A key's press was the field's as text (`type_text`): its release is the field's too.
    pub fn took_key(&mut self, code: KeyCode) {
        self.taken.insert(code);
    }

    /// The chosen object as the panel and the record name it.
    pub fn title(&self) -> String {
        self.chosen
            .as_ref()
            .filter(|c| c.target == self.target)
            .map(TargetInfo::label)
            .unwrap_or_else(|| "Player's vehicle".to_string())
    }

    /// The panel's status line: the commands applied in this run and the last one's fate.
    pub fn status(&self) -> String {
        let note = self.command_note.as_deref().unwrap_or("");
        match (self.applied, note.is_empty()) {
            (0, true) => "Click a value to change it".to_string(),
            (0, false) => note.to_string(),
            (n, true) => format!("Commands applied: {n} · not a 1:1 run"),
            (n, false) => format!("Commands applied: {n} · not a 1:1 run · {note}"),
        }
    }

    /// What the overlay draws of the tools this frame, at the run's time `now`.
    pub fn frame(&self, now: f64) -> DevFrame {
        DevFrame {
            badge: match (self.recording.is_some(), self.applied > 0) {
                (true, true) => BADGE_CHANGED_RECORDING.to_string(),
                (true, false) => BADGE_RECORDING.to_string(),
                (false, true) => BADGE_CHANGED.to_string(),
                (false, false) => BADGE.to_string(),
            },
            panel: self.panel.then(|| PanelFrame {
                tab: self.tab,
                title: self.title(),
                recording: self.recording.is_some(),
                record_note: match self.recording.as_ref() {
                    Some(r) => Some(format!("Recording to {}", r.file_name())),
                    None => self.record_note.clone(),
                },
                edit: self.edit.clone(),
                status: self.status(),
                changed: self.applied > 0,
                filter: self.filter.clone(),
                filter_focus: self.filter_focus,
                names: self.sample.names.clone(),
                values: self.sample.values.clone(),
                pinned: self
                    .sample
                    .names
                    .iter()
                    .map(|n| self.pinned.contains(&n.to_lowercase()))
                    .collect(),
                recent: (0..self.sample.values.len())
                    .map(|i| self.sample.recent(i, now))
                    .collect(),
                strings: self.sample.strings.clone(),
                physics: self.physics.as_ref().map(physics_lines),
                world: self.world.as_ref().map(world_lines),
                perf: self.perf.shown.as_ref().map(perf_lines),
                events: self.events.newest_first().map(EventRow::of).collect(),
                events_of_vehicle: !matches!(self.target, Target::Scenery(_)),
                markers: self.markers,
                marks: self.marks.iter().rev().cloned().collect(),
                targets: self
                    .targets
                    .iter()
                    .map(|t| TargetRow {
                        target: t.target,
                        label: t.label(),
                        distance: format!("{:.0} m", t.distance_m),
                        chosen: t.target == self.target,
                    })
                    .collect(),
            }),
        }
    }
}

/// The badge's text: screenshots and reports of a run in developer mode show it.
pub const BADGE: &str = "Developer mode";
/// The badge's text once a command changed the simulation in this run.
pub const BADGE_CHANGED: &str = "Developer mode · changed";
/// The badge's text while a run record is written of a run a command changed.
pub const BADGE_CHANGED_RECORDING: &str = "Developer mode · changed · REC";
/// The badge's text while a run record is written.
pub const BADGE_RECORDING: &str = "Developer mode · REC";

/// What a click in the tools asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DevEvent {
    /// The badge was clicked: the panel opens or closes.
    TogglePanel,
    /// A page of the panel was chosen (its place in [`Tab::ALL`]).
    Tab(usize),
    /// An object of the list was chosen (its place in the list).
    Select(Target),
    /// The filter's field takes or lets go of the keyboard.
    FocusFilter(bool),
    ClearFilter,
    /// The pin at the left of a numeric variable's line was clicked (its place in the
    /// values): the variable is pinned to the top of the list, or let go.
    PinVar(usize),
    /// The Record button: a run record starts, or the one being written ends.
    ToggleRecord,
    /// A numeric variable's line was clicked (its place in the values): its value is typed.
    EditVar(usize),
    /// A string variable's line was clicked (its place in the strings).
    EditText(usize),
    /// The Reload button: the chosen vehicle's scripts are compiled again from their files.
    ReloadScripts,
    /// A switch of the Record page: the markers of a kind (its place in
    /// [`MarkerKind::WATCHED`]) are written or not.
    ToggleMarker(usize),
    /// The Record page's buttons by the hard braking's deceleration: a step up (true) or
    /// down.
    HardBrake(bool),
    /// The Mark button: a marker by hand in the record being written.
    Mark,
}

/// A line of the objects' list.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetRow {
    /// The object the line is of.
    pub target: Target,
    pub label: String,
    pub distance: String,
    pub chosen: bool,
}

/// The inspector's panel in a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelFrame {
    pub tab: Tab,
    /// The chosen object's name.
    pub title: String,
    /// A run record is being written.
    pub recording: bool,
    /// The line under the title about the record: its file, or why there is none.
    pub record_note: Option<String>,
    /// The value being typed into a line.
    pub edit: Option<Edit>,
    /// The status line at the panel's foot.
    pub status: String,
    /// A command changed the simulation in this run.
    pub changed: bool,
    pub filter: String,
    pub filter_focus: bool,
    pub names: Arc<Vec<String>>,
    pub values: Vec<f32>,
    /// Per value: it changed a moment ago.
    pub recent: Vec<bool>,
    /// Per value: its variable is pinned to the top of the list.
    pub pinned: Vec<bool>,
    pub strings: Vec<(String, String)>,
    /// The Physics page's lines; none when the chosen object is no vehicle.
    pub physics: Option<Vec<PhysicsLine>>,
    /// The World page's lines; none when the chosen object is not there.
    pub world: Option<Vec<PhysicsLine>>,
    /// The Perf page's lines; none until the first numbers are there.
    pub perf: Option<Vec<PhysicsLine>>,
    /// The Events page's lines, newest first.
    pub events: Vec<EventRow>,
    /// The chosen object is a vehicle: only a vehicle's triggers are shown.
    pub events_of_vehicle: bool,
    /// Which markers the record gets.
    pub markers: MarkerSettings,
    /// The markers of the record, newest first.
    pub marks: Vec<MarkRow>,
    pub targets: Vec<TargetRow>,
}

/// What the overlay draws of the tools in a frame, owned so that it can cross to the
/// renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct DevFrame {
    /// The badge that says the run is in developer mode.
    pub badge: String,
    /// The inspector's panel, while it is open.
    pub panel: Option<PanelFrame>,
}
