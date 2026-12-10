//! What the Developer tab of the Diagnostics page keeps between frames: the run records the
//! game wrote in developer mode, a copy being made to hand to someone else, and the record
//! open in the viewer.

use omsi_devtools_record::{Exported, RecordPart, RecordView, Series};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

/// A run record of the records' folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordFile {
    pub path: PathBuf,
    /// Its file name (`run-20261122-101500.jsonl`).
    pub name: String,
    pub bytes: u64,
}

impl RecordFile {
    /// When the record started, from its name (UTC): `2026-11-22 10:15:00`, or the name
    /// itself when it has no time stamp.
    pub fn started(&self) -> String {
        let stem = self.name.trim_end_matches(".jsonl");
        let stamp = stem.strip_prefix("run-").unwrap_or(stem);
        let digits: Vec<char> = stamp.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 14 || stamp.as_bytes().get(8) != Some(&b'-') {
            return self.name.clone();
        }
        let d: String = digits.iter().collect();
        let mut text = format!(
            "{}-{}-{} {}:{}:{} UTC",
            &d[0..4],
            &d[4..6],
            &d[6..8],
            &d[8..10],
            &d[10..12],
            &d[12..14]
        );
        // (a second session in the same second: `…-101500-2`)
        if let Some(n) = stamp.splitn(3, '-').nth(2) {
            text.push_str(&format!(" ({n})"));
        }
        text
    }
}

/// What became of the last copy asked for: its file, how many lines the redaction changed
/// and how many still hold a private name, or why there is none.
pub type ExportOutcome = Result<Exported, String>;

/// The Developer tab's state.
#[derive(Default)]
pub struct RecordsView {
    /// The records, newest first, as last listed.
    pub(crate) list: Vec<RecordFile>,
    /// Seconds until the folder is listed again (it is while the tab is shown).
    pub(crate) list_due: f32,
    /// A copy being made, and of which record.
    pub(crate) exporting: Option<(String, Receiver<ExportOutcome>)>,
    /// What the last copy came to.
    pub(crate) exported: Option<ExportOutcome>,
    /// A record being read to view it.
    pub(crate) reading: Option<(RecordFile, Receiver<ReadOutcome>)>,
    /// Why the last record asked for could not be viewed.
    pub(crate) unread: Option<String>,
    /// The record viewed, if one is.
    pub open: Option<OpenRecord>,
}

impl RecordsView {
    /// Whether a copy is being made now.
    pub fn exporting(&self) -> bool {
        self.exporting.is_some()
    }
}

/// What became of reading a record to view it.
pub type ReadOutcome = Result<RecordView, String>;

/// How many graphs the viewer shows at once.
pub const GRAPHS: usize = 3;

/// The values graphed first when a record is opened, those of them the object has (else
/// its first values).
const FIRST_GRAPHS: [&str; 3] = ["Speed (km/h)", "Throttle", "Brake"];

/// A record open in the viewer.
pub struct OpenRecord {
    pub file: RecordFile,
    pub view: RecordView,
    /// The object shown (an index of `view.parts`).
    pub part: usize,
    /// Where the cursor is, in the simulation's time (s).
    pub cursor_s: f64,
    /// The values graphed (indices of the part's `numbers`), each in its own place: a
    /// graph keeps its place and colour while others come and go.
    pub graphs: [Option<usize>; GRAPHS],
    /// The place a value goes to when every place is taken (they are taken in turn).
    next_place: usize,
    /// The cursor was moved along the record (not to a moment of the list): the list shows
    /// the moment it is at.
    pub follow: bool,
}

impl OpenRecord {
    /// The record `view` of `file`, its first object shown with the cursor at its start.
    pub fn new(file: RecordFile, view: RecordView) -> Self {
        let mut open = OpenRecord {
            file,
            view,
            part: 0,
            cursor_s: 0.0,
            graphs: [None; GRAPHS],
            next_place: 0,
            follow: false,
        };
        open.show_part(0);
        open
    }

    /// The object shown, if the record has any.
    pub fn shown(&self) -> Option<&RecordPart> {
        self.view.parts.get(self.part)
    }

    /// Show the object `part`: the cursor goes to its start and its first values are graphed.
    pub fn show_part(&mut self, part: usize) {
        self.part = part.min(self.view.parts.len().saturating_sub(1));
        self.graphs = [None; GRAPHS];
        self.next_place = 0;
        self.follow = true;
        let Some(p) = self.view.parts.get(self.part) else {
            self.cursor_s = self.view.from_s;
            return;
        };
        self.cursor_s = p.from_s;
        let index = |name: &str| p.numbers.iter().position(|(n, _)| n == name);
        let mut graphs: Vec<usize> = FIRST_GRAPHS.iter().filter_map(|n| index(n)).collect();
        for i in 0..p.numbers.len() {
            if graphs.len() >= GRAPHS {
                break;
            }
            if !graphs.contains(&i) {
                graphs.push(i);
            }
        }
        for (place, g) in graphs.into_iter().enumerate() {
            self.graphs[place] = Some(g);
        }
    }

