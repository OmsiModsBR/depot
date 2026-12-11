//! A cut text under the mouse slides to show the rest of it: still at first, then left to its
//! end, a rest there, back, and again.

use omsi_ui::widgets::slide_offset;

#[test]
fn a_cut_text_waits_slides_to_its_end_rests_and_comes_back() {
    let over = 80.0;
    assert_eq!(slide_offset(0.0, over), 0.0);
    assert_eq!(slide_offset(0.5, over), 0.0);
    let mid = slide_offset(1.6, over);
    assert!(mid > 0.0 && mid < over, "{mid}");
    // (80 points at 40 a second: at its end two seconds after the wait, and resting there)
    assert_eq!(slide_offset(2.7, over), over);
    assert_eq!(slide_offset(3.7, over), over);
    // (back twice as fast, then the cycle begins again)
    assert!(slide_offset(4.3, over) < over);
    let cycle = 0.6 + 2.0 + 1.2 + 1.0;
    assert_eq!(slide_offset(cycle + 0.1, over), 0.0);
    // (a text that fits never moves)
    assert_eq!(slide_offset(2.0, 0.0), 0.0);
}
