//! Settings › Simulation, the card "Real world (OpenWeather)": the player's OpenWeather key
//! (kept on this PC only, in a file of its own), how often a session asks for the weather,
//! the default place and the places chosen for maps. All of it is saved at once, outside the
//! settings file, so a settings export or a preset never carries the key.
//!
//! The real weather and the real time themselves are chosen for each start, in the Start
//! card's Weather window.

use super::super::domain::place::place_line;
use super::super::interface::output::{core, Host, Ui};
use core::realworld::{Fetched, Outcome, Place, RealWorldFile};
use glam::Vec2;
use omsi_ui::paint::Align;
use omsi_ui::theme::*;
use omsi_ui::widgets::ButtonKind;
use omsi_ui::{Rect, Weight};
use std::cell::RefCell;
use std::sync::mpsc::Receiver;

const ROW_H: f32 = 50.0;
const HEAD_H: f32 = 44.0;

/// Where the player gets a key (opened only on a click).
pub const KEY_URL: &str = "https://home.openweathermap.org/api_keys";

#[derive(Default)]
struct CardState {
    file: Option<RealWorldFile>,
    /// When `file` was read (read again after two seconds: others write it too).
    read_at: Option<std::time::Instant>,
    key_saved: Option<bool>,
    typed: String,
    /// The answer of the last test or save, and whether it is good news.
    msg: Option<(String, bool)>,
    test: Option<Receiver<Fetched>>,
}

thread_local! {
    static CARD: RefCell<CardState> = RefCell::new(CardState::default());
}

/// Change the file as it is on disk now (the Start window and the game write it too: the
/// offsets they learn are kept), save it, and give it back for the card to show.
fn edit(change: impl FnOnce(&mut RealWorldFile)) -> RealWorldFile {
    let mut f = RealWorldFile::load();
    change(&mut f);
    f.save();
    f
}

/// The intervals offered, in minutes.
const INTERVALS: [u32; 4] = [5, 10, 15, 30];

/// Read the file again (a place was saved for a map elsewhere).
pub fn reload() {
    CARD.with(|c| c.borrow_mut().file = None);
}

/// The default place the place window chose.
pub fn set_default_place(p: Place) {
    CARD.with(|c| {
        let mut c = c.borrow_mut();
        c.file = Some(edit(|f| f.default_place = Some(p)));
    });
}

fn test_answer(f: &Fetched) -> (String, bool) {
    match (f.outcome, f.reading.as_ref()) {
        (Outcome::Ok, Some(r)) => {
            let at = if r.name.is_empty() {
                String::new()
            } else {
                format!(" ({})", r.name)
            };
            (
                omsi_ui::tr("The key works: %{temp} °C now%{at}.")
                    .replace("%{temp}", &format!("{:.0}", r.temp_c))
                    .replace("%{at}", &at),
                true,
            )
        }
        (Outcome::Unauthorized, _) => (
            omsi_ui::tr("OpenWeather refused the key. A new key can take up to two hours to work.")
                .into_owned(),
            false,
        ),
        (Outcome::TooMany, _) => (
            omsi_ui::tr("Too many requests to OpenWeather. Try again in an hour.").into_owned(),
            false,
        ),
        _ => (
            omsi_ui::tr("OpenWeather could not be reached. Check the connection and try again.")
                .into_owned(),
            false,
        ),
    }
}

/// A row's name and the line under it, on the left of `r`.
fn row_text(ui: &mut Ui, r: Rect, room: f32, label: &str, hint: &str) {
    ui.p().rect(Rect::new(r.x, r.y, r.w, 1.0), EDGE);
    let x = r.x + 16.0;
    let label = crate::kit::fit_text(ui, label, 13.5, room);
    ui.text_in(
        &label,
        Rect::new(x, r.y + 6.0, room, 20.0),
        13.5,
        Weight::Regular,
        TEXT,
        Align::Left,
    );
    if !hint.is_empty() {
        // (a hint given as English text is translated here; one translated already stays)
        let hint = omsi_ui::tr(hint);
        let hint = crate::kit::fit_text_as_is(ui, &hint, 11.5, Weight::Regular, room);
        ui.text_in_as_is(
            &hint,
            Rect::new(x, r.y + 26.0, room, 16.0),
            11.5,
            Weight::Regular,
            TEXT_DIM,
        );
    }
}

