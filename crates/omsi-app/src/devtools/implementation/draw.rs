//! The tools' drawing, with the interface's own widgets, over the game's picture: the badge
//! and the inspector's panel. What a click asks for goes back to the game as events.

use super::super::domain::drawings::{Drawing, Ink, Picture};
use super::super::domain::edit::{command_text, Outcome};
use super::super::domain::inspect::{value_text, variable_rows};
use super::super::domain::lines::InfoLine;
use super::super::domain::text::{
    Badge, CommandNote, RecordNote, Status, Title, BADGE, CHANGED, NOT_ONE_TO_ONE, REC,
};
use super::super::domain::tools::{DevEvent, DevFrame, PanelFrame, Tab};
use glam::Vec2;
use omsi_devtools_proto::{Command, CommandError};
use omsi_ui::paint::Align;
use omsi_ui::paint::Color;
use omsi_ui::theme::{accent, EDGE, FIELD, PANEL, TEXT, TEXT_DIM, TEXT_FAINT, WARN};
use omsi_ui::widgets::{id_nth, id_of, ButtonKind, Ui};
use omsi_ui::{tr, Rect, Weight};

/// How far the tools stand from the picture's edges.
const MARGIN: f32 = 12.0;
const BADGE_H: f32 = 18.0;
/// The badge's text size, and its room at each side of the text.
const BADGE_PX: f32 = 10.0;
const BADGE_PAD: f32 = 10.0;
/// The narrowest badge: as wide as its plain English text, so that it keeps its place
/// before its text was first measured.
pub const BADGE_W_MIN: f32 = 112.0;
/// Where the panel begins, clear of the information bar.
const PANEL_TOP: f32 = 72.0;
/// (wide enough for the pages' buttons side by side)
const PANEL_W: f32 = 472.0;
/// The smallest panel worth drawing: below it the panel is not drawn and takes no click.
const PANEL_MIN: Vec2 = Vec2::new(120.0, 160.0);
const PAD: f32 = 12.0;
/// A line of a list.
const LINE: f32 = 22.0;
/// The pin's room at the left of a variable's line.
const PIN_W: f32 = 18.0;
/// The status line at the panel's foot.
const STATUS_H: f32 = 16.0;

/// Where the tools stand in a picture: its size (in the interface's units), what they stand
/// clear of (the navigator), and the badge's width (its text's, as last drawn). The drawing
/// and the game's hit tests both place the tools from it, so a click lands where they were
/// drawn without the frame being made again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub size: Vec2,
    pub clear: Option<Rect>,
    pub badge_w: f32,
}

impl Layout {
    /// The tools in a picture of `size` with nothing to stand clear of, the badge at its
    /// narrowest.
    pub fn new(size: Vec2) -> Layout {
        Layout {
            size,
            clear: None,
            badge_w: BADGE_W_MIN,
        }
    }

    /// [`Layout::new`] standing clear of `clear`.
    pub fn clear_of(self, clear: Option<Rect>) -> Layout {
        Layout { clear, ..self }
    }

    /// [`Layout::new`] with a badge `badge_w` wide (never narrower than [`BADGE_W_MIN`]).
    pub fn badge_wide(self, badge_w: f32) -> Layout {
        Layout {
            badge_w: badge_w.max(BADGE_W_MIN),
            ..self
        }
    }

    /// Whether `clear` takes some of the tools' column at the left.
    fn in_column(&self, c: Rect) -> bool {
        let w = PANEL_W.max(self.badge_w) + MARGIN;
        c.x < w && c.right() > 0.0 && c.y < self.size.y && c.bottom() > 0.0
    }

    /// The navigator, when it takes some of the tools' column.
    fn clear_in_column(&self) -> Option<Rect> {
        self.clear.filter(|&c| self.in_column(c))
    }

