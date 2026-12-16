//! The window's events: winit's `ApplicationHandler` for `App`.

pub use crate::frame::domain::street::street_limit;

use crate::core::app::App;
use crate::frame::domain::frame_locals::FrameLocals;
use crate::frame::quit;
use crate::output::{ORBIT_MAX, ORBIT_MIN};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode;
use winit::window::WindowId;

use super::redraw::screenshot_written;

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.resumed_impl(event_loop);
    }

    /// A phone put the app into the background: its window's surface goes (made again on
    /// `resumed`), the fingers and the held keys are let go.
    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.surface = None;
        self.touch.drop_gpu();
        self.input_lost();
        self.save_last_situation();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // (a mouse button of any kind makes Alt a modifier, not a tap, for the Alt bar)
        if matches!(
            event,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                ..
            }
        ) {
            self.new_ui.alt.other_down();
        }
        match event {
            WindowEvent::CloseRequested => {
                self.finish_vr_nav_edit();
                self.finish_session();
                crate::core::platform::exit(event_loop);
            }
            WindowEvent::Resized(size) => {
                if let (Some(s), Some(r)) = (self.surface.as_mut(), self.renderer.as_ref()) {
                    s.resize(r, size.width, size.height);
                }
                self.output.resize(size.width, size.height);
                // (minimised, Windows makes the window 0 x 0)
                let hidden = size.width == 0 || size.height == 0;
                if hidden && !self.window_hidden {
                    self.input_lost();
                }
                self.window_hidden = hidden;
            }
            // (minimised or covered entirely, macOS and Wayland: the focus goes with it, and a
            // window merely covered by another may still be the one the player drives with)
            WindowEvent::Occluded(hidden) => self.window_hidden = hidden,
            WindowEvent::Focused(true) => {
                self.window_focused = true;
                if let Some(ctl) = self.controllers.as_mut() {
                    ctl.set_focus(true);
                }
                self.input_back();
            }
            WindowEvent::Focused(false) => {
                self.finish_vr_nav_edit();
                self.window_focused = false;
                if let Some(ctl) = self.controllers.as_mut() {
                    ctl.set_focus(false);
                }
                #[cfg(windows)]
                {
                    self.vr_cursor_physical = None;
                    self.vr_cursor_warp_pending = None;
                }
                // No key-up reaches us for whatever was held when focus left (alt-tab, a
                // click outside the window, an OS dialog popping up): without this, a held
                // modifier got "stuck" and made the next plain key press look like it was
                // held with that modifier - Shift got stuck this way once, and a plain `W`
                // (throttle in the wasd preset) was then read as Shift+W, OMSI's own wiper
                // key, toggling the wipers on every press instead of driving. The vehicle's
                // own keys, a door button, a switch held with the mouse and the mouse
                // steering's throttle went on as well, with the window minimised.
                self.input_lost();
            }
            // nothing the keyboard or the mouse does reaches the game while the window is
            // in the background (a wheel turned over a window behind another one zoomed;
            // the keys a system sends again for what is still held when the focus comes
            // back count only when pressed anew)
            WindowEvent::KeyboardInput {
                is_synthetic,
                ref event,
                ..
            } if self.input_away || (is_synthetic && event.state == ElementState::Pressed) => {}
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } if self.input_away => {}
            WindowEvent::KeyboardInput { event, .. } => self.key_input(event_loop, event),
            WindowEvent::MouseInput { state, button, .. } => {
                self.mouse_button(event_loop, button, state)
            }
            WindowEvent::MouseWheel { delta, .. } => self.mouse_wheel(delta),
            WindowEvent::CursorMoved { position, .. } => self.cursor_moved(position),
            // a finger (a phone; see touch.rs)
            WindowEvent::Touch(t) => self.on_touch(event_loop, t),
            WindowEvent::RedrawRequested => {
                if !self.frame_begin(event_loop) {
                    return;
                }
                self.frame_output_settings();
                let FrameLocals { now, raw_dt, dt } = self.frame_timing();
                if !self.frame_menu(event_loop) {
                    return;
                }
                // the developer tools' commands, before this frame's input and scripts (a game
                // that was not started in developer mode has none)
                self.dev_begin_frame();
                self.dev_cargo_sync();
                self.frame_traffic(dt);
                // The player's vehicle moves before the passengers are placed: they sit in
                // the bus frame, and placing them on the pose of the frame before made everyone
                // aboard tremble at speed (a quarter of a metre behind the seat, every frame).
                let __t = Instant::now();
                self.frame_controllers(dt);
                self.frame_player(dt);
                *self.profile.entry("player").or_default() += __t.elapsed().as_secs_f64();
                self.frame_people(dt);
                self.frame_duty(dt);
                self.frame_camera(dt);
                let daylight = self.frame_environment(dt);
                self.frame_lights(dt, &daylight);
                self.frame_scripted(dt, &daylight);
                let vr_nav_display = self.vr_nav_display();
                self.frame_hud(dt, vr_nav_display);
                let lighting = self.frame_scene_lighting(dt, &daylight);
                self.frame_draw(event_loop, now, raw_dt, lighting, vr_nav_display);
            }
            _ => {}
        }
    }

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if matches!(&event, DeviceEvent::Added | DeviceEvent::Removed) {
            if let Some(controllers) = self.controllers.as_ref() {
                controllers.refresh_devices();
            }
        }
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.vr_nav_edit.is_some() {
                if self.window_focused {
                    self.vr_nav_drag(delta.0 as f32, delta.1 as f32);
                }
                return;
            }
            // (in a view of the bus the cursor's own way turns it: move_cursor)
            if self.mouse_look {
                if !self.cursor_looks() {
                    if self.view == "outside" {
                        // F3 chase orbits at its own gain, not the head's.
                        self.sync_view_look();
                        let (y, p) = crate::input::chase_orbit_step(
                            self.look.0,
                            self.look.1,
                            delta.0 as f32,
                            delta.1 as f32,
                        );
                        self.look.0 = y;
                        self.look.1 = p;
                    } else {
                        let k = 0.15 * self.settings.look_sens;
                        self.look_by(delta.0 as f32 * k, delta.1 as f32 * k);
                    }
                }
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let _ = event_loop;
        crate::hud::lists::flush_settings(false);
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// The only user event: a quit signal arrived (see quit.rs).
    fn user_event(&mut self, event_loop: &ActiveEventLoop, _event: ()) {
        if let Some(sig) = quit::requested() {
            log::info!("{} received: ending the session", quit::signal_name(sig));
            self.finish_session();
            crate::core::platform::exit(event_loop);
        }
    }

    /// Every way out ends here (Escape, the window's close button, Cmd+Q, --exit-after, a
    /// quit signal): the session is written and the LAN peers hear that we left, before
    /// anything else is torn down (Cmd+Q ends the process without returning from the loop).
    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        crate::hud::lists::flush_settings(true);
        // (a screenshot still being written is finished before the process ends)
        for (path, result) in self.shot_saves.wait() {
            screenshot_written(&path, result);
        }
        self.finish_session();
        log::info!("game ends");
    }
}

