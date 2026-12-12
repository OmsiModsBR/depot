//! The Perf page: where the frames' time goes. The game adds up the seconds each stage of
//! a frame took, from its start, whether anyone looks or not; the meter here reads those
//! sums once a frame while the page is shown and gives, twice a second, what each stage
//! took per frame over that time ([`PerfReading`]). It times nothing itself, and what a
//! stage took between two sums is worked out by the game's own profile report, which the
//! meter is handed ([`StageTimes`]).

use super::lines::InfoLine;
use omsi_render::PassTotal;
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
    /// The GPU's time per pass (none: not asked yet).
    pub gpu: Option<GpuTimes>,
    /// What the scene keeps on the graphics card (none: not read yet).
    pub memory: Option<MemoryReading>,
}

/// What the scene keeps on the graphics card, as the game counts it (the sizes it put up;
/// the driver's own and the render targets are not in it), in bytes, and the card's own
/// memory as the system tells it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryReading {
    pub textures: u64,
    /// The meshes' buffers.
    pub meshes: u64,
    /// The per-draw, light and grid buffers.
    pub draw_data: u64,
    /// The textures' budget (the setting, or what the card is taken to hold; none: no
    /// budget): past it the far scenery textures lose their finest level.
    pub budget: Option<u64>,
    /// The discrete graphics card's own memory, in MiB as the system tells it (the "MB" of
    /// a card's specification); none where it is not told.
    pub card_mib: Option<u64>,
}

/// What the graphics card's passes took, as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum GpuTimes {
    /// Vanilla's Direct3D 9 renderer: its passes are not timed.
    NotInDx9,
    /// The graphics card, through this graphics interface, cannot time its passes.
    NotOnThisCard,
    /// Over the last half second: how many frames the GPU timed (one at a time: its
    /// answer comes a frame or two later), and per pass the ms of a timed frame, the
    /// longest first ("(all passes)", the whole frame on the GPU, among them). None timed
    /// yet: measuring.
    Passes {
        frames: u32,
        passes: Vec<(String, f32)>,
    },
}

/// Reads the game's sums and makes a [`PerfReading`] of them every [`PERF_EVERY_S`].
#[derive(Clone, Debug, Default)]
pub struct PerfMeter {
    /// The sums at the start of the time being measured.
    from: Option<BTreeMap<&'static str, f64>>,
    frames: u32,
    /// When that time started (the run's seconds).
    since_s: f64,
    /// The GPU's sums at the start of that time, by pass.
    gpu_from: BTreeMap<String, PassTotal>,
    /// The latest numbers; none until the first half second is over.
    shown: Option<PerfReading>,
    /// The page's lines of `shown`: made when the numbers are, not for every picture.
    lines: Option<Arc<Vec<InfoLine>>>,
}