    /// Where the badge stands: bottom left, above the navigator when that is in the bottom
    /// left corner (where it is by default).
    pub fn badge(&self) -> Rect {
        let mut y = self.size.y - MARGIN - BADGE_H;
        if let Some(c) = self.clear_in_column().filter(|c| c.bottom() > y) {
            y = (c.y - 8.0 - BADGE_H).max(MARGIN);
        }
        Rect::new(MARGIN, y, self.badge_w, BADGE_H)
    }

    /// Where the inspector's panel stands: down the left side, above the badge; from below
    /// the navigator when that is in the top left corner, down to the badge, which already
    /// stands above it in the bottom left one.
    pub fn panel(&self) -> Rect {
        let size = self.size;
        let w = PANEL_W.min((size.x - 2.0 * MARGIN).max(0.0));
        let mut top = PANEL_TOP;
        let mut bottom = self.badge().y - 8.0;
        if let Some(c) = self.clear_in_column() {
            if c.bottom() <= bottom && c.y < size.y * 0.5 {
                top = top.max(c.bottom() + 8.0);
            } else if c.y > top && c.y - 8.0 < bottom {
                bottom = c.y - 8.0;
            }
            // (a tall navigator in a small picture leaves too little above or below it: the
            // panel then stands beside it, at the right, its whole height; where there is no
            // room there either, it goes back to its own place, over the navigator)
            if bottom - top < PANEL_MIN.y {
                // (right of the navigator and of the badge above it, which may be wider)
                let x = c.right().max(MARGIN + self.badge_w) + 8.0;
                let side = PANEL_W.min((size.x - MARGIN - x).max(0.0));
                let bottom = size.y - MARGIN - BADGE_H - 8.0;
                if side >= PANEL_MIN.x && bottom - PANEL_TOP >= PANEL_MIN.y {
                    return Rect::new(x, PANEL_TOP, side, bottom - PANEL_TOP);
                }
                return self.clear_of(None).panel();
            }
        }
        Rect::new(MARGIN, top, w, (bottom - top).max(0.0))
    }

    /// Whether the point `p` is over the tools: the badge, or the panel while it is open
    /// (`panel`) and large enough to be drawn. A click there is theirs and not the game's.
    pub fn over(&self, panel: bool, p: Vec2) -> bool {
        self.badge().contains(p)
            || (panel && {
                let r = self.panel();
                usable(r) && r.contains(p)
            })
    }

    /// Whether `p` is over the filter's field, which the panel open on `tab` shows on the
    /// Variables page only.
    pub fn over_filter(&self, tab: Option<Tab>, p: Vec2) -> bool {
        tab == Some(Tab::Variables) && usable(self.panel()) && filter_rect(self.panel()).contains(p)
    }
}

/// Whether the panel `r` is large enough to be drawn (and so to take clicks).
fn usable(r: Rect) -> bool {
    r.w >= PANEL_MIN.x && r.h >= PANEL_MIN.y
}

/// `key` in the interface's language, its slot `slot` filled with `with`.
fn filled(key: &str, slot: &str, with: &str) -> String {
    tr(key).replace(slot, with)
}

/// The badge in the interface's language ("REC" is the same in every one).
pub fn badge_text(badge: &Badge) -> String {
    let mut text = tr(BADGE).into_owned();
    if badge.changed {
        text = format!("{text} \u{b7} {}", tr(CHANGED));
    }
    if badge.recording {
        text = format!("{text} \u{b7} {REC}");
    }
    text
}

/// An object's title in the interface's language: its kind translated, its own name as it
/// is.
pub fn title_text(title: &Title) -> String {
    let kind = tr(title.kind.english());
    if title.name.is_empty() {
        kind.into_owned()
    } else {
        format!("{kind}: {}", title.name)
    }
}

/// What the panel says of the run record, in the interface's language (a file's name as it
/// is).
pub fn record_note_text(note: &RecordNote) -> String {
    match note {
        RecordNote::Recording { file } => filled("Recording to %{file}", "%{file}", file),
        RecordNote::Saved { file } => filled("Saved %{file}", "%{file}", file),
        RecordNote::Full { file } => filled("%{file} is full (50 MB)", "%{file}", file),
        RecordNote::NoFolder => tr("No folder to record to").into_owned(),
        RecordNote::NotStarted => tr("The record could not be started").into_owned(),
        RecordNote::WriteFailed => tr("The record stopped: it could not be written").into_owned(),
    }
}

