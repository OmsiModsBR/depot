//! A row of tabs keeps every label whole: each tab is as wide as its label, the row fills the
//! line when they fit, and rolls sideways to show a tab when they do not.

use omsi_ui::widgets::{roll_to_show, tab_places, TAB_PAD};

#[test]
fn each_tab_is_as_wide_as_its_label_and_the_row_rolls_past_the_line() {
    // (three labels that do not fit in 100 points: no tab is cut, the row runs on)
    let places = tab_places(&[50.0, 20.0, 60.0], 100.0);
    assert_eq!(
        places,
        vec![
            (0.0, 50.0 + 2.0 * TAB_PAD),
            (70.0, 20.0 + 2.0 * TAB_PAD),
            (110.0, 60.0 + 2.0 * TAB_PAD)
        ]
    );
    // (labels that fit share the room left over, and the row fills the line)
    let places = tab_places(&[10.0, 30.0], 100.0);
    let (x, w) = *places.last().unwrap();
    assert_eq!(x + w, 100.0);
    assert_eq!(places[0].1 - 10.0, places[1].1 - 30.0);
    assert!(tab_places(&[], 100.0).is_empty());
}

#[test]
fn a_tab_out_of_the_line_is_rolled_into_view_and_one_in_view_stays() {
    // a line 100 wide over a row 300 wide (rolls at most 200)
    let max = 200.0;
    // (a tab past the right edge: rolled so that it ends inside, with the margin)
    assert_eq!(roll_to_show(0.0, 250.0, 40.0, 100.0, max, 5.0), 195.0);
    // (and back to one past the left edge)
    assert_eq!(roll_to_show(195.0, 20.0, 40.0, 100.0, max, 5.0), 15.0);
    // (one that shows leaves the roll alone)
    assert_eq!(roll_to_show(15.0, 40.0, 40.0, 100.0, max, 5.0), 15.0);
    // (never past either end)
    assert_eq!(roll_to_show(50.0, 0.0, 40.0, 100.0, max, 24.0), 0.0);
    assert_eq!(roll_to_show(0.0, 260.0, 40.0, 100.0, max, 24.0), 200.0);
}
