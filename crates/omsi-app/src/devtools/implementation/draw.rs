//! The tools' drawing, with the interface's own widgets, over the game's picture: the badge
//! and the inspector's panel. What a click asks for goes back to the game as events.

use super::super::domain::cargo::{CargoFrame, CargoState, WorldFlag};
use super::super::domain::constfiles::{const_rows_shown, ConstRow};
use super::super::domain::drawings::{Drawing, Ink, Picture};
use super::super::domain::edit::{command_text, Edit, EditTarget, Outcome};
use super::super::domain::events::EventLine;
use super::super::domain::file_values::{FileView, RowGroup};
use super::super::domain::history::{Graph, GRAPHED_MOST};
use super::super::domain::inspect::{system_rows, value_text, variable_rows};
use super::super::domain::lines::InfoLine;
use super::super::domain::markers::MarkerKind;
use super::super::domain::text::{
    Badge, CommandNote, RecordNote, Status, Title, BADGE, CHANGED, NOT_ONE_TO_ONE, REC,
};
use super::super::domain::tools::{
    camera_view_index, DevEvent, DevFrame, PanelFrame, PhysicsView, Tab, CAMERA_VIEW_LABELS,
};
use glam::Vec2;
use omsi_devtools_proto::{Command, CommandError};
use omsi_ui::paint::Align;
use omsi_ui::theme::{accent, DANGER, EDGE, FIELD, OK, PANEL, TEXT, TEXT_DIM, TEXT_FAINT, WARN};
use omsi_ui::widgets::{id_nth, id_of, ButtonKind, Ui};
use omsi_ui::{tr, Color, Rect, Weight};
use omsi_vehicle::edit::CameraList;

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
const PANEL_W: f32 = 540.0;
/// The smallest panel worth drawing: below it the panel is not drawn and takes no click.
const PANEL_MIN: Vec2 = Vec2::new(120.0, 160.0);
const PAD: f32 = 12.0;
/// A reload button's room in the title's line (with the gap before the next).
const RELOAD_W: f32 = 72.0;
/// What stands before the two reload buttons, and what each button of the panel's head
/// says when the mouse rests on it.
/// What the Objects page says over its list: which objects it holds.
pub const OBJECTS_HINT: &str =
    "What runs scripts: your vehicle, placed and AI vehicles, scripted scenery within 400 m";
/// What a file value's line says when OMSI Classic does not read it.
pub const DEPOT_ONLY: &str = "Project Depot Physics only";
pub const RELOAD_CAPTION: &str = "Reload:";
pub const RELOAD_SCRIPTS_TIP: &str = "Compile the chosen object's scripts again from their files";
pub const RELOAD_SOUNDS_TIP: &str = "Read the chosen object's sounds again from their files";
pub const RECORD_TIP: &str = "Write what the chosen object does to a run record file";
pub const RECORD_STOP_TIP: &str = "End the run record and close its file";
/// A line of a list.
const LINE: f32 = 22.0;
/// The pin's room at the left of a variable's line.
const PIN_W: f32 = 18.0;
/// The status line at the panel's foot.
const STATUS_H: f32 = 16.0;
/// A curve's point on the Constants page: how far in from the line's left.
const POINT_INDENT: f32 = 24.0;
/// The room for where a value was written (`cockpit.osc:1200`), before the value.
const WRITER_W: f32 = 108.0;
/// The graph of the pinned variables, above the list, and a line of its legend.
const GRAPH_H: f32 = 84.0;
const LEGEND_LINE: f32 = 16.0;
/// The graph's variables' colours, in the order they were pinned.
const GRAPH_COLOURS: [Color; GRAPHED_MOST] = [Color::hex(0x6aa8ff), WARN, OK, Color::hex(0xb48cff)];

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
    /// Variables and the Constants pages.
    pub fn over_filter(&self, tab: Option<Tab>, p: Vec2) -> bool {
        matches!(tab, Some(Tab::Variables | Tab::Consts))
            && usable(self.panel())
            && filter_rect(self.panel()).contains(p)
    }
}

/// A variable's value at the right of its line `value`, in `colour`.
fn draw_value(ui: &mut Ui, value: Rect, number: f32, colour: omsi_ui::Color) {
    ui.text_as_is(
        &value_text(number),
        Vec2::new(value.right(), value.center().y + 4.5),
        12.5,
        Weight::Medium,
        colour,
        Align::Right,
    );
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
        CommandError::TooManyNames(_)
        | CommandError::UnknownFile(_)
        | CommandError::FileValues(_)
        | CommandError::CargoWeights(_) => tr("The game does not take this command").into_owned(),
    }
}

