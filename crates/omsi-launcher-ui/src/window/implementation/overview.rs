//! The Diagnostics page's Overview tab: this build, the OMSI 2 folder and whether its essential
//! files are there, the logs, and what the launcher watches (in the bar of the tabs). Nothing
//! on it changes a setting, but the log level.

use super::super::domain::{frame::Frame, overview::Overview};
use super::super::interface::output::{core, root_problem, Page, Ui};
use crate::kit::{action, action_quiet, card, clipped, dot, text, Status};
use crate::look::*;
use glam::Vec2;
use omsi_cfg::logfile::LogLevel;
use omsi_ui::{Rect, Weight};

/// The first tab: this build, the folder, the log and the games running.
pub fn diagnostics_overview(f: &mut Frame, area: Rect, seen: &Overview) -> Option<Page> {
    let y = area.y;
    let col = (area.w - 16.0) * 0.5;
    // (with the pages in a bar at the top the page is less tall than the three cards as
    // designed: they then stand closer, so the log card ends inside the page and not under
    // the status line at the window's foot)
    let tight = area.h < TOP_CARD_H + 16.0 + LOG_CARD_H + 24.0;
    let top_h = if tight { TOP_CARD_TIGHT_H } else { TOP_CARD_H };
    let left = Rect::new(area.x, y, col, top_h);
    let right = Rect::new(area.x + col + 16.0, y, col, top_h);
    build_card(f, left, seen, if tight { 36.0 } else { 40.0 });
    let open = folder_card(f, right);
    let y2 = y + top_h + 16.0;
    // (never shorter than what it holds, so its note keeps the room under it the other two
    // cards give theirs)
    let rest = (area.bottom() - y2 - 24.0).max(if tight {
        LOG_CARD_TIGHT_H
    } else {
        LOG_CARD_H
    });
    log_card(f, Rect::new(area.x, y2, area.w, rest));
    open
}

/// What the launcher watches, side by side in the bar of the tabs: the game, the OMSI 2 folder and the preview
/// helper (the pills that were at the foot of every page). The dot is green when the thing is
/// as it should be, amber when the folder is missing, and none while there is nothing to say.
pub fn diagnostics_status(f: &mut Frame, r: Rect, seen: &Overview) {
    if r.w < 360.0 {
        return;
    }
    let games = f.state.instances.iter().any(|i| i.running);
    let root_ok = f.root.ok(&f.state.config.root);
    let helper = seen.preview_live;
    let rows: [(&str, &str, Option<omsi_ui::Color>); 3] = [
        (
            "o-play",
            if games {
                "Game: running"
            } else {
                "Game: not running"
            },
            games.then_some(OK),
        ),
        (
            "o-folder",
            if root_ok {
                "OMSI 2 folder: read"
            } else {
                "OMSI 2 folder: not chosen"
            },
            Some(if root_ok { OK } else { WARN }),
        ),
        (
            "o-package",
            if helper {
                "Preview helper: running, stops when the page closes"
            } else {
                "Preview helper: stopped"
            },
            helper.then_some(OK),
        ),
    ];
    let col = r.w / 3.0;
    for (i, (icon, text, dot)) in rows.into_iter().enumerate() {
        let x = r.x + col * i as f32;
        let cy = r.center().y;
        f.ui.icon(icon, Vec2::new(x + 10.0, cy), 16.0, MUTED);
        if let Some(c) = dot {
            f.ui.p().circle(Vec2::new(x + 30.0, cy), 3.0, c);
        }
        f.ui.text_in_tip(
            text,
            Rect::new(x + 40.0, cy - 12.0, col - 48.0, 24.0),
            12.5,
            Weight::Regular,
            FG,
            omsi_ui::paint::Align::Left,
        );
    }
}

