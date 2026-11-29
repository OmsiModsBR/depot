use omsi_audio::mixer::Clip;
use openomsi_game::testing::wire_sounds::{excerpt, loud_cracks};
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
    let e = excerpt(&clip, 0.05, 500);
    assert_eq!((e.sample_rate, e.channels), (1000, 2));
    assert_eq!(e.frames(), 50, "50 ms");
    let left: Vec<i16> = e.samples.iter().step_by(2).copied().collect();
    assert!(
        left[0] < i16::MAX && left[49] < left[25],
        "faded in and out: {left:?}"
    );
    assert_eq!(left[25], i16::MAX, "full in the middle");
    // the whole recording when it is shorter than the spark
    assert_eq!(excerpt(&clip, 2.0, 300).frames(), 1000);
}

/// Where the excerpt starts: at the frame asked for, moved back when the excerpt would run
/// past the end.
#[test]
fn an_excerpt_starts_where_it_is_asked_within_its_recording() {
    let clip = Arc::new(Clip {
        sample_rate: 1000,
        channels: 1,
        samples: (0..1000).map(|i| i as i16 * 30).collect(),
    });
    let mid = |e: &Clip| e.samples[e.samples.len() / 2] / 30;
    assert_eq!(mid(&excerpt(&clip, 0.1, 0)), 50);
    assert_eq!(mid(&excerpt(&clip, 0.1, 400)), 450);
    assert_eq!(
        mid(&excerpt(&clip, 0.1, 5000)),
        950,
        "kept within the recording"
    );
}

/// A spark's excerpt starts at one of its recording's loud cracks, a little before it, not
/// in the quiet between them; a recording with no crack louder than the rest starts at 0.
#[test]
fn a_recordings_loud_cracks_are_found_where_they_start() {
    let mut samples = vec![500i16; 1000];
    for at in [100, 400, 405, 800] {
        samples[at] = 30000;
    }
    let clip = Clip {
        sample_rate: 1000,
        channels: 1,
        samples,
    };
    // (2 ms before each; the crack 5 ms after another is the same crack)
    assert_eq!(loud_cracks(&clip), [98, 398, 798]);
    let quiet = Clip {
        sample_rate: 1000,
        channels: 1,
        samples: vec![0; 1000],
    };
    assert_eq!(loud_cracks(&quiet), [0]);
}
