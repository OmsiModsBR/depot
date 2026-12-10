//! The run record's viewer, on the Diagnostics page's Developer tab: one object of the
//! record at a time, its values at the cursor, up to three of them as graphs, the markers,
//! triggers and commands, and a timeline to move the cursor along. It only reads the record.

use super::super::domain::{
    frame::Frame,
    records::{clock_text, graph_columns, GraphColumn, OpenRecord, RecordsView, GRAPHS},
};
use super::super::interface::output::run_record::{Series, PHYSICS_SERIES};
use crate::kit::{card, fit_text_as_is, spaced_by};
use crate::look::*;
use glam::Vec2;
use omsi_ui::paint::{Align, Color};
use omsi_ui::widgets::{id_of, ButtonKind};
use omsi_ui::{Rect, Weight};

/// A line of the values' and the moments' lists.
const LINE_H: f32 = 24.0;
/// The right column, of the graphs.
const GRAPHS_W: f32 = 380.0;
/// The timeline's card.
const TIMELINE_H: f32 = 108.0;
/// How near the mouse must come to a dot of the timeline to go to its moment, in units.
const DOT_SNAP: f32 = 6.0;

/// The colours of the graphs, in their order.
fn graph_color(i: usize) -> Color {
    [omsi_ui::theme::ACCENT_2, accent(), OK][i % GRAPHS]
}

/// A moment's colour: the motion's markers amber, the stops' and doors' green, those by
/// hand in the accent, commands red, triggers blue.
fn moment_color(kind: &str) -> Color {
    match kind {
        "hard_brake" | "skid" => WARN,
        "doors" | "stop" => OK,
        "manual" => accent(),
        "cmd" => omsi_ui::theme::DANGER,
        _ => omsi_ui::theme::ACCENT_2,
    }
}

/// A moment's kind as the viewer names it (a kind of a later build as it is written).
pub(crate) fn moment_name(kind: &str) -> String {
    let key = match kind {
        "hard_brake" => "Hard braking",
        "skid" => "Skid",
        "doors" => "Doors",
        "stop" => "Bus stop",
        "manual" => "By hand",
        "trigger" => "Trigger",
        "macro" => "Macro",
        "toggle" => "Toggle",
        "cmd" => "Command",
        other => return other.to_string(),
    };
    omsi_ui::tr(key).to_string()
}

/// A value's name as the viewer shows it: the physics' translated, a script variable's as
/// the script writes it.
fn value_name(name: &str) -> String {
    if PHYSICS_SERIES.contains(&name) {
        omsi_ui::tr(name).to_string()
    } else {
        name.to_string()
    }
}

/// What the viewer was asked for this frame.
#[derive(Default)]
pub(crate) struct ViewerAsk {
    /// Back to the list of records.
    pub close: bool,
    /// A copy of the record to share.
    pub copy: bool,
}