/// A command as the status line writes it: a variable's name and value as they are, the
/// reload in the interface's language.
fn command_shown(command: &Command) -> String {
    match command {
        Command::ReloadScripts => tr("reload scripts").into_owned(),
        _ => command_text(command),
    }
}

/// Why the protocol's shape check refused a typed value, in the interface's language.
fn command_error_text(e: &CommandError) -> String {
    match e {
        CommandError::BadName(_) | CommandError::PathLike => {
            tr("The variable's name is not one the game takes").into_owned()
        }
        CommandError::ControlInText => tr("The text has a control character").into_owned(),
        CommandError::TextTooLong(n) => filled(
            "The text is longer than %{n} characters",
            "%{n}",
            &n.to_string(),
        ),
        CommandError::NotFinite => tr("The value is not a finite number").into_owned(),
        CommandError::TooManyNames(_) | CommandError::UnknownFile(_) => {
            tr("The game does not take this command").into_owned()
        }
    }
}

/// What the status line says of the last command, in the interface's language.
pub fn command_note_text(note: &CommandNote) -> String {
    let of = |key: &str, command: &Command| filled(key, "%{command}", &command_shown(command));
    match note {
        CommandNote::Waiting(c) => of("%{command}: at the next frame's start", c),
        CommandNote::OnlyVehicleReload => tr("reload scripts: only a vehicle's").into_owned(),
        CommandNote::NotANumber(text) => {
            filled("%{text} is not a number", "%{text}", &format!("\"{text}\""))
        }
        CommandNote::NotValid(e) => command_error_text(e),
        // (the script compiler's own text, about the content)
        CommandNote::Refused { command, why } => format!("{}: {why}", command_shown(command)),
        CommandNote::Done {
            command,
            outcome,
            frame,
        } => match outcome {
            Outcome::Applied => {
                of("%{command} at frame %{frame}", command).replace("%{frame}", &frame.to_string())
            }
            Outcome::UnknownName => of("%{command}: no such variable", command),
            Outcome::Gone => of("%{command}: the object is gone", command),
            Outcome::Unsupported => of("%{command}: not done from here", command),
            Outcome::Invalid => of("%{command}: not a value a variable takes", command),
            Outcome::Refused => of("%{command}: refused", command),
        },
    }
}

/// The panel's status line in the interface's language.
pub fn status_text(status: &Status) -> String {
    match (status.applied, &status.note) {
        (0, None) => tr("Click a value to change it").into_owned(),
        (0, Some(note)) => command_note_text(note),
        (n, note) => {
            let mut text = format!(
                "{} \u{b7} {}",
                filled("Commands applied: %{n}", "%{n}", &n.to_string()),
                tr(NOT_ONE_TO_ONE)
            );
            if let Some(note) = note {
                text = format!("{text} \u{b7} {}", command_note_text(note));
            }
            text
        }
    }
}

impl DevFrame {
    /// The badge's width in `ui`: its text's, in the interface's language, with its room at
    /// each side.
    pub fn badge_width(&self, ui: &Ui) -> f32 {
        let text = badge_text(&self.badge);
        (ui.fonts.width_as_is(&text, BADGE_PX, Weight::Bold) + 2.0 * BADGE_PAD).max(BADGE_W_MIN)
    }

    /// Where the tools of this frame stand in a picture of `size`, drawn in `ui`.
    pub fn layout(&self, ui: &Ui, size: Vec2) -> Layout {
        Layout::new(size)
            .clear_of(self.clear)
            .badge_wide(self.badge_width(ui))
    }

