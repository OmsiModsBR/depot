//! `[coupling_pitch_offset]`'s optional second line: how strong an articulation's joint damper is under
//! Project Depot Physics (`D-9`), as a factor of its default. A file without it keeps the
//! default; the line never takes a following section's values.

use omsi_cfg::CfgFile;
use omsi_vehicle::Vehicle;

fn load(text: &str) -> Vehicle {
    Vehicle::parse(&CfgFile::from_str("test.bus", text))
}

#[test]
fn without_the_line_the_damper_is_the_default() {
    let v = load("[coupling_pitch_offset]\n0.785\n\n[mass]\n7\n");
    assert_eq!(v.coupling_damping, None);
    assert_eq!(v.joint_damping_scale(), 1.0);
    assert_eq!(v.pitch_offset(), 0.785);
    assert_eq!(v.mass, 7.0);
    assert_eq!(load("[mass]\n7\n").joint_damping_scale(), 1.0);
}

#[test]
fn the_second_line_scales_the_damper() {
    let v = load("[coupling_pitch_offset]\n0.785\n0.4\n\n[mass]\n7\n");
    assert_eq!(v.pitch_offset(), 0.785);
    assert_eq!(v.coupling_damping, Some(0.4));
    assert_eq!(v.joint_damping_scale(), 0.4);
    assert_eq!(v.mass, 7.0);
    // a decimal comma reads as a point
    assert_eq!(
        load("[coupling_pitch_offset]\n0.785\n0,25\n").joint_damping_scale(),
        0.25
    );
}

#[test]
fn zero_or_a_negative_value_turns_the_damper_off() {
    assert_eq!(
        load("[coupling_pitch_offset]\n0.785\n0\n").joint_damping_scale(),
        0.0
    );
    assert_eq!(
        load("[coupling_pitch_offset]\n0.785\n-2\n").joint_damping_scale(),
        0.0
    );
}

#[test]
fn a_following_section_or_comment_is_not_read_as_the_line() {
    let v = load("[coupling_pitch_offset]\n0.785\n[mass]\n7\n");
    assert_eq!(v.coupling_damping, None);
    assert_eq!(v.mass, 7.0);
    let v = load("[coupling_pitch_offset]\n0.785\nhinge of the floor plate\n[mass]\n7\n");
    assert_eq!(v.coupling_damping, None);
    assert_eq!(v.mass, 7.0);
}

#[test]
fn a_puller_sets_the_strength_after_a_first_line_of_zero() {
    // a puller's joint pitches at the ball (offset 0) and still has a damper to set
    let v = load("[coupling_pitch_offset]\n0\n0.3\n\n[mass]\n7\n");
    assert_eq!(v.pitch_offset(), 0.0);
    assert_eq!(v.coupling_damping, Some(0.3));
    assert_eq!(v.joint_damping_scale(), 0.3);
}
