//! The tools' side of the game's frame: the mouse and the keys they take, what their clicks
//! ask for, and the reading of the chosen object after the frame's scripts.

use super::super::domain::edit::{command_text, Outcome};
use super::super::domain::events::left_behind;
use super::super::domain::inspect::Target;
use super::super::domain::performance::MemoryReading;
use super::super::domain::record::Recording;
use super::super::domain::text::RecordNote;
use super::super::domain::tools::{Availability, DevEvent, DevFrame, DevTools, KeyAnswer, Tab};
use super::super::interface::output::{
    records_dir, scale_for, App, Area, Backend, WinInput, ADAPTER_VRAM_MB, BUILD,
};
use super::draw::Layout;
use glam::Vec2;
use omsi_devtools_proto::{validate_command, Command};
use omsi_ui::Rect;
use winit::keyboard::KeyCode;

/// How often the list of objects is made again while the panel shows it, in seconds.
const TARGETS_EVERY_S: f32 = 0.5;

impl DevTools {
    /// The tools of a game started with (`dev`) or without the developer mode's parameter,
    /// in whichever graphics mode; the log says when the mode is on.
    pub(crate) fn start(dev: bool) -> Option<DevTools> {
        let availability = Availability::of(dev);
        if availability == Availability::On {
            log::info!("developer mode: on for this run");
        }
        DevTools::for_run(availability)
    }
}

