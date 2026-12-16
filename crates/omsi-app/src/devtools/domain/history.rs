//! The Variables page's graph: the pinned variables' values over the last [`HISTORY_S`]
//! seconds of the simulation's time, and the moments a command of the panel changed the
//! simulation. It is kept from the readings the inspector takes anyway (`Sample`): it reads
//! nothing of the game itself, and writes nothing.

use super::inspect::Sample;
use glam::Vec2;
use std::collections::VecDeque;
use std::sync::Arc;

/// How far back the graph goes, in seconds of the simulation's time (a pause stops it).
pub const HISTORY_S: f64 = 20.0;
/// The most variables drawn: the first ones pinned that the chosen object has.
pub const GRAPHED_MOST: usize = 4;
/// The shortest time between two points of a variable, in seconds: at most 60 points a
/// second are kept, whatever the frame rate.
pub const HISTORY_STEP_S: f64 = 1.0 / 60.0;
/// The graph's columns across: a line keeps at most four points in each (its first, lowest,
/// highest and last), about one column every two units of the panel's graph.
pub const GRAPH_COLUMNS: f32 = 200.0;

/// A variable's value at a moment of the simulation's time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    at: f64,
    value: f32,
}

/// One variable's points.
#[derive(Clone, Debug, Default, PartialEq)]
struct Series {
    /// The name as the object's script declares it.
    name: String,
    /// Its place in the sample's values.
    index: usize,
    points: VecDeque<Point>,
}

/// The pinned variables' values over the last seconds (see the module).
#[derive(Clone, Debug, Default)]
pub struct History {
    series: Vec<Series>,
    /// When a command changed the simulation (the simulation's time).
    marks: VecDeque<f64>,
    /// The names the series were found in (the sample's own: another set of names is
    /// another object, and the graph starts afresh).
    names: Option<Arc<Vec<Arc<str>>>>,
    /// The pins the series were chosen by.
    pins: Vec<String>,
    /// Which vehicle the player's readings were of (`Player::uid`): two vehicles of one
    /// type share their names, and a change of vehicle starts the graph afresh too.
    who: Option<u64>,
    /// The time of the last reading.
    now: Option<f64>,
    /// What the graph draws, made again after each reading in the same buffers (none while
    /// no variable is graphed).
    graph: Option<Graph>,
}

impl History {
    /// After the frame's reading `sample` of the object `who` (the player's vehicle's
    /// `Player::uid`; none for the other objects, whose change the names tell), at the
    /// simulation's time `t`: the first [`GRAPHED_MOST`] variables of `pinned` (lower case,
    /// in the order they were pinned) that the object has get a point each.
    pub fn take(&mut self, who: Option<u64>, pinned: &[String], sample: &Sample, t: f64) {
        let other = !self
            .names
            .as_ref()
            .is_some_and(|n| Arc::ptr_eq(n, &sample.names))
            || self.who != who;
        self.who = who;
        // (the simulation's time went back: a session loaded again)
        if other || self.now.is_some_and(|now| t < now) {
            self.series.clear();
            self.marks.clear();
            self.names = Some(sample.names.clone());
            self.pins.clear();
        }
        if other || self.pins != pinned {
            self.choose(pinned, &sample.names);
        }
        self.now = Some(t);
        for s in &mut self.series {
            let Some(&v) = sample.values.get(s.index) else {
                continue;
            };
            // (one point in each sixtieth of a second, the first one in it)
            let slot = |at: f64| (at / HISTORY_STEP_S).floor();
            if s.points.back().is_some_and(|p| slot(p.at) >= slot(t)) {
                continue;
            }
            s.points.push_back(Point { at: t, value: v });
            while s.points.front().is_some_and(|p| t - p.at > HISTORY_S) {
                s.points.pop_front();
            }
        }
        while self.marks.front().is_some_and(|&at| t - at > HISTORY_S) {
            self.marks.pop_front();
        }
        self.make_graph();
    }

    /// The series for `pinned` among `names`: those kept keep their points.
    fn choose(&mut self, pinned: &[String], names: &[Arc<str>]) {
        self.pins = pinned.to_vec();
        let mut wanted: Vec<(usize, usize)> = Vec::new(); // (pin's place, value's place)
                                                          // (nothing pinned: the names are not gone through)
        for (i, name) in names.iter().enumerate().filter(|_| !pinned.is_empty()) {
            let lower = name.to_lowercase();
            if let Some(p) = pinned.iter().position(|p| *p == lower) {
                // (two variables of one name: the first one)
                if !wanted.iter().any(|w| w.0 == p) {
                    wanted.push((p, i));
                }
            }
        }
        wanted.sort_unstable();
        wanted.truncate(GRAPHED_MOST);
        let mut old = std::mem::take(&mut self.series);
        self.series = wanted
            .into_iter()
            .map(
                |(_, index)| match old.iter().position(|s| s.index == index) {
                    Some(k) => old.swap_remove(k),
                    None => Series {
                        name: names[index].to_string(),
                        index,
                        points: VecDeque::new(),
                    },
                },
            )
            .collect();
    }

