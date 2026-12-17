//! The tools' side of the game's frame: the mouse and the keys they take, what their clicks
//! ask for, and the reading of the chosen object after the frame's scripts.

use super::super::domain::edit::{command_text, Outcome};
use super::super::domain::events::left_behind;
use super::super::domain::file_values::FileSet;
use super::super::domain::inspect::Target;
use super::super::domain::performance::MemoryReading;
use super::super::domain::record::{RecordAt, Recording};
use super::super::domain::text::RecordNote;
use super::super::domain::tools::{
    title_of, DevEvent, DevFrame, DevTools, KeyAnswer, PhysicsView, Tab,
};
use super::super::interface::output::{
    profile_window, records_dir, scale_for, App, Area, Backend, WinInput, BUILD,
};
use super::draw::Layout;
use super::file_values::kept_text;
use super::targets::vehicle_name;
use glam::Vec2;
use omsi_devtools_proto::{validate_command, Command};
use omsi_ui::Rect;
use winit::keyboard::KeyCode;

/// How often the list of objects is made again while the panel shows it, in seconds.
const TARGETS_EVERY_S: f32 = 0.5;
/// How often the Physics page reads the vehicle again, in seconds.
const PHYSICS_EVERY_S: f32 = 0.1;

/// The record being written ends here, because it is `full` or could not be written: the
/// panel and the log say so, and what is still in memory goes to the file.
fn record_stopped(tools: &mut DevTools, full: bool) {
    let Some(recording) = tools.recording.take() else {
        return;
    };
    tools.record_note = Some(if full {
        RecordNote::Full {
            file: recording.file_name(),
        }
    } else {
        RecordNote::WriteFailed
    });
    log::warn!(
        "developer mode: run record ended ({}), {}",
        if full { "size limit" } else { "write error" },
        recording.path.display()
    );
    if let Err(e) = recording.end() {
        log::warn!("developer mode: the run record's last lines were not written: {e}");
    }
}

impl DevTools {
    /// The tools of a game started with (`dev`) or without the developer mode's parameter,
    /// in whichever graphics mode; the log says when the mode is on.
    pub(crate) fn start(dev: bool) -> Option<DevTools> {
        if dev {
            log::info!("developer mode: on for this run");
        }
        DevTools::for_run(dev)
    }
}

impl DevTools {
    /// The start of the frame `frame`: every command that waits is checked again (the
    /// protocol's shape check, here where the write happens, whoever queued the command)
    /// and handed to `apply`, which writes it to its object and says what became of it. A
    /// command that does not pass is not handed on. A run in which one was applied is no
    /// 1:1 comparison run: the badge, the log and the run record say so.
    pub fn begin_frame(
        &mut self,
        frame: u64,
        mut apply: impl FnMut(Target, usize, &Command) -> Outcome,
    ) {
        for pending in std::mem::take(&mut self.pending) {
            let outcome = match validate_command(&pending.command, 0) {
                Ok(()) => apply(pending.target, pending.part, &pending.command),
                Err(_) => Outcome::Invalid,
            };
            let text = command_text(&pending.command);
            if outcome == Outcome::Applied {
                if self.applied == 0 {
                    log::warn!(
                        "developer mode: a command changed the simulation; this run is no 1:1 comparison run"
                    );
                }
                log::info!("developer mode: {}: {text} at frame {frame}", pending.label);
                if let Some(recording) = self.recording.as_mut() {
                    if let Err(e) =
                        recording.command(pending.target, &pending.label, frame, &pending.command)
                    {
                        log::warn!(
                            "developer mode: the command was not written to the run record: {e}"
                        );
                    }
                }
            } else {
                log::info!(
                    "developer mode: {}: {text} not applied ({outcome:?})",
                    pending.label
                );
            }
            self.command_done(&pending, outcome, frame);
        }
    }
}

