//! The quiet text and the marks of a control keep the contrast a reader needs: 4.5:1 for
//! text that is read, 3:1 for the line that says "this is a field".

use omsi_ui::theme::{contrast, v5, BG, FIELD, FIELD_LINE, PANEL, RAIL, TEXT_FAINT};

#[test]
fn faint_text_is_still_read_on_the_window_the_cards_and_the_fields() {
    for surface in [
        BG,
        RAIL,
        PANEL,
        FIELD,
        v5::CARD,
        v5::PANEL,
        v5::CELL,
        v5::FIELD,
    ] {
        assert!(
            contrast(TEXT_FAINT, surface) >= 4.5,
            "faint text on {surface:?}"
        );
    }
}

#[test]
fn the_line_under_a_field_shows_on_the_field() {
    for surface in [FIELD, v5::FIELD] {
        assert!(
            contrast(FIELD_LINE, surface) >= 3.0,
            "field line on {surface:?}"
        );
    }
}
