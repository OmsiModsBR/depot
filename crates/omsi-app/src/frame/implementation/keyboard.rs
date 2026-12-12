//! The keyboard: a key press or release in the window. It goes first to the fields that take
//! text (the Alt bar's windows, the route numbers, the ICAO field of the menu), then to the
//! game's keys (`on_key`). Key repeats and keys sent by the system are left out by the window
//! before they get here.

use crate::core::app::App;
use winit::event::{ElementState, KeyEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{KeyCode, PhysicalKey};

impl App {
    /// A key press or release (`event`) in the window, routed as described in the module.
    pub(crate) fn key_input(&mut self, event_loop: &ActiveEventLoop, event: KeyEvent) {
        // what is typed while a field of the Alt bar's window has the keyboard is the
        // field's (the key itself does not reach the game either)
        if event.state == ElementState::Pressed {
            let code = match event.physical_key {
                PhysicalKey::Code(c) => Some(c),
                _ => None,
            };
            if let Some(text) = event.text.as_deref() {
                if self.add_text(text, code)
                    || self.tool_text(text, code)
                    || self.dev_text(text, code)
                {
                    return;
                }
            }
        }
        if event.state == ElementState::Pressed && self.menu_edit_icao {
            if let Some(text) = event.text.as_deref() {
                self.icao_edit_text(text);
            }
        }
        // Route numbers are free display text in OMSI. Take the text produced by
        // the keyboard layout (rather than only the physical key) so '-', shifted
        // symbols and non-US layouts reach the destination display unchanged.
        if event.state == ElementState::Pressed
            && self.menu_edit.is_some()
            && !self.menu_edit_icao
            && matches!(
                self.list_kind,
                Some(crate::hud::lists::ListKind::RouteNumbers)
            )
        {
            if let Some(text) = event.text.as_deref() {
                if text.chars().any(|c| !c.is_control()) {
                    self.route_edit_text(text);
                    return;
                }
            }
        }
        // a phone's back key is Escape (the game menu, out of the city map ...)
        let physical = match event.physical_key {
            PhysicalKey::Code(KeyCode::BrowserBack) => PhysicalKey::Code(KeyCode::Escape),
            k => k,
        };
        if let PhysicalKey::Code(code) = physical {
            self.on_key(
                event_loop,
                code,
                event.state == ElementState::Pressed,
                event.repeat,
            );
        }
    }
}