impl App {
    /// The speed limit of the street the player's vehicle is on, to five km/h, for the
    /// information bar (see [`street_limit`]); none on foot or on a map without lanes.
    pub(crate) fn speed_limit_here(&self) -> Option<f32> {
        if self.on_foot.is_some() {
            return None;
        }
        let p = self.player.as_ref()?;
        let net = self.navigator.as_ref().and_then(|n| n.map_net()).or(self
            .session
            .traffic
            .as_ref()
            .map(|t| &t.net))?;
        street_limit(net, p.vehicle.position, p.vehicle.heading)
    }

    /// The window's size in pixels, while the mirror panels can be worked (in the cab, no menu).
    pub(crate) fn mirror_hud_size(&self) -> Option<(f32, f32)> {
        if !self.in_cab || self.game_menu.is_some() || !self.mirror_hud.editing() {
            return None;
        }
        Some(self.hud_size())
    }

    /// The mouse wheel (or a pinch of two fingers): `amount` notches, up positive.
    pub(crate) fn wheel(&mut self, amount: f32) {
        if self.vr_nav_edit.is_some() {
            self.vr_nav_scroll(amount);
            return;
        }
        // over the new interface's "Add vehicle" window the wheel scrolls its list
        if self.report_wheel(amount)
            || self.add_wheel(amount)
            || self.tool_wheel(amount)
            || self.dev_wheel(amount)
        {
            return;
        }
        // over a mirror panel the wheel resizes it (Shift: wider or narrower)
        if let Some(size) = self.mirror_hud_size() {
            let shift =
                self.keys.contains(&KeyCode::ShiftLeft) || self.keys.contains(&KeyCode::ShiftRight);
            if self
                .mirror_hud
                .wheel(amount, shift, self.hud_cursor(), size)
            {
                return;
            }
        }
        // the object editor: the wheel turns (Shift: lifts) the object
        if self.game_menu.is_none() && self.editor_wheel(amount) {
            return;
        }
        // placing a vehicle: the wheel turns it
        if self.placing.is_some() && self.game_menu.is_none() {
            self.placing_wheel(amount);
            return;
        }
        // the game menu and its lists scroll with the wheel
        if self.game_menu.is_some() {
            self.menu_wheel(amount);
            return;
        }
        // the city map takes the wheel while it is open
        if let Some(n) = self.navigator.as_mut().filter(|n| n.map_open()) {
            n.map_wheel(amount, self.cursor.0, self.cursor.1);
            return;
        }
        // The wheel over a cockpit switch turns it: the same <event>_drag the
        // original fires while the mouse is dragged, with the notch as the
        // movement. Knobs, the sun blind and the ignition key are far easier to
        // set that way than by holding the button down and moving the mouse.
        if self.hover.is_some() && self.view != "free" {
            let ray = self
                .camera
                .as_ref()
                .zip(self.surface.as_ref())
                .map(|(cam, s)| self.cockpit_cursor_ray(cam, (s.config.width, s.config.height)));
            if let (Some(p), Some((o, d, spread))) = (self.player.as_mut(), ray) {
                if p.pick(o, d, spread).is_some() {
                    // a notch is worth a good push of the mouse: the scripts divide
                    // the movement by 10 (the ignition key), 200 (the parking brake)
                    // or 500 (the driver's window), so a few pixels would do nothing
                    p.wheel(o, d, spread, -amount * 40.0);
                    return;
                }
            }
        }
        let ctrl =
            self.keys.contains(&KeyCode::ControlLeft) || self.keys.contains(&KeyCode::ControlRight);
        if self.view == "outside" && self.player.is_some() && ctrl {
            // Ctrl+wheel: the outside camera stays where it is and narrows its field of view
            // (a telephoto; OMSI's own zoom there only moves the camera, as the wheel does)
            self.zoom_by(amount);
        } else if self.view == "outside" && self.player.is_some() {
            self.orbit = (self.orbit - amount * 1.5).clamp(ORBIT_MIN, ORBIT_MAX);
        } else if matches!(self.view.as_str(), "driver" | "pax") && self.player.is_some() {
            // inside the bus the wheel zooms, as in OMSI (the camera itself stays in the seat)
            self.zoom_by(amount);
        } else if matches!(self.view.as_str(), "free" | "foot") && !ctrl {
            // the free camera and on foot: the wheel zooms too (Ctrl+wheel moves the free
            // camera on, as the wheel alone did)
            self.zoom_by(amount);
        } else if let Some(cam) = self.camera.as_mut() {
            let f = cam.forward();
            cam.position += (f * amount * 4.0).as_dvec3();
        }
    }

