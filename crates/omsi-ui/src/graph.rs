//! A value over time thinned to the columns of a graph: per column a unit wide, the first,
//! the lowest, the highest and the last value in its time, so that a graph of many values
//! is drawn with a few lines per column and no peak is lost. The record viewer of the
//! launcher and the value graphs of the game's developer tools draw from it.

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