impl PerfMeter {
    /// A frame went by. True when a time to measure starts: the first frame, and each one
    /// that made new numbers (the GPU's sums are wanted then, [`PerfMeter::gpu`]).
    ///
    /// The run's time is `now_s` seconds, and the stages' sums stand at `totals` (seconds
    /// since the game's start). `fps` and `fps_low` are the game's own, and `stage_times`
    /// is its profile report's reckoning.
    pub fn frame(
        &mut self,
        totals: &BTreeMap<&'static str, f64>,
        now_s: f64,
        fps: f32,
        fps_low: Option<f32>,
        stage_times: StageTimes,
    ) -> bool {
        let Some(from) = self.from.as_ref() else {
            // (the first frame the page is shown: measuring starts here)
            self.from = Some(totals.clone());
            self.frames = 0;
            self.since_s = now_s;
            return true;
        };
        self.frames += 1;
        let time_s = (now_s - self.since_s).max(0.0);
        if time_s < f64::from(PERF_EVERY_S) {
            return false;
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
            gpu: None,
            memory: None,
        });
        self.from = Some(totals.clone());
        self.frames = 0;
        self.since_s = now_s;
        true
    }

    /// What the scene keeps on the graphics card as a time to measure starts (`frame` said
    /// so): the new numbers show it.
    pub fn memory(&mut self, memory: MemoryReading) {
        // (the page's lines are made again with it)
        if let Some(mut shown) = self.shown.take() {
            shown.memory = Some(memory);
            self.show(shown);
        }
    }

    /// The GPU's sums as a time to measure starts (`frame` said so): `totals` is none where
    /// the passes cannot be timed, and `dx9` says the window is drawn by Vanilla's Direct3D 9
    /// renderer. The new numbers get the GPU's time per pass over the time that ended.
    pub fn gpu(&mut self, totals: Option<Vec<PassTotal>>, dx9: bool) {
        let times = match (dx9, totals) {
            (true, _) => GpuTimes::NotInDx9,
            (false, None) => GpuTimes::NotOnThisCard,
            (false, Some(totals)) => {
                let times = gpu_times(&self.gpu_from, &totals);
                self.gpu_from = totals.into_iter().map(|p| (p.name.clone(), p)).collect();
                times
            }
        };
        if !matches!(times, GpuTimes::Passes { .. }) {
            self.gpu_from.clear();
        }
        // (the page's lines are made again with them)
        if let Some(mut shown) = self.shown.take() {
            shown.gpu = Some(times);
            self.show(shown);
        }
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

/// The GPU's time per pass between the sums `from` (by pass) and `to`: per pass the ms of a
/// timed frame, the longest first, and the frames timed (those of the whole frame).
pub fn gpu_times(from: &BTreeMap<String, PassTotal>, to: &[PassTotal]) -> GpuTimes {
    let mut frames = 0;
    let mut passes: Vec<(String, f32)> = Vec::new();
    for p in to {
        let (s0, n0) = from.get(&p.name).map_or((0.0, 0), |f| (f.secs, f.frames));
        let timed = p.frames.saturating_sub(n0);
        if timed == 0 {
            continue;
        }
        frames = frames.max(timed);
        let ms = ((p.secs - s0).max(0.0) / f64::from(timed) * 1000.0) as f32;
        passes.push((p.name.clone(), ms));
    }
    passes.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    passes.truncate(PERF_STAGES_MOST);
    GpuTimes::Passes { frames, passes }
}

/// Bytes as the page writes them: in MB of 10^6 bytes (the unit of the texture memory
/// setting), one decimal below 10.
pub fn mb(bytes: u64) -> String {
    let v = bytes as f64 / 1e6;
    if v < 10.0 {
        format!("{v:.1} MB")
    } else {
        format!("{v:.0} MB")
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
    match &r.gpu {
        None => {}
        Some(GpuTimes::Passes { frames, passes }) if !passes.is_empty() => {
            all.push(InfoLine::head("GPU, per timed frame"));
            all.push(InfoLine::of("Timed frames", frames.to_string()));
            for (name, ms) in passes {
                all.push(InfoLine::of(name, format!("{ms:.2} ms")));
            }
        }
        // (no times: the head, and why)
        Some(gpu) => {
            let why = match gpu {
                GpuTimes::NotInDx9 => "not in DirectX 9",
                GpuTimes::NotOnThisCard => "not on this graphics card",
                GpuTimes::Passes { .. } => "measuring",
            };
            all.push(InfoLine::head("GPU"));
            all.push(InfoLine::of("Pass times", why));
        }
    }
    if let Some(m) = &r.memory {
        all.push(InfoLine::head("Memory, as the game counts it"));
        all.push(InfoLine::of(
            "Textures",
            match m.budget {
                Some(b) => format!("{} of {}", mb(m.textures), mb(b)),
                None => mb(m.textures),
            },
        ));
        all.push(InfoLine::of("Meshes", mb(m.meshes)));
        all.push(InfoLine::of("Draw data", mb(m.draw_data)));
        // (the card's memory in the system's own unit: no conversion, the unit said)
        all.push(InfoLine::of(
            "Card's own memory",
            m.card_mib
                .map_or("not known for this card".to_string(), |c| {
                    format!("{c} MiB")
                }),
        ));
    }
    all.push(InfoLine::head("Stages, per frame"));
    for (name, ms) in &r.stages {
        all.push(InfoLine::of(name, format!("{ms:.2} ms")));
    }
    all
}
