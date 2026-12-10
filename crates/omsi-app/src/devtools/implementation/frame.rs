//! The tools' side of the game's frame: the mouse and the keys they take, what their clicks
//! ask for, and the reading of the chosen object after the frame's scripts.

use super::super::domain::tools::{Availability, DevFrame, DevTools, KeyAnswer, Tab};
use super::super::interface::output::{scale_for, App, Area, Backend, WinInput};
use glam::Vec2;
use winit::keyboard::KeyCode;

/// How often the list of objects is made again while the panel shows it, in seconds.
const TARGETS_EVERY_S: f32 = 0.5;

impl DevTools {
    /// The tools of a game started with (`dev`) or without the developer mode's parameter,
    /// its window drawn by `backend`; the log says when the mode is on and what it gives.
    pub(crate) fn start(dev: bool, backend: Backend) -> Option<DevTools> {
        let availability = Availability::of(dev, backend == Backend::D3d9);
        match availability {
            Availability::Off => {}
            Availability::NotInVanilla => log::warn!(
                "developer mode: its tools are not drawn in Vanilla (DirectX 9); choose Vanilla+ to use them"
            ),
            Availability::On => log::info!("developer mode: on for this run"),
        }
        DevTools::for_run(availability)
    }
}

impl App {
    /// What the overlay draws of the developer tools this frame (none in a game that was
    /// not started in developer mode).
    pub(crate) fn dev_frame(&self) -> Option<DevFrame> {
        let now = self.started.elapsed().as_secs_f64();
        let mut frame = self.devtools.as_ref().map(|d| d.frame(now))?;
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

    /// Whether the cursor is over the tools (their badge, or their panel while it is open).
    fn over_dev(&self) -> bool {
        // (the Esc menu and its pages have the mouse while they show)
        if self.game_menu.is_some() {
            return false;
        }
        let (Some(tools), Some((size, at))) = (self.devtools.as_ref(), self.dev_units()) else {
            return false;
        };
        tools.frame(0.0).over(size, at)
    }

    /// A press or release of the left button. True when the tools take it: a press over
    /// them, and the release of a press they took. The game does not see it then.
    pub(crate) fn dev_click(&mut self, pressed: bool) -> bool {
        if self.devtools.is_none() {
            return false;
        }
        let over = self.over_dev();
        let over_filter = over
            && self
                .dev_units()
                .zip(self.devtools.as_ref())
                .is_some_and(|((size, at), tools)| tools.frame(0.0).over_filter(size, at));
        let Some(tools) = self.devtools.as_mut() else {
            return false;
        };
        if pressed {
            tools.pressed = over;
            // (a click anywhere but in the filter's field lets go of the keyboard)
            if !over_filter {
                tools.filter_focus = false;
            }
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

    /// Text typed while the filter's field has the keyboard. True when it took it.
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
        for e in self.new_ui.take_dev_events() {
            tools.apply(e);
        }
    }

    /// After the frame's scripts ran: read the chosen object for the panel, and list the
    /// objects again when the panel shows them. Nothing is read while the panel is closed,
    /// and the reading writes nothing back.
    pub(crate) fn dev_sample(&mut self, dt: f32) {
        if self.devtools.as_ref().is_none_or(|t| !t.panel) {
            return;
        }
        let now = self.started.elapsed().as_secs_f64();
        let mut tools = self.devtools.take().expect("checked above");
        tools.targets_due -= dt;
        if tools.tab == Tab::Objects && tools.targets_due <= 0.0 {
            tools.targets_due = TARGETS_EVERY_S;
            tools.targets = self.dev_targets();
        }
        if !self.dev_read(tools.target, &mut tools.sample, now) {
            // (the chosen object is gone: back to the player's vehicle, read next frame)
            tools.target_lost();
        }
        self.devtools = Some(tools);
    }
}
