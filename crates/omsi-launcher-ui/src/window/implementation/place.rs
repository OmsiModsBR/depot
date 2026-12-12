//! The window that chooses a real place (the real world, OpenWeather): the map's own place,
//! the default place, a search by name, or coordinates typed; for a map, also whether the
//! place is for this start only or kept for the map on this PC.

use super::super::domain::place::*;
use super::super::interface::output::{core, Ui};
use super::dialog::{dialog, dialog_foot};
use glam::Vec2;
use omsi_ui::paint::Align;
use omsi_ui::theme::*;
use omsi_ui::widgets::ButtonKind;
use omsi_ui::{Rect, Weight};

const ITEM_H: f32 = 52.0;

/// The window, over the page. Closes on Cancel; on "Use this place" closes with the place in
/// `v.answer`.
pub fn place_dialog(ui: &mut Ui, v: &mut PlaceView) {
    // a search under way answers
    if let Some(rx) = v.searching.as_ref() {
        if let Ok(res) = rx.try_recv() {
            v.searching = None;
            match res {
                Ok(hits) => {
                    v.search_msg = if hits.is_empty() {
                        omsi_ui::tr("Nothing found. Try a city or district name.").into_owned()
                    } else {
                        String::new()
                    };
                    v.hits = hits;
                    v.hit = 0;
                }
                Err(e) => {
                    v.hits.clear();
                    v.search_msg =
                        omsi_ui::tr("The search did not answer: %{why}").replace("%{why}", &e);
                }
            }
        }
    }
    let size = ui.size;
    // (as high as what it shows: the sources, the open one's field and results, the scope)
    let open_h = match v.sources.get(v.source) {
        Some(PlaceSource::Search) => {
            48.0 + v.hits.len() as f32 * 32.0 + if v.search_msg.is_empty() { 0.0 } else { 40.0 }
        }
        Some(PlaceSource::Coordinates) => 62.0,
        _ => 0.0,
    };
    let want = 56.0
        + v.sources.len() as f32 * ITEM_H
        + open_h
        + if v.scope.is_some() { 74.0 } else { 0.0 }
        + 56.0
        + 76.0;
    let inside = dialog(ui, 560.0, want.min(size.y - 96.0), v.title, &v.note);
    let (buttons, body) = dialog_foot(ui, inside);
    let mut y = body.y;
    let w = body.w;
    let x = body.x;
    for i in 0..v.sources.len() {
        let src = v.sources[i].clone();
        let on = v.source == i;
        let (title, sub) = match &src {
            PlaceSource::MapFiles(p) => (
                "From the map's files",
                p.as_ref().map(place_line).unwrap_or_else(|| {
                    omsi_ui::tr("This map does not say where it is").into_owned()
                }),
            ),
            PlaceSource::DefaultPlace(p) => (
                "Default place",
                p.as_ref()
                    .map(place_line)
                    .unwrap_or_else(|| omsi_ui::tr("None set in Settings").into_owned()),
            ),
            PlaceSource::Search => (
                "Search for a city, district or address",
                omsi_ui::tr("OpenStreetMap").into_owned(),
            ),
            PlaceSource::Coordinates => (
                "Coordinates",
                omsi_ui::tr("Latitude, longitude").into_owned(),
            ),
        };
        let usable = !matches!(
            src,
            PlaceSource::MapFiles(None) | PlaceSource::DefaultPlace(None)
        );
        let head = Rect::new(x, y, w, ITEM_H - 6.0);
        if usable && ui.row(&format!("place-src-{i}"), head, on) {
            v.source = i;
        }
        let fade = if usable { 1.0 } else { 0.5 };
        ui.text_in(
            title,
            Rect::new(x + 14.0, y + 5.0, w - 28.0, 20.0),
            13.5,
            Weight::Medium,
            TEXT.alpha(fade),
            Align::Left,
        );
        ui.text_in_as_is(
            &sub,
            Rect::new(x + 14.0, y + 24.0, w - 28.0, 18.0),
            12.0,
            Weight::Regular,
            TEXT_DIM.alpha(fade),
        );
        y += ITEM_H;
        if !on {
            continue;
        }
        match src {
            PlaceSource::Search => {
                let bw = 96.0;
                let field = Rect::new(x + 14.0, y, w - 28.0 - bw - 8.0, 34.0);
                ui.text_input(
                    "place-query",
                    field,
                    &mut v.query,
                    "City, district or address",
                    None,
                );
                let busy = v.searching.is_some();
                if ui.button(
                    "place-search",
                    Rect::new(field.right() + 8.0, y, bw, 34.0),
                    if busy { "Searching" } else { "Search" },
                    Some("o-search"),
                    ButtonKind::Normal,
                ) && !busy
                {
                    match core::realworld::search_url(&v.query) {
                        None => {
                            v.search_msg = omsi_ui::tr("Type at least three letters.").into_owned()
                        }
                        Some(_) => {
                            let q = v.query.clone();
                            let (tx, rx) = std::sync::mpsc::channel();
                            v.searching = Some(rx);
                            v.search_msg.clear();
                            std::thread::spawn(move || {
                                let _ = tx.send(core::realworld::search_places(&q));
                            });
                        }
                    }
                }
                y += 42.0;
                for (k, h) in v.hits.clone().iter().enumerate() {
                    let r = Rect::new(x + 14.0, y, w - 28.0, 30.0);
                    if ui.row(&format!("place-hit-{k}"), r, v.hit == k) {
                        v.hit = k;
                    }
                    let line = format!(
                        "{} · {}",
                        short_name(&h.name),
                        coordinates_text(h.lat, h.lon)
                    );
                    let line =
                        crate::kit::fit_text_as_is(ui, &line, 12.5, Weight::Regular, r.w - 20.0);
                    ui.text_in_as_is(
                        &line,
                        Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h),
                        12.5,
                        Weight::Regular,
                        TEXT,
                    );
                    y += 32.0;
                }
                if !v.search_msg.is_empty() {
                    y += ui.paragraph_as_is(
                        &v.search_msg,
                        Vec2::new(x + 14.0, y),
                        w - 28.0,
                        12.5,
                        Weight::Regular,
                        TEXT_DIM,
                    ) + 6.0;
                }
                y += 6.0;
            }
            PlaceSource::Coordinates => {
                let field = Rect::new(x + 14.0, y, w - 28.0, 34.0);
                ui.text_input("place-coords", field, &mut v.coords, "-23.55, -46.63", None);
                y += 42.0;
                if !v.coords.trim().is_empty() && v.chosen().is_none() {
                    y += ui.paragraph(
                        "Type the latitude, a comma and the longitude, in degrees.",
                        Vec2::new(x + 14.0, y),
                        w - 28.0,
                        12.5,
                        Weight::Regular,
                        WARN,
                    ) + 6.0;
                }
            }
            _ => {}
        }
    }
    if let Some(scope) = v.scope.as_mut() {
        y += 6.0;
        ui.text_in(
            "Use it for",
            Rect::new(x, y, w, 20.0),
            12.5,
            Weight::Regular,
            TEXT_DIM,
            Align::Left,
        );
        y += 24.0;
        let mut k = usize::from(*scope == PlaceScope::Map);
        if ui.segmented(
            "place-scope",
            Rect::new(x, y, w, 34.0),
            &mut k,
            &["This session only", "This map, on this PC"],
        ) {
            *scope = if k == 1 {
                PlaceScope::Map
            } else {
                PlaceScope::Session
            };
        }
        y += 44.0;
    }
    let note = if v.scope.is_some() {
        "Never written into the map's files. A search sends only what you type, when you press Search. Place search © OpenStreetMap contributors."
    } else {
        "A search sends only what you type, when you press Search. Place search © OpenStreetMap contributors."
    };
    if y < buttons.y - 40.0 {
        ui.paragraph(note, Vec2::new(x, y), w, 12.0, Weight::Regular, TEXT_DIM);
    }
    if ui.button(
        "place-cancel",
        Rect::new(buttons.right() - 160.0 - 10.0 - 90.0, buttons.y, 90.0, 34.0),
        "Cancel",
        None,
        ButtonKind::Normal,
    ) {
        v.open = false;
        return;
    }
    let use_r = Rect::new(buttons.right() - 160.0, buttons.y, 160.0, 34.0);
    match v.chosen() {
        // (nothing to use yet - no result picked, no coordinates typed: the button is dimmed)
        None => {
            ui.p()
                .rounded(use_r, CONTROL_RADIUS, omsi_ui::theme::surface(FIELD));
            ui.text_in(
                "Use this place",
                use_r,
                13.0,
                Weight::Bold,
                TEXT_FAINT,
                Align::Center,
            );
        }
        Some(p) => {
            if ui.button(
                "place-use",
                use_r,
                "Use this place",
                None,
                ButtonKind::Primary,
            ) {
                v.answer = Some((p, v.scope.unwrap_or_default()));
                v.open = false;
            }
        }
    }
}
