//! The cubic resampler behind the `audio_cubic` test switch.

use omsi_audio::mixer::catmull_rom;

#[test]
fn the_curve_runs_through_the_middle_pair() {
    assert_eq!(catmull_rom(0.3, -0.2, 0.7, 0.1, 0.0), -0.2);
    assert!((catmull_rom(0.3, -0.2, 0.7, 0.1, 1.0) - 0.7).abs() < 1e-6);
}

#[test]
fn a_straight_line_stays_straight() {
    for k in 0..=10 {
        let t = k as f32 / 10.0;
        assert!((catmull_rom(1.0, 2.0, 3.0, 4.0, t) - (2.0 + t)).abs() < 1e-5);
    }
}

/// Halfway between the samples of a tone at a quarter of the file's rate, the straight
/// line loses about 3 dB of it; the cubic keeps much more.
#[test]
fn the_cubic_keeps_more_treble_than_the_straight_line() {
    let tone = |i: f32| (std::f32::consts::FRAC_PI_2 * i + std::f32::consts::FRAC_PI_4).sin();
    let (a, b, c, d) = (tone(-1.0), tone(0.0), tone(1.0), tone(2.0));
    let truth = tone(0.5).abs();
    let linear = (b + (c - b) * 0.5).abs();
    let cubic = catmull_rom(a, b, c, d, 0.5).abs();
    assert!(linear < 0.75 * truth, "linear {linear} of {truth}");
    assert!(cubic > 0.85 * truth, "cubic {cubic} of {truth}");
}