impl DevTools {
    /// The start of the frame `frame`: every command that waits is checked again (the
    /// protocol's shape check, here where the write happens, whoever queued the command)
    /// and handed to `apply`, which writes it to its object and says what became of it. A
    /// command that does not pass is not handed on. A run in which one was applied is no
    /// 1:1 comparison run: the badge, the log and the run record say so.
    pub fn begin_frame(&mut self, frame: u64, mut apply: impl FnMut(Target, &Command) -> Outcome) {
        for pending in std::mem::take(&mut self.pending) {
            let outcome = match validate_command(&pending.command, 0) {
                Ok(()) => apply(pending.target, &pending.command),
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
        let card = ADAPTER_VRAM_MB.load(std::sync::atomic::Ordering::Relaxed);
        Some(MemoryReading {
            textures,
            meshes,
            draw_data,
            budget,
            // (the system tells it in MiB)
            card: (card > 0).then_some(card << 20),
        })
    }

    /// What the overlay draws of the developer tools this frame (none in a game that was
    /// not started in developer mode).
    pub(crate) fn dev_frame(&self) -> Option<DevFrame> {
        let now = self.started.elapsed().as_secs_f64();
        let mut frame = self.devtools.as_ref().map(|d| d.frame(now))?;
        frame.clear = self.dev_clear();
        // (the Esc menu and its pages have the mouse while they show: the panel would lie
        // over them and take no click, so only the badge stays)
        if self.game_menu.is_some() {
            frame.panel = None;
        }
        Some(frame)
    }

    /// The picture's size and the cursor in the interface's units, where the tools are
    /// drawn (the centre screen of a triple screen).
    fn dev_units(&self) -> Option<(Vec2, Vec2)> {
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
        let Some(tools) = self.devtools.as_mut() else {
            return false;
        };
        if pressed {
            tools.pressed = over;
            // (a click anywhere but in the filter's field lets go of the keyboard, and a
            // value being typed is dropped: a click on a line starts typing its value)
            tools.unfocus(over_filter);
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
        for e in self.new_ui.take_dev_events() {
            toggle_record ^= e == DevEvent::ToggleRecord;
            tools.apply(e);
        }
        if toggle_record {
            self.dev_toggle_record();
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
    }

    /// Take what was asked of the traced vehicle since it was last taken: to the Events
    /// page's log and, for those that ran, to the run record being written (a write that
    /// fails ends the record at the frame's reading, which fails too).
    fn dev_take_events(&mut self, tools: &mut DevTools, frame: u64) {
        let Some(traced) = tools.traced else {
            return;
        };
        let asked = self.dev_take_triggers(traced);
        let title = tools.title().to_string();
        if let Some(recording) = tools.recording.as_mut() {
            let ran: Vec<String> = asked
                .iter()
                .filter(|(_, ran)| *ran)
                .map(|(name, _)| name.clone())
                .collect();
            let _ = recording.triggers(traced, &title, frame, self.clock.run_time, &ran);
        }
        tools.triggers_taken(frame, self.clock.run_time, asked);
    }

    /// The Record button: end the record being written, or start one in the folder the
    /// game's log is in. A record that cannot be started says why in the panel and the log.
    fn dev_toggle_record(&mut self) {
        let frame = u64::from(self.total_frames);
        // (a record that ends: the triggers of the frame just run are still its own)
        if self
            .devtools
            .as_ref()
            .is_some_and(|t| t.recording.is_some())
        {
            let mut tools = self.devtools.take().expect("checked above");
            self.dev_take_events(&mut tools, frame);
            self.devtools = Some(tools);
        }
        let Some(tools) = self.devtools.as_mut() else {
            return;
        };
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
                tools.recording = Some(recording);
            }
            Err(e) => {
                tools.record_note = Some(RecordNote::NotStarted);
                log::warn!("developer mode: the run record could not be started: {e}");
            }
        }
    }

    /// At the start of a frame, before its input and its scripts: apply the commands the
    /// panel sent since the last one ([`DevTools::begin_frame`]). This is the only place the
    /// developer tools change the simulation, and a game that was not started in developer
    /// mode has no command.
    pub(crate) fn dev_begin_frame(&mut self) {
        if self
            .devtools
            .as_ref()
            .is_none_or(|t| t.pending.is_empty() && t.traced.is_none() && t.wants_trace().is_none())
        {
            return;
        }
        let mut tools = self.devtools.take().expect("checked above");
        let frame = u64::from(self.total_frames);
        // the Events page and the run record: take what was asked of their vehicle since the
        // last frame's start, then keep the trace on the vehicle wanted now (another's
        // events are dropped)
        // (the player sits in another vehicle than the one traced: the one left ends its
        // trace, and what the page shows of it goes)
        let player_uid = self.player.as_ref().map(|p| p.uid);
        if let Some(left) = left_behind(tools.traced, tools.traced_uid, player_uid) {
            self.dev_trace(Some(left), None);
            tools.events.clear();
            tools.traced = None;
        }
        self.dev_take_events(&mut tools, frame);
        let wanted = tools.wants_trace();
        if tools.traced != wanted {
            tools.events.clear();
        }
        tools.traced = self.dev_trace(tools.traced, wanted);
        tools.traced_uid = player_uid.filter(|_| tools.traced == Some(Target::Player));
        if tools.pending.is_empty() {
            self.devtools = Some(tools);
            return;
        }
        let mut refused = None;
        let applied = tools.applied;
        tools.begin_frame(frame, |target, command| match command {
            Command::ReloadScripts => match self.dev_reload_scripts(target) {
                Ok(types) => {
                    log::info!(
                        "developer mode: scripts compiled again for {types} vehicle type(s)"
                    );
                    Outcome::Applied
                }
                Err(why) => {
                    log::warn!("developer mode: scripts not reloaded: {why}");
                    refused = Some(why);
                    Outcome::Refused
                }
            },
            _ => self.dev_apply(target, command),
        });
        if let Some(why) = refused {
            tools.command_refused(&Command::ReloadScripts, &why);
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
        let names = tools.sample.names.clone();
        let read = self.dev_read(tools.target, &mut tools.sample, now);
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
        // (the Physics page: read while it is shown only)
        tools.physics = (tools.panel && tools.tab == Tab::Physics)
            .then(|| self.dev_read_physics(tools.target))
            .flatten();
        // (the Perf page: the stages' sums the game keeps anyway, read while it is shown)
        if tools.panel && tools.tab == Tab::Perf {
            if tools.perf.frame(&self.profile, now, self.fps, self.fps_low) {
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
            tools
                .history
                .take(who, &tools.pinned, &tools.sample, self.clock.run_time);
        }
        if !read {
            // (the chosen object is gone: back to the player's vehicle, read next frame)
            tools.target_lost();
        } else if !self.paused {
            // the run record: this frame's reading (none while the game stands still)
            let title = tools.title().to_string();
            if let Some(recording) = tools.recording.as_mut() {
                let written = recording.write(
                    tools.target,
                    &title,
                    &tools.sample,
                    u64::from(self.total_frames),
                    self.clock.run_time,
                    now,
                );
                let full = recording.full();
                if written.is_err() || full {
                    let recording = tools.recording.take().expect("is being written");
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
                    let _ = recording.end();
                }
            }
        }
        self.devtools = Some(tools);
    }
}
