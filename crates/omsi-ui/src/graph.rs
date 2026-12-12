//! A value over time thinned to the columns of a graph: per column a unit wide, the first,
//! the lowest, the highest and the last value in its time, so that a graph of many values
//! is drawn with a few lines per column and no peak is lost. The record viewer of the
//! launcher and the value graphs of the game's developer tools draw from it.

use glam::Vec2;

/// What one column of a graph shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    /// No value written in its time: the one before holds.
    Holds,
    /// Only values that are none (not finite): the line breaks.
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

/// The columns of a graph of `points` ((time, value), oldest first) from the time `from`
/// to `to`, `count` of them; the last one takes the values at `to` too.
pub fn columns(points: &[(f64, f32)], from: f64, to: f64, count: usize) -> Vec<Column> {
    let span = (to - from).max(1e-6);
    // (the points before `from` belong to no column)
    let mut i = points.partition_point(|(t, _)| *t < from);
    (0..count)
        .map(|c| {
            let t1 = from + span * (c + 1) as f64 / count as f64;
            let start = i;
            while i < points.len() && (points[i].0 < t1 || c + 1 == count) {
                i += 1;
            }
            let values = &points[start..i];
            let mut finite = values.iter().map(|(_, v)| *v).filter(|v| v.is_finite());
            let Some(first) = finite.next() else {
                return if values.is_empty() {
                    Column::Holds
                } else {
                    Column::Breaks
                };
            };
            let (lowest, highest) =
                finite.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let end = values[values.len() - 1].1;
            Column::Values {
                first,
                lowest,
                highest,
                last: end.is_finite().then_some(end),
            }
        })
        .collect()
}

/// A piece of a graph's line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stroke {
    Line(Vec2, Vec2),
    /// A value with no line into it (the last column's, or the first after a break) and
    /// no spread in its column: without a dot it would not show.
    Dot(Vec2),
}

/// The line of the columns `columns`, the first at `x0` and each a unit to the right of
/// the one before, a value at the height `y_of` gives it: a column's first value joined
/// to the column before, its lowest to its highest upright, a value held level across the
/// columns with none, and a break where the values are none.
pub fn strokes(columns: &[Column], x0: f32, y_of: impl Fn(f32) -> f32) -> Vec<Stroke> {
    let mut out = Vec::new();
    let mut last: Option<Vec2> = None;
    for (c, column) in columns.iter().enumerate() {
        let x = x0 + c as f32;
        match *column {
            Column::Holds => {
                if let Some(p) = last {
                    let next = Vec2::new(x, p.y);
                    out.push(Stroke::Line(p, next));
                    last = Some(next);
                }
            }
            Column::Breaks => last = None,
            Column::Values {
                first,
                lowest,
                highest,
                last: end,
            } => {
                let at = Vec2::new(x, y_of(first));
                match last {
                    Some(p) => out.push(Stroke::Line(p, at)),
                    None if highest <= lowest => out.push(Stroke::Dot(at)),
                    None => {}
                }
                if highest > lowest {
                    out.push(Stroke::Line(
                        Vec2::new(x, y_of(lowest)),
                        Vec2::new(x, y_of(highest)),
                    ));
                }
                last = end.map(|v| Vec2::new(x, y_of(v)));
            }
        }
    }
    out
}