    /// The left mouse button (or a finger's tap) where the cursor is.
    pub(crate) fn left_button(&mut self, event_loop: &ActiveEventLoop, pressed: bool) {
        if let Some(edit) = self.vr_nav_edit.as_mut() {
            edit.moving = pressed;
            return;
        }
        // a mirror panel is dragged with the left button (a release always ends a drag; no
        // drag starts under the end-of-trip report, which takes the press)
        if let Some(size) = self
            .mirror_hud_size()
            .filter(|_| !self.report_active())
            .or_else(|| (!pressed).then(|| self.hud_size()))
        {
            if self.mirror_hud.press(pressed, self.hud_cursor(), size) {
                return;
            }
        }
        // the new interface's end-of-trip report takes every click while it shows
        if self.report_click(pressed) {
            return;
        }
        // the new interface's "Add vehicle" window takes the clicks on it
        if self.add_click(pressed) {
            return;
        }
        // and so do the Alt bar's other windows
        if self.tool_click(pressed) {
            return;
        }
        // and the developer tools, in a game started in developer mode
        if self.dev_click(pressed) {
            return;
        }
        // the Alt bar of the new interface takes the clicks on it (never the game's)
        if self.alt_click(pressed) {
            return;
        }
        let state = if pressed {
            ElementState::Pressed
        } else {
            ElementState::Released
        };
        // placing a vehicle: a click sets it down
        if self.placing.is_some() && self.game_menu.is_none() {
            if state == ElementState::Pressed {
                self.placing_click();
            }
            return;
        }
        // the game menu takes the clicks while it is open
        if self.game_menu.is_some() {
            // (the new menu, when it is the one showing, takes the press; a release ends a drag as before)
            if state == ElementState::Pressed && self.new_menu_click(event_loop) {
                return;
            }
            if state == ElementState::Pressed {
                // (a tap or a click: only what is under the finger or the mouse is lit)
                self.menu_kbd = false;
            }
            // Releasing the mouse button finishes scrollbar dragging.
            if state == ElementState::Released {
                self.menu_drag = None;
                self.dd_scroll_drag = None;
                self.pane_scroll_drag = None;
                if self.menu_scroll_drag {
                    self.menu_scroll_drag = false;
                    self.menu_top = self.menu_top.map(f32::round);
                }
                return;
            }

            // an open drop-down takes the click: an entry is chosen, anywhere else closes it
            if self.dropdown.is_some() {
                let inside = |r: &[f32; 4]| {
                    self.cursor.0 >= r[0]
                        && self.cursor.0 <= r[2]
                        && self.cursor.1 >= r[1]
                        && self.cursor.1 <= r[3]
                };
                let hit = self.ui.as_ref().and_then(|u| {
                    u.hits
                        .dd_rects
                        .iter()
                        .position(|r| inside(r))
                        .map(|i| i + u.hits.dd_top)
                });
                // its scroll bar is dragged (a press on the track beside the thumb takes the
                // thumb there by its middle); before, the press closed the list (#794)
                if let Some((track, thumb)) = self
                    .ui
                    .as_ref()
                    .and_then(|u| u.hits.dd_scroll)
                    .filter(|_| hit.is_none())
                {
                    let bar = [thumb[0], track[1], thumb[2], track[3]];
                    if inside(&bar) {
                        let grab = if inside(&thumb) {
                            self.cursor.1 - thumb[1]
                        } else {
                            (thumb[3] - thumb[1]) * 0.5
                        };
                        self.dd_scroll_drag = Some(grab);
                        self.drag_dropdown(self.cursor.1);
                        return;
                    }
                }
                match hit {
                    Some(i) => self.dropdown_pick(i),
                    None => self.dropdown = None,
                }
                return;
            }

            // Pressing the mouse button on the scrollbar thumb starts dragging.
            if state == ElementState::Pressed {
                if let Some(thumb) = self.ui.as_ref().and_then(|u| u.hits.menu_scroll_thumb) {
                    if self.cursor.0 >= thumb[0]
                        && self.cursor.0 <= thumb[2]
                        && self.cursor.1 >= thumb[1]
                        && self.cursor.1 <= thumb[3]
                    {
                        self.menu_scroll_drag = true;
                        return;
                    }
                }

                // The sidebar of a settings window: a page, or the way back.
                if self.chooser.is_some() {
                    let side = self.ui.as_ref().and_then(|u| {
                        u.hits.menu_side.iter().position(|r| {
                            self.cursor.0 >= r[0]
                                && self.cursor.0 <= r[2]
                                && self.cursor.1 >= r[1]
                                && self.cursor.1 <= r[3]
                        })
                    });
                    if let Some(i) = side {
                        self.settings_side_click(i);
                        return;
                    }
                }

                // The timetable beside a line's tours: a stop to start from, or the button.
                if self.chooser.is_some() {
                    // its scroll bar is dragged (a press on the track beside the thumb takes
                    // the thumb there by its middle)
                    if let Some((track, thumb, _, _)) =
                        self.ui.as_ref().and_then(|u| u.hits.menu_pane_scroll)
                    {
                        let inside = |r: &[f32; 4]| {
                            self.cursor.0 >= r[0]
                                && self.cursor.0 <= r[2]
                                && self.cursor.1 >= r[1]
                                && self.cursor.1 <= r[3]
                        };
                        if inside(&[thumb[0], track[1], thumb[2], track[3]]) {
                            let grab = if inside(&thumb) {
                                self.cursor.1 - thumb[1]
                            } else {
                                (thumb[3] - thumb[1]) * 0.5
                            };
                            self.pane_scroll_drag = Some(grab);
                            self.drag_pane(self.cursor.1);
                            return;
                        }
                    }
                    let pane = self.ui.as_ref().and_then(|u| {
                        let inside = |r: &[f32; 4]| {
                            self.cursor.0 >= r[0]
                                && self.cursor.0 <= r[2]
                                && self.cursor.1 >= r[1]
                                && self.cursor.1 <= r[3]
                        };
                        if u.hits.menu_pane_go.as_ref().is_some_and(inside) {
                            return Some(usize::MAX);
                        }
                        if let Some(j) = u.hits.menu_time.iter().position(inside) {
                            return Some(usize::MAX - 1 - j);
                        }
                        u.hits
                            .menu_pane
                            .iter()
                            .position(inside)
                            .map(|i| i + u.hits.menu_pane_start)
                    });
                    if let Some(i) = pane {
                        self.tour_pane_click(i);
                        return;
                    }
                }

                // Otherwise check whether a menu row was clicked.
                let hit = self.ui.as_ref().and_then(|u| {
                    u.hits.menu_rects.iter().position(|r| {
                        self.cursor.0 >= r[0]
                            && self.cursor.0 <= r[2]
                            && self.cursor.1 >= r[1]
                            && self.cursor.1 <= r[3]
                    })
                });

                if let Some(row) = hit {
                    // (a click on a slider or a stepper sets the value there)
                    let k = row + self.ui.as_ref().map(|u| u.hits.menu_start).unwrap_or(0);
                    let ctl = self
                        .ui
                        .as_ref()
                        .and_then(|u| u.hits.menu_ctl.get(row).copied().flatten());

                    // (a greyed-out line cannot be clicked)
                    if self.menu_item_off(k) {
                        return;
                    }

                    if let Some(c) = ctl {
                        if self.chooser.is_some() && self.cursor.0 >= c[0] && self.cursor.0 <= c[2]
                        {
                            let fx =
                                ((self.cursor.0 - c[0]) / (c[2] - c[0]).max(1.0)).clamp(0.0, 1.0);
                            self.chooser = Some(k);
                            // (a slider is held: it follows the cursor till the button is let go)
                            if self.list_click(k, fx) {
                                self.menu_drag = Some(k);
                            }
                            return;
                        }
                    }

                    if self.chooser.is_none() {
                        self.game_menu = Some(k);
                    }

                    // (a click on a tour shows its stops: the trip starts with the button)
                    if matches!(self.list_kind, Some(crate::hud::lists::ListKind::Tours(..)))
                        && crate::hud::lists::tour_at(self, k).is_some()
                    {
                        self.chooser = Some(k);
                        if let Some(crate::hud::lists::ListKind::Tours(line, _)) =
                            self.list_kind.clone()
                        {
                            self.list_kind = Some(crate::hud::lists::ListKind::Tours(line, None));
                        }
                        return;
                    }

                    // on the arrows round a line's value: one step down or up; elsewhere on
                    // the line as Enter
                    let arrows = self
                        .ui
                        .as_ref()
                        .and_then(|u| u.hits.menu_arrows.get(row).copied().flatten());
                    match arrows {
                        Some([from, to, _]) if self.cursor.0 >= from && self.cursor.0 < to => {
                            self.chooser_adjust(k, "-")
                        }
                        Some([_, _, plus]) if self.cursor.0 >= plus => self.chooser_adjust(k, "+"),
                        _ => self.menu_choose(event_loop, k),
                    }
                }
            }

            return;
        }
        self.on_left(state == ElementState::Pressed)
    }
}

