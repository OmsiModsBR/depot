//! The tools' state in a game started in developer mode, and what the overlay draws of
//! them in a frame.

use super::inspect::{Sample, Target, TargetInfo};
use super::record::Recording;
use std::sync::Arc;
use winit::keyboard::KeyCode;

/// Why a game has its developer tools or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    /// The game was not started in developer mode: nothing of the tools exists.
    Off,
    /// Started in developer mode, but the window is drawn by Vanilla's Direct3D 9 renderer,
    /// which draws none of the tools.
    NotInVanilla,
    On,
}

impl Availability {
    /// `dev`: the game was started with the developer mode's parameter; `vanilla`: its
    /// window is drawn by the Direct3D 9 renderer.
    pub fn of(dev: bool, vanilla: bool) -> Availability {
        match (dev, vanilla) {
            (false, _) => Availability::Off,
            (true, true) => Availability::NotInVanilla,
            (true, false) => Availability::On,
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
    /// The objects there are to choose from.
    Objects,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Variables, Tab::Text, Tab::Objects];
    pub const LABELS: [&'static str; 3] = ["Variables", "Text", "Objects"];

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
    /// The filter's field has the keyboard.
    pub filter_focus: bool,
    /// Keys the field took: their release is its too.
    pub(in crate::devtools) taken: std::collections::HashSet<KeyCode>,
    /// A press of the mouse the tools took: its release is theirs too.
    pub(in crate::devtools) pressed: bool,
    /// The chosen object's variables after the last frame's scripts.
    pub sample: Sample,
    /// The run record, while the Record button is on.
    pub recording: Option<Recording>,
    /// What the panel says of the record last ended or refused (its file, or why not).
    pub record_note: Option<String>,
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
            filter_focus: false,
            taken: Default::default(),
            pressed: false,
            sample: Sample::default(),
            recording: None,
            record_note: None,
        }
    }
}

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
                self.filter_focus = false;
                self.targets_due = 0.0;
                // (a record goes on with the panel closed, and needs the readings)
                if !self.panel && self.recording.is_none() {
                    self.sample.clear();
                }
            }
            DevEvent::Tab(i) => {
                self.tab = Tab::ALL.get(i).copied().unwrap_or_default();
                self.filter_focus = false;
                self.targets_due = 0.0;
            }
            DevEvent::Select(target) => {
                // (by the object itself: the list may have been made again since the click)
                if let Some(t) = self.targets.iter().find(|t| t.target == target) {
                    self.target = t.target;
                    self.chosen = Some(t.clone());
                    self.sample.clear();
                    self.tab = Tab::Variables;
                }
            }
            DevEvent::FocusFilter(on) => self.filter_focus = on && self.panel,
            DevEvent::ClearFilter => self.filter.clear(),
            // (starting and ending a record is the game's: it opens the file)
            DevEvent::ToggleRecord => {}
        }
    }

    /// The chosen object is gone (its vehicle was removed, its tile unloaded): the
    /// inspector goes back to the player's vehicle.
    pub fn target_lost(&mut self) {
        self.target = Target::Player;
        self.chosen = None;
        self.sample.clear();
    }

    /// Text typed while the filter's field has the keyboard. True when the field took it.
    pub fn type_text(&mut self, text: &str) -> bool {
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
        title_of(self.chosen.as_ref(), self.target)
    }

    /// What the overlay draws of the tools this frame, at the run's time `now`.
    pub fn frame(&self, now: f64) -> DevFrame {
        DevFrame {
            badge: if self.recording.is_some() {
                BADGE_RECORDING.to_string()
            } else {
                BADGE.to_string()
            },
            recording: self.recording.is_some(),
            panel: self.panel.then(|| PanelFrame {
                tab: self.tab,
                title: self.title(),
                recording: self.recording.is_some(),
                record_note: match self.recording.as_ref() {
                    Some(r) => Some(format!("Recording to {}", r.file_name())),
                    None => self.record_note.clone(),
                },
                filter: self.filter.clone(),
                filter_focus: self.filter_focus,
                names: self.sample.names.clone(),
                values: self.sample.values.clone(),
                recent: (0..self.sample.values.len())
                    .map(|i| self.sample.recent(i, now))
                    .collect(),
                strings: self.sample.strings.clone(),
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
    /// The Record button: a run record starts, or the one being written ends.
    ToggleRecord,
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
    pub filter: String,
    pub filter_focus: bool,
    pub names: Arc<Vec<String>>,
    pub values: Vec<f32>,
    /// Per value: it changed a moment ago.
    pub recent: Vec<bool>,
    pub strings: Vec<(String, String)>,
    pub targets: Vec<TargetRow>,
}

/// What the overlay draws of the tools in a frame, owned so that it can cross to the
/// renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct DevFrame {
    /// The badge that says the run is in developer mode.
    pub badge: String,
    /// A record is being written: the badge says so and is wider.
    pub recording: bool,
    /// The inspector's panel, while it is open.
    pub panel: Option<PanelFrame>,
}

/// The object `target` as the panel and the record name it, `chosen` being what the list
/// last told of the choice. (A function of the two fields, so that the record can ask for
/// the name while it is itself borrowed from the tools.)
pub fn title_of(chosen: Option<&TargetInfo>, target: Target) -> String {
    chosen
        .filter(|c| c.target == target)
        .map(TargetInfo::label)
        .unwrap_or_else(|| "Player's vehicle".to_string())
}