/// The viewer of `view.open` in `area`.
pub(crate) fn viewer(f: &mut Frame, view: &mut RecordsView, area: Rect) -> ViewerAsk {
    let mut ask = ViewerAsk::default();
    let busy = view.exporting();
    let Some(open) = view.open.as_mut() else {
        ask.close = true;
        return ask;
    };
    let px = 12.5 * TEXT_SCALE;
    // the heading: what the record is, and what can be done with it
    let back = Rect::new(area.right() - 170.0, area.y, 170.0, 32.0);
    if f.ui.button(
        "viewer-back",
        back,
        "Back to the list",
        None,
        ButtonKind::Normal,
    ) {
        ask.close = true;
    }
    let copy = Rect::new(back.x - 10.0 - 150.0, area.y, 150.0, 32.0);
    if f.ui.button(
        "viewer-copy",
        copy,
        "Copy to share",
        None,
        if busy {
            ButtonKind::Ghost
        } else {
            ButtonKind::Normal
        },
    ) && !busy
    {
        ask.copy = true;
    }
    let mut room_right = copy.x - 12.0;
    if open.view.parts.len() > 1 {
        let names: Vec<String> = open.view.parts.iter().map(|p| p.name.clone()).collect();
        let pick = Rect::new(copy.x - 12.0 - 320.0, area.y, 320.0, 32.0);
        let mut part = open.part;
        if f.ui.select_as_is("viewer-part", pick, &mut part, &names) && part != open.part {
            open.show_part(part);
        }
        room_right = pick.x - 12.0;
    }
    let chip_text = omsi_ui::tr("Recorded session").to_string();
    let chip_w =
        f.ui.fonts
            .width_as_is(&chip_text, 12.0 * TEXT_SCALE, Weight::Medium)
            + 20.0;
    let chip = Rect::new(area.x, area.y + 4.0, chip_w, 24.0);
    f.ui.p().rounded(chip, 12.0, PANEL_2);
    f.ui.p().rounded_border(chip, 12.0, 1.0, LINE);
    f.ui.text_in_as_is(
        &chip_text,
        Rect::new(chip.x + 10.0, chip.y, chip.w - 10.0, chip.h),
        12.0 * TEXT_SCALE,
        Weight::Medium,
        FG,
    );
    let mut about = vec![open.file.started()];
    if let Some(p) = open.shown() {
        about.push(p.name.clone());
    }
    about.push(clock_text(open.length_s()));
    if !open.view.build.is_empty() {
        about.push(open.view.build.clone());
    }
    let about_r = Rect::new(
        chip.right() + 12.0,
        area.y,
        (room_right - chip.right() - 12.0).max(0.0),
        32.0,
    );
    let about = fit_text_as_is(f.ui, &about.join(" · "), px, Weight::Regular, about_r.w);
    f.ui.text_in_as_is(&about, about_r, px, Weight::Regular, MUTED);
    let mut y = area.y + 32.0 + 12.0;
    // what makes the record no plain one
    let mut notes = Vec::new();
    if open.view.changed {
        notes.push(omsi_ui::tr("Changed by the tools during the record: no 1:1 run.").to_string());
    }
    if open.view.truncated {
        notes.push(omsi_ui::tr("Cut at the size limit.").to_string());
    }
    if open.view.clock_back > 0 {
        notes.push(
            omsi_ui::tr("The simulation's clock went back %{n} times: the times shown run on.")
                .replace("%{n}", &open.view.clock_back.to_string()),
        );
    }
    if open.view.unread > 0 {
        notes.push(
            omsi_ui::tr("Lines not read: %{n}").replace("%{n}", &open.view.unread.to_string()),
        );
    }
    if !notes.is_empty() {
        f.ui.text_in_as_is(
            &notes.join("  "),
            Rect::new(area.x, y, area.w, 20.0),
            px,
            Weight::Regular,
            WARN,
        );
        y += 20.0 + 10.0;
    }
    if open.shown().is_none() {
        f.ui.text_in(
            "This record has no snapshot to show.",
            Rect::new(area.x, y, area.w, 24.0),
            px,
            Weight::Regular,
            MUTED,
            Align::Left,
        );
        return ask;
    }
    let timeline = Rect::new(area.x, area.bottom() - TIMELINE_H, area.w, TIMELINE_H);
    let body_h = (timeline.y - 12.0 - y).max(160.0);
    let graphs = Rect::new(area.right() - GRAPHS_W, y, GRAPHS_W, body_h);
    let left = Rect::new(area.x, y, (graphs.x - 12.0 - area.x).max(200.0), body_h);
    at_cursor(f, open, left);
    graphs_column(f, open, graphs);
    timeline_card(f, open, timeline);
    ask
}

