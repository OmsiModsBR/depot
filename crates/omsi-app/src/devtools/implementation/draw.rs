//! The tools' drawing, with the interface's own widgets, over the game's picture.

use super::super::domain::tools::DevFrame;
use glam::Vec2;
use omsi_ui::widgets::Ui;

/// How far the badge stands from the picture's corner.
const MARGIN: f32 = 12.0;

impl DevFrame {
    /// Draw the tools in a picture of `size` (in the interface's units).
    pub fn draw(&self, ui: &mut Ui, size: Vec2) {
        // (the badge: bottom left, clear of the information bar and the Alt bar)
        ui.badge(
            Vec2::new(MARGIN, size.y - MARGIN - 16.0),
            &self.badge,
            omsi_ui::theme::WARN,
        );
    }
}
