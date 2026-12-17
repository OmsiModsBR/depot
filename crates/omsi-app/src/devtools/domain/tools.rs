//! The tools' state in a game started in developer mode, and what the overlay draws of
//! them in a frame.

use super::cargo::{CargoFrame, SimCargo, WorldFlag, CARGO_KG_STEP};
use super::constfiles::{ConstPage, ConstRow};
use super::drawings::{Drawing, Drawings, Picture};
use super::edit::{parse_number, Edit, EditTarget, FileField, Outcome, Pending};
use super::events::{EventKind, EventLog, EventRow, ScriptEvent};
use super::file_values::{FileBases, FileView};
use super::history::{Graph, History};
use super::inspect::{value_text, Sample, Target, TargetInfo};
use super::lines::InfoLine;
use super::markers::{MarkRow, Marker, MarkerKind, MarkerSettings, MARKS_KEPT};
use super::performance::PerfMeter;
use super::physics::{physics_lines, PhysicsReading};
use super::record::Recording;
use super::setvars::SetvarReading;
use super::text::{Badge, CommandNote, RecordNote, Status, Title};
use super::world::{world_lines, WorldReading};
use glam::Vec2;
use omsi_devtools_proto::Command;
use omsi_sim::TriggerAsked;
use omsi_ui::Rect;
use omsi_vehicle::edit::CameraList;
use std::sync::Arc;
use winit::keyboard::KeyCode;

/// The panel's pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The chosen object's numeric variables.
    #[default]
    Variables,
    /// Its string variables.
    Text,
    /// The constfiles of its scripts, with their values.
    Consts,
    /// The variables its paint schemes set (`[setvar]`), to change.
    Setvars,
    /// The chosen vehicle's motion as the physics left it.
    Physics,
    /// The player's vehicle's mirrors as its file gives them, to change and save.
    Cameras,
    /// Where the chosen object stands and what is around it.
    World,
    /// The triggers asked of the chosen vehicle, and the macros its scripts run.
    Events,
    /// Where the frames' time goes.
    Perf,
    /// The objects there are to choose from.
    Objects,
    /// The run record's markers: which are written, and those of the record.
    Record,
    /// The drawings over the world, switched on and off.
    Draw,
    /// Weights put in the player's vehicle, as a load of passengers would be.
    Cargo,
}

/// What the Physics page shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhysicsView {
    /// The vehicle's motion as the physics left it, read only.
    #[default]
    Reading,
    /// The values of the player's vehicle's own file, to change in the running game and
    /// save to the file.
    File,
}

