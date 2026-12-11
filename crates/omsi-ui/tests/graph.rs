//! A value over time thinned to the columns of a graph.

use omsi_ui::graph::{columns, Column};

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