impl App {
    /// What the scene keeps on the graphics card, for the Perf page (none before a scene).
    fn dev_read_memory(&self) -> Option<MemoryReading> {
        let (textures, meshes, draw_data) = self.scene.as_ref()?.gpu_bytes();
        let budget = self
            .world
            .as_ref()
            .map(|w| w.texture_budget_bytes())
            .filter(|b| *b > 0);
        Some(MemoryReading {
            textures,
            meshes,
            draw_data,
            budget,
            card_mib: self.renderer.as_ref().and_then(|r| r.card_memory_mb()),
        })
    }

    /// What the overlay draws of the developer tools this frame (none in a game that was
    /// not started in developer mode).
    pub(crate) fn dev_frame(&self) -> Option<DevFrame> {
        let now = self.started.elapsed().as_secs_f64();
        let tools = self.devtools.as_ref()?;
        let mut frame = tools.frame(now);
        frame.clear = self.dev_clear();
        frame.flags = self.dev_cargo_flags();
        // (the Esc menu and its pages have the mouse while they show: the panel would lie
        // over them and take no click, so only the badge stays, and the drawings go too)
        if self.game_menu.is_some() {
            frame.panel = None;
            return Some(frame);
        }
        // the drawings over the world: made only while one is on
        if tools.drawings.any() {
            let (world, none) = self.dev_drawings(tools.drawings, tools.target);
            frame.world = world;
            if let Some(panel) = frame.panel.as_mut() {
                panel.drawn_none = none;
            }
        }
        Some(frame)
    }

    /// The picture's size and the cursor in the interface's units, where the tools are
    /// drawn (the centre screen of a triple screen).
    pub(in crate::devtools) fn dev_units(&self) -> Option<(Vec2, Vec2)> {
        let s = self.surface.as_ref()?;
        let whole = (s.config.width, s.config.height);
        let area = self
            .new_ui_area()
            .map_or(Area::whole(whole), |a| a.within(whole));
        let scale = scale_for(area.size.0, area.size.1);
        Some((
            Vec2::new(area.size.0 as f32, area.size.1 as f32) / scale,
            area.local(Vec2::new(self.cursor.0, self.cursor.1)) / scale,
        ))
    }

    /// Where the tools stand now and the cursor, in the interface's units: placed as the
    /// last frame drew them, from the panel's state alone (no frame is made for a hit test).
    fn dev_layout(&self) -> Option<(Layout, Vec2)> {
        let (size, at) = self.dev_units()?;
        let layout = Layout::new(size)
            .clear_of(self.dev_clear())
            .badge_wide(self.new_ui.dev_badge_width());
        Some((layout, at))
    }

    /// Whether the cursor is over the tools (their badge, or their panel while it is open).
    fn over_dev(&self) -> bool {
        // (the Esc menu and its pages have the mouse while they show)
        if self.game_menu.is_some() {
            return false;
        }
        let (Some(tools), Some((layout, at))) = (self.devtools.as_ref(), self.dev_layout()) else {
            return false;
        };
        layout.over(tools.panel, at)
    }

    /// The navigator, in the interface's units, for the tools to stand clear of (none while
    /// it is not drawn).
    fn dev_clear(&self) -> Option<Rect> {
        let r = self.navigator.as_ref()?.panel_rect;
        if r[2] <= r[0] || r[3] <= r[1] {
            return None;
        }
        let s = self.surface.as_ref()?;
        let whole = (s.config.width, s.config.height);
        let area = self
            .new_ui_area()
            .map_or(Area::whole(whole), |a| a.within(whole));
        let scale = scale_for(area.size.0, area.size.1);
        let a = area.local(Vec2::new(r[0], r[1])) / scale;
        let b = area.local(Vec2::new(r[2], r[3])) / scale;
        Some(Rect::new(a.x, a.y, b.x - a.x, b.y - a.y))
    }