/// The left card: the shown object's values at the cursor (a click graphs one), and the
/// record's moments (a click moves the cursor to one).
fn at_cursor(f: &mut Frame, open: &mut OpenRecord, r: Rect) {
    let px = 12.5 * TEXT_SCALE;
    let from = open.view.from_s;
    card(
        f.ui,
        r,
        "At cursor",
        Some(&clock_text(open.cursor_s - from)),
    );
    let inner = Rect::new(r.x + 12.0, r.y + 44.0, r.w - 24.0, r.h - 52.0);
    let moments_h = (inner.h * 0.4).max(90.0);
    let values_r = Rect::new(inner.x, inner.y, inner.w, inner.h - moments_h - 8.0);
    let numbers = open.shown().map_or(0, |p| p.numbers.len());
    let rows = open.values_at_cursor();
    let graphs = open.graphs;
    let mut clicked = None;
    f.ui.text_in(
        "Click a value to graph it",
        Rect::new(values_r.x + 6.0, values_r.y - 8.0, values_r.w, 16.0),
        11.0 * TEXT_SCALE,
        Weight::Regular,
        omsi_ui::theme::TEXT_FAINT,
        Align::Left,
    );
    let list_r = Rect::new(values_r.x, values_r.y + 12.0, values_r.w, values_r.h - 12.0);
    f.ui.scroll_area("viewer-values", list_r, &mut |ui, at| {
        for (i, (name, value)) in rows.iter().enumerate() {
            let row = Rect::new(at.x, at.y + i as f32 * LINE_H, at.w - 8.0, LINE_H);
            if !ui.rect_visible(row) {
                continue;
            }
            let graphed = graphs.iter().position(|g| *g == Some(i));
            if i < numbers && ui.row(&format!("viewer-value-{i}"), row, graphed.is_some()) {
                clicked = Some(i);
            }
            if let Some(g) = graphed {
                ui.p()
                    .circle(Vec2::new(row.x + 10.0, row.center().y), 4.0, graph_color(g));
            }
            let (value_r, name_r) = row.cut_right((row.w * 0.4).min(220.0));
            ui.text_in_as_is(
                &value_name(name),
                Rect::new(name_r.x + 22.0, name_r.y, name_r.w - 26.0, name_r.h),
                px,
                Weight::Regular,
                FG,
            );
            let shown = fit_text_as_is(ui, value, px, Weight::Medium, value_r.w - 10.0);
            ui.text_as_is(
                &shown,
                Vec2::new(value_r.right() - 8.0, row.center().y + px * 0.36),
                px,
                Weight::Medium,
                FG,
                Align::Right,
            );
        }
        rows.len() as f32 * LINE_H
    });
    if let Some(i) = clicked {
        open.toggle_graph(i);
    }
    // the moments
    let m_r = Rect::new(inner.x, values_r.bottom() + 8.0, inner.w, moments_h);
    f.ui.p().rect(Rect::new(m_r.x, m_r.y, m_r.w, 1.0), LINE);
    f.ui.text_in(
        "Markers and events",
        Rect::new(m_r.x + 6.0, m_r.y + 4.0, m_r.w, 20.0),
        px,
        Weight::Medium,
        FG,
        Align::Left,
    );
    let list_r = Rect::new(m_r.x, m_r.y + 28.0, m_r.w, m_r.h - 28.0);
    if open.view.moments.is_empty() {
        f.ui.text_in(
            "No marker, trigger or command in this record.",
            Rect::new(list_r.x + 6.0, list_r.y, list_r.w, LINE_H),
            px,
            Weight::Regular,
            MUTED,
            Align::Left,
        );
        return;
    }
    let current = open.moment_at_cursor();
    if open.follow {
        if let Some(i) = current {
            f.ui.scroll_to("viewer-moments", i as f32 * LINE_H, LINE_H, list_r.h);
        }
        open.follow = false;
    }
    let moments = &open.view.moments;
    let mut go = None;
    f.ui.scroll_area("viewer-moments", list_r, &mut |ui, at| {
        for (i, m) in moments.iter().enumerate() {
            let row = Rect::new(at.x, at.y + i as f32 * LINE_H, at.w - 8.0, LINE_H);
            if !ui.rect_visible(row) {
                continue;
            }
            if ui.row(&format!("viewer-moment-{i}"), row, current == Some(i)) {
                go = Some(m.sim_s);
            }
            let (when, rest) = row.cut_left(76.0);
            ui.text_in_as_is(
                &clock_text(m.sim_s - from),
                Rect::new(when.x + 8.0, when.y, when.w - 8.0, when.h),
                px,
                Weight::Regular,
                MUTED,
            );
            let kind = moment_name(&m.kind);
            let kind_w = ui
                .fonts
                .width_as_is(&kind, px, Weight::Medium)
                .min(rest.w * 0.4);
            ui.text_in_as_is(
                &kind,
                Rect::new(rest.x, rest.y, kind_w + 2.0, rest.h),
                px,
                Weight::Medium,
                moment_color(&m.kind),
            );
            ui.text_in_as_is(
                &m.text,
                Rect::new(
                    rest.x + kind_w + 10.0,
                    rest.y,
                    (rest.w - kind_w - 10.0).max(0.0),
                    rest.h,
                ),
                px,
                Weight::Regular,
                FG,
            );
        }
        moments.len() as f32 * LINE_H
    });
    if let Some(t) = go {
        open.cursor_to(t);
    }
}

