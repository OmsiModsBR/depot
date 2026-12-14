//! The Perf page: where the frames' time goes. The game adds up the seconds each stage of
//! a frame took, from its start, whether anyone looks or not; the meter here reads those
//! sums once a frame while the page is shown and gives, twice a second, what each stage
//! took per frame over that time ([`PerfReading`]). It times nothing itself, and what a
//! stage took between two sums is worked out by the game's own profile report, which the
//! meter is handed ([`StageTimes`]).

use super::lines::InfoLine;
use std::collections::BTreeMap;
use std::sync::Arc;

/// How often the page's numbers are made anew, in seconds.
pub const PERF_EVERY_S: f32 = 0.5;
/// The most stages the page lists (the costliest ones).
pub const PERF_STAGES_MOST: usize = 24;

/// What each stage took per frame between two sums: the sums at the start, those at the
/// end and the frames between give (name, ms a frame), costliest first. The game's
/// profile report has it (`profile_window`), and leaves out a stage that took next to
/// nothing.
pub type StageTimes =
    fn(&BTreeMap<&'static str, f64>, &BTreeMap<&'static str, f64>, u32) -> Vec<(&'static str, f64)>;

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
    shown: Option<PerfReading>,
    /// The page's lines of `shown`: made when the numbers are, not for every picture.
    lines: Option<Arc<Vec<InfoLine>>>,
}

impl PerfMeter {
    /// A frame went by: the run's time is `now_s` seconds, and the stages' sums stand at
    /// `totals` (seconds since the game's start). `fps` and `fps_low` are the game's own,
    /// and `stage_times` is its profile report's reckoning.
    pub fn frame(
        &mut self,
        totals: &BTreeMap<&'static str, f64>,
        now_s: f64,
        fps: f32,
        fps_low: Option<f32>,
        stage_times: StageTimes,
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
        let mut stages = stage_times(from, totals, self.frames);
        stages.truncate(PERF_STAGES_MOST);
        self.show(PerfReading {
            frames: self.frames,
            frame_ms: (time_s / f64::from(self.frames.max(1)) * 1000.0) as f32,
            fps,
            fps_low,
            stages: stages
                .into_iter()
                .map(|(name, ms)| (name.to_string(), ms as f32))
                .collect(),
        });
        self.from = Some(totals.clone());
        self.frames = 0;
        self.since_s = now_s;
    }

    /// These are the numbers now.
    pub fn show(&mut self, reading: PerfReading) {
        self.lines = Some(Arc::new(perf_lines(&reading)));
        self.shown = Some(reading);
    }

    /// The latest numbers; none until the first half second is over.
    pub fn shown(&self) -> Option<&PerfReading> {
        self.shown.as_ref()
    }

    /// The page's lines of the latest numbers.
    pub fn lines(&self) -> Option<Arc<Vec<InfoLine>>> {
        self.lines.clone()
    }

    /// The page is not shown: nothing is measured, and the next showing starts anew.
    pub fn stop(&mut self) {
        *self = PerfMeter::default();
    }
}

/// The lines the page writes of `r`.
pub fn perf_lines(r: &PerfReading) -> Vec<InfoLine> {
    let mut all = vec![
        InfoLine::head("Frames"),
        InfoLine::of("Frame time", format!("{:.2} ms", r.frame_ms)),
        InfoLine::of("Frame rate", format!("{:.0} fps", r.fps)),
    ];
    if let Some(low) = r.fps_low {
        all.push(InfoLine::of("1 % low", format!("{low:.0} fps")));
    }
    all.push(InfoLine::of(
        "Measured over",
        format!("{} frames", r.frames),
    ));
    all.push(InfoLine::head("Stages, per frame"));
    for (name, ms) in &r.stages {
        all.push(InfoLine::of(name, format!("{ms:.2} ms")));
    }
    all
}