/// The log card's least height: its three lines, the switch, the button and the note under
/// it, with the room at its foot the other cards keep under theirs.
const LOG_CARD_H: f32 = 290.0;
/// The same in a page too short for it: the button right under the switch.
const LOG_CARD_TIGHT_H: f32 = 258.0;
/// The height of the two cards at the top, and in a page too short for it (the lines of
/// "This build" then 36 apart, as the log card's are).
const TOP_CARD_H: f32 = 300.0;
const TOP_CARD_TIGHT_H: f32 = 280.0;

/// The log levels as the Diagnostics page names them, in the order of `LogLevel::ALL`.
const LOG_LEVEL_LABELS: [&str; 4] = ["Error", "Warning", "Info", "Debug"];

/// Where the values of a card's lines start: the usual column, or after the longest of its
/// labels when a translation is longer, the same for every line of the card so they align.
fn value_x(ui: &Ui, r: Rect, labels: &[&str]) -> f32 {
    let widest = labels
        .iter()
        .map(|l| {
            ui.fonts
                .width(&omsi_ui::tr(l), 13.0 * TEXT_SCALE, Weight::Regular)
        })
        .fold(0.0, f32::max);
    (r.x + 170.0).max(r.x + 19.0 + widest + 14.0)
}

/// A label and its value on one line of a card, `y` its middle, the value from `x`.
fn line(ui: &mut Ui, r: Rect, y: f32, x: f32, label: &str, value: &str) {
    ui.p()
        .rect(Rect::new(r.x + 1.0, y - 20.0, r.w - 2.0, 1.0), LINE);
    text(ui, label, r.x + 19.0, y, 13.0, Weight::Regular, MUTED);
    clipped(
        ui,
        value,
        x,
        y,
        (r.right() - 20.0 - x).max(40.0),
        13.0,
        Weight::Regular,
        FG,
    );
}

/// `pitch`: how far apart the card's four lines are.
fn build_card(f: &mut Frame, r: Rect, seen: &Overview, pitch: f32) {
    let (version, build) = f.host.version();
    card(f.ui, r, "This build", None);
    let x = value_x(f.ui, r, &["Version", "Build", "System", "Graphics"]);
    line(f.ui, r, r.y + 72.0, x, "Version", version);
    line(f.ui, r, r.y + 72.0 + pitch, x, "Build", build);
    line(
        f.ui,
        r,
        r.y + 72.0 + pitch * 2.0,
        x,
        "System",
        std::env::consts::OS,
    );
    let adapter = if seen.adapter.is_empty() {
        "not known yet".to_string()
    } else {
        seen.adapter.to_string()
    };
    line(f.ui, r, r.y + 72.0 + pitch * 3.0, x, "Graphics", &adapter);
    let b = Rect::new(r.x + 19.0, r.bottom() - 84.0, r.w - 38.0, 44.0);
    if action(
        f.ui,
        "diagnostics:report",
        b,
        "Report a problem",
        "Opens a new issue on the project's page, with this build filled in.",
        true,
    ) {
        let body = format!(
            "Project Depot {} (build {}, {})\n\nWhat happened:\n",
            version,
            build,
            std::env::consts::OS
        );
        f.host.open_url(&format!(
            "{}/issues/new?body={}",
            f.host.repo_url(),
            url_encode(&body)
        ));
    }
}

/// Returns the page to open (Setup) when its button is pressed.
fn folder_card(f: &mut Frame, r: Rect) -> Option<Page> {
    let root = f.state.config.root.clone();
    let missing = omsi_cfg::missing_original_essentials(std::path::Path::new(&root));
    card(f.ui, r, "OMSI 2 folder", None);
    let x = value_x(f.ui, r, &["Folder"]);
    line(
        f.ui,
        r,
        r.y + 72.0,
        x,
        "Folder",
        if root.trim().is_empty() {
            "not chosen"
        } else {
            &root
        },
    );
    let (status, said) = if missing.is_empty() {
        (Status::Found, "The essential files are there.".to_string())
    } else {
        (Status::Missing, root_problem(&root))
    };
    // (the dot at the middle of the paragraph's first line)
    dot(f.ui, r.x + 24.0, r.y + 129.0, status);
    f.ui.paragraph(
        &said,
        Vec2::new(r.x + 42.0, r.y + 117.0),
        r.w - 61.0,
        13.0,
        Weight::Regular,
        status.color(),
    );
    let b = Rect::new(r.x + 19.0, r.bottom() - 84.0, r.w - 38.0, 44.0);
    if action_quiet(
        f.ui,
        "diagnostics:setup",
        b,
        "Open Setup",
        "Choose the folder or look at what is installed.",
        true,
    ) {
        return Some(Page::Setup);
    }
    None
}

