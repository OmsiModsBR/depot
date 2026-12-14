//! The Diagnostics page's Developer tab: the run records the game wrote in developer mode
//! (docs/DEVELOPER_MODE.md), and a copy of one to hand to someone else, with the computer's
//! private names taken out. The tab is listed only while developer mode is on in the
//! launcher; it reads the records and writes only the copies, in a folder of their own.
//! A record can also be viewed there ([`super::record_viewer`]).

use super::super::domain::{
    frame::Frame,
    records::{ExportOutcome, OpenRecord, ReadOutcome, RecordFile, RecordsView},
};
use super::super::interface::output::{core, fmt_bytes, run_record, Redactor, GAME_FOLDER};
use super::record_viewer::viewer;
use crate::kit::card;
use crate::look::*;
use glam::Vec2;
use omsi_ui::paint::Align;
use omsi_ui::widgets::ButtonKind;
use omsi_ui::{Rect, Weight};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, TryRecvError};

/// How often the records' folder is listed again while the tab is shown, in seconds.
const LIST_EVERY_S: f32 = 2.0;
/// A record's line in the list.
const ROW_H: f32 = 44.0;

/// Whether the Diagnostics page lists the Developer tab: while developer mode is on in the
/// launcher (`depot --dev`, or the setting).
pub fn developer_tab_shown() -> bool {
    core::dev_run() || core::developer_mode_on()
}

/// The folder the game writes its run records to (the one its log is in).
pub fn records_folder() -> PathBuf {
    core::data_dir()
}

/// The folder the copies to hand on go to, in the records' folder.
pub fn exports_folder() -> PathBuf {
    records_folder().join(run_record::EXPORTS_DIR)
}

/// The run records of `dir`, newest first.
pub fn records_of(dir: &Path) -> Vec<RecordFile> {
    let mut list: Vec<RecordFile> = run_record::records_in(dir)
        .into_iter()
        .map(|path| RecordFile {
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            bytes: std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
            path,
        })
        .collect();
    list.reverse();
    list
}

/// The redaction of a copy: the user's folder, the account's and the computer's names (as
/// in the logs) and the OMSI 2 folder `game_root` (when one is chosen) become placeholders.
pub fn copy_redactor(game_root: &str) -> Redactor {
    let own = Redactor::of_this_machine().clone();
    if game_root.trim().is_empty() {
        own
    } else {
        own.with_folder(game_root.trim(), GAME_FOLDER)
    }
}

/// Start a copy of `record` into `out`, its lines through `redactor`, on a thread of its own.
pub fn start_export(view: &mut RecordsView, record: &RecordFile, out: PathBuf, redactor: Redactor) {
    if view.exporting.is_some() {
        return;
    }
    let (tx, rx) = channel();
    let path = record.path.clone();
    std::thread::spawn(move || {
        let done: ExportOutcome = run_record::export_redacted(
            &path,
            &out,
            |text| redactor.redact(text),
            |line| redactor.holds_a_name(line),
        )
        .map_err(|e| e.to_string());
        let _ = tx.send(done);
    });
    view.exported = None;
    view.exporting = Some((record.name.clone(), rx));
}

/// Start reading `record` to view it, on a thread of its own.
pub fn start_reading(view: &mut RecordsView, record: &RecordFile) {
    if view.reading.is_some() {
        return;
    }
    let (tx, rx) = channel();
    let path = record.path.clone();
    std::thread::spawn(move || {
        let done: ReadOutcome = run_record::read_record_file(&path).map_err(|e| e.to_string());
        let _ = tx.send(done);
    });
    view.unread = None;
    view.reading = Some((record.clone(), rx));
}

/// Take the answer of a record being read: the viewer opens it, or says why it cannot.
pub fn take_reading(view: &mut RecordsView) {
    let Some((file, rx)) = view.reading.as_ref() else {
        return;
    };
    let done = match rx.try_recv() {
        Ok(done) => done,
        Err(TryRecvError::Disconnected) => Err("the reading stopped".into()),
        Err(TryRecvError::Empty) => return,
    };
    let file = file.clone();
    view.reading = None;
    match done {
        Ok(record) => {
            log::info!(
                "run record {} opened: {} objects, {} moments",
                file.name,
                record.parts.len(),
                record.moments.len()
            );
            view.open = Some(OpenRecord::new(file, record));
        }
        Err(e) => {
            log::warn!("run record {} not read: {e}", file.name);
            view.unread = Some(e);
        }
    }
}