    /// Draw the tools in a picture of `size` (in the interface's units). Returns what the
    /// clicks of this frame asked for.
    pub fn draw(&self, ui: &mut Ui, size: Vec2) -> Vec<DevEvent> {
        let mut events = Vec::new();
        // the drawings over the world first: the badge and the panel lie over them
        if let Some(world) = &self.world {
            draw_picture(ui, world, size);
        }
        let layout = self.layout(ui, size);
        let badge = layout.badge();
        // (a dark plate under it: the badge is read over any picture, a bright sky included)
        ui.p().rounded(badge, 4.0, PANEL.alpha(0.9));
        ui.p().rounded_border(badge, 4.0, 1.0, WARN.alpha(0.6));
        let base = badge.center().y + ui.fonts.cap_height(BADGE_PX, Weight::Bold) * 0.5;
        ui.text_as_is(
            &badge_text(&self.badge),
            Vec2::new(badge.center().x, base),
            BADGE_PX,
            Weight::Bold,
            WARN,
            Align::Center,
        );
        if ui.interact(id_of("dev-badge"), badge).2 {
            events.push(DevEvent::TogglePanel);
        }
        if let Some(panel) = &self.panel {
            let r = layout.panel();
            panel.draw(ui, r, filter_rect(r), &mut events);
        }
        events
    }
}

/// The inside of the panel `panel`, below its title and its pages' buttons.
fn body_rect(panel: Rect) -> Rect {
    let r = panel.inset(PAD);
    let top = 26.0 + 22.0 + 8.0 + 28.0 + 8.0;
    Rect::new(r.x, r.y + top, r.w, (r.h - top).max(0.0))
}

/// The filter's field, at the top of the Variables page of the panel `panel`.
fn filter_rect(panel: Rect) -> Rect {
    let b = body_rect(panel);
    Rect::new(b.x, b.y, b.w, 28.0)
}

impl PanelFrame {
    fn draw(&self, ui: &mut Ui, r: Rect, filter: Rect, events: &mut Vec<DevEvent>) {
        if !usable(r) {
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
        ui.text_in_as_is(
            &title_text(&self.title),
            title.pad(0.0, 0.0),
            13.0,
            Weight::Medium,
            TEXT,
        );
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
                &record_note_text(note),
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
            &status_text(&self.status),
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
            Tab::Draw => self.draw_drawings(ui, body, events),
        }
    }