    /// A press or release of the left button. True when the tools take it: a press over
    /// them, and the release of a press they took. The game does not see it then.
    pub(crate) fn dev_click(&mut self, pressed: bool) -> bool {
        if self.devtools.is_none() {
            return false;
        }
        let over = self.over_dev();
        let over_filter = over
            && self.dev_layout().zip(self.devtools.as_ref()).is_some_and(
                |((layout, at), tools)| layout.over_filter(tools.panel.then_some(tools.tab), at),
            );
        let over_edit = self
            .dev_units()
            .zip(self.devtools.as_ref())
            .is_some_and(|((_, at), tools)| over && tools.over_edit_field(at));
        let Some(tools) = self.devtools.as_mut() else {
            return false;
        };
        if pressed {
            tools.pressed = over;
            // (a click anywhere but in the filter's field lets go of the keyboard, and a
            // value being typed is dropped: a click on a line starts typing its value; a click in the field being typed in
            // only moves its cursor)
            tools.unfocus(over_filter, over_edit);
            if !over {
                return false;
            }
            self.new_ui.push_input(WinInput::Press);
            true
        } else if std::mem::take(&mut tools.pressed) {
            self.new_ui.push_input(WinInput::Release);
            true
        } else {
            false
        }
    }

    /// The wheel over the panel scrolls its list.
    pub(crate) fn dev_wheel(&mut self, amount: f32) -> bool {
        if self.devtools.as_ref().is_none_or(|t| !t.panel) || !self.over_dev() {
            return false;
        }
        self.new_ui.push_input(WinInput::Wheel(amount));
        true
    }

    /// A key, before the game sees it. True when the tools take it.
    pub(crate) fn dev_key(&mut self, code: KeyCode, pressed: bool) -> bool {
        self.devtools
            .as_mut()
            .is_some_and(|t| t.key(code, pressed) == KeyAnswer::Taken)
    }

    /// Text typed while a field of the panel (the filter's, or a value's) has the keyboard.
    /// True when the field took it.
    pub(crate) fn dev_text(&mut self, text: &str, code: Option<KeyCode>) -> bool {
        let Some(tools) = self.devtools.as_mut() else {
            return false;
        };
        if !text.chars().any(|c| !c.is_control()) || !tools.type_text(text) {
            return false;
        }
        if let Some(code) = code {
            tools.took_key(code);
        }
        true
    }

    /// Apply what the clicks in the tools asked for (before each frame is drawn).
    pub(crate) fn dev_events(&mut self) {
        let Some(tools) = self.devtools.as_mut() else {
            return;
        };
        let mut toggle_record = false;
        let mut save = false;
        let events = self.new_ui.take_dev_events();
        // (where the last frame drew the typed value's field; none when it drew none, as when
        // its line scrolled out of view or the page changed)
        tools.set_edit_field(self.new_ui.dev_edit_field());
        for e in events {
            toggle_record ^= e == DevEvent::ToggleRecord;
            save |= e == DevEvent::SaveFile;
            tools.apply(e);
        }
        if toggle_record {
            self.dev_toggle_record();
        }
        if save {
            self.dev_save_file();
        }
        if let Some((list, i)) = self.devtools.as_mut().and_then(|t| t.go_to.take()) {
            self.dev_go_to_camera(list, i);
        }
        // the GPU times its passes while the Perf page is shown (one frame at a time), and
        // not otherwise; Vanilla's Direct3D 9 renderer does not time them
        let timing = self
            .devtools
            .as_ref()
            .is_some_and(|t| t.panel && t.tab == Tab::Perf)
            && self.game_menu.is_none()
            && self.output.backend() != Backend::D3d9;
        if let Some(r) = self.renderer.as_mut() {
            r.set_pass_timing(timing);
        }
        self.dev_mark_by_hand();
    }

