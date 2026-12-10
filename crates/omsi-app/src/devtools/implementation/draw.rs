//! The tools' drawing, with the interface's own widgets, over the game's picture: the badge
//! and the inspector's panel. What a click asks for goes back to the game as events.

use super::super::domain::history::{Graph, GRAPHED_MOST};
use super::super::domain::inspect::{value_text, variable_rows};
use super::super::domain::physics::PhysicsLine;
use super::super::domain::tools::{DevEvent, DevFrame, PanelFrame, Tab};
use glam::Vec2;
use omsi_ui::paint::Align;
use omsi_ui::theme::{accent, DANGER, EDGE, FIELD, OK, PANEL, TEXT, TEXT_DIM, TEXT_FAINT, WARN};
use omsi_ui::widgets::{id_of, ButtonKind, Ui};
use omsi_ui::{Color, Rect, Weight};

/// How far the tools stand from the picture's edges.
const MARGIN: f32 = 12.0;
const BADGE_H: f32 = 18.0;
/// (room for the badge's longest text: a changed run while a record is written, in the
/// longer languages too)
const BADGE_W: f32 = 230.0;
/// Where the panel begins, clear of the information bar.
const PANEL_TOP: f32 = 72.0;
/// (wide enough for the pages' buttons side by side)
const PANEL_W: f32 = 440.0;
const PAD: f32 = 12.0;
/// A line of a list.
const LINE: f32 = 22.0;
/// The pin's room at the left of a variable's line.
const PIN_W: f32 = 18.0;
/// The status line at the panel's foot.
const STATUS_H: f32 = 16.0;
/// The graph of the pinned variables, above the list, and a line of its legend.
const GRAPH_H: f32 = 84.0;
const LEGEND_LINE: f32 = 16.0;
/// The graph's variables' colours, in the order they were pinned.
const GRAPH_COLOURS: [Color; GRAPHED_MOST] = [Color::hex(0x6aa8ff), WARN, OK, Color::hex(0xb48cff)];

/// Where the badge stands in a picture of `size` (the interface's units): bottom left.
pub fn badge_rect(size: Vec2) -> Rect {
    badge_rect_clear(size, None)
}

/// Where the inspector's panel stands in a picture of `size`: down the left side, above
/// the badge.
pub fn panel_rect(size: Vec2) -> Rect {
    panel_rect_clear(size, None)
}

/// Whether `clear` (`[x0, y0, x1, y1]`) takes some of the tools' column at the left.
fn in_column(size: Vec2, clear: [f32; 4]) -> bool {
    let w = PANEL_W.max(BADGE_W) + MARGIN;
    clear[0] < w && clear[2] > 0.0 && clear[1] < size.y && clear[3] > 0.0
}

/// [`badge_rect`] standing clear of `clear`: above it, when it is in the bottom left corner
/// (where the navigator is by default).
pub fn badge_rect_clear(size: Vec2, clear: Option<[f32; 4]>) -> Rect {
    let mut y = size.y - MARGIN - BADGE_H;
    if let Some(c) = clear.filter(|&c| in_column(size, c) && c[3] > y) {
        y = (c[1] - 8.0 - BADGE_H).max(MARGIN);
    }
    Rect::new(MARGIN, y, BADGE_W, BADGE_H)
}

/// [`panel_rect`] standing clear of `clear`: from below it when it is in the top left
/// corner, down to the badge, which already stands above it in the bottom left one.
pub fn panel_rect_clear(size: Vec2, clear: Option<[f32; 4]>) -> Rect {
    let w = PANEL_W.min((size.x - 2.0 * MARGIN).max(0.0));
    let mut top = PANEL_TOP;
    let mut bottom = badge_rect_clear(size, clear).y - 8.0;
    if let Some(c) = clear.filter(|&c| in_column(size, c)) {
        if c[3] <= bottom && c[1] < size.y * 0.5 {
            top = top.max(c[3] + 8.0);
        } else if c[1] > top && c[1] - 8.0 < bottom {
            bottom = c[1] - 8.0;
        }
    }
    Rect::new(MARGIN, top, w, (bottom - top).max(0.0))
}

/// One of the tools' texts in the interface's language. They are kept in English (a record
/// is named by its object's label, and the log says them), and are made of parts: "Developer
/// mode · changed · REC", "AI vehicle: <name>", "Commands applied: 2 · not a 1:1 run · <note>",
/// "Recording to <file>". Each known part is translated; a name or a file stays as it is.
pub fn shown(s: &str) -> String {
    let part = |p: &str| -> String {
        let filled = |key: &str, slot: &str, rest: &str| omsi_ui::tr(key).replace(slot, rest);
        if let Some(n) = p.strip_prefix("Commands applied: ") {
            filled("Commands applied: %{n}", "%{n}", n)
        } else if let Some(f) = p.strip_prefix("Recording to ") {
            filled("Recording to %{file}", "%{file}", f)
        } else if let Some(f) = p.strip_prefix("Saved ") {
            filled("Saved %{file}", "%{file}", f)
        } else if let Some((kind, name)) = p.split_once(": ").filter(|(k, _)| KINDS.contains(k)) {
            format!("{}: {name}", omsi_ui::tr(kind))
        } else {
            omsi_ui::tr(p).into_owned()
        }
    };
    s.split(" \u{b7} ")
        .map(part)
        .collect::<Vec<_>>()
        .join(" \u{b7} ")
}

