//! The suspension entries of spec 008 (`contracts/bus-entries.md`, T8-15): `achse_suspension` and
//! `achse_steel_share` in a `[newachse]`, and the `[depot_design_travel]` section. Anything that
//! cannot be read falls back to today's behaviour and is logged, never a panic.

use omsi_cfg::CfgFile;
use omsi_vehicle::{SuspensionType, Vehicle};

fn load(text: &str) -> Vehicle {
    Vehicle::parse(&CfgFile::from_str("test.bus", text))
}

fn axle(params: &str) -> Vehicle {
    load(&format!(
        "[newachse]\nachse_long\n2.9\n{params}achse_feder\n150000\n[mass]\n12\n"
    ))
}

#[test]
fn every_type_word_is_read_in_any_case() {
    for (word, t) in [
        ("air", SuspensionType::Air),
        ("MIXED", SuspensionType::Mixed),
        ("Leaf", SuspensionType::Leaf),
        ("coil", SuspensionType::Coil),
        ("leaf_coil", SuspensionType::LeafCoil),
    ] {
        let v = axle(&format!("achse_suspension\n{word}\n"));
        assert_eq!(v.axles[0].suspension, Some(t), "{word}");
        assert_eq!(
            v.axles[0].spring, 150000.0,
            "the axle's other parameters still read"
        );
        assert_eq!(v.mass, 12.0);
    }
}

#[test]
fn without_the_entries_nothing_changes() {
    let v = axle("");
    assert_eq!(v.axles[0].suspension, None);
    assert_eq!(v.axles[0].steel_share, None);
    assert_eq!(v.design_travel, None);
}

#[test]
fn an_unknown_type_keeps_the_plain_spring() {
    let v = axle("achse_suspension\nhydropneumatic\n");
    assert_eq!(v.axles[0].suspension, None);
    assert_eq!(v.axles[0].spring, 150000.0);
}

#[test]
fn a_mixed_axle_reads_its_steel_share() {
    let v = axle("achse_steel_share\n0,4\nachse_suspension\nmixed\n");
    assert_eq!(v.axles[0].suspension, Some(SuspensionType::Mixed));
    assert_eq!(v.axles[0].steel_share, Some(0.4));
}

#[test]
fn a_share_out_of_range_is_clamped() {
    assert_eq!(
        axle("achse_suspension\nmixed\nachse_steel_share\n1.5\n").axles[0].steel_share,
        Some(1.0)
    );
    assert_eq!(
        axle("achse_suspension\nmixed\nachse_steel_share\n-0.2\n").axles[0].steel_share,
        Some(0.0)
    );
}

#[test]
fn a_share_that_is_no_number_or_not_on_a_mixed_axle_is_dropped() {
    assert_eq!(
        axle("achse_suspension\nmixed\nachse_steel_share\nhalf\n").axles[0].steel_share,
        None
    );
    let v = axle("achse_suspension\nair\nachse_steel_share\n0.5\n");
    assert_eq!(v.axles[0].suspension, Some(SuspensionType::Air));
    assert_eq!(v.axles[0].steel_share, None);
}

#[test]
fn an_entry_given_twice_keeps_the_first() {
    let v = axle("achse_suspension\nair\nachse_suspension\nleaf\n");
    assert_eq!(v.axles[0].suspension, Some(SuspensionType::Air));
}

#[test]
fn the_design_travel_is_read_in_metres() {
    assert_eq!(
        load("[depot_design_travel]\n0.10\n").design_travel,
        Some(0.10)
    );
    assert_eq!(
        load("[depot_design_travel]\n0,08\n").design_travel,
        Some(0.08)
    );
    assert_eq!(load("[depot_design_travel]\n0\n").design_travel, Some(0.0));
}

#[test]
fn a_design_travel_out_of_range_or_no_number_falls_back() {
    for text in ["-0.05", "0.24", "0.5", "ten", ""] {
        let v = load(&format!("[depot_design_travel]\n{text}\n[mass]\n12\n"));
        assert_eq!(v.design_travel, None, "{text:?}");
    }
}

#[test]
fn a_design_travel_given_twice_keeps_the_first() {
    let v = load("[depot_design_travel]\n0.10\n\n[depot_design_travel]\n0.15\n");
    assert_eq!(v.design_travel, Some(0.10));
}

#[test]
fn the_entries_do_not_end_up_among_the_unknown_keywords() {
    let v = load("[depot_design_travel]\n0.10\n");
    assert!(v.unknown_keywords.is_empty());
}

/// T10-11 (spec 010): the four roll entries of a beam axle are read in any case and order, each
/// on its own; without them nothing is set.
#[test]
fn the_roll_entries_are_read() {
    let v = axle(
        "ACHSE_SPRING_TRACK\n0,97\nachse_roll_centre\n0.7\nachse_antiroll\n120\nAchse_Rebound_Share\n0.75\n",
    );
    let roll = v.axles[0].roll;
    assert_eq!(roll.spring_track, Some(0.97));
    assert_eq!(roll.roll_centre, Some(0.7));
    assert_eq!(roll.antiroll, Some(120.0));
    assert_eq!(roll.rebound_share, Some(0.75));
    assert_eq!(
        v.axles[0].spring, 150000.0,
        "the axle's other parameters still read"
    );
    assert_eq!(axle("").axles[0].roll, omsi_vehicle::AxleRoll::default());
    let one = axle("achse_antiroll\n80\n").axles[0].roll;
    assert_eq!(one.antiroll, Some(80.0));
    assert_eq!(one.spring_track, None);
}

/// T10-11: a value line that is not a number leaves the entry unset (the default applies), and
/// a second copy of an entry is ignored; neither panics.
#[test]
fn a_bad_roll_entry_is_left_unset() {
    let v = axle("achse_roll_centre\nhigh\nachse_antiroll\n50\nachse_antiroll\n90\n");
    assert_eq!(v.axles[0].roll.roll_centre, None);
    assert_eq!(v.axles[0].roll.antiroll, Some(50.0));
}

/// T10-11: the positional `[newachse]` form is unaffected.
#[test]
fn the_positional_axle_has_no_roll_entries() {
    let v = load("[newachse]\n2.9\n2.4\n1.8\n0.94\n250\n110\n20\n1\n\n[mass]\n12\n");
    assert_eq!(v.axles[0].roll, omsi_vehicle::AxleRoll::default());
    assert_eq!(v.axles[0].spring, 250.0);
}