    /// A command changed the simulation at the simulation's time `t`: the graph marks it.
    pub fn mark(&mut self, t: f64) {
        self.marks.push_back(t);
        self.make_graph();
    }

    /// How many points each graphed variable keeps (before the graph thins them).
    pub fn kept(&self) -> Vec<usize> {
        self.series.iter().map(|s| s.points.len()).collect()
    }

    /// Forget everything: the next reading starts afresh.
    pub fn clear(&mut self) {
        *self = History::default();
    }

    /// What the graph draws now; none while no variable is graphed.
    pub fn graph(&self) -> Option<&Graph> {
        self.graph.as_ref()
    }

    /// Make the graph again from the points, in the buffers of the last one: each line
    /// thinned to [`GRAPH_COLUMNS`] as it is mapped, in one pass over its points.
    fn make_graph(&mut self) {
        let (Some(now), false) = (self.now, self.series.is_empty()) else {
            self.graph = None;
            return;
        };
        let graph = self.graph.get_or_insert_with(Graph::default);
        let x = |at: f64| (1.0 - (now - at) / HISTORY_S).clamp(0.0, 1.0) as f32;
        graph.marks.clear();
        graph.marks.extend(self.marks.iter().map(|&at| x(at)));
        graph
            .lines
            .resize_with(self.series.len(), GraphLine::default);
        for (s, line) in self.series.iter().zip(&mut graph.lines) {
            line.name.clone_from(&s.name);
            line.value = s.index;
            line.points.clear();
            let (mut min, mut max) = (f32::INFINITY, f32::NEG_INFINITY);
            let mut column: Option<Column> = None;
            for p in &s.points {
                // (across, and the value as it is: the scale is known after the pass)
                let at = Vec2::new(x(p.at), p.value);
                if !p.value.is_finite() {
                    if let Some(c) = column.take() {
                        c.put(&mut line.points);
                    }
                    // (a gap: up is not a number)
                    if line.points.last().is_some_and(|l| l.y.is_finite()) {
                        line.points.push(Vec2::new(at.x, f32::NAN));
                    }
                    continue;
                }
                min = min.min(p.value);
                max = max.max(p.value);
                let slot = (at.x * GRAPH_COLUMNS).floor() as i32;
                match column.as_mut() {
                    Some(c) if c.slot == slot => c.add(at),
                    _ => {
                        if let Some(c) = column.replace(Column::new(slot, at)) {
                            c.put(&mut line.points);
                        }
                    }
                }
            }
            if let Some(c) = column {
                c.put(&mut line.points);
            }
            // (up its own range, now that it is known)
            let span = max - min;
            for p in line.points.iter_mut().filter(|p| p.y.is_finite()) {
                p.y = if span > 0.0 && span.is_finite() {
                    (p.y - min) / span
                } else {
                    // (a value that stays the same: a line across the middle)
                    0.5
                };
            }
            line.min = min.is_finite().then_some(min);
            line.max = max.is_finite().then_some(max);
        }
    }
}

/// The points of a line in one column of the graph: its first, lowest, highest and last
/// one, across and as they were read.
#[derive(Clone, Copy, Debug)]
struct Column {
    slot: i32,
    first: Vec2,
    low: Vec2,
    high: Vec2,
    last: Vec2,
}

impl Column {
    fn new(slot: i32, p: Vec2) -> Column {
        Column {
            slot,
            first: p,
            low: p,
            high: p,
            last: p,
        }
    }

    fn add(&mut self, p: Vec2) {
        if p.y < self.low.y {
            self.low = p;
        }
        if p.y > self.high.y {
            self.high = p;
        }
        self.last = p;
    }

    /// The column's points onto `out`, in their order, each once.
    fn put(self, out: &mut Vec<Vec2>) {
        // (the lowest and the highest in the order they came)
        let (a, b) = if self.low.x <= self.high.x {
            (self.low, self.high)
        } else {
            (self.high, self.low)
        };
        for p in [self.first, a, b, self.last] {
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
    }
}

/// The graph as the panel draws it: the time across, from [`HISTORY_S`] ago (0) to now
/// (1); each variable up its own range, from its lowest value (0) to its highest (1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    pub lines: Vec<GraphLine>,
    /// Where a command changed the simulation, across.
    pub marks: Vec<f32>,
}

/// A variable of the graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphLine {
    pub name: String,
    /// Its place in the sample's values (the panel's line it is drawn for).
    pub value: usize,
    /// Its lowest and highest value over the graph's time (none before a finite one).
    pub min: Option<f32>,
    pub max: Option<f32>,
    /// Across and up, both 0..1, thinned to at most four points a column
    /// ([`GRAPH_COLUMNS`]); up is NaN where the value was not a number (a gap).
    pub points: Vec<Vec2>,
}
