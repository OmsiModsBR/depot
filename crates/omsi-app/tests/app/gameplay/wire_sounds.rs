use omsi_audio::mixer::Clip;
use openomsi_game::testing::wire_sounds::excerpt;
use std::sync::Arc;

/// One second of a stereo recording at 1000 Hz, every sample at full scale.
fn steady() -> Arc<Clip> {
    Arc::new(Clip {
        sample_rate: 1000,
        channels: 2,
        samples: vec![i16::MAX; 2000],
    })
}

/// A spark is heard as long as it flashes: an excerpt of its recording that long, from where
/// it is asked to start, faded in and out so the cut does not click.
#[test]
fn a_spark_plays_an_excerpt_of_its_recording_as_long_as_it_flashes() {
    let clip = steady();
    let e = excerpt(&clip, 0.05, 0.5);
    assert_eq!((e.sample_rate, e.channels), (1000, 2));
    assert_eq!(e.frames(), 50, "50 ms");
    let left: Vec<i16> = e.samples.iter().step_by(2).copied().collect();
    assert!(
        left[0] < i16::MAX && left[49] < left[25],
        "faded in and out: {left:?}"
    );
    assert_eq!(left[25], i16::MAX, "full in the middle");
    // the whole recording when it is shorter than the spark
    assert_eq!(excerpt(&clip, 2.0, 0.3).frames(), 1000);
}

/// Where the excerpt starts: at the start, the end, or in between, never past the end.
#[test]
fn an_excerpt_starts_where_it_is_asked_within_its_recording() {
    let clip = Arc::new(Clip {
        sample_rate: 1000,
        channels: 1,
        samples: (0..1000).map(|i| i as i16 * 30).collect(),
    });
    let mid = |e: &Clip| e.samples[e.samples.len() / 2] / 30;
    assert_eq!(mid(&excerpt(&clip, 0.1, 0.0)), 50);
    assert_eq!(mid(&excerpt(&clip, 0.1, 1.0)), 950);
    assert_eq!(mid(&excerpt(&clip, 0.1, 2.0)), 950, "clamped");
}