    /// The Mark button: a marker by hand, numbered, in the record being written at this
    /// frame. A marker that cannot be written ends nothing: the next reading's write says
    /// whether the record still takes lines.
    fn dev_mark_by_hand(&mut self) {
        let frame = u64::from(self.total_frames);
        let sim_s = self.clock.run_time;
        let Some(tools) = self.devtools.as_mut() else {
            return;
        };
        if !std::mem::take(&mut tools.mark_asked) {
            return;
        }
        // (the record asks for the title only when its lines turn to another object)
        let (chosen, target) = (tools.chosen.as_ref(), tools.target);
        let Some(recording) = tools.recording.as_mut() else {
            return;
        };
        let at = RecordAt {
            target,
            label: &|| title_of(chosen, target).to_string(),
            frame,
            sim_s,
        };
        match recording.mark_by_hand(at) {
            Ok(marker) => tools.marked(&[marker], frame, sim_s),
            Err(e) => log::warn!("developer mode: the marker was not written: {e}"),
        }
    }

    /// Take what was asked of the traced vehicle since it was last taken, and the macros
    /// its scripts ran: to the Events page's log and, for the triggers that ran (with their
    /// macros), to the run record being written. A write that fails ends the record, with
    /// a note in the panel and the log, as a reading's does.
    fn dev_take_events(&mut self, tools: &mut DevTools, frame: u64) {
        let Some(traced) = tools.traced else {
            return;
        };
        if let Target::Scenery(_) = traced {
            // (a scenery object is traced for who wrote its variables only)
            return;
        }
        let mut asked = std::mem::take(&mut tools.asked);
        self.dev_take_triggers(traced, &mut asked);
        // (nothing ran, as in most frames: no title is made and nothing is written)
        if tools.recording.is_some() && asked.iter().any(|t| t.ran) {
            let (chosen, target) = (tools.chosen.as_ref(), tools.target);
            let title = || title_of(chosen, target).to_string();
            let ran = asked
                .iter()
                .filter(|t| t.ran)
                .map(|t| (t.name.as_str(), t.macros.iter().map(|m| &*m.name)));
            let at = RecordAt {
                target: traced,
                label: &title,
                frame,
                sim_s: self.clock.run_time,
            };
            let written = tools
                .recording
                .as_mut()
                .is_none_or(|r| r.triggers(at, ran).is_ok());
            if !written {
                record_stopped(tools, false);
            }
        }
        if !tools.wants_events() {
            // (the vehicle is traced for who wrote its variables: it notes no trigger or
            // macro, and the Events page starts empty when it opens)
            asked.clear();
            tools.asked = asked;
            tools.forget_events();
            return;
        }
        tools.triggers_taken(frame, self.clock.run_time, &mut asked);
        tools.asked = asked;
        if let Some((names, frames)) = self.dev_take_frame_macros(traced) {
            tools.frame_macros_taken(frame, self.clock.run_time, names, frames);
        }
    }

    /// The Record button: end the record being written, or start one in the folder the
    /// game's log is in. A record that cannot be started says why in the panel and the log.
    fn dev_toggle_record(&mut self) {
        let frame = u64::from(self.total_frames);
        // (a record that ends: the triggers of the frame just run are still its own)
        let was_recording = self
            .devtools
            .as_ref()
            .is_some_and(|t| t.recording.is_some());
        if was_recording {
            let mut tools = self.devtools.take().expect("checked above");
            self.dev_take_events(&mut tools, frame);
            self.devtools = Some(tools);
        }
        let Some(tools) = self.devtools.as_mut() else {
            return;
        };
        if was_recording && tools.recording.is_none() {
            // (those triggers could not be written, which ended the record with its note:
            // the click meant to stop it, so no new record begins)
            return;
        }
        if let Some(recording) = tools.recording.take() {
            tools.record_note = Some(RecordNote::Saved {
                file: recording.file_name(),
            });
            log::info!(
                "developer mode: run record ended, {}",
                recording.path.display()
            );
            if let Err(e) = recording.end() {
                log::warn!("developer mode: the run record's last lines were not written: {e}");
            }
            return;
        }
        let Some(dir) = records_dir() else {
            tools.record_note = Some(RecordNote::NoFolder);
            log::warn!("developer mode: no data folder, so no run record");
            return;
        };
        match Recording::start(&dir, BUILD) {
            Ok(recording) => {
                log::info!(
                    "developer mode: run record started, {}",
                    recording.path.display()
                );
                let mut recording = recording;
                if tools.applied > 0 {
                    // (its commands are no lines of this record: the record says so itself)
                    if let Err(e) = recording.changed_before(frame, tools.applied) {
                        log::warn!("developer mode: the run record's mark was not written: {e}");
                    }
                }
                tools.record_note = None;
                tools.marks.clear();
                tools.recording = Some(recording);
            }
            Err(e) => {
                tools.record_note = Some(RecordNote::NotStarted);
                log::warn!("developer mode: the run record could not be started: {e}");
            }
        }
    }

