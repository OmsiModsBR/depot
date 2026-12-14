//! A value over time thinned to the columns of a graph.

use glam::Vec2;
use omsi_ui::graph::{columns, strokes, Column, Stroke};

#[test]
fn a_graph_shows_the_last_value_and_breaks_where_values_are_none() {
    let values = |first: f32, lowest: f32, highest: f32, last: Option<f32>| Column::Values {
        first,
        lowest,
        highest,
        last,
    };
    // the value at the record's end is in the last column
    let s = [(0.0, 0.0), (1.0, 10.0)];
    assert_eq!(
        columns(&s, 0.0, 1.0, 2),
        [
            values(0.0, 0.0, 0.0, Some(0.0)),
            values(10.0, 10.0, 10.0, Some(10.0))
        ]
    );
    // a value that is none breaks the line until a value comes again
    let s = [(0.0, 1.0), (1.0, f32::NAN), (3.0, 2.0)];
    assert_eq!(
        columns(&s, 0.0, 4.0, 4),
        [
            values(1.0, 1.0, 1.0, Some(1.0)),
            Column::Breaks,
            Column::Holds,
            values(2.0, 2.0, 2.0, Some(2.0)),
        ]
    );
    // values as far apart as f32 goes keep their bounds
    let s = [(0.0, f32::MAX), (0.5, -f32::MAX)];
    assert_eq!(
        columns(&s, 0.0, 1.0, 1),
        [values(f32::MAX, -f32::MAX, f32::MAX, Some(-f32::MAX))]
    );
}

/// Values before the graph's start belong to no column.
#[test]
fn values_before_the_start_are_left_out() {
    let s = [(-1.0, 99.0), (0.0, 1.0)];
    assert_eq!(
        columns(&s, 0.0, 1.0, 1),
        [Column::Values {
            first: 1.0,
            lowest: 1.0,
            highest: 1.0,
            last: Some(1.0)
        }]
    );
}

/// A value with no line into it and no spread in its column shows as a dot: alone, after
/// a break, and at the graph's start; a value with a line into it does not.
#[test]
fn a_single_value_with_no_line_into_it_is_a_dot() {
    let one = |v: f32| Column::Values {
        first: v,
        lowest: v,
        highest: v,
        last: Some(v),
    };
    let y = |v: f32| -v;
    assert_eq!(
        strokes(&[Column::Holds, one(2.0)], 10.0, y),
        [Stroke::Dot(Vec2::new(11.0, -2.0))]
    );
    assert_eq!(
        strokes(&[one(1.0), Column::Breaks, one(3.0)], 0.0, y),
        [
            Stroke::Dot(Vec2::new(0.0, -1.0)),
            Stroke::Dot(Vec2::new(2.0, -3.0))
        ]
    );
    assert_eq!(
        strokes(&[one(1.0), Column::Holds, one(3.0)], 0.0, y),
        [
            Stroke::Dot(Vec2::new(0.0, -1.0)),
            Stroke::Line(Vec2::new(0.0, -1.0), Vec2::new(1.0, -1.0)),
            Stroke::Line(Vec2::new(1.0, -1.0), Vec2::new(2.0, -3.0)),
        ]
    );
    // a column with a spread draws its upright instead
    let spread = Column::Values {
        first: 1.0,
        lowest: 0.0,
        highest: 4.0,
        last: Some(4.0),
    };
    assert_eq!(
        strokes(&[spread], 0.0, y),
        [Stroke::Line(Vec2::new(0.0, 0.0), Vec2::new(0.0, -4.0))]
    );
}