/// The kinds of object a label begins with (`TargetInfo::label`).
const KINDS: [&str; 4] = ["Player's vehicle", "Placed vehicle", "AI vehicle", "Object"];

impl DevFrame {
    fn badge_rect(&self, size: Vec2) -> Rect {
        badge_rect_clear(size, self.clear)
    }

    fn panel_rect(&self, size: Vec2) -> Rect {
        panel_rect_clear(size, self.clear)
    }

    /// Whether the point `p` of a picture of `size` is over the tools: a click there is
    /// theirs and not the game's.
    pub fn over(&self, size: Vec2, p: Vec2) -> bool {
        self.badge_rect(size).contains(p)
            || (self.panel.is_some() && self.panel_rect(size).contains(p))
    }

    /// Whether `p` is over the filter's field.
    pub fn over_filter(&self, size: Vec2, p: Vec2) -> bool {
        let filter = filter_rect(self.panel_rect(size));
        self.panel
            .as_ref()
            .is_some_and(|panel| panel.tab == Tab::Variables && filter.contains(p))
    }

    /// Draw the tools in a picture of `size` (in the interface's units). Returns what the
    /// clicks of this frame asked for.
    pub fn draw(&self, ui: &mut Ui, size: Vec2) -> Vec<DevEvent> {
        let mut events = Vec::new();
        let badge = self.badge_rect(size);
        // (a dark plate under it: the badge is read over any picture, a bright sky included)
        ui.p().rounded(badge, 4.0, PANEL.alpha(0.9));
        ui.p().rounded_border(badge, 4.0, 1.0, WARN.alpha(0.6));
        ui.text_in(
            &shown(&self.badge),
            badge,
            10.0,
            Weight::Bold,
            WARN,
            Align::Center,
        );
        if ui.interact(id_of("dev-badge"), badge).2 {
            events.push(DevEvent::TogglePanel);
        }
        if let Some(panel) = &self.panel {
            let r = self.panel_rect(size);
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
        ui.text_in_as_is(
            &shown(&self.title),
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
                &shown(note),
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
            &shown(&self.status),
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
                self.perf.as_deref(),
                "Measuring the first half second",
            ),
            Tab::Events => self.draw_events(ui, body),
            Tab::Objects => self.draw_targets(ui, body, events),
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
        // the pinned variables' graph, between the field and the list
        let mut top = field.bottom() + 8.0;
        if let Some(graph) = &self.graph {
            let h = GRAPH_H + graph.lines.len() as f32 * LEGEND_LINE;
            // (only when the list keeps some room below it)
            if body.bottom() - top - h - 8.0 >= 3.0 * LINE {
                draw_graph(ui, Rect::new(body.x, top, body.w, h), graph);
                top += h + 8.0;
            }
        }
        let list = Rect::new(body.x, top, body.w, (body.bottom() - top).max(0.0));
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
                    // (a variable the graph draws has its line's colour)
                    let colour = self
                        .graph
                        .as_ref()
                        .and_then(|g| g.lines.iter().position(|l| l.name == self.names[i]))
                        .map_or(accent(), |k| GRAPH_COLOURS[k % GRAPH_COLOURS.len()]);
                    ui.p().rounded(dot, 4.0, colour);
                } else {
                    ui.p().rounded_border(dot, 4.0, 1.0, TEXT_FAINT);
                }
                if ui.interact(id_of(&format!("dev-pin-{i}")), pin).2 {
                    events.push(DevEvent::PinVar(i));
                }
                // (a click on the line: its value is typed, and sent with Enter)
                if ui.row(&format!("dev-var-{i}"), line, false) {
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
                if ui.row(&format!("dev-text-{k}"), line, false) {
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
                if ui.row(&format!("dev-object-{k}"), line, t.chosen) {
                    events.push(DevEvent::Select(t.target));
                }
                let (distance, label) = line.pad(8.0, 0.0).cut_right(60.0);
                ui.text_in_as_is(&shown(&t.label), label, 12.5, Weight::Medium, TEXT);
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
fn draw_lines(ui: &mut Ui, body: Rect, id: &str, lines: Option<&[PhysicsLine]>, none: &str) {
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

/// The pinned variables' graph in `r`: the plot, each variable up its own range, the
/// commands as red lines across it, and a legend line a variable below it.
fn draw_graph(ui: &mut Ui, r: Rect, graph: &Graph) {
    let (plot, legend) = r.cut_top(GRAPH_H);
    ui.p().rounded(plot, 4.0, FIELD);
    ui.p().rounded_border(plot, 4.0, 1.0, EDGE);
    // (the time the graph spans: HISTORY_S)
    ui.text_in(
        "Last 20 s",
        Rect::new(plot.x + 6.0, plot.y + 2.0, plot.w - 12.0, 14.0),
        10.5,
        Weight::Regular,
        TEXT_FAINT,
        Align::Left,
    );
    let area = Rect::new(plot.x + 6.0, plot.y + 16.0, plot.w - 12.0, plot.h - 22.0);
    let at = |p: [f32; 2]| Vec2::new(area.x + p[0] * area.w, area.bottom() - p[1] * area.h);
    // (the middle, faint: where a value that stays the same is drawn)
    seg(
        ui,
        Vec2::new(area.x, area.center().y),
        Vec2::new(area.right(), area.center().y),
        1.0,
        EDGE,
    );
    for &m in &graph.marks {
        let x = area.x + m * area.w;
        let mut y = area.y;
        while y < area.bottom() {
            let to = (y + 4.0).min(area.bottom());
            seg(ui, Vec2::new(x, y), Vec2::new(x, to), 1.0, DANGER);
            y += 7.0;
        }
    }
    for (k, line) in graph.lines.iter().enumerate() {
        let colour = GRAPH_COLOURS[k % GRAPH_COLOURS.len()];
        let mut prev: Option<Vec2> = None;
        for p in thin(&line.points, area.w) {
            let Some(p) = p else {
                prev = None;
                continue;
            };
            let p = at(p);
            if let Some(a) = prev {
                seg(ui, a, p, 1.5, colour);
            }
            prev = Some(p);
        }
        // the legend: the colour, the name, and the range the line is drawn up
        let row = Rect::new(
            legend.x,
            legend.y + k as f32 * LEGEND_LINE,
            legend.w,
            LEGEND_LINE,
        );
        ui.p()
            .circle(Vec2::new(row.x + 5.0, row.center().y), 3.5, colour);
        let (range, name) = row.pad(14.0, 0.0).cut_right(150.0);
        ui.text_in_as_is(&line.name, name, 11.5, Weight::Regular, TEXT_DIM);
        let range_text = match (line.min, line.max) {
            (Some(a), Some(b)) if a == b => value_text(a),
            (Some(a), Some(b)) => format!("{} \u{2026} {}", value_text(a), value_text(b)),
            _ => String::new(),
        };
        ui.text_as_is(
            &range_text,
            Vec2::new(range.right(), range.center().y + 4.0),
            11.5,
            Weight::Medium,
            TEXT,
            Align::Right,
        );
    }
}

/// A straight piece of a line `w` wide, without the round ends of `Painter::line` (a graph
/// has hundreds of them).
fn seg(ui: &mut Ui, a: Vec2, b: Vec2, w: f32, c: Color) {
    let d = (b - a).normalize_or_zero();
    let d = if d == Vec2::ZERO { Vec2::Y } else { d };
    let n = Vec2::new(-d.y, d.x) * w * 0.5;
    // (half a width past each end: the pieces of a line join without a gap)
    let (a, b) = (a - d * w * 0.5, b + d * w * 0.5);
    ui.p().convex(&[a + n, b + n, b - n, a - n], c);
}

/// A column of [`thin`]: its place, its first, lowest and highest point, its last one.
type Column = (i64, [f32; 2], [f32; 2], [f32; 2], [f32; 2]);

/// The points of a graph's line `w` units across, thinned to the lowest and the highest of
/// every two units, in their order; a gap (none) where a value was not a number.
pub fn thin(points: &[[f32; 2]], w: f32) -> Vec<Option<[f32; 2]>> {
    let columns = (w / 2.0).max(1.0);
    let mut out: Vec<Option<[f32; 2]>> = Vec::new();
    let mut column: Option<Column> = None;
    let flush = |out: &mut Vec<Option<[f32; 2]>>, c: Column| {
        let (_, first, low, high, last) = c;
        let mut put = |p: [f32; 2]| {
            if out.last() != Some(&Some(p)) {
                out.push(Some(p));
            }
        };
        put(first);
        // (the lowest and the highest in the order they came)
        if low[0] <= high[0] {
            put(low);
            put(high);
        } else {
            put(high);
            put(low);
        }
        put(last);
    };
    for &p in points {
        if !p[1].is_finite() {
            if let Some(c) = column.take() {
                flush(&mut out, c);
            }
            if out.last().is_some_and(|l| l.is_some()) {
                out.push(None);
            }
            continue;
        }
        let k = (p[0] * columns).floor() as i64;
        match column.as_mut() {
            Some(c) if c.0 == k => {
                if p[1] < c.2[1] {
                    c.2 = p;
                }
                if p[1] > c.3[1] {
                    c.3 = p;
                }
                c.4 = p;
            }
            _ => {
                if let Some(c) = column.take() {
                    flush(&mut out, c);
                }
                column = Some((k, p, p, p, p));
            }
        }
    }
    if let Some(c) = column.take() {
        flush(&mut out, c);
    }
    out
}