/// The card. Returns its height; `choose_place` is set when the player asks to choose the
/// default place (the window is the launcher's, over the page).
pub fn real_world_card(ui: &mut Ui, r: Rect, host: &dyn Host, choose_place: &mut bool) -> f32 {
    ui.panel(r);
    crate::kit::heading(
        ui,
        Rect::new(r.x + 16.0, r.y + 6.0, r.w - 32.0, 30.0),
        "Real world (OpenWeather)",
    );
    let mut y = r.y + HEAD_H;
    CARD.with(|c| {
        let mut c = c.borrow_mut();
        let c = &mut *c;
        if let Some(rx) = c.test.as_ref() {
            if let Ok(f) = rx.try_recv() {
                c.test = None;
                c.msg = Some(test_answer(&f));
            }
        }
        let saved = *c.key_saved.get_or_insert_with(core::realworld::key_present);
        if c.read_at.is_none_or(|t| t.elapsed().as_secs_f32() > 2.0) {
            c.file = Some(RealWorldFile::load());
            c.read_at = Some(std::time::Instant::now());
        }
        let file = c.file.get_or_insert_with(RealWorldFile::load);
        let cw = (r.w * 0.42).clamp(160.0, 240.0);
        let ctrl_x = r.right() - 16.0 - cw;
        let room = ctrl_x - r.x - 16.0 - 12.0;
        // the key
        let row = Rect::new(r.x, y, r.w, ROW_H);
        let ctrl = Rect::new(ctrl_x, y + (ROW_H - 32.0) * 0.5, cw, 32.0);
        if saved {
            row_text(
                ui,
                row,
                room,
                "OpenWeather API key",
                "Saved on this PC only",
            );
            let half = (cw - 8.0) * 0.5;
            let testing = c.test.is_some();
            if ui.button(
                "rw-key-test",
                Rect::new(ctrl.x, ctrl.y, half, ctrl.h),
                if testing { "Testing" } else { "Test" },
                None,
                ButtonKind::Normal,
            ) && !testing
            {
                if let Some(key) = core::realworld::load_key() {
                    let place = file
                        .default_place
                        .clone()
                        .or_else(|| Place::new("London", 51.51, -0.13));
                    if let Some(place) = place {
                        let (tx, rx) = std::sync::mpsc::channel();
                        c.test = Some(rx);
                        c.msg = None;
                        std::thread::spawn(move || {
                            let _ = tx.send(core::realworld::fetch_current(&key, &place));
                        });
                    }
                } else {
                    c.msg = Some((
                        omsi_ui::tr(
                            "The saved key could not be read. Remove it and save it again.",
                        )
                        .into_owned(),
                        false,
                    ));
                }
            }
            if ui.button(
                "rw-key-remove",
                Rect::new(ctrl.x + half + 8.0, ctrl.y, half, ctrl.h),
                "Remove",
                None,
                ButtonKind::Danger,
            ) {
                core::realworld::forget_key();
                c.key_saved = Some(false);
                c.msg = None;
            }
        } else {
            row_text(ui, row, room, "OpenWeather API key", "Kept on this PC only");
            let bw = 70.0;
            let field = Rect::new(ctrl.x, ctrl.y, cw - bw - 8.0, ctrl.h);
            ui.text_input("rw-key", field, &mut c.typed, "API key", None);
            if ui.button(
                "rw-key-save",
                Rect::new(field.right() + 8.0, ctrl.y, bw, ctrl.h),
                "Save",
                None,
                ButtonKind::Normal,
            ) {
                if let Some(from) = core::realworld::save_key(&c.typed) {
                    c.typed.clear();
                    c.key_saved = Some(true);
                    let mut said =
                        omsi_ui::tr("Saved. A new key can take up to two hours to work.")
                            .into_owned();
                    if from == core::realworld::KeyFrom::Link {
                        said = format!(
                            "{} {said}",
                            omsi_ui::tr("The key was taken from the link you pasted.")
                        );
                    }
                    c.msg = Some((said, true));
                } else {
                    c.msg = Some((
                        omsi_ui::tr(
                            "That is not an OpenWeather key: it has 32 letters and digits.",
                        )
                        .into_owned(),
                        false,
                    ));
                }
            }
        }
        y += ROW_H;
        if let Some((m, good)) = c.msg.clone() {
            y += ui.paragraph_as_is(
                &m,
                Vec2::new(r.x + 16.0, y),
                r.w - 32.0,
                12.0,
                Weight::Regular,
                if good { OK } else { WARN },
            ) + 8.0;
        }
        if !saved {
            if ui.button(
                "rw-key-get",
                Rect::new(r.x + 10.0, y, r.w - 20.0, 30.0),
                "Get a free key at openweathermap.org",
                Some("open_in_new"),
                ButtonKind::Ghost,
            ) {
                host.open_url(KEY_URL);
            }
            y += 36.0;
        }
        // how often
        let row = Rect::new(r.x, y, r.w, ROW_H);
        let ctrl = Rect::new(ctrl_x, y + (ROW_H - 32.0) * 0.5, cw, 32.0);
        row_text(
            ui,
            row,
            room,
            "Ask for the weather every",
            "Only while a session runs",
        );
        let now = if file.interval_min == 0 {
            10
        } else {
            file.interval_min
        };
        let mut sel = INTERVALS.iter().position(|m| *m == now).unwrap_or(1);
        let labels: Vec<String> = INTERVALS
            .iter()
            .map(|m| omsi_ui::tr("%{n} minutes").replace("%{n}", &m.to_string()))
            .collect();
        if ui.select("rw-interval", ctrl, &mut sel, &labels) {
            *file = edit(|f| f.interval_min = INTERVALS[sel]);
        }
        y += ROW_H;
        // smooth transitions: the forecast too
        let row = Rect::new(r.x, y, r.w, ROW_H);
        row_text(
            ui,
            row,
            room,
            "Smooth transitions",
            "Also asks for the forecast of the place",
        );
        let mut smooth = file.smooth();
        // (the switch sits where the other controls end)
        if ui.toggle(
            "rw-smooth",
            Rect::new(r.x, y, r.w - 16.0, ROW_H),
            &mut smooth,
            "",
        ) {
            *file = edit(|f| f.smooth_off = !smooth);
        }
        y += ROW_H;
        // the default place
        let row = Rect::new(r.x, y, r.w, ROW_H);
        let ctrl = Rect::new(ctrl_x, y + (ROW_H - 32.0) * 0.5, cw, 32.0);
        row_text(
            ui,
            row,
            room,
            "Default place",
            "For maps with no place of their own",
        );
        let text = file
            .default_place
            .as_ref()
            .map(|p| p.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| omsi_ui::tr("Choose").into_owned());
        let text = crate::kit::fit_text_as_is(ui, &text, 13.0, Weight::Regular, cw - 44.0);
        if ui.button("rw-default", ctrl, &text, Some("o-pin"), ButtonKind::Normal) {
            *choose_place = true;
        }
        y += ROW_H;
        // the places chosen for maps
        let row = Rect::new(r.x, y, r.w, ROW_H);
        let n = file.map_places.len();
        let hint = if n == 0 {
            omsi_ui::tr("None yet: chosen in the Start card's Weather window").into_owned()
        } else {
            omsi_ui::tr("%{n} maps").replace("%{n}", &n.to_string())
        };
        row_text(ui, row, r.w - 32.0, "Places saved for maps", &hint);
        y += ROW_H;
        let mut forget: Option<String> = None;
        for (map, p) in file.map_places.iter() {
            let line = format!("{map} → {}", place_line(p));
            let lr = Rect::new(r.x + 16.0, y, r.w - 32.0 - 30.0, 26.0);
            let line = crate::kit::fit_text_as_is(ui, &line, 12.5, Weight::Regular, lr.w);
            ui.text_in_as_is(&line, lr, 12.5, Weight::Regular, TEXT_SOFT);
            if ui.icon_button(
                &format!("rw-forget-{map}"),
                Vec2::new(r.right() - 16.0 - 11.0, y + 13.0),
                11.0,
                "o-close",
                "Forget this map's place",
            ) {
                forget = Some(map.clone());
            }
            y += 28.0;
        }
        if let Some(m) = forget {
            *file = edit(|f| {
                f.map_places.remove(&m);
            });
        }
        // attribution (ODbL asks for it where the data is shown)
        ui.p().rect(Rect::new(r.x, y + 4.0, r.w, 1.0), EDGE);
        y += 10.0;
        y += ui.paragraph(
            "Weather data © OpenWeather. Place search © OpenStreetMap contributors.",
            Vec2::new(r.x + 16.0, y),
            r.w - 32.0,
            11.5,
            Weight::Regular,
            TEXT_DIM,
        );
    });
    y + 14.0 - r.y
}
