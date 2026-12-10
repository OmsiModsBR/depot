//! The Perf page: where the frames' time goes. The game adds up the seconds each stage of
//! a frame took, from its start, whether anyone looks or not; the meter here reads those
//! sums once a frame while the page is shown and gives, twice a second, what each stage
//! took per frame over that time ([`PerfReading`]). It times nothing itself.

use super::physics::PhysicsLine;
use std::collections::BTreeMap;

/// How often the page's numbers are made anew, in seconds.
pub const PERF_EVERY_S: f32 = 0.5;
/// The most stages the page lists (the costliest ones).
pub const PERF_STAGES_MOST: usize = 24;

/// What the frames of the last half second cost.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PerfReading {
    /// How many frames the numbers are of.
    pub frames: u32,
    /// A frame's time, ms (the time between two frames, over those frames).
    pub frame_ms: f32,
    /// The game's own frame rate and its 1 % low, as the information bar shows them.
    pub fps: f32,
    pub fps_low: Option<f32>,
    /// The stages, costliest first: name and ms a frame. A stage with a dot in its name
    /// is a part of the one named before the dot.
    pub stages: Vec<(String, f32)>,
}

/// Reads the game's sums and makes a [`PerfReading`] of them every [`PERF_EVERY_S`].
#[derive(Clone, Debug, Default)]
pub struct PerfMeter {
    /// The sums at the start of the time being measured.
    from: Option<BTreeMap<&'static str, f64>>,
    frames: u32,
    /// When that time started (the run's seconds).
    since_s: f64,
    /// The latest numbers; none until the first half second is over.
    pub shown: Option<PerfReading>,
}

impl PerfMeter {
    /// A frame went by: the run's time is `now_s` seconds, and the stages' sums stand at
    /// `totals` (seconds since the game's start). `fps` and `fps_low` are the game's own.
    pub fn frame(
        &mut self,
        totals: &BTreeMap<&'static str, f64>,
        now_s: f64,
        fps: f32,
        fps_low: Option<f32>,
    ) {
        let Some(from) = self.from.as_ref() else {
            // (the first frame the page is shown: measuring starts here)
            self.from = Some(totals.clone());
            self.frames = 0;
            self.since_s = now_s;
            return;
        };
        self.frames += 1;
        let time_s = (now_s - self.since_s).max(0.0);
        if time_s < f64::from(PERF_EVERY_S) {
            return;
        }
        let frames = self.frames.max(1) as f64;
        let mut stages: Vec<(String, f32)> = totals
            .iter()
            .map(|(name, total)| {
                let took = total - from.get(name).copied().unwrap_or(0.0);
                (name.to_string(), (took.max(0.0) / frames * 1000.0) as f32)
            })
            .collect();
        stages.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        stages.truncate(PERF_STAGES_MOST);
        self.shown = Some(PerfReading {
            frames: self.frames,
            frame_ms: (time_s / frames * 1000.0) as f32,
            fps,
            fps_low,
            stages,
        });
        self.from = Some(totals.clone());
        self.frames = 0;
        self.since_s = now_s;
    }

    /// The page is not shown: nothing is measured, and the next showing starts anew.
    pub fn stop(&mut self) {
        *self = PerfMeter::default();
    }
}

fn line(label: &str, value: String) -> PhysicsLine {
    PhysicsLine {
        label: label.to_string(),
        value,
    }
}

/// The lines the page writes of `r`.
pub fn perf_lines(r: &PerfReading) -> Vec<PhysicsLine> {
    let mut all = vec![
        line("Frames", String::new()),
        line("Frame time", format!("{:.2} ms", r.frame_ms)),
        line("Frame rate", format!("{:.0} fps", r.fps)),
    ];
    if let Some(low) = r.fps_low {
        all.push(line("1 % low", format!("{low:.0} fps")));
    }
    all.push(line("Measured over", format!("{} frames", r.frames)));
    all.push(line("Stages, per frame", String::new()));
    for (name, ms) in &r.stages {
        all.push(line(name, format!("{ms:.2} ms")));
    }
    all
}