/// The right column: a card for each value graphed, over the whole record, with the cursor.
fn graphs_column(f: &mut Frame, open: &mut OpenRecord, r: Rect) {
    let gap = 12.0;
    let h = ((r.h - gap * (GRAPHS - 1) as f32) / GRAPHS as f32).max(80.0);
    let mut cursor_to = None;
    for slot in 0..GRAPHS {
        let card_r = Rect::new(r.x, r.y + slot as f32 * (h + gap), r.w, h);
        let Some((name, series)) =
            open.graphs[slot].and_then(|i| open.shown().and_then(|p| p.numbers.get(i)))
        else {
            card(f.ui, card_r, "", None);
            f.ui.text_in(
                "Click a value to graph it",
                Rect::new(
                    card_r.x + 17.0,
                    card_r.center().y - 10.0,
                    card_r.w - 34.0,
                    20.0,
                ),
                12.0 * TEXT_SCALE,
                Weight::Regular,
                MUTED,
                Align::Left,
            );
            continue;
        };
        let range = series.range();
        let note = range.map(|(lo, hi)| {
            format!(
                "{} – {}",
                super::super::domain::records::number_text(lo),
                super::super::domain::records::number_text(hi)
            )
        });
        card(f.ui, card_r, "", note.as_deref());
        let title = fit_text_as_is(
            f.ui,
            &value_name(name).to_uppercase(),
            12.5,
            Weight::Bold,
            card_r.w * 0.55,
        );
        spaced_by(
            f.ui,
            &title,
            card_r.x + 17.0,
            card_r.y + 22.0,
            12.5,
            Weight::Bold,
            FG,
            0.08,
        );
        let plot = Rect::new(
            card_r.x + 14.0,
            card_r.y + 40.0,
            card_r.w - 28.0,
            (card_r.h - 52.0).max(20.0),
        );
        f.ui.p().rounded(plot, 4.0, PANEL_2);
        plot_series(
            f,
            series,
            range,
            open.view.from_s,
            open.view.to_s,
            plot,
            graph_color(slot),
        );
        cursor_line(f, open, plot);
        let (_, held, _) = f.ui.interact(id_of(&format!("viewer-graph-{slot}")), plot);
        if held {
            cursor_to = Some(time_at(open, plot, f.ui.input.mouse.x));
        }
    }
    if let Some(t) = cursor_to {
        open.cursor_to(t);
        open.follow = true;
    }
}

/// The series `s` from `from` to `to` in `plot`: one column a unit wide, its lowest to its
/// highest value, joined to the column before (a value holds until the next one).
fn plot_series(
    f: &mut Frame,
    s: &Series,
    range: Option<(f32, f32)>,
    from: f64,
    to: f64,
    plot: Rect,
    color: Color,
) {
    let Some((lo, hi)) = range else {
        return;
    };
    // (in f64: the values of a series may be as far apart as f32 goes)
    let (lo, hi) = (f64::from(lo), f64::from(hi));
    let (lo, hi) = if hi - lo < 1e-6 {
        let pad = (lo.abs() * 0.1).max(0.5);
        (lo - pad, hi + pad)
    } else {
        (lo, hi)
    };
    let y_of =
        |v: f32| plot.bottom() - 4.0 - ((f64::from(v) - lo) / (hi - lo)) as f32 * (plot.h - 8.0);
    let columns = plot.w.max(1.0) as usize;
    let mut last: Option<Vec2> = None;
    for (c, column) in graph_columns(s, from, to, columns).into_iter().enumerate() {
        let x = plot.x + c as f32 + 0.5;
        match column {
            GraphColumn::Holds => {
                if let Some(p) = last {
                    let next = Vec2::new(x, p.y);
                    f.ui.p().line(p, next, 1.5, color);
                    last = Some(next);
                }
            }
            GraphColumn::Breaks => last = None,
            GraphColumn::Values {
                first,
                lowest,
                highest,
                last: end,
            } => {
                let at = Vec2::new(x, y_of(first));
                if let Some(p) = last {
                    f.ui.p().line(p, at, 1.5, color);
                }
                if highest > lowest {
                    f.ui.p().line(
                        Vec2::new(x, y_of(lowest)),
                        Vec2::new(x, y_of(highest)),
                        1.5,
                        color,
                    );
                }
                last = end.map(|v| Vec2::new(x, y_of(v)));
            }
        }
    }
}