fn log_card(f: &mut Frame, r: Rect) {
    let log = core::data_dir().join("game.log");
    card(f.ui, r, "The game's log", None);
    let x = value_x(
        f.ui,
        r,
        &["File", "Launcher and preview helper", "Log level"],
    );
    line(f.ui, r, r.y + 72.0, x, "File", &log.to_string_lossy());
    line(
        f.ui,
        r,
        r.y + 108.0,
        x,
        "Launcher and preview helper",
        &core::launcher_log_path().to_string_lossy(),
    );
    // (how much the next games started from here write: the level goes to them as
    // `--log-level`)
    let level = core::log_level_of(
        f.state
            .settings
            .get("log_level")
            .and_then(|v| v.as_str())
            .unwrap_or(""),
    );
    let mut chosen = LogLevel::ALL
        .iter()
        .position(|l| *l == level)
        .unwrap_or(0);
    let row = Rect::new(r.x + 19.0, r.y + 130.0, r.w - 38.0, 32.0);
    text(
        f.ui,
        "Log level",
        row.x,
        row.y + 21.0,
        13.0,
        Weight::Regular,
        MUTED,
    );
    let levels = Rect::new(x, row.y, (row.right() - x).clamp(40.0, 380.0), row.h);
    if f.ui.segmented(
        "diagnostics:log-level",
        levels,
        &mut chosen,
        &LOG_LEVEL_LABELS,
    ) {
        f.state.settings["log_level"] = serde_json::json!(LogLevel::ALL[chosen].name());
        f.state.settings_dirty = 0.3;
    }
    f.ui.tooltip(
        row,
        "How much the next games started from here write to their log. Error: errors only. Warning: errors and warnings. Info: the usual log. Debug: also everything the game loads and every failure, so the file is larger. Each log is written again when its program starts.",
    );
    let b = Rect::new(r.x + 19.0, r.bottom() - 84.0, r.w - 38.0, 44.0);
    if action_quiet(
        f.ui,
        "diagnostics:copy-log",
        b,
        "Copy its path",
        "The path goes on the clipboard, to paste where you send it from.",
        true,
    ) {
        f.ui.clipboard_out = Some(log.to_string_lossy().to_string());
        f.state
            .set_status("The log's path is on the clipboard.", false);
    }
}

/// `text` for a URL's query (everything but the unreserved characters as `%XX`).
pub fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long label (a translation) moves the values of every line of its card, so they stay
    /// in one column; short ones keep the usual column.
    #[test]
    fn the_values_of_a_card_start_in_one_column() {
        let ui = Ui::new();
        let r = Rect::new(0.0, 0.0, 900.0, 290.0);
        assert_eq!(value_x(&ui, r, &["File", "Launcher"]), 170.0);
        let long = "A label much longer than the usual column of a card";
        let x = value_x(&ui, r, &["File", long]);
        assert!(x > 170.0);
        assert_eq!(x, value_x(&ui, r, &[long, "File"]));
    }

    /// The log card at its least height still has its button under the switch, so the note
    /// under the button keeps the room at the card's foot the other cards give theirs.
    #[test]
    fn the_log_card_has_room_for_its_note() {
        // (the switch's row ends at 162; the button and its note take the last 84)
        assert!(LOG_CARD_H - 84.0 >= 170.0);
    }
}
