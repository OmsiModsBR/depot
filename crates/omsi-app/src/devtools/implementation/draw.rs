//! The tools' drawing, with the interface's own widgets, over the game's picture: the badge
//! and the inspector's panel. What a click asks for goes back to the game as events.

use super::super::domain::inspect::{value_text, variable_rows};
use super::super::domain::lines::InfoLine;
use super::super::domain::markers::MarkerKind;
use super::super::domain::tools::{DevEvent, DevFrame, PanelFrame, Tab};
use glam::Vec2;
use omsi_ui::paint::Align;
use omsi_ui::theme::{accent, EDGE, FIELD, PANEL, TEXT, TEXT_DIM, TEXT_FAINT, WARN};
use omsi_ui::widgets::{id_nth, id_of, ButtonKind, Ui};
use omsi_ui::{Rect, Weight};

/// How far the tools stand from the picture's edges.
const MARGIN: f32 = 12.0;
const BADGE_H: f32 = 18.0;
const BADGE_W: f32 = 104.0;
/// (room for the badge's longer texts: while a record is written, of a changed run, both)
const BADGE_W_RECORDING: f32 = 136.0;
const BADGE_W_CHANGED: f32 = 152.0;
const BADGE_W_CHANGED_RECORDING: f32 = 180.0;
/// Where the panel begins, clear of the information bar.
const PANEL_TOP: f32 = 72.0;
/// (wide enough for the pages' eight buttons side by side)
const PANEL_W: f32 = 480.0;
const PAD: f32 = 12.0;
/// A line of a list.
const LINE: f32 = 22.0;
/// The pin's room at the left of a variable's line.
const PIN_W: f32 = 18.0;
/// The status line at the panel's foot.
const STATUS_H: f32 = 16.0;

/// Where the badge stands in a picture of `size` (the interface's units): bottom left.
/// With a longer text it is wider ([`DevFrame::badge_rect`]).
pub fn badge_rect(size: Vec2) -> Rect {
    Rect::new(MARGIN, size.y - MARGIN - BADGE_H, BADGE_W, BADGE_H)
}

/// Where the inspector's panel stands in a picture of `size`: down the left side, above
/// the badge.
pub fn panel_rect(size: Vec2) -> Rect {
    let w = PANEL_W.min((size.x - 2.0 * MARGIN).max(0.0));
    let h = (badge_rect(size).y - 8.0 - PANEL_TOP).max(0.0);
    Rect::new(MARGIN, PANEL_TOP, w, h)
}

impl DevFrame {
    /// Where this frame's badge stands: as wide as its text, which is longer while a
    /// record is written and once a command changed the run.
    pub fn badge_rect(&self, size: Vec2) -> Rect {
        let mut rect = badge_rect(size);
        rect.w = match (self.recording, self.changed) {
            (true, true) => BADGE_W_CHANGED_RECORDING,
            (true, false) => BADGE_W_RECORDING,
            (false, true) => BADGE_W_CHANGED,
            (false, false) => BADGE_W,
        };
        rect
    }

    /// Whether the point `p` of a picture of `size` is over the tools: a click there is
    /// theirs and not the game's.
    pub fn over(&self, size: Vec2, p: Vec2) -> bool {
        self.badge_rect(size).contains(p) || (self.panel.is_some() && panel_rect(size).contains(p))
    }

    /// Whether `p` is over the filter's field.
    pub fn over_filter(&self, size: Vec2, p: Vec2) -> bool {
        self.panel
            .as_ref()
            .is_some_and(|panel| panel.tab == Tab::Variables && filter_rect(size).contains(p))
    }

    /// Draw the tools in a picture of `size` (in the interface's units). Returns what the
    /// clicks of this frame asked for.
    pub fn draw(&self, ui: &mut Ui, size: Vec2) -> Vec<DevEvent> {
        let mut events = Vec::new();
        let badge = self.badge_rect(size);
        // (a dark plate under it: the badge is read over any picture, a bright sky included)
        ui.p().rounded(badge, 4.0, PANEL.alpha(0.9));
        ui.p().rounded_border(badge, 4.0, 1.0, WARN.alpha(0.6));
        ui.text_in(self.badge, badge, 10.0, Weight::Bold, WARN, Align::Center);
        if ui.interact(id_of("dev-badge"), badge).2 {
            events.push(DevEvent::TogglePanel);
        }
        if let Some(panel) = &self.panel {
            panel.draw(ui, panel_rect(size), filter_rect(size), &mut events);
        }
        events
    }
}

