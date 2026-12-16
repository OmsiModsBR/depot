//! The mouse: buttons, the wheel and the pointer. Steering with the mouse, the cab's look,
//! zoom and the plugins' panels are decided by the window and the app; this module only
//! routes each mouse event to them.

use crate::core::app::App;
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::event_loop::ActiveEventLoop;

impl App {
    /// A mouse button pressed or released in the window.
    pub(crate) fn mouse_button(
        &mut self,
        event_loop: &ActiveEventLoop,
        button: MouseButton,
        state: ElementState,
    ) {
        match button {
            // In VR right-click zooms; with mouse steering it first releases the steering.
            // On the desktop a right-drag zooms, as in OMSI (`on_right`).
            winit::event::MouseButton::Right => {
                if let Some(edit) = self.vr_nav_edit.as_mut() {
                    edit.rotating = state == ElementState::Pressed;
                    return;
                }
                if self
                    .navigator
                    .as_ref()
                    .map(|n| n.map_open())
                    .unwrap_or(false)
                {
                    return;
                }
                if self.vr_active() {
                    #[cfg(windows)]
                    if state == ElementState::Pressed
                        && self.game_menu.is_none()
                        && self.chooser.is_none()
                    {
                        if self.mouse_drive {
                            self.set_mouse_drive(false);
                            self.service_msg = Some(("Mouse steering off".into(), 3.0));
                        } else {
                            self.vr_zoom_active = !self.vr_zoom_active;
                        }
                    }
                } else {
                    self.on_right(state == ElementState::Pressed);
                }
            }
            // (the middle button - the wheel pressed - turns the view as well: OMSI's pan)
            winit::event::MouseButton::Middle => {
                if self.vr_nav_edit.is_some() {
                    return;
                }
                if self
                    .navigator
                    .as_ref()
                    .map(|n| n.map_open())
                    .unwrap_or(false)
                {
                    return;
                }
                self.mouse_look = state == ElementState::Pressed;
                self.mmb_held = state == ElementState::Pressed;
                self.update_hover();
            }
            winit::event::MouseButton::Left => {
                // while the plugins' panels have the mouse its clicks are theirs, none the bus's
                if self.plugin_focus() {
                    self.plugin_click(state == ElementState::Pressed);
                    return;
                }
                if self.touch.enabled {
                    let p = glam::Vec2::new(self.cursor.0, self.cursor.1);
                    if state == ElementState::Pressed {
                        self.finger_down(event_loop, 0, p);
                    } else {
                        self.finger_up(event_loop, 0, p, false);
                    }
                } else {
                    let pressed = state == ElementState::Pressed;
                    self.buttons_held.0 = pressed;
                    // the right button already down (looking round): both held zoom, and
                    // the click works nothing in the cab
                    if pressed && self.buttons_held.1 && self.start_both_drag() {
                        return;
                    }
                    // (the right button still held goes on zooming by itself, unless with
                    // `[altView]` it turns the view)
                    if !pressed
                        && self.both_drag.is_some()
                        && !(self.buttons_held.1 && self.right_zooms())
                    {
                        self.both_drag = None;
                        self.mouse_look = self.buttons_held.1;
                        self.update_hover();
                    }
                    self.left_button(event_loop, pressed);
                }
            }
            _ => {}
        }
    }

    /// The mouse wheel (or a pinch of two fingers): see [`App::wheel`].
    pub(crate) fn mouse_wheel(&mut self, delta: MouseScrollDelta) {
        let amount = match delta {
            winit::event::MouseScrollDelta::LineDelta(_, y) => y,
            winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
        };
        self.wheel(amount);
    }

    /// The pointer moved to `position` (physical pixels) in the window.
    pub(crate) fn cursor_moved(&mut self, position: PhysicalPosition<f64>) {
        if self.vr_nav_edit.is_some() {
            return;
        }
        // (both physical pixels)
        if let Some((x, y)) = self.cursor_hidden {
            if (position.x as f32 - x).abs() + (position.y as f32 - y).abs() > 8.0 {
                self.cursor_hidden = None;
                if let Some(win) = self.window.as_ref() {
                    win.set_cursor_visible(true);
                }
            }
        }
        // (the on-screen controls on a computer, `OMSI_TOUCH=1`: the mouse is a
        // finger on them - from #202)
        if self.touch.enabled {
            self.finger_move(0, glam::Vec2::new(position.x as f32, position.y as f32));
        }
        #[cfg(windows)]
        let vr_cockpit = self.vr.is_some()
            && self.game_menu.is_none()
            && matches!(self.view.as_str(), "driver" | "pax");
        #[cfg(not(windows))]
        let vr_cockpit = false;
        if vr_cockpit && !self.mouse_look && !self.mouse_drive {
            #[cfg(windows)]
            self.on_vr_cursor_moved(position.x as f32, position.y as f32);
        } else {
            self.on_mouse_moved(position.x as f32, position.y as f32);
        }
    }
}