    /// The 3D page: a switch a drawing, with what it shows under it, and why it shows
    /// nothing while it is on and does.
    fn draw_drawings(&self, ui: &mut Ui, body: Rect, events: &mut Vec<DevEvent>) {
        let intro = Rect::new(body.x, body.y, body.w, 34.0);
        ui.paragraph(
            "Drawn over the picture, through walls, from what the simulation left after the frame",
            Vec2::new(intro.x, intro.y),
            intro.w,
            11.5,
            Weight::Regular,
            TEXT_DIM,
        );
        let list = Rect::new(
            body.x,
            intro.bottom() + 6.0,
            body.w,
            (body.bottom() - intro.bottom() - 6.0).max(0.0),
        );
        const ROW: f32 = 74.0;
        ui.scroll_area("dev-drawings", list, &mut |ui, at| {
            for (k, d) in Drawing::ALL.iter().enumerate() {
                let row = Rect::new(at.x, at.y + k as f32 * ROW, at.w - 8.0, ROW - 6.0);
                if !ui.rect_visible(row) {
                    continue;
                }
                let mut on = self.drawings.is_on(*d);
                let switch = Rect::new(row.x + 4.0, row.y, row.w - 8.0, 28.0);
                if ui.toggle(&format!("dev-draw-{k}"), switch, &mut on, d.label()) {
                    events.push(DevEvent::Draw(*d));
                }
                let note = Rect::new(row.x + 4.0, switch.bottom(), row.w - 8.0, 30.0);
                ui.paragraph(
                    d.note(),
                    Vec2::new(note.x, note.y),
                    note.w,
                    11.5,
                    Weight::Regular,
                    TEXT_DIM,
                );
                if let Some(why) = self.drawn_none.get(k).copied().flatten() {
                    ui.text_in(
                        why,
                        Rect::new(note.x, note.bottom(), note.w, 14.0),
                        11.0,
                        Weight::Regular,
                        WARN,
                        Align::Left,
                    );
                }
            }
            Drawing::ALL.len() as f32 * ROW
        });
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
                ui.text_in_as_is(&title_text(&t.title), label, 12.5, Weight::Medium, TEXT);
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

/// The colour of a drawing's marks.
pub fn ink_color(ink: Ink) -> Color {
    match ink {
        Ink::Grip => Color::hex(0x5fd38a),
        Ink::Slip => Color::hex(0xf0b13c),
        Ink::Locked => Color::hex(0xf0584a),
        Ink::Air => Color::hex(0x9aa0aa),
        Ink::Rolling => Color::hex(0xf3f4f6),
        Ink::Mass => Color::hex(0xd77cf2),
        Ink::MassEmpty => Color::hex(0x8fd3ff),
        Ink::Street => Color::hex(0xc9ced6),
        Ink::Pavement => Color::hex(0x7fd67a),
        Ink::Rail => Color::hex(0xc8935a),
        Ink::Flight => Color::hex(0x9fa8ff),
        Ink::Spline => Color::hex(0xffffff).alpha(0.8),
        Ink::ChosenLane => Color::hex(0xffd23f),
        Ink::Path => Color::hex(0x4fd1e8).alpha(0.85),
        Ink::ChosenPath => Color::hex(0x7df9ff),
        Ink::Wait => Color::hex(0xff4d4d),
        Ink::Lead => Color::hex(0xffa64d),
        Ink::Solid => Color::hex(0xe6e8ec).alpha(0.75),
        Ink::Pole => Color::hex(0xf0b13c),
        Ink::Vehicle => Color::hex(0x6aa8ff),
        Ink::Own => Color::hex(0x5fd38a),
    }
}

/// The drawings over the world on a picture of `size` (the interface's units): each line
/// with a dark edge under it, so that it reads over a bright sky and a dark road alike.
fn draw_picture(ui: &mut Ui, picture: &Picture, size: Vec2) {
    let at = |p: Vec2| Vec2::new((p.x + 1.0) * 0.5 * size.x, (1.0 - p.y) * 0.5 * size.y);
    let shade = Color::BLACK.alpha(0.55);
    let band = |ui: &mut Ui, a: Vec2, b: Vec2, w: f32, c: Color| {
        let d = (b - a).normalize_or_zero();
        let n = Vec2::new(-d.y, d.x) * w * 0.5;
        // (the ends a half width further: the lines of a polyline meet without a notch)
        let (a, b) = (a - d * w * 0.5, b + d * w * 0.5);
        ui.p().convex(&[a + n, b + n, b - n, a - n], c);
    };
    for l in &picture.lines {
        band(ui, at(l.a), at(l.b), l.width + 2.0, shade);
    }
    for l in &picture.lines {
        band(ui, at(l.a), at(l.b), l.width, ink_color(l.ink));
    }
    for m in &picture.marks {
        let p = at(m.at);
        ui.p().circle(p, m.radius + 1.0, shade);
        ui.p().circle(p, m.radius, ink_color(m.ink));
        // (the empty body's centre of gravity: a ring)
        if m.ink == Ink::MassEmpty {
            ui.p().circle(p, m.radius * 0.5, shade);
        }
    }
    for l in &picture.labels {
        let p = at(l.at);
        let w = ui.width(&l.text, 11.0, Weight::Medium) + 8.0;
        let plate = Rect::new(p.x - w * 0.5, p.y - 16.0, w, 16.0);
        ui.p().rounded(plate, 3.0, PANEL.alpha(0.85));
        ui.text_as_is(
            &l.text,
            Vec2::new(p.x, plate.bottom() - 4.0),
            11.0,
            Weight::Medium,
            ink_color(l.ink),
            Align::Center,
        );
    }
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