impl PhysicsView {
    pub const ALL: [PhysicsView; 2] = [PhysicsView::Reading, PhysicsView::File];
    pub const LABELS: [&'static str; 2] = ["Reading", "File values"];

    pub fn index(self) -> usize {
        PhysicsView::ALL
            .iter()
            .position(|v| *v == self)
            .unwrap_or(0)
    }
}

/// The file's camera lists the Cameras page shows, in the order of its view buttons
/// (`CAMERA_VIEW_LABELS`): the mirrors, the driver's cameras, the passengers'.
pub const CAMERA_VIEWS: [CameraList; 3] = [CameraList::Mirror, CameraList::Driver, CameraList::Pax];
pub const CAMERA_VIEW_LABELS: [&str; 3] = ["Mirrors", "Driver", "Passengers"];

/// The place of the camera list `list` among the Cameras page's view buttons.
pub fn camera_view_index(list: CameraList) -> usize {
    match list {
        CameraList::Mirror => 0,
        CameraList::Driver => 1,
        CameraList::Pax => 2,
    }
}

impl Tab {
    pub const ALL: [Tab; 13] = [
        Tab::Variables,
        Tab::Text,
        Tab::Consts,
        Tab::Setvars,
        Tab::Physics,
        Tab::Cameras,
        Tab::World,
        Tab::Events,
        Tab::Perf,
        Tab::Objects,
        Tab::Record,
        Tab::Draw,
        Tab::Cargo,
    ];
    pub const LABELS: [&'static str; 13] = [
        "Variables",
        "Text",
        "Constants",
        "Setvar",
        "Physics",
        "Cameras",
        "World",
        "Events",
        "Perf",
        "Objects",
        "Recording",
        "3D",
        "Cargo",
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
    /// Seconds until the Physics page reads the vehicle again.
    pub(in crate::devtools) physics_due: f32,
    /// The chosen object as last listed (its name stays when it leaves the list's reach).
    pub chosen: Option<TargetInfo>,
    /// The player's vehicle the chosen object's name was last checked against (none: the
    /// player has no vehicle).
    player_vehicle: Option<u64>,
    /// What the variables' names are filtered by.
    pub filter: String,
    /// The names of the variables pinned to the top of the Variables page (lower case), in
    /// the order they were pinned. They stay for the run, whatever object is chosen: an
    /// object that has a variable of a pinned name shows it first, filter or not.
    ///
    /// The names are compared in lower case on purpose: OMSI's variable names do not tell
    /// upper case from lower, so `Velocity` and `velocity` are one variable.
    pinned: Vec<String>,
    /// Per value of the reading: its variable is pinned. Made when a pin changes or the
    /// reading turns to other names, not for every picture.
    pin_mask: Arc<Vec<bool>>,
    /// The names `pin_mask` was made for.
    pin_mask_of: Arc<Vec<Arc<str>>>,
    /// The pinned variables' values over the last seconds, for the Variables page's graph.
    pub history: History,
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
    /// What the Physics page shows: the reading or the file's values.
    pub physics_view: PhysicsView,
    /// What the Cameras page shows.
    pub camera_view: CameraList,
    /// The coupled part whose cameras the Cameras page lists (0: the front part's).
    pub file_part: usize,
    /// How many parts the player's vehicle has, the front one included (0 until read).
    pub file_parts: usize,
    /// A camera of the player's vehicle to look through, asked by the Cameras page (the
    /// game switches its view to it before the frame is drawn).
    pub go_to: Option<(CameraList, usize)>,
    /// The player's vehicle's file values, while the Physics page shows them.
    pub file: Option<FileView>,
    /// The vehicle files as they are on the disk, each from the first change of one of its
    /// values on (what a revert goes back to, and a save compares with).
    pub file_bases: FileBases,
    /// Where the last save kept the file as it was.
    pub save_note: Option<String>,
    /// The keys of the player's vehicle's file that have a line of their own in it.
    pub(in crate::devtools) file_given:
        Option<(std::path::PathBuf, Vec<omsi_vehicle::edit::FileKey>)>,
    /// The Constants page's lines of the chosen object's scripts, made again when they are
    /// another program's.
    pub consts: ConstPage,
    /// The chosen vehicle's paint schemes' variables after the last frame, while the Setvar
    /// page shows them (none: the page is not shown, or the object is no vehicle).
    pub setvars: Option<SetvarReading>,
    /// The world around the chosen object after the last frame, while the World page shows
    /// it.
    pub world: Option<WorldReading>,
    /// What the frames cost, while the Perf page shows it.
    pub perf: PerfMeter,
    /// The triggers asked of the chosen vehicle and the macros its scripts ran, while the
    /// Events page shows them.
    pub events: EventLog,
    /// The page's lines of `events`, newest first: made again when events come, not for
    /// every picture.
    pub(in crate::devtools) event_rows: Arc<Vec<EventRow>>,
    /// The triggers taken from the traced vehicle on their way to `events` (kept for its
    /// room).
    pub(in crate::devtools) asked: Vec<TriggerAsked>,
    /// The vehicle the game keeps a trace of the triggers of, for the Events page.
    pub(in crate::devtools) traced: Option<Target>,
    /// The player's vehicle (`Player::uid`) when the trace was put on it: the player's
    /// vehicle is another one after a change of vehicle.
    pub(in crate::devtools) traced_uid: Option<u64>,
    /// The run record, while the Record button is on.
    pub recording: Option<Recording>,
    /// What the panel says of the record last ended or refused (its file, or why not).
    pub record_note: Option<RecordNote>,
    /// Which markers the record gets, for the run.
    pub markers: MarkerSettings,
    /// The markers written to the record being written (or the last one), newest last.
    pub marks: std::collections::VecDeque<MarkRow>,
    /// The Mark button was pressed: the game writes a marker by hand to the record.
    pub(in crate::devtools) mark_asked: bool,
    /// The value being typed into a line of the panel; it has the keyboard.
    pub edit: Option<Edit>,
    /// Where the field of that value was drawn last (x, y, width, height in the interface's
    /// units), for a click in it to move the cursor instead of ending the typing.
    edit_field: Option<Rect>,
    /// The weights of the Cargo page.
    pub cargo: SimCargo,
    /// The weights changed since the run record and the count of commands last took them.
    cargo_unwritten: bool,
    /// The mouse holds a free weight (said every frame it does): the change is one command
    /// when it lets go, however far the weight was dragged.
    cargo_held: bool,
    /// The commands that wait for the start of the next frame.
    pub pending: Vec<Pending>,
    /// How many commands the game applied in this run. With any, the run is no 1:1
    /// comparison run.
    pub applied: u64,
    /// What the panel's status line says of the last command.
    pub command_note: Option<CommandNote>,
    /// The drawings over the world that are on (the 3D page). They stay on with the panel
    /// closed.
    pub drawings: Drawings,
}

impl Default for DevTools {
    fn default() -> Self {
        DevTools {
            panel: false,
            tab: Tab::default(),
            target: Target::Player,
            targets: Vec::new(),
            targets_due: 0.0,
            physics_due: 0.0,
            chosen: None,
            player_vehicle: None,
            filter: String::new(),
            pinned: Vec::new(),
            history: History::default(),
            pin_mask: Arc::default(),
            pin_mask_of: Arc::default(),
            filter_focus: false,
            taken: Default::default(),
            pressed: false,
            sample: Sample::default(),
            physics: None,
            physics_view: PhysicsView::default(),
            camera_view: CameraList::Mirror,
            file_part: 0,
            file_parts: 0,
            go_to: None,
            file: None,
            file_bases: FileBases::default(),
            save_note: None,
            file_given: None,
            consts: ConstPage::default(),
            setvars: None,
            world: None,
            perf: PerfMeter::default(),
            events: EventLog::default(),
            event_rows: Arc::default(),
            asked: Vec::new(),
            traced: None,
            traced_uid: None,
            recording: None,
            record_note: None,
            markers: MarkerSettings::default(),
            marks: Default::default(),
            mark_asked: false,
            edit: None,
            edit_field: None,
            cargo: SimCargo::default(),
            cargo_unwritten: false,
            cargo_held: false,
            pending: Vec::new(),
            applied: 0,
            command_note: None,
            drawings: Drawings::default(),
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
    /// The tools of a run: none unless the game was started with the developer mode's
    /// parameter (`dev`). Nothing else counts: the tools are the same in every graphics
    /// mode, Vanilla's Direct3D 9 renderer included, which draws them as it draws the
    /// rest of the interface.
    pub fn for_run(dev: bool) -> Option<DevTools> {
        dev.then(DevTools::default)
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
            DevEvent::EditCursor(place) => {
                if let Some(edit) = self.edit.as_mut() {
                    edit.set_cursor(place);
                }
            }
            DevEvent::EditVar(i) => {
                if let (true, Some(name), Some(v)) = (
                    self.panel,
                    self.sample.names.get(i),
                    self.sample.values.get(i),
                ) {
                    self.filter_focus = false;
                    self.edit = Some(Edit::open(
                        EditTarget::Number(i),
                        name.to_string(),
                        value_text(*v),
                    ));
                }
            }
            DevEvent::EditText(i) => {
                if let (true, Some((name, text))) = (self.panel, self.sample.strings.get(i)) {
                    self.filter_focus = false;
                    self.edit = Some(Edit::open(
                        EditTarget::Text(i),
                        name.to_string(),
                        text.clone(),
                    ));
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
                    self.make_pin_mask();
                }
            }
            DevEvent::ReloadScripts => self.ask_reload(Command::ReloadScripts),
            DevEvent::ReloadSounds => self.ask_reload(Command::ReloadSounds),
            DevEvent::Draw(drawing) => {
                if self.panel {
                    self.drawings.flip(drawing);
                }
            }
            DevEvent::PhysicsView(i) => {
                self.physics_view = PhysicsView::ALL.get(i).copied().unwrap_or_default();
                self.edit = None;
            }
            DevEvent::EditFile(i) => {
                if let (true, Some(FileView::Rows { rows, .. })) = (self.panel, self.file.as_ref())
                {
                    if let Some(row) = rows.get(i) {
                        self.filter_focus = false;
                        self.edit = Some(Edit::open(
                            EditTarget::File {
                                row: i,
                                field: FileField {
                                    key: row.key,
                                    part: row.part,
                                    values: row.values.clone(),
                                },
                            },
                            row.key.name(),
                            omsi_vehicle::edit::value_text(row.value()),
                        ));
                    }
                }
            }
            DevEvent::CameraView(i) => {
                self.camera_view = CAMERA_VIEWS.get(i).copied().unwrap_or(CameraList::Mirror);
                self.edit = None;
            }
            DevEvent::FilePart(i) => {
                self.file_part = i.min(self.file_parts.saturating_sub(1));
                self.edit = None;
            }
            DevEvent::GoToCamera(i) => {
                let list = self.camera_view;
                if self.panel && list != CameraList::Mirror {
                    self.go_to = Some((list, i));
                }
            }
            DevEvent::RevertFile => self.ask_revert(),
            DevEvent::EditSetvar(i) => {
                let row = self.setvars.as_ref().and_then(|s| s.rows.get(i));
                if let (true, Some(row)) = (self.panel, row) {
                    if let Some(v) = row.value {
                        self.filter_focus = false;
                        self.edit = Some(Edit::open(
                            EditTarget::Setvar(i),
                            row.name.clone(),
                            value_text(v),
                        ));
                    }
                }
            }
            DevEvent::RevertSetvars => self.ask_revert_setvars(),
            // (writing the file is the game's: it reads the running vehicle's values)
            DevEvent::SaveFile => {}
            DevEvent::ToggleMarker(kind) => self.markers.toggle(kind),
            DevEvent::HardBrake(up) => self.markers.step_hard_brake(up),
            // (the marker is the game's to write: it has the frame and the record)
            DevEvent::Mark => self.mark_asked = self.recording.is_some(),
            // (starting and ending a record is the game's: it opens the file)
            DevEvent::ToggleRecord => {}
            DevEvent::CargoFill => {
                let done = self.cargo.fill_all();
                self.cargo_done(done);
            }
            DevEvent::CargoClear => {
                let done = self.cargo.clear();
                self.cargo_done(done);
            }
            DevEvent::CargoSeat(i) => {
                let done = self.cargo.click_seat(i);
                self.cargo_done(done);
            }
            DevEvent::CargoPut(x, y) => {
                let done = self.cargo.put_free(cm_to_m(x, y));
                self.cargo_done(done);
            }
            DevEvent::CargoMove(id, x, y) => {
                let by = Vec2::new(x as f32, y as f32) / 1000.0;
                let done = self.cargo.move_by(id, by);
                self.cargo_held = true;
                self.cargo_done(done);
            }
            DevEvent::CargoHold => self.cargo_held = true,
            DevEvent::CargoSelect(id) => {
                self.cargo.select(id);
            }
            DevEvent::CargoRemove => {
                let done = self.cargo.remove_selected();
                self.cargo_done(done);
            }
            DevEvent::CargoStep(steps) => {
                self.set_cargo_kg(self.cargo.kg + f32::from(steps) * CARGO_KG_STEP);
            }
            DevEvent::CargoKg(kg) => {
                self.set_cargo_kg(f32::from(kg));
            }
            DevEvent::EditCargoKg => {
                if self.panel && self.cargo.usable() {
                    self.filter_focus = false;
                    self.edit = Some(Edit::open(
                        EditTarget::CargoKg,
                        "kg",
                        value_text(self.cargo.kg),
                    ));
                }
            }
        }
    }

    /// The weight in the Cargo page's field is `kg`. The run counts as changed only when a
    /// weight in the vehicle changed with it (the field alone is the next weight's).
    fn set_cargo_kg(&mut self, kg: f32) {
        let before = self.cargo.total_kg();
        let set = self.cargo.set_kg(kg);
        self.cargo_done(set && self.cargo.total_kg() != before);
    }

    /// A change of the Cargo page's weights was made (`done`): it waits to be counted and
    /// written as one command ([`DevTools::cargo_settled`]).
    fn cargo_done(&mut self, done: bool) {
        self.cargo_unwritten |= done;
    }

    /// Once a frame: the weights as a command, when they changed and the mouse holds none of
    /// them any more (a drag is one change, made when the weight is let go). The run is then
    /// no 1:1 comparison run any more, as with a command that changed a variable, and the
    /// caller writes the command to the run record.
    pub fn cargo_settled(&mut self) -> Option<Command> {
        let held = std::mem::take(&mut self.cargo_held);
        if held || !self.cargo_unwritten {
            return None;
        }
        self.cargo_unwritten = false;
        if self.applied == 0 {
            log::warn!(
                "developer mode: a cargo was put in the vehicle; this run is no 1:1 comparison run"
            );
        }
        self.applied += 1;
        Some(Command::SetCargo {
            weights: self
                .cargo
                .points()
                .iter()
                .map(|(at, kg)| [at.x, at.y, at.z, *kg])
                .collect(),
        })
    }

    /// Whether the start of a frame has nothing to do for the tools: no command waits and
    /// no trace is kept or wanted. So it is in a run with the panel closed (or on a page
    /// that needs no trace) and no record, and the game then goes on at once (a game without developer mode has no tools to
    /// ask).
    pub fn idle_at_frame_start(&self) -> bool {
        self.pending.is_empty() && self.traced.is_none() && self.wants_trace().is_none()
    }

    /// Whether the chosen vehicle's triggers and macros are wanted: the panel is open on
    /// the Events page, or a run record is written.
    pub fn wants_events(&self) -> bool {
        (self.panel && self.tab == Tab::Events) || self.recording.is_some()
    }

    /// The object whose scripts are wanted traced now: the chosen vehicle while its
    /// triggers and macros are wanted ([`DevTools::wants_events`]), and the chosen object,
    /// scenery too, while the panel shows its variables (where each was last written). None
    /// otherwise: no trace is kept.
    pub fn wants_trace(&self) -> Option<Target> {
        let vehicle = !matches!(self.target, Target::Scenery(_));
        let writers = self.panel && matches!(self.tab, Tab::Variables | Tab::Text);
        ((self.wants_events() && vehicle) || writers).then_some(self.target)
    }

    /// The game took `asked` (each trigger with whether its block ran and the macros it
    /// ran) from the traced vehicle at the start of frame `frame`, the simulation's time
    /// being `time_s`: they are the page's newest events, and `asked` is left empty with
    /// its room.
    pub fn triggers_taken(&mut self, frame: u64, time_s: f64, asked: &mut Vec<TriggerAsked>) {
        if asked.is_empty() {
            return;
        }
        for TriggerAsked {
            name,
            ran,
            macros,
            macros_more,
        } in asked.drain(..)
        {
            self.events.push(ScriptEvent {
                frame,
                time_s,
                name,
                kind: EventKind::Trigger {
                    ran,
                    macros,
                    more: macros_more,
                },
            });
        }
        self.rows_again();
    }

    /// The macros the traced vehicle's `{frame}` blocks ran, taken at the start of frame
    /// `frame` (see [`EventLog::frame_macros_taken`]).
    pub fn frame_macros_taken(
        &mut self,
        frame: u64,
        time_s: f64,
        names: Vec<Arc<str>>,
        frames: u32,
    ) {
        let seen = self.events.seen;
        self.events.frame_macros_taken(frame, time_s, names, frames);
        if self.events.seen != seen {
            self.rows_again();
        }
    }

    /// Make the page's lines again from its events.
    fn rows_again(&mut self) {
        self.event_rows = Arc::new(self.events.newest_first().flat_map(EventRow::of).collect());
    }

    /// Forget the page's events: they were another object's.
    pub fn forget_events(&mut self) {
        self.events.clear();
        self.event_rows = Arc::default();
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

    /// The player's vehicle is `uid` now (none: the player has none), named by `name`. When
    /// it is another one than at the last call and the player's vehicle is the chosen
    /// object, the panel's title and the record name the new one: "the player's vehicle"
    /// is whichever the player sits in, not the one that was listed when it was chosen.
    /// `name` is only asked then.
    pub fn player_vehicle_is(&mut self, uid: Option<u64>, name: impl FnOnce() -> String) {
        if self.player_vehicle == uid {
            return;
        }
        self.player_vehicle = uid;
        // (what was of the vehicle before goes with it: the part chosen of its file values,
        // and a value being typed for it, which would be sent to the new one)
        self.file_part = 0;
        let of_the_file =
            |e: &Edit| matches!(e.target, EditTarget::File { .. } | EditTarget::CargoKg);
        if self
            .edit
            .as_ref()
            .is_some_and(|e| self.target == Target::Player || of_the_file(e))
        {
            self.edit = None;
        }
        if let Some(chosen) = self.chosen.as_mut().filter(|c| c.target == Target::Player) {
            match uid {
                Some(_) => chosen.name = name(),
                // (no vehicle: the title falls back to "Player's vehicle" alone)
                None => self.chosen = None,
            }
        }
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
    /// dropped. (`keep_filter`: the click was in the filter's field; `keep_edit`: it was in
    /// the field the value is typed in, which only moves the cursor.)
    pub fn unfocus(&mut self, keep_filter: bool, keep_edit: bool) {
        if !keep_filter {
            self.filter_focus = false;
        }
        if !keep_edit {
            self.edit = None;
        }
    }

    /// The coupled part whose file the page shows: on the Cameras page the driver's and the
    /// passengers' cameras of the part chosen there (the game uses the front part's
    /// mirrors only), on the Physics page's file values the part chosen there, the front
    /// part's everywhere else.
    pub fn part_in_use(&self) -> usize {
        let cameras = self.tab == Tab::Cameras && self.camera_view != CameraList::Mirror;
        let physics = self.tab == Tab::Physics && self.physics_view == PhysicsView::File;
        if cameras || physics {
            self.file_part.min(self.file_parts.saturating_sub(1))
        } else {
            0
        }
    }

    /// Where the last frame drew the field a value is being typed in (none: it drew none,
    /// as when its line scrolled out of view or the page changed).
    pub fn set_edit_field(&mut self, field: Option<Rect>) {
        self.edit_field = field.filter(|_| self.edit.is_some());
    }

    /// Whether `p` (the interface's units) is over the field a value is being typed in, as
    /// the last frame drew it.
    pub fn over_edit_field(&self, p: Vec2) -> bool {
        self.panel && self.edit.is_some() && self.edit_field.is_some_and(|r| r.contains(p))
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
        // (the Cargo page's weight is the tools' own: no command, the game reads it next frame)
        if edit.target == EditTarget::CargoKg {
            let kg = parse_number(&edit.text);
            self.edit = None;
            if let Some(kg) = kg {
                self.set_cargo_kg(kg);
            }
            return;
        }
        match edit.command() {
            Ok(command) => {
                self.command_note = Some(CommandNote::Waiting(command.clone()));
                // (a file value is the player's vehicle's: the page shows no other's)
                let (target, part) = match edit.target {
                    EditTarget::File { .. } => (Target::Player, self.part_in_use()),
                    _ => (self.target, 0),
                };
                self.pending.push(Pending {
                    target,
                    label: self.title().to_string(),
                    part,
                    command,
                });
                self.edit = None;
            }
            Err(why) => self.command_note = Some(why),
        }
    }

    /// The Scripts and Sounds buttons (`command`: [`Command::ReloadScripts`] or
    /// [`Command::ReloadSounds`]): the chosen object's scripts are compiled again, or its
    /// sounds read again, at the start of the next frame, a vehicle's or a scenery object's.
    pub fn ask_reload(&mut self, command: Command) {
        if !self.panel {
            return;
        }
        // (one reload waits at a time)
        if self.pending.iter().any(|p| p.command == command) {
            return;
        }
        self.command_note = Some(CommandNote::Waiting(command.clone()));
        self.pending.push(Pending {
            target: self.target,
            label: self.title().to_string(),
            part: 0,
            command,
        });
    }

    /// The Revert button of the file's values: the player's vehicle takes its file's values
    /// back at the start of the next frame. Nothing to do while none is changed.
    pub fn ask_revert(&mut self) {
        let changed = matches!(self.file, Some(FileView::Rows { changed, .. }) if changed > 0);
        if !self.panel || !changed {
            return;
        }
        let command = Command::RevertFileValues;
        if self.pending.iter().any(|p| p.command == command) {
            return;
        }
        self.edit = None;
        self.command_note = Some(CommandNote::Waiting(command.clone()));
        self.pending.push(Pending {
            target: Target::Player,
            label: self.title().to_string(),
            part: 0,
            command,
        });
    }

    /// The Setvar page's Revert button: each variable that holds something else than the
    /// chosen vehicle's paint scheme set gets the scheme's value back, at the start of the
    /// next frame, as a changed variable of its own (each is applied, counted, logged and
    /// recorded as one).
    pub fn ask_revert_setvars(&mut self) {
        let Some(reading) = self.setvars.as_ref().filter(|_| self.panel) else {
            return;
        };
        let commands: Vec<Command> = reading
            .differing()
            .filter_map(|r| {
                Some(Command::SetVariable {
                    name: r.name.clone(),
                    value: omsi_devtools_proto::VarValue::Float(r.scheme?),
                })
            })
            .collect();
        let Some(last) = commands.last().cloned() else {
            return;
        };
        self.edit = None;
        self.command_note = Some(CommandNote::Waiting(last));
        let label = self.title().to_string();
        for command in commands {
            if self
                .pending
                .iter()
                .any(|p| p.target == self.target && p.command == command)
            {
                continue;
            }
            self.pending.push(Pending {
                target: self.target,
                label: label.clone(),
                part: 0,
                command,
            });
        }
    }

    /// The game refused `command` and says `why`: the status line says it.
    pub fn command_refused(&mut self, command: &Command, why: &str) {
        self.command_note = Some(CommandNote::Refused {
            command: command.clone(),
            why: why.to_string(),
        });
    }

    /// What the game says of `command` it made (a reload: at which frame, and what it
    /// reloaded): the status line says it.
    pub fn command_says(&mut self, command: &Command, text: &str) {
        self.command_note = Some(CommandNote::Said {
            command: command.clone(),
            text: text.to_string(),
        });
    }

    /// The game applied or refused `pending` at the frame `frame`: the count and the status
    /// line follow.
    pub fn command_done(&mut self, pending: &Pending, outcome: Outcome, frame: u64) {
        if outcome == Outcome::Applied {
            self.applied += 1;
        }
        self.command_note = Some(CommandNote::Done {
            command: pending.command.clone(),
            outcome,
            frame,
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
        let room = FILTER_MAX.saturating_sub(self.filter.chars().count());
        self.filter
            .extend(text.chars().filter(|c| !c.is_control()).take(room));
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
                code => {
                    if let Some(edit) = self.edit.as_mut() {
                        match code {
                            KeyCode::Backspace => edit.backspace(),
                            KeyCode::Delete => edit.delete_ahead(),
                            KeyCode::ArrowLeft => edit.move_cursor(-1),
                            KeyCode::ArrowRight => edit.move_cursor(1),
                            KeyCode::Home => edit.set_cursor(0),
                            KeyCode::End => edit.set_cursor(usize::MAX),
                            _ => {}
                        }
                    }
                }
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
    pub fn title(&self) -> Title {
        title_of(self.chosen.as_ref(), self.target)
    }

    /// The panel's status line: the commands applied in this run and the last one's fate.
    pub fn status(&self) -> Status {
        Status {
            applied: self.applied,
            note: self.command_note.clone(),
        }
    }

    /// The badge: the run is in developer mode, and whether a command changed it and a
    /// record is written.
    pub fn badge(&self) -> Badge {
        Badge {
            changed: self.applied > 0,
            recording: self.recording.is_some(),
        }
    }

    /// Per value of the sample: the graph's line it is drawn as, on the Variables page.
    fn graphed(&self) -> Vec<Option<usize>> {
        let mut graphed = vec![None; self.sample.values.len()];
        let lines = self.history.graph().filter(|_| self.tab == Tab::Variables);
        for (k, line) in lines.into_iter().flat_map(|g| g.lines.iter()).enumerate() {
            if let Some(g) = graphed.get_mut(line.value) {
                *g = Some(k);
            }
        }
        graphed
    }

    /// The names of the pinned variables (lower case), in the order they were pinned.
    pub fn pinned(&self) -> &[String] {
        &self.pinned
    }

    /// Keep this reading's values of the pinned variables for the graph, at the run's time
    /// `t`; `who` is the vehicle's uid where the reading is of the player's vehicle.
    pub fn take_history(&mut self, who: Option<u64>, t: f64) {
        self.history.take(who, &self.pinned, &self.sample, t);
    }

    /// Let every pinned variable go.
    pub fn unpin_all(&mut self) {
        self.pinned.clear();
        self.make_pin_mask();
    }

    /// Which of the reading's names are pinned.
    fn pin_mask_for(&self, names: &[Arc<str>]) -> Vec<bool> {
        if self.pinned.is_empty() {
            return vec![false; names.len()];
        }
        names
            .iter()
            .map(|n| self.pinned.contains(&n.to_lowercase()))
            .collect()
    }

    /// Make the pins' mask for the reading's names as they are now.
    fn make_pin_mask(&mut self) {
        self.pin_mask = Arc::new(self.pin_mask_for(&self.sample.names));
        self.pin_mask_of = self.sample.names.clone();
    }

    /// The reading was taken: when it turned to other names (another object, or another
    /// type of it), the pins' mask is made for them.
    pub fn reading_taken(&mut self) {
        if !Arc::ptr_eq(&self.pin_mask_of, &self.sample.names) {
            self.make_pin_mask();
        }
    }

    /// Per value of the reading: its variable is pinned. The kept mask where it is of
    /// these names (in the game always: [`DevTools::reading_taken`] follows every reading).
    fn pin_mask(&self) -> Arc<Vec<bool>> {
        if Arc::ptr_eq(&self.pin_mask_of, &self.sample.names) {
            self.pin_mask.clone()
        } else {
            Arc::new(self.pin_mask_for(&self.sample.names))
        }
    }

    /// What the overlay draws of the tools this frame, at the run's time `now` (without the
    /// drawings over the world, which the game lays in: [`DevFrame::world`]).
    pub fn frame(&self, now: f64) -> DevFrame {
        DevFrame {
            world: None,
            badge: self.badge(),
            panel: self.panel.then(|| PanelFrame {
                tab: self.tab,
                title: self.title(),
                recording: self.recording.is_some(),
                record_note: match self.recording.as_ref() {
                    Some(r) => Some(RecordNote::Recording {
                        file: r.file_name(),
                    }),
                    None => self.record_note.clone(),
                },
                edit: self.edit.clone(),
                status: self.status(),
                changed: self.applied > 0,
                filter: self.filter.clone(),
                filter_focus: self.filter_focus,
                names: self.sample.names.clone(),
                values: self.sample.values.clone(),
                pinned: self.pin_mask(),
                recent: (0..self.sample.values.len())
                    .map(|i| self.sample.recent(i, now))
                    .collect(),
                graph: (self.tab == Tab::Variables)
                    .then(|| self.history.graph().cloned())
                    .flatten(),
                graphed: self.graphed(),
                strings: self.sample.strings.clone(),
                system: self.sample.system.clone(),
                written_at: self.sample.written_at.clone(),
                str_written_at: self.sample.str_written_at.clone(),
                physics: self.physics.as_ref().map(physics_lines),
                physics_view: self.physics_view,
                camera_view: self.camera_view,
                file_part: self.part_in_use(),
                file_parts: self.file_parts,
                file: self.file.clone(),
                file_note: self.save_note.clone(),
                consts: self.consts.rows.clone(),
                setvars: self.setvars.clone(),
                world: self.world.as_ref().map(world_lines),
                perf: self.perf.lines(),
                events: self.event_rows.clone(),
                events_of_vehicle: !matches!(self.target, Target::Scenery(_)),
                cargo: (self.tab == Tab::Cargo).then(|| self.cargo.frame()),
                markers: self.markers,
                marks: self.marks.iter().rev().cloned().collect(),
                drawings: self.drawings,
                drawn_none: vec![None; Drawing::ALL.len()],
                targets: self
                    .targets
                    .iter()
                    .map(|t| TargetRow {
                        target: t.target,
                        title: t.title(),
                        distance: format!("{:.0} m", t.distance_m),
                        chosen: t.target == self.target,
                    })
                    .collect(),
            }),
            clear: None,
            flags: Vec::new(),
        }
    }
}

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
    /// The field of the value being typed was clicked: the cursor goes to this place among
    /// its characters.
    EditCursor(usize),
    /// A string variable's line was clicked (its place in the strings).
    EditText(usize),
    /// The Scripts button: the chosen object's scripts are compiled again from their files.
    ReloadScripts,
    /// The Sounds button: the chosen object's sound configurations and sound files are read
    /// again.
    ReloadSounds,
    /// A switch of the 3D page: the drawing goes on, or off.
    Draw(Drawing),
    /// The Physics page's view was chosen (its place in [`PhysicsView::ALL`]).
    PhysicsView(usize),
    /// A file value's line was clicked (its place in the rows): its number is typed.
    EditFile(usize),
    /// The Cameras page's view was chosen (its place in [`CAMERA_VIEWS`]).
    CameraView(usize),
    /// The Cameras page's part was chosen (0: the front part).
    FilePart(usize),
    /// A camera's "Look through it" was clicked (its place in the file's list of the
    /// cameras shown): the player's view goes to that camera.
    GoToCamera(usize),
    /// The Revert button: the player's vehicle takes its file's values back.
    RevertFile,
    /// A line of the Setvar page was clicked (its place in the rows): its variable's value
    /// is typed.
    EditSetvar(usize),
    /// The Setvar page's Revert button: every variable its scheme sets and that holds
    /// something else now gets the scheme's value back.
    RevertSetvars,
    /// The Save button: the changed values are written into the player's vehicle's file.
    SaveFile,
    /// A switch of the Record page: the markers of a kind are written or not.
    ToggleMarker(MarkerKind),
    /// The Record page's buttons by the hard braking's deceleration: a step up (true) or
    /// down.
    HardBrake(bool),
    /// The Mark button: a marker by hand in the record being written.
    Mark,
    /// The Cargo page's "all places": every passenger place takes the weight in the field.
    CargoFill,
    /// The Cargo page's "clear": every weight goes.
    CargoClear,
    /// A passenger place of the plan was clicked (its place in the cabin's list).
    CargoSeat(usize),
    /// An empty spot of the plan was clicked: a free weight there (x, y in centimetres of the
    /// cabin's frame: x right, y forward).
    CargoPut(i32, i32),
    /// A free weight (by its id) was dragged this far (x right, y forward, millimetres).
    CargoMove(u32, i32, i32),
    /// The mouse holds a free weight, moved or not (said every frame it does).
    CargoHold,
    /// A weight (by its id) was clicked.
    CargoSelect(u32),
    /// The chosen weight goes.
    CargoRemove,
    /// The weight's - or + button (steps of ten kg).
    CargoStep(i8),
    /// One of the weight's presets (kg).
    CargoKg(u16),
    /// The weight's number was clicked: it is typed.
    EditCargoKg,
}

/// A place of the plan in metres, from the centimetres an event carries.
fn cm_to_m(x: i32, y: i32) -> glam::Vec2 {
    glam::Vec2::new(x as f32, y as f32) / 100.0
}

/// A line of the objects' list.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetRow {
    /// The object the line is of.
    pub target: Target,
    pub title: Title,
    pub distance: String,
    pub chosen: bool,
}

/// The inspector's panel in a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelFrame {
    pub tab: Tab,
    /// The chosen object's name.
    pub title: Title,
    /// A run record is being written.
    pub recording: bool,
    /// The line under the title about the record: its file, or why there is none.
    pub record_note: Option<RecordNote>,
    /// The value being typed into a line.
    pub edit: Option<Edit>,
    /// The status line at the panel's foot.
    pub status: Status,
    /// A command changed the simulation in this run.
    pub changed: bool,
    pub filter: String,
    pub filter_focus: bool,
    pub names: Arc<Vec<Arc<str>>>,
    pub values: Vec<f32>,
    /// Per value: it changed a moment ago.
    pub recent: Vec<bool>,
    /// Per value: its variable is pinned to the top of the list.
    pub pinned: Arc<Vec<bool>>,
    /// The graph of the pinned variables over the last seconds, on the Variables page;
    /// none while no variable of the object is pinned.
    pub graph: Option<Graph>,
    /// Per value: the graph's line it is drawn as (its colour), if any.
    pub graphed: Vec<Option<usize>>,
    pub strings: Vec<(Arc<str>, String)>,
    /// The system variables, name and value, below the script's own on the Variables page.
    pub system: Vec<(&'static str, f32)>,
    /// Per value: where a script last wrote it (`cockpit.osc:120`), when that is known.
    pub written_at: Vec<Option<Arc<str>>>,
    /// Per string: the same.
    pub str_written_at: Vec<Option<Arc<str>>>,
    /// The Physics page's lines; none when the chosen object is no vehicle.
    pub physics: Option<Vec<InfoLine>>,
    /// What the Physics page shows.
    pub physics_view: PhysicsView,
    /// What the Cameras page shows.
    pub camera_view: CameraList,
    /// The part the Cameras page lists the cameras of, and how many parts there are.
    pub file_part: usize,
    pub file_parts: usize,
    /// The Physics page's file values, while it shows them.
    pub file: Option<FileView>,
    /// Where the last save kept the file as it was.
    pub file_note: Option<String>,
    /// The Constants page's lines (none: the object has no constfiles, or is not there).
    pub consts: Arc<Vec<ConstRow>>,
    /// The Setvar page; none when the chosen object is no vehicle.
    pub setvars: Option<SetvarReading>,
    /// The World page's lines; none when the chosen object is not there.
    pub world: Option<Vec<InfoLine>>,
    /// The Perf page's lines; none until the first numbers are there.
    pub perf: Option<Arc<Vec<InfoLine>>>,
    /// The Events page's lines, newest first.
    pub events: Arc<Vec<EventRow>>,
    /// The chosen object is a vehicle: only a vehicle's triggers are shown.
    pub events_of_vehicle: bool,
    /// The Cargo page's weights, while it is shown.
    pub cargo: Option<CargoFrame>,
    /// Which markers the record gets.
    pub markers: MarkerSettings,
    /// The markers of the record, newest first.
    pub marks: Vec<MarkRow>,
    /// The drawings over the world that are on.
    pub drawings: Drawings,
    /// Per drawing (its place in [`Drawing::ALL`]), while it is on and shows nothing: why.
    pub drawn_none: Vec<Option<&'static str>>,
    pub targets: Vec<TargetRow>,
}

/// What the overlay draws of the tools in a frame, owned so that it can cross to the
/// renderer.
#[derive(Clone, Debug, PartialEq)]
pub struct DevFrame {
    /// The drawings over the world that are on, on the picture (under the badge and the
    /// panel).
    pub world: Option<Picture>,
    /// The badge that says the run is in developer mode.
    pub badge: Badge,
    /// The inspector's panel, while it is open.
    pub panel: Option<PanelFrame>,
    /// What the tools stand clear of, in the interface's units: the navigator, so that the
    /// badge and the panel never lie over it.
    pub clear: Option<Rect>,
    /// The weights of the Cargo page, where they stand in the picture.
    pub flags: Vec<WorldFlag>,
}

/// The object `target` as the panel and the record name it, `chosen` being what the list
/// last told of the choice. (A function of the two fields, so that the record can ask for
/// the name while it is itself borrowed from the tools.)
pub fn title_of(chosen: Option<&TargetInfo>, target: Target) -> Title {
    chosen
        .filter(|c| c.target == target)
        .map_or_else(Title::player, TargetInfo::title)
}