/// The panel's inside, below its title and its pages' buttons.
fn body_rect(size: Vec2) -> Rect {
    let r = panel_rect(size).inset(PAD);
    let top = 26.0 + 22.0 + 8.0 + 28.0 + 8.0;
    Rect::new(r.x, r.y + top, r.w, (r.h - top).max(0.0))
}

/// The filter's field, at the top of the Variables page.
fn filter_rect(size: Vec2) -> Rect {
    let b = body_rect(size);
    Rect::new(b.x, b.y, b.w, 28.0)
}

impl PanelFrame {
    fn draw(&self, ui: &mut Ui, r: Rect, filter: Rect, events: &mut Vec<DevEvent>) {
        if r.w < 120.0 || r.h < 160.0 {
            return;
        }
        ui.panel(r);
        let inner = r.inset(PAD);
        let rest = ui.heading(inner, "Developer mode", None);
        // (the chosen object's name is the content's own text)
        let (button, title) = Rect::new(rest.x, rest.y, rest.w, 22.0).cut_right(72.0);
        // the Reload button: the chosen vehicle's scripts, compiled again from their files
        let (reload, title) = title.cut_right(78.0);
        let reload = Rect::new(reload.x, reload.y, reload.w - 6.0, reload.h);
        if ui.button("dev-reload", reload, "Reload", None, ButtonKind::Normal) {
            events.push(DevEvent::ReloadScripts);
        }
        ui.text_in_as_is(&self.title, title.pad(0.0, 0.0), 13.0, Weight::Medium, TEXT);
        // the Record button: a run record of the chosen object starts or ends
        let (label, kind) = if self.recording {
            ("Stop", ButtonKind::Danger)
        } else {
            ("Record", ButtonKind::Normal)
        };
        if ui.button("dev-record", button, label, None, kind) {
            events.push(DevEvent::ToggleRecord);
        }
        if let Some(note) = &self.record_note {
            // (over the heading's line, at its right: the record's file name)
            ui.text_as_is(
                note,
                Vec2::new(inner.right(), inner.y + 14.0),
                11.0,
                Weight::Regular,
                if self.recording { WARN } else { TEXT_DIM },
                Align::Right,
            );
        }
        let mut tab = self.tab.index();
        let tabs = Rect::new(rest.x, rest.y + 30.0, rest.w, 28.0);
        if ui.segmented("dev-tabs", tabs, &mut tab, &Tab::LABELS) {
            events.push(DevEvent::Tab(tab));
        }
        // the status line at the panel's foot: the commands applied and the last one's fate
        let status = Rect::new(inner.x, inner.bottom() - STATUS_H, inner.w, STATUS_H);
        ui.text_in_as_is(
            &self.status,
            status,
            11.0,
            Weight::Regular,
            if self.changed { WARN } else { TEXT_DIM },
        );
        let body = Rect::new(
            rest.x,
            tabs.bottom() + 8.0,
            rest.w,
            (status.y - 6.0 - tabs.bottom() - 8.0).max(0.0),
        );
        match self.tab {
            Tab::Variables => self.draw_variables(ui, body, filter, events),
            Tab::Text => self.draw_strings(ui, body, events),
            Tab::Physics => self.draw_physics(ui, body),
            Tab::World => self.draw_world(ui, body),
            Tab::Perf => draw_lines(
                ui,
                body,
                "dev-perf",
                self.perf.as_ref().map(|lines| lines.as_slice()),
                "Measuring the first half second",
            ),
            Tab::Events => self.draw_events(ui, body),
            Tab::Objects => self.draw_targets(ui, body, events),
            Tab::Record => self.draw_record(ui, body, events),
        }
    }