    /// The Events page's and the run record's part of a frame's start: take what was asked
    /// of the traced vehicle since the last frame's start, then keep the trace on the
    /// vehicle wanted now and on no other. A trace is a list beside the simulation: this changes nothing a
    /// script or the physics reads.
    fn dev_follow_trace(&mut self, tools: &mut DevTools, frame: u64) {
        // (the player sits in another vehicle than the one traced: the one left ends its
        // trace, and what the page shows of it goes)
        let player_uid = self.player.as_ref().map(|p| p.uid);
        if let Some(left) = left_behind(tools.traced, tools.traced_uid, player_uid) {
            self.dev_trace(Some(left), None, false);
            tools.forget_events();
            tools.traced = None;
        }
        self.dev_take_events(tools, frame);
        let wanted = tools.wants_trace();
        if tools.traced != wanted {
            // (another object's events are dropped)
            tools.forget_events();
        }
        tools.traced = self.dev_trace(tools.traced, wanted, tools.wants_events());
        tools.traced_uid = player_uid.filter(|_| tools.traced == Some(Target::Player));
    }

    /// At the start of a frame, before its input and its scripts: apply the commands the
    /// panel sent since the last one ([`DevTools::begin_frame`]). This is the only place the
    /// developer tools change the simulation, and a game that was not started in developer
    /// mode has no command.
    pub(crate) fn dev_begin_frame(&mut self) {
        if self
            .devtools
            .as_ref()
            .is_none_or(DevTools::idle_at_frame_start)
        {
            return;
        }
        let mut tools = self.devtools.take().expect("checked above");
        let frame = u64::from(self.total_frames);
        self.dev_follow_trace(&mut tools, frame);
        if tools.pending.is_empty() {
            self.devtools = Some(tools);
            return;
        }
        let mut refused: Vec<(Command, String)> = Vec::new();
        let mut said: Vec<(Command, String)> = Vec::new();
        let mut reloaded = false;
        // (the file as it is on the disk: kept by the first change, gone back to by a revert)
        let mut bases = std::mem::take(&mut tools.file_bases);
        let applied = tools.applied;
        tools.begin_frame(frame, |target, part, command| match command {
            Command::ReloadScripts => match self.dev_reload_scripts(target) {
                Ok(what) => {
                    log::info!("developer mode: scripts compiled again for {what}");
                    // (the places of the scripts before are not those of the new ones)
                    reloaded = true;
                    Outcome::Applied
                }
                Err(why) => {
                    log::warn!("developer mode: scripts not reloaded: {why}");
                    refused.push((command.clone(), why));
                    Outcome::Refused
                }
            },
            Command::ReloadSounds => match self.dev_reload_sounds(target) {
                Ok(what) => {
                    log::info!("developer mode: sounds read again: {what}");
                    said.push((command.clone(), format!("at frame {frame}, {what}")));
                    Outcome::Applied
                }
                Err(why) => {
                    log::warn!("developer mode: sounds not reloaded: {why}");
                    refused.push((command.clone(), why));
                    Outcome::Refused
                }
            },
            Command::SetFileValue { key, values } => {
                match self.dev_set_file_value(target, part, key, values, &mut bases) {
                    Ok(kept) => {
                        said.extend(kept_text(kept).map(|text| (command.clone(), text)));
                        Outcome::Applied
                    }
                    Err(why) => {
                        refused.push((command.clone(), why));
                        Outcome::Refused
                    }
                }
            }
            Command::RevertFileValues => match self.dev_revert_file_values(target, &bases) {
                Ok(kept) => {
                    said.extend(kept_text(kept).map(|text| (command.clone(), text)));
                    Outcome::Applied
                }
                Err(why) => {
                    refused.push((command.clone(), why));
                    Outcome::Refused
                }
            },
            _ => self.dev_apply(target, command),
        });
        tools.file_bases = bases;
        for (command, why) in refused {
            tools.command_refused(&command, &why);
        }
        for (command, text) in said {
            tools.command_says(&command, &text);
        }
        if reloaded {
            if let Some(traced) = tools.traced {
                self.dev_forget_writers(traced);
            }
            tools.sample.forget_writers();
        }
        // (the Variables page's graph marks when a command changed the simulation)
        if tools.applied > applied {
            tools.history.mark(self.clock.run_time);
        }
        self.devtools = Some(tools);
    }