/// Where the cursor's time lies across `r`.
fn x_of(open: &OpenRecord, r: Rect, t: f64) -> f32 {
    let span = open.length_s();
    if span <= 0.0 {
        return r.x;
    }
    r.x + ((t - open.view.from_s) / span) as f32 * r.w
}

/// The record's time under `x` across `r`.
fn time_at(open: &OpenRecord, r: Rect, x: f32) -> f64 {
    open.view.from_s + ((x - r.x) / r.w.max(1.0)).clamp(0.0, 1.0) as f64 * open.length_s()
}

/// The cursor across a graph: a dashed upright line.
fn cursor_line(f: &mut Frame, open: &OpenRecord, plot: Rect) {
    let x = x_of(open, plot, open.cursor_s);
    let mut y = plot.y + 2.0;
    while y < plot.bottom() - 2.0 {
        let to = (y + 4.0).min(plot.bottom() - 2.0);
        f.ui.p()
            .line(Vec2::new(x, y), Vec2::new(x, to), 1.0, WARN.alpha(0.8));
        y += 7.0;
    }
}

/// The timeline: the record from start to end, the moments as dots, the cursor; dragging
/// moves the cursor, and near a dot it goes to its moment.
fn timeline_card(f: &mut Frame, open: &mut OpenRecord, r: Rect) {
    card(
        f.ui,
        r,
        "Timeline",
        Some(&omsi_ui::tr(
            "Drag to move the cursor, click a dot to go to it",
        )),
    );
    let track = Rect::new(r.x + 17.0, r.y + 50.0, r.w - 34.0, 18.0);
    f.ui.p().rounded(track, 4.0, PANEL_2);
    let cx = x_of(open, track, open.cursor_s);
    if cx > track.x + 1.0 {
        f.ui.p().rounded(
            Rect::new(track.x, track.y, cx - track.x, track.h),
            4.0,
            accent().alpha(0.35),
        );
    }
    let dots: Vec<(f32, f64, Color)> = open
        .view
        .moments
        .iter()
        .map(|m| (x_of(open, track, m.sim_s), m.sim_s, moment_color(&m.kind)))
        .collect();
    for (x, _, c) in &dots {
        f.ui.p().circle(Vec2::new(*x, track.center().y), 4.0, *c);
    }
    f.ui.p().line(
        Vec2::new(cx, track.y - 6.0),
        Vec2::new(cx, track.bottom() + 6.0),
        2.0,
        accent(),
    );
    let px = 11.5 * TEXT_SCALE;
    f.ui.text_as_is(
        &clock_text(0.0),
        Vec2::new(track.x, track.bottom() + 22.0),
        px,
        Weight::Regular,
        MUTED,
        Align::Left,
    );
    f.ui.text_as_is(
        &clock_text(open.length_s()),
        Vec2::new(track.right(), track.bottom() + 22.0),
        px,
        Weight::Regular,
        MUTED,
        Align::Right,
    );
    let grab = Rect::new(
        track.x - 6.0,
        track.y - 10.0,
        track.w + 12.0,
        track.h + 20.0,
    );
    let (_, held, _) = f.ui.interact(id_of("viewer-timeline"), grab);
    if held {
        let mx = f.ui.input.mouse.x;
        let near = dots
            .iter()
            .filter(|(x, _, _)| (x - mx).abs() <= DOT_SNAP)
            .min_by(|a, b| (a.0 - mx).abs().total_cmp(&(b.0 - mx).abs()));
        let t = near.map_or_else(|| time_at(open, track, mx), |(_, t, _)| *t);
        open.cursor_to(t);
        open.follow = true;
    }
}