/// The tab in `area`: what it is for, the records with a button to copy each, and what the
/// last copy came to.
pub fn developer_tab(f: &mut Frame, view: &mut RecordsView, area: Rect) {
    let dt = f.ui.dt;
    // the answer of a copy being made
    if let Some((name, rx)) = view.exporting.as_ref() {
        match rx.try_recv() {
            Ok(done) => {
                match &done {
                    Ok(e) => log::info!(
                        "run record {name} copied to {} ({} lines changed, {} left out, {} with a name)",
                        e.path.display(),
                        e.changed_lines,
                        e.left_out_lines,
                        e.suspect_lines
                    ),
                    Err(e) => log::warn!("run record {name} not copied: {e}"),
                }
                view.exported = Some(done);
                view.exporting = None;
            }
            Err(TryRecvError::Disconnected) => {
                view.exported = Some(Err("the copy stopped".into()));
                view.exporting = None;
            }
            Err(TryRecvError::Empty) => {}
        }
    }
    take_reading(view);
    if view.open.is_some() {
        let ask = viewer(f, view, area);
        if ask.copy {
            if let Some(file) = view.open.as_ref().map(|o| o.file.clone()) {
                let redactor = copy_redactor(&f.state.config.root);
                start_export(view, &file, exports_folder(), redactor);
            }
        }
        if ask.close {
            view.open = None;
        }
        return;
    }
    view.list_due -= dt;
    if view.list_due <= 0.0 {
        view.list_due = LIST_EVERY_S;
        view.list = records_of(&records_folder());
    }
    let mut y = area.y;
    let h = f.ui.paragraph(
        "The game writes a run record in developer mode with the Record button of its panel; the last 5 are kept. Copy to share makes a copy to hand to someone else, in which your user folder, your account's and computer's names and the OMSI 2 folder are replaced by placeholders. The records themselves are not changed.",
        Vec2::new(area.x, y),
        area.w.min(900.0),
        12.5 * TEXT_SCALE,
        Weight::Regular,
        MUTED,
    );
    y += h + 6.0;
    let h = f.ui.paragraph(
        "Text that scripts wrote (string variables, trigger names) is copied as it is: look through a copy before you send it.",
        Vec2::new(area.x, y),
        area.w.min(900.0),
        12.5 * TEXT_SCALE,
        Weight::Regular,
        WARN,
    );
    y += h + 12.0;
    // the folders
    let open = Rect::new(area.x, y, 200.0, 32.0);
    if f.ui.button(
        "records-open",
        open,
        "Open the records' folder",
        None,
        ButtonKind::Normal,
    ) {
        core::open_folder(&records_folder());
    }
    let exports = Rect::new(open.right() + 10.0, y, 200.0, 32.0);
    if f.ui.button(
        "records-exports",
        exports,
        "Open the copies' folder",
        None,
        ButtonKind::Normal,
    ) {
        let dir = exports_folder();
        let _ = std::fs::create_dir_all(&dir);
        core::open_folder(&dir);
    }
    // what the last copy came to
    let status = match (&view.exporting, &view.exported) {
        _ if view.reading.is_some() => view.reading.as_ref().map(|(file, _)| {
            let text = omsi_ui::tr("Reading %{file}…").replace("%{file}", &file.name);
            (text, MUTED)
        }),
        _ if view.unread.is_some() => view
            .unread
            .as_ref()
            .map(|e| (format!("{} {e}", omsi_ui::tr("Not read:")), WARN)),
        (Some((name, _)), _) => Some((format!("{} {name}…", omsi_ui::tr("Copying")), MUTED)),
        (None, Some(Ok(done))) => {
            let mut text = format!(
                "{} {} · {}",
                omsi_ui::tr("Copied to"),
                done.path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                omsi_ui::tr("lines changed: %{n}").replace("%{n}", &done.changed_lines.to_string())
            );
            if done.suspect_lines > 0 {
                text.push_str(" · ");
                text.push_str(
                    &omsi_ui::tr(
                        "%{n} lines still hold your account's or computer's name: look through the copy",
                    )
                    .replace("%{n}", &done.suspect_lines.to_string()),
                );
            }
            Some((text, if done.suspect_lines > 0 { WARN } else { OK }))
        }
        (None, Some(Err(e))) => Some((format!("{} {e}", omsi_ui::tr("Not copied:")), WARN)),
        (None, None) => None,
    };
    if let Some((text, color)) = status {
        let r = Rect::new(
            exports.right() + 16.0,
            y,
            (area.right() - exports.right() - 16.0).max(0.0),
            32.0,
        );
        f.ui.text_in_as_is(&text, r, 12.5 * TEXT_SCALE, Weight::Regular, color);
    }
    y += 32.0 + 16.0;
    // the records
    let list_r = Rect::new(area.x, y, area.w, (area.bottom() - y - 8.0).max(120.0));
    card(f.ui, list_r, "Run records", None);
    let inner = Rect::new(
        list_r.x + 17.0,
        list_r.y + 44.0,
        list_r.w - 34.0,
        list_r.h - 56.0,
    );
    if view.list.is_empty() {
        f.ui.text_in(
            "No run record yet. Start a game in developer mode, open its panel with a click on the badge and press Record.",
            Rect::new(inner.x, inner.y, inner.w, 24.0),
            12.5 * TEXT_SCALE,
            Weight::Regular,
            MUTED,
            Align::Left,
        );
        return;
    }
    let busy = view.exporting.is_some();
    let reading = view.reading.is_some();
    let mut asked = None;
    let mut to_view = None;
    for (i, rec) in view.list.iter().enumerate() {
        let row = Rect::new(inner.x, inner.y + i as f32 * ROW_H, inner.w, ROW_H - 4.0);
        if row.bottom() > inner.bottom() {
            break;
        }
        if i > 0 {
            f.ui.p()
                .rect(Rect::new(row.x, row.y - 2.0, row.w, 1.0), LINE);
        }
        let (button, rest) = row.cut_right(150.0);
        let (open_b, rest) = rest.cut_right(110.0);
        let (size, names) = rest.cut_right(110.0);
        let o = Rect::new(open_b.x, open_b.y + 5.0, open_b.w - 10.0, 30.0);
        if f.ui.button(
            &format!("records-view-{i}"),
            o,
            "Open",
            None,
            if reading {
                ButtonKind::Ghost
            } else {
                ButtonKind::Normal
            },
        ) && !reading
        {
            to_view = Some(rec.clone());
        }
        f.ui.text_in_as_is(
            &rec.started(),
            Rect::new(names.x, names.y + 2.0, names.w, 20.0),
            13.0 * TEXT_SCALE,
            Weight::Medium,
            FG,
        );
        f.ui.text_in_as_is(
            &rec.name,
            Rect::new(names.x, names.y + 20.0, names.w, 18.0),
            11.5 * TEXT_SCALE,
            Weight::Regular,
            MUTED,
        );
        f.ui.text_as_is(
            &fmt_bytes(rec.bytes),
            Vec2::new(size.right() - 12.0, size.center().y + 5.0),
            12.5 * TEXT_SCALE,
            Weight::Regular,
            MUTED,
            Align::Right,
        );
        let b = Rect::new(button.x, button.y + 5.0, button.w, 30.0);
        if f.ui.button(
            &format!("records-copy-{i}"),
            b,
            "Copy to share",
            None,
            if busy {
                ButtonKind::Ghost
            } else {
                ButtonKind::Normal
            },
        ) && !busy
        {
            asked = Some(rec.clone());
        }
    }
    if let Some(rec) = to_view {
        start_reading(view, &rec);
    }
    if let Some(rec) = asked {
        let redactor = copy_redactor(&f.state.config.root);
        start_export(view, &rec, exports_folder(), redactor);
    }
}