    /// After the frame's scripts ran: read the chosen object for the panel, and list the
    /// objects again when the panel shows them. Nothing is read while the panel is closed,
    /// and the reading writes nothing back.
    pub(crate) fn dev_sample(&mut self, dt: f32) {
        if self
            .devtools
            .as_ref()
            .is_none_or(|t| !t.panel && t.recording.is_none())
        {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        let mut tools = self.devtools.take().expect("checked above");
        tools.targets_due -= dt;
        if tools.tab == Tab::Objects && tools.targets_due <= 0.0 {
            tools.targets_due = TARGETS_EVERY_S;
            tools.targets = self.dev_targets();
        }
        // (the player's vehicle may be another one since the last frame: its name follows)
        tools.player_vehicle_is(self.player.as_ref().map(|p| p.uid), || {
            self.player
                .as_ref()
                .map(|p| vehicle_name(&p.vehicle))
                .unwrap_or_default()
        });
        let names = tools.sample.names.clone();
        let read = self.dev_read(tools.target, &mut tools.sample, now);
        tools.reading_taken();
        // (the reading started afresh: the player sits in another vehicle, or in one now)
        let afresh = !std::sync::Arc::ptr_eq(&names, &tools.sample.names)
            && !(names.is_empty() && tools.sample.names.is_empty());
        if afresh && !names.is_empty() {
            // (the lines are another vehicle's variables now)
            tools.reading_afresh();
        }
        if let Some(recording) = tools.recording.as_mut() {
            if afresh {
                recording.another_object();
            }
            if self.paused {
                recording.stood_still();
            }
        }
        // (the Physics page: its reading read while it is shown only, and a few times a
        // second, so that its numbers can be read)
        let physics_page = tools.panel && tools.tab == Tab::Physics;
        // (whether the page's reading is of this frame: only then is it the record's too)
        let mut physics_now = false;
        if physics_page && tools.physics_view == PhysicsView::Reading {
            tools.physics_due -= dt;
            if tools.physics_due <= 0.0 || tools.physics.is_none() {
                tools.physics_due = PHYSICS_EVERY_S;
                tools.physics = self.dev_read_physics(tools.target);
                physics_now = true;
            }
        } else {
            tools.physics = None;
        }
        tools.file_parts = self
            .player
            .as_ref()
            .map_or(0, |p| p.vehicle.trailers.len() + 1);
        // (the file's values, read while the page shows them)
        let file_set = if physics_page && tools.physics_view == PhysicsView::File {
            Some(FileSet::Physics)
        } else {
            (tools.panel && tools.tab == Tab::Cameras)
                .then_some(FileSet::Cameras(tools.camera_view))
        };
        tools.file = file_set.map(|set| {
            let mut given = tools.file_given.take();
            let view = self.dev_file_view(
                tools.target,
                &tools.file_bases,
                &mut given,
                set,
                tools.part_in_use(),
            );
            tools.file_given = given;
            view
        });
        // (the Perf page: the stages' sums the game keeps anyway, read while it is shown)
        if tools.panel && tools.tab == Tab::Perf {
            if tools
                .perf
                .frame(&self.profile, now, self.fps, self.fps_low, profile_window)
            {
                // (the GPU's sums of its passes, which it times while the page is shown)
                let dx9 = self.output.backend() == Backend::D3d9;
                let totals = self
                    .renderer
                    .as_ref()
                    .filter(|_| !dx9)
                    .and_then(|r| r.gpu_pass_totals());
                tools.perf.gpu(totals, dx9);
                if let Some(memory) = self.dev_read_memory() {
                    tools.perf.memory(memory);
                }
            }
        } else {
            tools.perf.stop();
        }
        // (the Constants page: read while it is shown, made again only for another program)
        if tools.panel && tools.tab == Tab::Consts {
            self.dev_read_constfiles(tools.target, &mut tools.consts);
        }
        // (the Setvar page: read while it is shown only)
        tools.setvars = (tools.panel && tools.tab == Tab::Setvars)
            .then(|| self.dev_read_setvars(tools.target))
            .flatten();
        // (the World page: read while it is shown only)
        tools.world = (tools.panel && tools.tab == Tab::World)
            .then(|| self.dev_read_world(tools.target))
            .flatten();
        if read {
            // (the Variables page's graph: the pinned variables' values of this reading; the
            // player's vehicle by its uid, another of the same type being read by one names)
            let who = (tools.target == Target::Player)
                .then(|| self.player.as_ref().map(|p| p.uid))
                .flatten();
            tools.take_history(who, self.clock.run_time);
        }
        if !read {
            // (the chosen object is gone: back to the player's vehicle, read next frame)
            tools.target_lost();
        } else if !self.paused {
            // the run record: this frame's reading (none while the game stands still)
            // (the record asks for the title only when its lines turn to another object)
            let (chosen, target) = (tools.chosen.as_ref(), tools.target);
            let mut marked = Vec::new();
            if let Some(recording) = tools.recording.as_mut() {
                let sim_s = self.clock.run_time;
                let frame = u64::from(self.total_frames);
                // (the vehicle's physics, ten times a second: the Physics page's reading
                // when it has one of this frame, never the one it keeps from a frame before)
                let physics = recording
                    .physics_due(target, sim_s)
                    .then(|| {
                        tools
                            .physics
                            .clone()
                            .filter(|_| physics_now)
                            .or_else(|| self.dev_read_physics(target))
                    })
                    .flatten();
                let at = RecordAt {
                    target,
                    label: &|| title_of(chosen, target).to_string(),
                    frame,
                    sim_s,
                };
                let mut written = recording.write(at, &tools.sample, physics.as_ref());
                // the markers: what the watch finds in this frame's reading
                if written.is_ok() {
                    recording.player_vehicle_is(self.player.as_ref().map(|p| p.uid));
                    // (what the watch reads every frame: three numbers of the motion, the
                    // doors and the stop, not the whole physics reading)
                    if let Some(input) = self.dev_marker_input(target) {
                        match recording.watch(at, &input, &tools.markers) {
                            Ok(found) => marked = found,
                            Err(e) => written = Err(e),
                        }
                    }
                }
                let full = recording.full();
                if written.is_err() || full {
                    record_stopped(&mut tools, full);
                }
            }
            tools.marked(&marked, u64::from(self.total_frames), self.clock.run_time);
        }
        self.devtools = Some(tools);
    }
}