/// What the status line says of the last command, in the interface's language.
pub fn command_note_text(note: &CommandNote) -> String {
    let of = |key: &str, command: &Command| filled(key, "%{command}", &command_shown(command));
    match note {
        CommandNote::Waiting(c) => of("%{command}: at the next frame's start", c),
        CommandNote::NotANumber(text) => {
            filled("%{text} is not a number", "%{text}", &format!("\"{text}\""))
        }
        CommandNote::NotValid(e) => command_error_text(e),
        // (the script compiler's own text, about the content)
        CommandNote::Refused { command, why } => format!("{}: {why}", command_shown(command)),
        CommandNote::Said { command, text } => format!("{}: {text}", command_shown(command)),
        // (the file's keyword and its range, as the check says them)
        CommandNote::FileValue(why) => why.clone(),
        CommandNote::FileSaved { file } => filled("Saved %{file}", "%{file}", file),
        CommandNote::FileNotSaved { why } => filled("Not saved: %{why}", "%{why}", why),
        CommandNote::NotOnFoot => tr("Not on foot: back in the vehicle first").into_owned(),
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

/// The id of the field a value is typed in.
const EDIT_FIELD: &str = "dev-edit-field";

/// What drawing the tools leaves besides the picture: what the clicks asked for, and where
/// the field a value is typed in stands. The pages push their events as into a list.
#[derive(Default)]
struct Drawn {
    events: Vec<DevEvent>,
    edit_field: Option<Rect>,
}

impl std::ops::Deref for Drawn {
    type Target = Vec<DevEvent>;
    fn deref(&self) -> &Vec<DevEvent> {
        &self.events
    }
}

impl std::ops::DerefMut for Drawn {
    fn deref_mut(&mut self) -> &mut Vec<DevEvent> {
        &mut self.events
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
        self.draw_with_field(ui, size).0
    }

    /// [`Self::draw`], and where the field a value is being typed in was drawn (none: no
    /// value is being typed, or its line is out of view): the game's hit test asks it.
    pub fn draw_with_field(&self, ui: &mut Ui, size: Vec2) -> (Vec<DevEvent>, Option<Rect>) {
        let mut events = Drawn::default();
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
        for flag in &self.flags {
            draw_flag(ui, flag);
        }
        if let Some(panel) = &self.panel {
            let r = layout.panel();
            panel.draw(ui, r, filter_rect(r), &mut events);
        }
        (events.events, events.edit_field)
    }
}

/// A weight's flag in the picture: a pole and a pennant over its place, its kg beside it.
fn draw_flag(ui: &mut Ui, flag: &WorldFlag) {
    let c = flag.at;
    let col = if flag.chosen { WARN } else { accent() };
    ui.p().line(c, c - Vec2::new(0.0, 16.0), 2.0, PANEL);
    ui.p().line(c, c - Vec2::new(0.0, 16.0), 1.2, col);
    ui.p().tri(
        c - Vec2::new(0.0, 16.0),
        c - Vec2::new(-10.0, 12.0),
        c - Vec2::new(0.0, 8.0),
        col,
        col,
        col,
    );
    if flag.named {
        let text = format!("{:.0} kg", flag.kg);
        let w = ui.width(&text, 11.0, Weight::Medium) + 8.0;
        let plate = Rect::new(c.x + 12.0, c.y - 22.0, w, 15.0);
        ui.p().rounded(plate, 3.0, PANEL.alpha(0.85));
        ui.text_in_as_is(&text, plate, 11.0, Weight::Medium, TEXT);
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
    /// The value being typed, when it is `target`'s.
    fn edit_of(&self, target: &EditTarget) -> Option<&Edit> {
        self.edit.as_ref().filter(|e| e.target == *target)
    }

    fn draw(&self, ui: &mut Ui, r: Rect, filter: Rect, events: &mut Drawn) {
        if !usable(r) {
            return;
        }
        ui.panel(r);
        let inner = r.inset(PAD);
        let rest = ui.heading(inner, "Developer mode", None);
        // (the chosen object's name is the content's own text)
        let (button, title) = Rect::new(rest.x, rest.y, rest.w, 22.0).cut_right(72.0);
        // the reload buttons: the chosen object's scripts compiled again from their files,
        // and its sounds read again. "Reload" stands before the two, and each says what it
        // does when the mouse rests on it: a button named "Scripts" alone does not.
        let (sounds, title) = title.cut_right(RELOAD_W);
        let sounds = Rect::new(sounds.x, sounds.y, sounds.w - 6.0, sounds.h);
        if ui.button(
            "dev-reload-sounds",
            sounds,
            "Sounds",
            None,
            ButtonKind::Normal,
        ) {
            events.push(DevEvent::ReloadSounds);
        }
        ui.tooltip(sounds, RELOAD_SOUNDS_TIP);
        let (scripts, title) = title.cut_right(RELOAD_W);
        let scripts = Rect::new(scripts.x, scripts.y, scripts.w - 6.0, scripts.h);
        if ui.button("dev-reload", scripts, "Scripts", None, ButtonKind::Normal) {
            events.push(DevEvent::ReloadScripts);
        }
        ui.tooltip(scripts, RELOAD_SCRIPTS_TIP);
        let caption_w = ui.fonts.width(RELOAD_CAPTION, 12.0, Weight::Regular) + 8.0;
        let (caption, title) = title.cut_right(caption_w);
        ui.text_in(
            RELOAD_CAPTION,
            Rect::new(caption.x, caption.y, caption.w - 8.0, caption.h),
            12.0,
            Weight::Regular,
            TEXT_DIM,
            Align::Right,
        );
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
        ui.tooltip(
            button,
            if self.recording {
                RECORD_STOP_TIP
            } else {
                RECORD_TIP
            },
        );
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
        if ui.tab_strip("dev-tabs", tabs, &mut tab, &Tab::LABELS) {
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
            Tab::Consts => self.draw_consts(ui, body, filter, events),
            Tab::Setvars => self.draw_setvars(ui, body, events),
            Tab::Physics => self.draw_physics(ui, body, events),
            Tab::Cameras => self.draw_cameras(ui, body, events),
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
            Tab::Cargo => self.draw_cargo(ui, body, events),
            Tab::Draw => self.draw_drawings(ui, body, events),
        }
    }

    /// The 3D page: a switch a drawing, with what it shows under it, and why it shows
    /// nothing while it is on and does.
    fn draw_drawings(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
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

    /// The filter's field `field`: a click gives it the keyboard, the cross empties it.
    fn draw_filter(&self, ui: &mut Ui, field: Rect, events: &mut Drawn) {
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
    }

    /// The Constants page: the constfiles of the chosen object's scripts, file by file,
    /// with each constant's value and each curve's points, as the scripts were compiled
    /// with them. A value a later line gives again is written faint: the later one is used.
    fn draw_consts(&self, ui: &mut Ui, body: Rect, field: Rect, events: &mut Drawn) {
        self.draw_filter(ui, field, events);
        let list = Rect::new(
            body.x,
            field.bottom() + 8.0,
            body.w,
            (body.bottom() - field.bottom() - 8.0).max(0.0),
        );
        let shown = const_rows_shown(&self.consts, &self.filter);
        if shown.is_empty() {
            let note = if self.consts.is_empty() {
                "The scripts have no constfiles"
            } else {
                "No constant matches the filter"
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
        ui.scroll_area("dev-consts", list, &mut |ui, at| {
            for (k, &i) in shown.iter().enumerate() {
                let line = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
                if !ui.rect_visible(line) {
                    continue;
                }
                let (value, name) = line.pad(4.0, 0.0).cut_right(110.0);
                match &self.consts[i] {
                    ConstRow::File { file, read } => {
                        let head = if *read { line.pad(4.0, 0.0) } else { name };
                        ui.text_in_as_is(file, head, 12.5, Weight::Bold, TEXT);
                        if !read {
                            ui.text(
                                "Not read",
                                Vec2::new(value.right(), value.center().y + 4.5),
                                11.5,
                                Weight::Regular,
                                WARN,
                                Align::Right,
                            );
                        }
                    }
                    ConstRow::Const {
                        name: text,
                        value: number,
                        replaced,
                    } => {
                        let (_, name) = name.cut_left(PIN_W);
                        let colour = if *replaced { TEXT_FAINT } else { TEXT_DIM };
                        ui.text_in_as_is(text, name, 12.5, Weight::Regular, colour);
                        draw_value(
                            ui,
                            value,
                            *number,
                            if *replaced { TEXT_FAINT } else { TEXT },
                        );
                    }
                    ConstRow::Curve {
                        name: text,
                        points,
                        replaced,
                    } => {
                        let (_, name) = name.cut_left(PIN_W);
                        let colour = if *replaced { TEXT_FAINT } else { TEXT_DIM };
                        ui.text_in_as_is(text, name, 12.5, Weight::Medium, colour);
                        ui.text_as_is(
                            &filled("%{n} points", "%{n}", &points.to_string()),
                            Vec2::new(value.right(), value.center().y + 4.5),
                            11.5,
                            Weight::Regular,
                            TEXT_FAINT,
                            Align::Right,
                        );
                    }
                    ConstRow::Point { x, y } => {
                        let (_, name) = name.cut_left(PIN_W + POINT_INDENT);
                        ui.text_in_as_is(&value_text(*x), name, 11.5, Weight::Regular, TEXT_FAINT);
                        draw_value(ui, value, *y, TEXT_DIM);
                    }
                }
            }
            shown.len() as f32 * LINE
        });
    }

    /// The Setvar page: the variables the chosen vehicle's paint schemes set, what its own
    /// scheme sets each to and what each holds now; a click on a line types a new value, as
    /// on the Variables page, and Revert gives every one its scheme's value back.
    fn draw_setvars(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
        let note = |ui: &mut Ui, r: Rect, text: &str| {
            ui.text_in(text, r, 12.5, Weight::Regular, TEXT_DIM, Align::Left);
        };
        let first = Rect::new(body.x, body.y, body.w, LINE);
        let Some(reading) = &self.setvars else {
            return note(ui, first, "Only a vehicle has paint schemes");
        };
        // the vehicle's own scheme
        let head = Rect::new(body.x, body.y, body.w, 18.0);
        match &reading.scheme {
            Some(name) => {
                ui.text_in_as_is(
                    &filled("Paint scheme: %{name}", "%{name}", name),
                    head.pad(4.0, 0.0),
                    12.0,
                    Weight::Medium,
                    TEXT,
                );
            }
            None => {
                ui.text_in(
                    "The model's own textures",
                    head.pad(4.0, 0.0),
                    12.0,
                    Weight::Medium,
                    TEXT,
                    Align::Left,
                );
            }
        }
        let below = Rect::new(body.x, head.bottom() + 6.0, body.w, LINE);
        if reading.rows.is_empty() {
            let text = if reading.schemes == 0 {
                "The vehicle has no paint schemes"
            } else {
                "No paint scheme of the vehicle sets a variable"
            };
            return note(ui, below, text);
        }
        // the columns' heads
        let columns = |r: Rect| {
            let (now, rest) = r.pad(4.0, 0.0).cut_right(110.0);
            let (scheme, name) = rest.cut_right(90.0);
            (name, scheme, now)
        };
        let (name_h, scheme_h, now_h) = columns(below);
        let base = below.center().y + 4.0;
        ui.text_in(
            "Variable",
            name_h,
            11.0,
            Weight::Medium,
            TEXT_FAINT,
            Align::Left,
        );
        ui.text(
            "Its scheme",
            Vec2::new(scheme_h.right(), base),
            11.0,
            Weight::Medium,
            TEXT_FAINT,
            Align::Right,
        );
        ui.text(
            "Now",
            Vec2::new(now_h.right(), base),
            11.0,
            Weight::Medium,
            TEXT_FAINT,
            Align::Right,
        );
        // the foot: Revert while a variable holds something else than its scheme set
        let foot = Rect::new(body.x, body.bottom() - 26.0, body.w, 26.0);
        if reading.differing().next().is_some() {
            let revert = Rect::new(foot.x, foot.y, 100.0, 26.0);
            if ui.button(
                "dev-setvar-revert",
                revert,
                "Revert",
                None,
                ButtonKind::Normal,
            ) {
                events.push(DevEvent::RevertSetvars);
            }
            ui.text_in(
                "Back to what the scheme sets",
                Rect::new(revert.right() + 10.0, foot.y, foot.w - 110.0, 26.0),
                11.5,
                Weight::Regular,
                TEXT_FAINT,
                Align::Left,
            );
        } else {
            ui.text_in(
                "Changes reach the vehicle at once; no file is written",
                foot,
                11.5,
                Weight::Regular,
                TEXT_FAINT,
                Align::Left,
            );
        }
        let list = Rect::new(
            body.x,
            below.bottom(),
            body.w,
            (foot.y - 6.0 - below.bottom()).max(0.0),
        );
        ui.scroll_area("dev-setvars", list, &mut |ui, at| {
            for (i, row) in reading.rows.iter().enumerate() {
                let line = Rect::new(at.x, at.y + i as f32 * LINE, at.w - 8.0, LINE);
                if !ui.rect_visible(line) {
                    continue;
                }
                // (a variable the scripts have: a click types its value)
                if row.value.is_some() && ui.row_id(id_nth(id_of("dev-setvar"), i), line, false) {
                    events.push(DevEvent::EditSetvar(i));
                }
                let (name, scheme, now) = columns(line);
                ui.text_in_as_is(&row.name, name, 12.5, Weight::Regular, TEXT_DIM);
                let y = line.center().y + 4.5;
                match row.scheme {
                    Some(v) => draw_value(ui, scheme, v, TEXT_DIM),
                    None => {
                        ui.text_as_is(
                            "\u{2013}",
                            Vec2::new(scheme.right(), y),
                            12.5,
                            Weight::Regular,
                            TEXT_FAINT,
                            Align::Right,
                        );
                    }
                }
                if let Some(edit) = self.edit_of(&EditTarget::Setvar(i)) {
                    edit_field(ui, now, edit, events);
                    continue;
                }
                match row.value {
                    Some(v) => draw_value(ui, now, v, if row.differs() { WARN } else { TEXT }),
                    None => {
                        ui.text(
                            "No variable",
                            Vec2::new(now.right(), y),
                            11.5,
                            Weight::Regular,
                            TEXT_FAINT,
                            Align::Right,
                        );
                    }
                }
            }
            reading.rows.len() as f32 * LINE
        });
    }

    fn draw_variables(&self, ui: &mut Ui, body: Rect, field: Rect, events: &mut Drawn) {
        self.draw_filter(ui, field, events);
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
        let system = system_rows(&self.system, &self.filter);
        if rows.is_empty() && system.is_empty() {
            let note = if self.values.is_empty() && self.system.is_empty() {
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
                        .graphed
                        .get(i)
                        .copied()
                        .flatten()
                        .map_or(accent(), |k| GRAPH_COLOURS[k % GRAPH_COLOURS.len()]);
                    ui.p().rounded(dot, 4.0, colour);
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
                // (where a script last wrote it, small and faint between name and value)
                let (writer, name) = name.cut_right(WRITER_W);
                ui.text_in_as_is(&self.names[i], name, 12.5, Weight::Regular, TEXT_DIM);
                if let Some(at) = self.written_at.get(i).and_then(Option::as_deref) {
                    ui.text_in_as_is(at, writer, 10.5, Weight::Regular, TEXT_FAINT);
                }
                if let Some(edit) = self.edit_of(&EditTarget::Number(i)) {
                    edit_field(ui, value, edit, events);
                    continue;
                }
                let recent = self.recent.get(i).copied().unwrap_or(false);
                draw_value(ui, value, self.values[i], if recent { WARN } else { TEXT });
            }
            let mut height = rows.len() as f32 * LINE;
            if system.is_empty() {
                return height;
            }
            // the system variables below the script's own: the game's values the scripts
            // read, shown read only
            let head = Rect::new(at.x, at.y + height, at.w - 8.0, LINE);
            if ui.rect_visible(head) {
                ui.text_in(
                    "System variables, read only",
                    head.pad(4.0, 0.0),
                    11.5,
                    Weight::Medium,
                    TEXT_FAINT,
                    Align::Left,
                );
            }
            height += LINE;
            for (k, &i) in system.iter().enumerate() {
                let line = Rect::new(at.x, at.y + height + k as f32 * LINE, at.w - 8.0, LINE);
                if !ui.rect_visible(line) {
                    continue;
                }
                let (_, line) = line.cut_left(PIN_W);
                let (value, name) = line.pad(4.0, 0.0).cut_right(110.0);
                let (system_name, number) = self.system[i];
                ui.text_in_as_is(system_name, name, 12.5, Weight::Regular, TEXT_DIM);
                draw_value(ui, value, number, TEXT);
            }
            height + system.len() as f32 * LINE
        });
    }

    fn draw_strings(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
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
                let (name_r, text_r) = line.pad(4.0, 0.0).cut_left(line.w * 0.36);
                let (writer, text_r) = text_r.cut_left(WRITER_W);
                ui.text_in_as_is(name, name_r, 12.5, Weight::Regular, TEXT_DIM);
                if let Some(at) = self.str_written_at.get(k).and_then(Option::as_deref) {
                    ui.text_in_as_is(at, writer, 10.5, Weight::Regular, TEXT_FAINT);
                }
                if let Some(edit) = self.edit_of(&EditTarget::Text(k)) {
                    edit_field(ui, text_r, edit, events);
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
            Some("Only a vehicle's triggers and macros are shown".to_string())
        } else if self.events.is_empty() {
            Some("No trigger or macro since this page was opened".to_string())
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
                match e.line {
                    EventLine::Trigger => {
                        // (a trigger the vehicle has no block for is written dim)
                        ui.text_in_as_is(
                            &e.name,
                            name,
                            12.5,
                            Weight::Medium,
                            if e.ran { TEXT } else { TEXT_FAINT },
                        );
                    }
                    EventLine::Macro { depth } => {
                        // (under the trigger that ran it, further in the deeper it was called)
                        let indent = 14.0 * f32::from(depth.clamp(1, 4));
                        let name = Rect::new(name.x + indent, name.y, name.w - indent, name.h);
                        ui.text_in_as_is(&e.name, name, 11.5, Weight::Regular, TEXT_DIM);
                    }
                    EventLine::More => {
                        let name = Rect::new(name.x + 14.0, name.y, name.w - 14.0, name.h);
                        ui.text_in_as_is(&e.name, name, 11.5, Weight::Regular, TEXT_FAINT);
                    }
                    EventLine::FrameStarted | EventLine::FrameStopped => {
                        let started = e.line == EventLine::FrameStarted;
                        let (tag, name) = name.cut_right(118.0);
                        ui.text_in_as_is(
                            &e.name,
                            name,
                            12.5,
                            Weight::Regular,
                            if started { TEXT } else { TEXT_FAINT },
                        );
                        ui.text_in(
                            if started {
                                "started in {frame}"
                            } else {
                                "stopped in {frame}"
                            },
                            tag,
                            11.0,
                            Weight::Regular,
                            if started { accent() } else { TEXT_FAINT },
                            Align::Left,
                        );
                    }
                }
                if !e.when.is_empty() {
                    ui.text_as_is(
                        &e.when,
                        Vec2::new(when.right(), when.center().y + 4.5),
                        11.5,
                        Weight::Regular,
                        TEXT_DIM,
                        Align::Right,
                    );
                }
            }
            self.events.len() as f32 * LINE
        });
    }

    /// The Physics page: the chosen vehicle's motion, a line a value, read only; or the
    /// player's vehicle's file values, to change.
    fn draw_physics(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
        let mut view = self.physics_view.index();
        let views = Rect::new(body.x, body.y, body.w.min(280.0), 26.0);
        if ui.segmented("dev-physics-view", views, &mut view, &PhysicsView::LABELS) {
            events.push(DevEvent::PhysicsView(view));
        }
        let mut top = views.bottom();
        if self.physics_view == PhysicsView::File {
            top = self.draw_part_choice(ui, body, top, events);
        }
        let rest = Rect::new(
            body.x,
            top + 8.0,
            body.w,
            (body.h - (top - body.y) - 8.0).max(0.0),
        );
        match self.physics_view {
            PhysicsView::Reading => draw_lines(
                ui,
                rest,
                "dev-physics",
                self.physics.as_deref(),
                "Only a vehicle has physics to show",
            ),
            PhysicsView::File => {
                self.draw_file(ui, rest, events, "The file has none of these values")
            }
        }
    }

    /// The choice of the coupled part whose file values are listed, under `top`, while the
    /// vehicle has parts. Where its row ends (`top` when there is none).
    fn draw_part_choice(&self, ui: &mut Ui, body: Rect, top: f32, events: &mut Drawn) -> f32 {
        if self.file_parts <= 1 {
            return top;
        }
        let labels: Vec<String> = (0..self.file_parts)
            .map(|k| {
                if k == 0 {
                    omsi_ui::tr("Front part").into_owned()
                } else {
                    omsi_ui::tr("Part %{n}").replace("%{n}", &(k + 1).to_string())
                }
            })
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        let parts = Rect::new(
            body.x,
            top + 6.0,
            body.w.min(110.0 * labels.len() as f32),
            26.0,
        );
        let mut part = self.file_part;
        if ui.segmented("dev-camera-part", parts, &mut part, &labels) {
            events.push(DevEvent::FilePart(part));
        }
        parts.bottom()
    }

    /// The Cameras page: the player's vehicle's mirrors, driver's or passengers' cameras as
    /// its file gives them, to change and save as the Physics page's file values.
    fn draw_cameras(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
        let mut view = camera_view_index(self.camera_view);
        let views = Rect::new(body.x, body.y, body.w.min(330.0), 26.0);
        if ui.segmented("dev-camera-view", views, &mut view, &CAMERA_VIEW_LABELS) {
            events.push(DevEvent::CameraView(view));
        }
        // (a vehicle with coupled parts: the part whose cameras are listed; the game uses
        // the front part's mirrors only)
        let mut top = views.bottom();
        if self.camera_view != CameraList::Mirror {
            top = self.draw_part_choice(ui, body, top, events);
        }
        let rest = Rect::new(
            body.x,
            top + 8.0,
            body.w,
            (body.h - (top - body.y) - 8.0).max(0.0),
        );
        let none = match self.camera_view {
            CameraList::Mirror => "The vehicle's file has no mirrors",
            CameraList::Driver => "The vehicle's file has no driver's cameras",
            CameraList::Pax => "The vehicle's file has no passenger cameras",
        };
        self.draw_file(ui, rest, events, none);
    }

    /// The player's vehicle's file values: a line a number, in the file's order, the ones
    /// the running vehicle has other numbers for marked with the file's; Save and Revert
    /// below them while any is changed. `none` is said when the page has no value to show.
    fn draw_file(&self, ui: &mut Ui, body: Rect, events: &mut Drawn, none: &str) {
        let note = |ui: &mut Ui, text: &str| {
            ui.text_in(
                text,
                Rect::new(body.x, body.y, body.w, LINE),
                12.5,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
        };
        let (file, target, rows, depot, changed) = match &self.file {
            None => return note(ui, "Reading the file's values"),
            Some(FileView::NotPlayers) => {
                return note(ui, "Only the player's vehicle's file is changed here")
            }
            Some(FileView::NoVehicle) => return note(ui, "The player is in no vehicle"),
            Some(FileView::Rows {
                file,
                target,
                rows,
                depot,
                changed,
            }) => (file, target, rows, depot, *changed),
        };
        // the file's name, and how many of its values the running vehicle has changed
        let head = Rect::new(body.x, body.y, body.w, 18.0);
        let (count, name) = head.pad(4.0, 0.0).cut_right(170.0);
        ui.text_in_as_is(file, name, 12.0, Weight::Medium, TEXT);
        if changed > 0 {
            ui.text(
                &omsi_ui::tr("%{n} changed, not saved").replace("%{n}", &changed.to_string()),
                Vec2::new(count.right(), count.center().y + 4.0),
                11.5,
                Weight::Medium,
                WARN,
                Align::Right,
            );
        }
        // the foot: Save and Revert while a value is changed; where the last save kept the
        // file as it was
        let foot_h = 28.0 + if self.file_note.is_some() { 18.0 } else { 0.0 };
        let foot = Rect::new(body.x, body.bottom() - foot_h, body.w, foot_h);
        if changed > 0 {
            let save = Rect::new(foot.x, foot.y, 130.0, 26.0);
            if ui.button(
                "dev-file-save",
                save,
                "Save to file",
                None,
                ButtonKind::Primary,
            ) {
                events.push(DevEvent::SaveFile);
            }
            let revert = Rect::new(save.right() + 8.0, foot.y, 100.0, 26.0);
            if ui.button(
                "dev-file-revert",
                revert,
                "Revert",
                None,
                ButtonKind::Normal,
            ) {
                events.push(DevEvent::RevertFile);
            }
            // (the file Save writes into, named before the click)
            let into = Rect::new(
                revert.right() + 10.0,
                foot.y,
                foot.right() - revert.right() - 10.0,
                26.0,
            );
            ui.text_in_as_is(target, into, 11.0, Weight::Regular, TEXT_DIM);
        } else {
            ui.text_in(
                "Changes reach the vehicle at once; the file only on Save",
                Rect::new(foot.x, foot.y, foot.w, 26.0),
                11.5,
                Weight::Regular,
                TEXT_FAINT,
                Align::Left,
            );
        }
        if let Some(copy) = &self.file_note {
            let line = Rect::new(foot.x, foot.y + 28.0, foot.w, 16.0);
            let (label, path) = line.cut_left(150.0);
            ui.text_in(
                "Copy of the file kept:",
                label,
                11.0,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
            ui.text_in_as_is(copy, path, 11.0, Weight::Regular, TEXT_DIM);
        }
        let list = Rect::new(
            body.x,
            head.bottom() + 6.0,
            body.w,
            (foot.y - 6.0 - head.bottom() - 6.0).max(0.0),
        );
        if rows.is_empty() {
            ui.text_in(
                none,
                Rect::new(list.x, list.y, list.w, LINE),
                12.5,
                Weight::Regular,
                TEXT_DIM,
                Align::Left,
            );
        }
        // (a group's head before its first row: the body's values, then each axle's; or
        // each mirror's)
        // (a head: its text, and the camera that can be looked through from it)
        let mut lines: Vec<FileLine> = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            if i == 0 || rows[i - 1].group() != row.group() {
                let numbered =
                    |key: &str, n: usize| omsi_ui::tr(key).replace("%{n}", &n.to_string());
                let (text, camera) = match row.group() {
                    // (what the file says to Project Depot Physics in words stands in the
                    // group's head, as the file writes it)
                    RowGroup::Body if depot.physics_key => (
                        format!("{}  \u{b7}  [depot_physics]", omsi_ui::tr("Body")),
                        None,
                    ),
                    RowGroup::Body => (omsi_ui::tr("Body").into_owned(), None),
                    RowGroup::Axle(n) => match depot.suspension.get(n - 1).copied().flatten() {
                        Some(word) => (
                            format!(
                                "{}  \u{b7}  {} {word}",
                                numbered("Axle %{n}", n),
                                omsi_vehicle::SuspensionType::KEY
                            ),
                            None,
                        ),
                        None => (numbered("Axle %{n}", n), None),
                    },
                    RowGroup::Camera(CameraList::Mirror, n) => (numbered("Mirror %{n}", n), None),
                    RowGroup::Camera(CameraList::Driver, n) => {
                        (numbered("Driver's camera %{n}", n), Some(n - 1))
                    }
                    RowGroup::Camera(CameraList::Pax, n) => {
                        (numbered("Passenger camera %{n}", n), Some(n - 1))
                    }
                };
                lines.push(FileLine::Head { text, camera });
            }
            lines.push(FileLine::Row(i));
        }
        ui.scroll_area("dev-file", list, &mut |ui, at| {
            for (k, line) in lines.iter().enumerate() {
                let r = Rect::new(at.x, at.y + k as f32 * LINE, at.w - 8.0, LINE);
                let i = match line {
                    FileLine::Row(i) => *i,
                    FileLine::Head { text, camera } => {
                        if ui.rect_visible(r) {
                            ui.text_in_as_is(text, r.pad(4.0, 0.0), 12.5, Weight::Bold, TEXT);
                            if let Some(c) = camera {
                                let go = Rect::new(r.right() - 130.0, r.y + 1.0, 130.0, LINE - 2.0);
                                if ui.button(
                                    &format!("dev-camera-go-{c}"),
                                    go,
                                    "Look through it",
                                    None,
                                    ButtonKind::Normal,
                                ) {
                                    events.push(DevEvent::GoToCamera(*c));
                                }
                            }
                        }
                        continue;
                    }
                };
                if !ui.rect_visible(r) {
                    continue;
                }
                let row = &rows[i];
                // (a click on the line: its number is typed, and sent with Enter)
                if ui.row(&format!("dev-file-{i}"), r, false) {
                    events.push(DevEvent::EditFile(i));
                }
                let (value, label) = r.pad(4.0, 0.0).cut_right(110.0);
                let (was, label) = label.cut_right(110.0);
                let label_c = if row.in_file { TEXT_DIM } else { TEXT_FAINT };
                ui.text_in_as_is(&row.label(), label, 12.5, Weight::Regular, label_c);
                if row.key.is_depot() {
                    // (a value OMSI Classic does not read: said on its line)
                    let after = ui.fonts.width_as_is(&row.label(), 12.5, Weight::Regular) + 10.0;
                    let tag = Rect::new(label.x + after, label.y, label.w - after, label.h);
                    ui.text_in(
                        DEPOT_ONLY,
                        tag,
                        11.0,
                        Weight::Regular,
                        TEXT_FAINT,
                        Align::Left,
                    );
                }
                if !row.in_file && row.was.is_none() {
                    // (the file leaves it out: the vehicle runs with its default)
                    ui.text(
                        "default",
                        Vec2::new(was.right() - 6.0, was.center().y + 4.5),
                        11.5,
                        Weight::Regular,
                        TEXT_FAINT,
                        Align::Right,
                    );
                }
                if let Some(file) = row.was {
                    ui.text_as_is(
                        &format!("{} {}", omsi_ui::tr("was"), value_short(file)),
                        Vec2::new(was.right() - 6.0, was.center().y + 4.5),
                        11.5,
                        Weight::Regular,
                        TEXT_FAINT,
                        Align::Right,
                    );
                }
                let in_row =
                    |e: &&Edit| matches!(e.target, EditTarget::File { row, .. } if row == i);
                if let Some(edit) = self.edit.as_ref().filter(in_row) {
                    edit_field(ui, value, edit, events);
                    continue;
                }
                ui.text_as_is(
                    &value_short(row.value()),
                    Vec2::new(value.right(), value.center().y + 4.5),
                    12.5,
                    Weight::Medium,
                    match (row.was.is_some(), row.in_file) {
                        (true, _) => WARN,
                        (false, true) => TEXT,
                        (false, false) => TEXT_DIM,
                    },
                    Align::Right,
                );
            }
            lines.len() as f32 * LINE
        });
    }

    /// The Cargo page: the weight in the field, the plan of the cabin to put weights on, and
    /// what they come to in each section.
    fn draw_cargo(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
        let note = |ui: &mut Ui, text: &str, c: omsi_ui::paint::Color| {
            ui.paragraph(
                text,
                Vec2::new(body.x, body.y),
                body.w,
                12.5,
                Weight::Regular,
                c,
            );
        };
        let Some(load) = &self.cargo else {
            return note(ui, "Reading the cabin", TEXT_DIM);
        };
        match load.state {
            CargoState::NoCabin => {
                return note(
                    ui,
                    "The player's vehicle has no passenger cabin to put weights in",
                    TEXT_DIM,
                )
            }
            CargoState::NotDepot => {
                return note(
                    ui,
                    "Weights need Project Depot Physics. This vehicle runs OMSI Classic, which has no weights in the cabin, so none is put",
                    WARN,
                )
            }
            CargoState::Active => {}
        }
        // the weight: - [ 80 kg ] + and the presets
        let row = Rect::new(body.x, body.y, body.w, 26.0);
        let (label, rest) = row.cut_left(84.0);
        ui.text_in(
            "Cargo weight",
            label,
            12.5,
            Weight::Medium,
            TEXT_DIM,
            Align::Left,
        );
        let minus = Rect::new(rest.x, rest.y, 26.0, 26.0);
        if ui.button("dev-cargo-minus", minus, "-", None, ButtonKind::Normal) {
            events.push(DevEvent::CargoStep(-1));
        }
        let field = Rect::new(minus.right() + 4.0, rest.y, 84.0, 26.0);
        match &self.edit {
            Some(edit) if edit.target == EditTarget::CargoKg => edit_field(ui, field, edit, events),
            _ => {
                ui.p().rounded(field, 3.0, FIELD);
                ui.text_in_as_is(
                    &format!("{:.0} kg", load.kg),
                    field,
                    12.5,
                    Weight::Medium,
                    TEXT,
                );
                let (_, _, clicked) = ui.interact(id_of("dev-cargo-kg"), field);
                if clicked {
                    events.push(DevEvent::EditCargoKg);
                }
            }
        }
        let plus = Rect::new(field.right() + 4.0, rest.y, 26.0, 26.0);
        if ui.button("dev-cargo-plus", plus, "+", None, ButtonKind::Normal) {
            events.push(DevEvent::CargoStep(1));
        }
        let mut x = plus.right() + 10.0;
        for kg in [60u16, 80, 100] {
            let r = Rect::new(x, rest.y, 38.0, 26.0);
            if ui.button(
                &format!("dev-cargo-{kg}"),
                r,
                &kg.to_string(),
                None,
                ButtonKind::Normal,
            ) {
                events.push(DevEvent::CargoKg(kg));
            }
            x = r.right() + 4.0;
        }
        // the actions
        let acts = Rect::new(body.x, row.bottom() + 6.0, body.w, 26.0);
        let all = Rect::new(acts.x, acts.y, 120.0, 26.0);
        if ui.button(
            "dev-cargo-all",
            all,
            "All places",
            None,
            ButtonKind::Primary,
        ) {
            events.push(DevEvent::CargoFill);
        }
        let clear = Rect::new(all.right() + 6.0, acts.y, 80.0, 26.0);
        if ui.button("dev-cargo-clear", clear, "Clear", None, ButtonKind::Normal) {
            events.push(DevEvent::CargoClear);
        }
        if load.selected.is_some() {
            let remove = Rect::new(clear.right() + 6.0, acts.y, 110.0, 26.0);
            if ui.button(
                "dev-cargo-remove",
                remove,
                "Remove weight",
                None,
                ButtonKind::Normal,
            ) {
                events.push(DevEvent::CargoRemove);
            }
        }
        // the plan
        let plan = Rect::new(body.x, acts.bottom() + 8.0, body.w, 118.0);
        draw_plan(ui, plan, load, events);
        // what the weights come to
        let mut y = plan.bottom() + 6.0;
        ui.text_in(
            "Click a place to weigh it, an empty spot for a free weight; drag a free weight to move it",
            Rect::new(body.x, y, body.w, 16.0),
            11.0,
            Weight::Regular,
            TEXT_FAINT,
            Align::Left,
        );
        y += 24.0;
        let line = |ui: &mut Ui, y: f32, name: &str, kg: f32, strong: bool| {
            let r = Rect::new(body.x, y, body.w, 18.0);
            let (l, v) = r.cut_left(body.w * 0.55);
            ui.text_in(name, l, 12.0, Weight::Regular, TEXT_DIM, Align::Left);
            ui.text_in_as_is(
                &format!("{kg:.0} kg"),
                v,
                12.0,
                if strong {
                    Weight::Medium
                } else {
                    Weight::Regular
                },
                TEXT,
            );
        };
        line(ui, y, "Weights in all", load.total_kg, true);
        y += 18.0;
        if load.sections_kg.len() > 1 {
            for (k, kg) in load.sections_kg.iter().enumerate() {
                if y + 18.0 > body.bottom() {
                    break;
                }
                let name = if k == 0 {
                    omsi_ui::tr("Front part").into_owned()
                } else {
                    omsi_ui::tr("Part %{n}").replace("%{n}", &(k + 1).to_string())
                };
                line(ui, y, &name, *kg, false);
                y += 18.0;
            }
        }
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
    fn draw_record(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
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

    fn draw_targets(&self, ui: &mut Ui, body: Rect, events: &mut Drawn) {
        // (what the list holds, said over it: with only the player's bus listed, nothing
        // else told which kinds of object belong here)
        let (hint, body) = body.cut_top(22.0);
        ui.text_in(
            OBJECTS_HINT,
            Rect::new(hint.x + 8.0, hint.y, hint.w - 16.0, 18.0),
            11.5,
            Weight::Regular,
            TEXT_DIM,
            Align::Left,
        );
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

/// A line of the file values' list: a value's row (its place in the rows), or the head of
/// a group of rows (the body, an axle, a camera), with the place of its camera in its list
/// where "Look through it" goes to one.
enum FileLine {
    Row(usize),
    Head { text: String, camera: Option<usize> },
}

/// A file's number as the file gets it.
fn value_short(v: f32) -> String {
    omsi_vehicle::edit::value_text(v)
}

/// The field a value is typed into, in place of the value on its line. A press in it puts
/// the cursor where it was (and holding the button moves it along).
fn edit_field(ui: &mut Ui, r: Rect, edit: &Edit, events: &mut Drawn) {
    let field = Rect::new(r.x, r.y + 1.0, r.w, r.h - 2.0);
    ui.p().rounded(field, 3.0, FIELD);
    ui.p().rounded_border(field, 3.0, 1.0, WARN);
    let inner = field.pad(5.0, 0.0);
    // (the text is drawn, the cursor placed and a press measured from one origin: a text
    // wider than the field slides left so the cursor stays in view)
    let before: String = edit.text.chars().take(edit.cursor).collect();
    let caret = ui.fonts.width_as_is(&before, 12.5, Weight::Medium);
    let slide = (caret - (inner.w - 2.0)).max(0.0);
    let origin = inner.x - slide;
    ui.push_clip(field, 3.0);
    ui.text_as_is(
        &edit.text,
        Vec2::new(origin, field.center().y + 4.5),
        12.5,
        Weight::Medium,
        TEXT,
        Align::Left,
    );
    ui.pop_clip();
    ui.p().rounded(
        Rect::new(origin + caret, field.y + 3.0, 1.0, field.h - 6.0),
        0.0,
        TEXT,
    );
    // (where it stands is kept for the game's hit test: `DevFrame::draw_with_field`)
    events.edit_field = Some(field);
    let (_, held, _) = ui.interact(id_of(EDIT_FIELD), field);
    if held {
        let mouse = ui.input.mouse.x - origin;
        let place = cursor_place(&edit.text, mouse, |s| {
            ui.fonts.width_as_is(s, 12.5, Weight::Medium)
        });
        events.push(DevEvent::EditCursor(place));
    }
}

/// The plan of the cabin seen from above, its front to the right and its right side down: the
/// passenger places as dots (a seat a square, a standing place a ring), the joints as lines,
/// the weights as flags. A click on a place weighs it, a click on empty floor puts a free
/// weight, a free weight is dragged to move it.
fn draw_plan(ui: &mut Ui, area: Rect, load: &CargoFrame, events: &mut Drawn) {
    ui.p().rounded(area, 4.0, FIELD);
    let plan = &load.plan;
    let (lo, hi) = (plan.min, plan.max);
    let (len, wid) = ((hi.y - lo.y).max(0.5), (hi.x - lo.x).max(0.5));
    let inner = area.pad(10.0, 14.0);
    let scale = (inner.w / len).min(inner.h / wid);
    let size = Vec2::new(len, wid) * scale;
    let origin = Vec2::new(
        inner.x + (inner.w - size.x) / 2.0,
        inner.y + (inner.h - size.y) / 2.0,
    );
    // (cabin frame, metres) <-> (picture, interface units)
    let to_px = |x: f32, y: f32| origin + Vec2::new((y - lo.y) * scale, (x - lo.x) * scale);
    let to_cabin = |p: Vec2| {
        let d = (p - origin) / scale;
        Vec2::new(lo.x + d.y, lo.y + d.x)
    };
    let floor = Rect::new(origin.x, origin.y, size.x, size.y);
    ui.p().rounded(floor, 6.0, PANEL);
    ui.p().rounded_border(floor, 6.0, 1.0, EDGE);
    for joint in &plan.joints {
        let x = to_px(0.0, *joint).x;
        ui.p().line(
            Vec2::new(x, floor.y),
            Vec2::new(x, floor.bottom()),
            1.5,
            TEXT_FAINT,
        );
    }
    // (empty floor first: a place or a weight drawn after it takes the click)
    let (_, _, clicked) = ui.interact(id_of("dev-cargo-floor"), floor);
    if clicked {
        let at = to_cabin(ui.input.mouse);
        events.push(DevEvent::CargoPut(
            (at.x * 100.0).round() as i32,
            (at.y * 100.0).round() as i32,
        ));
    }
    let accent = accent();
    for s in &plan.seats {
        let c = to_px(s.at.x, s.at.y);
        let loaded = load.marks.iter().any(|m| m.seat == Some(s.index));
        let spot = Rect::new(c.x - 5.0, c.y - 5.0, 10.0, 10.0);
        if loaded {
            ui.p().rounded(spot.inset(-1.0), 2.5, accent);
        } else if s.seated {
            ui.p().rounded_border(spot.inset(1.0), 1.5, 1.2, TEXT_DIM);
        } else {
            ui.p().circle(c, 3.6, TEXT_FAINT);
        }
        let (_, _, clicked) = ui.interact(id_nth(id_of("dev-cargo-seat"), s.index), spot);
        if clicked {
            events.push(DevEvent::CargoSeat(s.index));
        }
    }
    // the free weights: a flag each, its weight over it while it is chosen
    for m in load.marks.iter().filter(|m| m.seat.is_none()) {
        let c = to_px(m.at.x, m.at.y);
        let chosen = load.selected == Some(m.id);
        let col = if chosen { WARN } else { accent };
        ui.p().line(c, c - Vec2::new(0.0, 12.0), 1.5, col);
        ui.p().tri(
            c - Vec2::new(0.0, 12.0),
            c - Vec2::new(-8.0, 9.0),
            c - Vec2::new(0.0, 6.0),
            col,
            col,
            col,
        );
        ui.p().circle(c, 2.2, col);
        let grab = Rect::new(c.x - 7.0, c.y - 14.0, 16.0, 18.0);
        let id = id_nth(id_of("dev-cargo-flag"), m.id as usize);
        if let Some(moved) = ui.drag(id, grab) {
            // (pressed on it: it is the chosen weight; it goes where the mouse goes from
            // there, so a click alone leaves it where it is)
            if load.selected != Some(m.id) {
                events.push(DevEvent::CargoSelect(m.id));
            }
            events.push(DevEvent::CargoHold);
            // (the picture's x runs along the cabin's y, forward; its y along the cabin's x)
            let by = Vec2::new(moved.y, moved.x) / scale * 1000.0;
            let (x, y) = (by.x.round() as i32, by.y.round() as i32);
            if (x, y) != (0, 0) {
                events.push(DevEvent::CargoMove(m.id, x, y));
            }
        }
    }
    // a weight's number over the one that is chosen
    if let Some(m) = load.marks.iter().find(|m| load.selected == Some(m.id)) {
        let c = to_px(m.at.x, m.at.y);
        ui.text_in_as_is(
            &format!("{:.0} kg", m.kg),
            Rect::new(c.x - 30.0, c.y - 28.0, 60.0, 14.0),
            11.0,
            Weight::Medium,
            TEXT,
        );
    }
}

/// The place among `text`'s characters nearest to `x` pixels from the text's start, with
/// `width` measuring a piece of it.
pub fn cursor_place(text: &str, x: f32, width: impl Fn(&str) -> f32) -> usize {
    let mut best = (0, x.abs());
    let mut taken = String::new();
    for (i, c) in text.chars().enumerate() {
        taken.push(c);
        let d = (width(&taken) - x).abs();
        if d < best.1 {
            best = (i + 1, d);
        }
    }
    best.0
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
    let at = |p: Vec2| Vec2::new(area.x + p.x * area.w, area.bottom() - p.y * area.h);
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
        // (the points come thinned to the graph's columns; a gap where up is no number)
        for &p in &line.points {
            if !p.y.is_finite() {
                prev = None;
                continue;
            }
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