    /// The place of the value `i` among the graphs, if it is graphed.
    pub fn graph_of(&self, i: usize) -> Option<usize> {
        self.graphs.iter().position(|g| *g == Some(i))
    }

    /// Graph the value `i`, or stop graphing it. It takes the first free place; with none
    /// free, the places are taken in turn, the first one first.
    pub fn toggle_graph(&mut self, i: usize) {
        if let Some(place) = self.graph_of(i) {
            self.graphs[place] = None;
            return;
        }
        let place = match self.graphs.iter().position(|g| g.is_none()) {
            Some(free) => free,
            None => {
                let place = self.next_place;
                self.next_place = (place + 1) % GRAPHS;
                place
            }
        };
        self.graphs[place] = Some(i);
    }

    /// The latest of the record's moments at or before the cursor.
    pub fn moment_at_cursor(&self) -> Option<usize> {
        let moments = &self.view.moments;
        moments
            .partition_point(|m| m.sim_s <= self.cursor_s)
            .checked_sub(1)
    }

    /// Move the cursor to `t`, kept inside the record.
    pub fn cursor_to(&mut self, t: f64) {
        let (from, to) = (self.view.from_s, self.view.to_s.max(self.view.from_s));
        self.cursor_s = if t.is_finite() {
            t.clamp(from, to)
        } else {
            from
        };
    }

    /// How long the record runs, in the simulation's time (s).
    pub fn length_s(&self) -> f64 {
        (self.view.to_s - self.view.from_s).max(0.0)
    }

    /// The shown object's values at the cursor: (name, value as text), the numbers first.
    /// A value not yet written by then reads "–".
    pub fn values_at_cursor(&self) -> Vec<(String, String)> {
        let Some(p) = self.shown() else {
            return Vec::new();
        };
        let t = self.cursor_s;
        let mut rows: Vec<(String, String)> = p
            .numbers
            .iter()
            .map(|(n, s)| (n.clone(), s.at(t).map_or("–".into(), number_text)))
            .collect();
        for (n, texts) in &p.texts {
            let i = texts.partition_point(|(at, _)| *at <= t);
            let text = i
                .checked_sub(1)
                .map_or("–".into(), |i| format!("\"{}\"", texts[i].1));
            rows.push((n.clone(), text));
        }
        rows
    }
}

/// A number as the viewer writes it: up to three decimals, none that are zero.
pub fn number_text(x: f32) -> String {
    if !x.is_finite() {
        return "none".into();
    }
    let s = format!("{:.3}", x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

/// A time of the record from its start, `mm:ss.s` (`h:mm:ss.s` past an hour).
pub fn clock_text(s: f64) -> String {
    let tenths = (s.max(0.0) * 10.0).round() as u64;
    let (h, m, sec, t) = (
        tenths / 36_000,
        tenths / 600 % 60,
        tenths / 10 % 60,
        tenths % 10,
    );
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}.{t}")
    } else {
        format!("{m:02}:{sec:02}.{t}")
    }
}

/// What one column of a graph shows, a unit of width wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GraphColumn {
    /// No value written in its time: the one before holds.
    Holds,
    /// Only values that are none: the line breaks.
    Breaks,
    /// Values: the first, the lowest and the highest that are some, and whether the last
    /// one is (none breaks the line after the column).
    Values {
        first: f32,
        lowest: f32,
        highest: f32,
        last: Option<f32>,
    },
}

/// The columns of a graph of the series `s` from the time `from` to `to`, `columns` of
/// them; the last one takes the values at `to` too.
pub fn graph_columns(s: &Series, from: f64, to: f64, columns: usize) -> Vec<GraphColumn> {
    let span = (to - from).max(1e-6);
    let points = &s.points;
    let mut i = 0;
    (0..columns)
        .map(|c| {
            let t1 = from + span * (c + 1) as f64 / columns as f64;
            let start = i;
            while i < points.len() && (points[i].0 < t1 || c + 1 == columns) {
                i += 1;
            }
            let values = &points[start..i];
            let mut finite = values.iter().map(|(_, v)| *v).filter(|v| v.is_finite());
            let Some(first) = finite.next() else {
                return if values.is_empty() {
                    GraphColumn::Holds
                } else {
                    GraphColumn::Breaks
                };
            };
            let (lowest, highest) =
                finite.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let end = values[values.len() - 1].1;
            GraphColumn::Values {
                first,
                lowest,
                highest,
                last: end.is_finite().then_some(end),
            }
        })
        .collect()
}