    fn draw_variables(&self, ui: &mut Ui, body: Rect, field: Rect, events: &mut Vec<DevEvent>) {
        // the filter's field: a click gives it the keyboard, the cross empties it
        ui.p().rounded(field, 4.0, FIELD);
        ui.p().rounded_border(
            field,
            4.0,
            1.0,
            if self.filter_focus { accent() } else { EDGE },
        );
        let text = Rect::new(field.x + 8.0, field.y, field.w - 36.0, field.h);
        if self.filter.is_empty() && !self.filter_focus {
            ui.text_in(
                "Filter by name",
                text,
                12.5,
                Weight::Regular,
                TEXT_FAINT,
                Align::Left,
            );
        } else {
            let shown = if self.filter_focus {
                format!("{}|", self.filter)
            } else {
                self.filter.clone()
            };
            ui.text_in_as_is(&shown, text, 12.5, Weight::Regular, TEXT);
        }
        let cross = Rect::new(field.right() - 26.0, field.y, 26.0, field.h);
        if !self.filter.is_empty() {
            ui.icon("close", cross.center(), 14.0, TEXT_DIM);
            if ui.interact(id_of("dev-filter-clear"), cross).2 {
                events.push(DevEvent::ClearFilter);
            }
        }
        if ui.interact(id_of("dev-filter"), text).2 {
            events.push(DevEvent::FocusFilter(true));
        }
        let list = Rect::new(
            body.x,
            field.bottom() + 8.0,
            body.w,
            (body.bottom() - field.bottom() - 8.0).max(0.0),
        );
        let is_pinned = |i: usize| self.pinned.get(i).copied().unwrap_or(false);
        let rows = variable_rows(&self.names, &self.pinned, &self.filter, self.values.len());
        if rows.is_empty() {
            let note = if self.values.is_empty() {
                "This object has no script variables"
            } else {
                "No variable matches the filter"
            };
            ui.text_in(
                note,
                Rect::new(list.x, list.y, list.w, LINE),
                12.5,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
            return;
        }
        ui.scroll_area("dev-variables", list, &mut |ui, at| {
            for (k, &i) in rows.iter().enumerate() {
                let line = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
                // (only the lines in sight are written out)
                if !ui.rect_visible(line) {
                    continue;
                }
                // the pin at the line's left: a click pins the variable to the top, or lets
                // it go
                let (pin, line) = line.cut_left(PIN_W);
                let dot = Rect::new(pin.center().x - 4.0, pin.center().y - 4.0, 8.0, 8.0);
                if is_pinned(i) {
                    ui.p().rounded(dot, 4.0, accent());
                } else {
                    ui.p().rounded_border(dot, 4.0, 1.0, TEXT_FAINT);
                }
                if ui.interact(id_nth(id_of("dev-pin"), i), pin).2 {
                    events.push(DevEvent::PinVar(i));
                }
                // (a click on the line: its value is typed, and sent with Enter)
                if ui.row_id(id_nth(id_of("dev-var"), i), line, false) {
                    events.push(DevEvent::EditVar(i));
                }
                let (value, name) = line.pad(4.0, 0.0).cut_right(110.0);
                ui.text_in_as_is(&self.names[i], name, 12.5, Weight::Regular, TEXT_DIM);
                if let Some(edit) = self.edit.as_ref().filter(|e| !e.text_var && e.index == i) {
                    edit_field(ui, value, &edit.text);
                    continue;
                }
                let recent = self.recent.get(i).copied().unwrap_or(false);
                let base = value.center().y + 4.5;
                ui.text_as_is(
                    &value_text(self.values[i]),
                    Vec2::new(value.right(), base),
                    12.5,
                    Weight::Medium,
                    if recent { WARN } else { TEXT },
                    Align::Right,
                );
            }
            rows.len() as f32 * LINE
        });
    }

    fn draw_strings(&self, ui: &mut Ui, body: Rect, events: &mut Vec<DevEvent>) {
        if self.strings.is_empty() {
            ui.text_in(
                "This object has no string variables",
                Rect::new(body.x, body.y, body.w, LINE),
                12.5,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
            return;
        }
        ui.scroll_area("dev-strings", body, &mut |ui, at| {
            for (k, (name, text)) in self.strings.iter().enumerate() {
                let line = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
                if !ui.rect_visible(line) {
                    continue;
                }
                if ui.row_id(id_nth(id_of("dev-text"), k), line, false) {
                    events.push(DevEvent::EditText(k));
                }
                let (name_r, text_r) = line.pad(4.0, 0.0).cut_left(line.w * 0.45);
                ui.text_in_as_is(name, name_r, 12.5, Weight::Regular, TEXT_DIM);
                if let Some(edit) = self.edit.as_ref().filter(|e| e.text_var && e.index == k) {
                    edit_field(ui, text_r, &edit.text);
                    continue;
                }
                ui.text_in_as_is(text, text_r, 12.5, Weight::Medium, TEXT);
            }
            self.strings.len() as f32 * LINE
        });
    }

    /// The Events page: the triggers asked of the chosen vehicle, newest first.
    fn draw_events(&self, ui: &mut Ui, body: Rect) {
        let note = if !self.events_of_vehicle {
            Some("Only a vehicle's triggers are shown".to_string())
        } else if self.events.is_empty() {
            Some("No trigger since this page was opened".to_string())
        } else {
            None
        };
        if let Some(note) = note {
            ui.text_in(
                &note,
                Rect::new(body.x, body.y, body.w, LINE),
                12.5,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
            return;
        }
        ui.scroll_area("dev-events", body, &mut |ui, at| {
            for (k, e) in self.events.iter().enumerate() {
                let line = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
                if !ui.rect_visible(line) {
                    continue;
                }
                let (when, name) = line.pad(4.0, 0.0).cut_right(120.0);
                // (a trigger the vehicle has no block for is written dim)
                ui.text_in_as_is(
                    &e.name,
                    name,
                    12.5,
                    Weight::Medium,
                    if e.ran { TEXT } else { TEXT_FAINT },
                );
                ui.text_as_is(
                    &e.when,
                    Vec2::new(when.right(), when.center().y + 4.5),
                    11.5,
                    Weight::Regular,
                    TEXT_DIM,
                    Align::Right,
                );
            }
            self.events.len() as f32 * LINE
        });
    }

    /// The Physics page: the chosen vehicle's motion, a line a value, read only.
    fn draw_physics(&self, ui: &mut Ui, body: Rect) {
        draw_lines(
            ui,
            body,
            "dev-physics",
            self.physics.as_deref(),
            "Only a vehicle has physics to show",
        );
    }

    /// The World page: where the chosen object stands and what is around it, read only.
    fn draw_world(&self, ui: &mut Ui, body: Rect) {
        draw_lines(
            ui,
            body,
            "dev-world",
            self.world.as_deref(),
            "The object is not in the world now",
        );
    }

    /// The Record page: which markers the run record gets (a switch a kind, the hard
    /// braking's deceleration), the Mark button, and the markers of the record, newest
    /// first.
    fn draw_record(&self, ui: &mut Ui, body: Rect, events: &mut Vec<DevEvent>) {
        ui.text_in(
            "Markers written to the run record",
            Rect::new(body.x, body.y, body.w, LINE),
            12.5,
            Weight::Bold,
            TEXT,
            Align::Left,
        );
        let mut y = body.y + LINE + 4.0;
        for (i, kind) in MarkerKind::WATCHED.iter().enumerate() {
            let line = Rect::new(body.x, y, body.w, 26.0);
            let mut on = self.markers.watches(*kind);
            if ui.toggle(&format!("dev-marker-{i}"), line, &mut on, kind.label()) {
                events.push(DevEvent::ToggleMarker(*kind));
            }
            y += 28.0;
            if *kind == MarkerKind::HardBrake {
                // (the deceleration from which a braking is hard, a step at a time)
                let row = Rect::new(body.x + 16.0, y, body.w - 16.0, 24.0);
                let (plus, rest) = row.cut_right(30.0);
                let (value, rest) = rest.cut_right(84.0);
                let (minus, label) = rest.cut_right(30.0);
                ui.text_in(
                    "From a deceleration of",
                    label,
                    12.0,
                    Weight::Regular,
                    TEXT_DIM,
                    Align::Left,
                );
                if ui.button("dev-brake-down", minus, "-", None, ButtonKind::Normal) {
                    events.push(DevEvent::HardBrake(false));
                }
                ui.text_as_is(
                    &format!("{:.1} m/s²", self.markers.hard_brake_ms2),
                    Vec2::new(value.center().x, value.center().y + 4.5),
                    12.5,
                    Weight::Medium,
                    TEXT,
                    Align::Center,
                );
                if ui.button("dev-brake-up", plus, "+", None, ButtonKind::Normal) {
                    events.push(DevEvent::HardBrake(true));
                }
                y += 30.0;
            }
        }
        // the Mark button: a marker by hand, while a record is written
        y += 6.0;
        let mark = Rect::new(body.x, y, 120.0f32.min(body.w), 26.0);
        if self.recording {
            if ui.button("dev-mark", mark, "Mark", None, ButtonKind::Normal) {
                events.push(DevEvent::Mark);
            }
        } else {
            ui.text_in(
                "Start a record to write markers",
                Rect::new(body.x, y, body.w, 26.0),
                12.5,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
        }
        y += 34.0;
        let list = Rect::new(body.x, y, body.w, (body.bottom() - y).max(0.0));
        if self.marks.is_empty() {
            if self.recording {
                ui.text_in(
                    "No marker in this record yet",
                    Rect::new(list.x, list.y, list.w, LINE),
                    12.5,
                    Weight::Regular,
                    TEXT_DIM,
                    Align::Left,
                );
            }
            return;
        }
        ui.scroll_area("dev-marks", list, &mut |ui, at| {
            for (k, m) in self.marks.iter().enumerate() {
                let line = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
                if !ui.rect_visible(line) {
                    continue;
                }
                let (when, what) = line.pad(4.0, 0.0).cut_right(120.0);
                let (kind, note) = what.cut_left(what.w * 0.45);
                ui.text_in(
                    m.kind.short_label(),
                    kind,
                    12.5,
                    Weight::Medium,
                    TEXT,
                    Align::Left,
                );
                ui.text_in_as_is(&m.note, note, 12.5, Weight::Regular, TEXT_DIM);
                ui.text_as_is(
                    &m.when,
                    Vec2::new(when.right(), when.center().y + 4.5),
                    11.5,
                    Weight::Regular,
                    TEXT_DIM,
                    Align::Right,
                );
            }
            self.marks.len() as f32 * LINE
        });
    }

    fn draw_targets(&self, ui: &mut Ui, body: Rect, events: &mut Vec<DevEvent>) {
        ui.scroll_area("dev-objects", body, &mut |ui, at| {
            for (k, t) in self.targets.iter().enumerate() {
                let line = Rect::new(at.x, at.y + k as f32 * 28.0, at.w - 8.0, 26.0);
                if !ui.rect_visible(line) {
                    continue;
                }
                if ui.row_id(id_nth(id_of("dev-object"), k), line, t.chosen) {
                    events.push(DevEvent::Select(t.target));
                }
                let (distance, label) = line.pad(8.0, 0.0).cut_right(60.0);
                ui.text_in_as_is(&t.label, label, 12.5, Weight::Medium, TEXT);
                let base = distance.center().y + 4.5;
                ui.text_as_is(
                    &t.distance,
                    Vec2::new(distance.right(), base),
                    12.0,
                    Weight::Regular,
                    TEXT_DIM,
                    Align::Right,
                );
            }
            self.targets.len() as f32 * 28.0
        });
    }
}

/// A page of lines, a label and its value each, the groups' heads in bold; `none` in their
/// place when there are no lines.
fn draw_lines(ui: &mut Ui, body: Rect, id: &str, lines: Option<&[InfoLine]>, none: &str) {
    let Some(lines) = lines else {
        ui.text_in(
            none,
            Rect::new(body.x, body.y, body.w, LINE),
            12.5,
            Weight::Regular,
            TEXT_DIM,
            Align::Left,
        );
        return;
    };
    ui.scroll_area(id, body, &mut |ui, at| {
        for (k, l) in lines.iter().enumerate() {
            let line = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
            if !ui.rect_visible(line) {
                continue;
            }
            let inner = line.pad(4.0, 0.0);
            if l.is_head() {
                ui.text_in_as_is(&l.label, inner, 12.5, Weight::Bold, TEXT);
                continue;
            }
            ui.text_in_as_is(&l.label, inner, 12.5, Weight::Regular, TEXT_DIM);
            ui.text_as_is(
                &l.value,
                Vec2::new(inner.right(), inner.center().y + 4.5),
                12.5,
                Weight::Medium,
                TEXT,
                Align::Right,
            );
        }
        lines.len() as f32 * LINE
    });
}

/// The field a value is typed into, in place of the value on its line.
fn edit_field(ui: &mut Ui, r: Rect, text: &str) {
    let field = Rect::new(r.x, r.y + 1.0, r.w, r.h - 2.0);
    ui.p().rounded(field, 3.0, FIELD);
    ui.p().rounded_border(field, 3.0, 1.0, WARN);
    ui.text_in_as_is(
        &format!("{text}|"),
        field.pad(5.0, 0.0),
        12.5,
        Weight::Medium,
        TEXT,
    );
}
