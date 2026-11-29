//! Playing the wire's sounds: a switch or crossing passed, a spark under a shoe. Outside
//! they come from where they happen, heard up to the parameter file's `max_distance`; with
//! the camera in the bus a switch or crossing is its `_int` recording, coming from the
//! convention's interior source and as loud as the cab or the saloon hears it.
//! A spark is heard only as long as it flashes: an excerpt of one of its recordings (`iskra`,
//! `iskra_2` ... `iskra_4`, whichever the content has), from one of its loud cracks.

use std::sync::Arc;

use omsi_audio::mixer::Clip;
use omsi_audio::{AudioEngine, VoiceParams};
use omsi_trolley::{SoundParams, WireSound, WireSoundKind, SOUND_DIR};

use crate::gameplay::domain::wire_sounds::WireSounds;

/// A spark heard from inside comes through the bodywork (Hz).
const THROUGH_THE_BODY_HZ: f32 = 2500.0;

/// `clip` with its loudest sample at full scale.
fn full_scale(clip: &Arc<Clip>) -> Arc<Clip> {
    let peak = clip
        .samples
        .iter()
        .map(|s| i32::from(*s).unsigned_abs())
        .max()
        .unwrap_or(0);
    if peak == 0 {
        return clip.clone();
    }
    let k = f32::from(i16::MAX) / peak as f32;
    Arc::new(Clip {
        sample_rate: clip.sample_rate,
        channels: clip.channels,
        samples: clip
            .samples
            .iter()
            .map(|s| (f32::from(*s) * k).round().clamp(-32768.0, 32767.0) as i16)
            .collect(),
    })
}

/// Seconds a spark's excerpt fades in, and at most fades out (a cut without them clicks).
const EXCERPT_FADE_IN: f64 = 0.002;
const EXCERPT_FADE_OUT: f64 = 0.015;

/// How many recordings a spark is drawn from: `iskra`, then `iskra_2` up to this.
const SPARK_RECORDINGS: usize = 4;

/// A loud crack of a recording: where a 10 ms stretch reaches half its loudest sample (s).
const CRACK_WINDOW: f64 = 0.010;
/// An excerpt starts this long before its crack (s), and two cracks are at least this far
/// apart.
const CRACK_LEAD: f64 = 0.002;
const CRACK_GAP: f64 = 0.020;

/// Where the loud cracks of `clip` start (frames, a little before each): an excerpt from
/// one of them is heard, where one from just anywhere could fall in a quiet stretch.
/// The start when it has none.
pub fn loud_cracks(clip: &Clip) -> Vec<usize> {
    let ch = usize::from(clip.channels.max(1));
    let rate = f64::from(clip.sample_rate);
    let peak_at = |f: usize| {
        clip.samples[f * ch..(f + 1) * ch]
            .iter()
            .map(|s| i32::from(*s).unsigned_abs())
            .max()
            .unwrap_or(0)
    };
    let total = clip.frames();
    let peak = (0..total).map(peak_at).max().unwrap_or(0);
    let window = ((CRACK_WINDOW * rate) as usize).max(1);
    let (lead, gap) = ((CRACK_LEAD * rate) as usize, (CRACK_GAP * rate) as usize);
    let mut out: Vec<usize> = Vec::new();
    let mut f = 0;
    while f < total {
        let end = (f + window).min(total);
        if let Some(k) = (f..end).find(|&k| peak > 0 && peak_at(k) * 2 >= peak) {
            let start = k.saturating_sub(lead);
            if out.last().is_none_or(|&l| start >= l + gap) {
                out.push(start);
            }
        }
        f = end;
    }
    if out.is_empty() {
        out.push(0);
    }
    out
}

/// `seconds` of `clip` from the frame `first` (moved back so that much fits), faded in and
/// out; the whole clip when it is no longer than that.
pub fn excerpt(clip: &Arc<Clip>, seconds: f64, first: usize) -> Arc<Clip> {
    let ch = usize::from(clip.channels.max(1));
    let total = clip.frames();
    let len = ((seconds * f64::from(clip.sample_rate)).round() as usize).max(1);
    if len >= total {
        return clip.clone();
    }
    let first = first.min(total - len);
    let rate = f64::from(clip.sample_rate);
    let fade_in = (EXCERPT_FADE_IN * rate).max(1.0);
    let fade_out = (EXCERPT_FADE_OUT * rate).min(len as f64 / 2.0).max(1.0);
    let mut samples = Vec::with_capacity(len * ch);
    for f in 0..len {
        let k = ((f as f64 + 1.0) / fade_in)
            .min((len - f) as f64 / fade_out)
            .min(1.0) as f32;
        for c in 0..ch {
            let s = clip.samples[(first + f) * ch + c];
            samples.push((f32::from(s) * k).round() as i16);
        }
    }
    Arc::new(Clip {
        sample_rate: clip.sample_rate,
        channels: clip.channels,
        samples,
    })
}

fn gain(db: f64) -> f32 {
    10f64.powf(db / 20.0) as f32
}

impl WireSounds {
    fn clip(&mut self, audio: &AudioEngine, name: &str) -> Option<Arc<Clip>> {
        self.load(audio, name, true)
    }

    /// The recording `name`, read once (`required`: say so when there is none).
    fn load(&mut self, audio: &AudioEngine, name: &str, required: bool) -> Option<Arc<Clip>> {
        self.clips
            .entry(name.to_string())
            .or_insert_with(|| {
                let rel = format!("{SOUND_DIR}/{name}.wav");
                let found = omsi_cfg::find_in_roots(&rel).and_then(|(_, p)| audio.load_clip(&p));
                if found.is_none() && required {
                    log::warn!("trolleybus: no sound {rel}");
                }
                // the spark recordings are quiet (the stock one's peak some 30 dB under full
                // scale): brought up to full scale, as loud as the switches' recordings
                if name.starts_with(WireSoundKind::Spark.file_stem()) {
                    found.map(|c| full_scale(&c))
                } else {
                    found
                }
            })
            .clone()
    }

    /// The recording a spark plays this time: one of `iskra`, `iskra_2` ... drawn in turn
    /// (by the golden ratio, so no two in a row are alike), of those the content has.
    fn spark_recording(&mut self, audio: &AudioEngine, stem: &str) -> String {
        let names: Vec<String> = (1..=SPARK_RECORDINGS)
            .map(|k| match k {
                1 => stem.to_string(),
                k => format!("{stem}_{k}"),
            })
            .collect();
        let have: Vec<String> = names
            .into_iter()
            .filter(|name| {
                let required = name == stem;
                self.load(audio, name, required).is_some()
            })
            .collect();
        if have.is_empty() {
            return stem.to_string();
        }
        let k = (self.next_recording * have.len() as f64) as usize;
        self.next_recording = (self.next_recording + 0.618_034).fract();
        have[k.min(have.len() - 1)].clone()
    }

    /// The recording `s` plays: the whole of `clip`, or the excerpt its length asks for,
    /// from one of the recording's loud cracks.
    fn heard(&mut self, name: &str, clip: Arc<Clip>, s: &WireSound) -> Arc<Clip> {
        match s.length {
            Some(len) => {
                let cracks = self
                    .cracks
                    .entry(name.to_string())
                    .or_insert_with(|| loud_cracks(&clip));
                let k = (self.next_excerpt * cracks.len() as f64) as usize;
                let first = cracks[k.min(cracks.len() - 1)];
                self.next_excerpt = (self.next_excerpt + 0.618_034).fract();
                excerpt(&clip, len, first)
            }
            None => clip,
        }
    }

    /// Play `sounds` for the vehicle whose pole-carrying part stands at `carrier` (its world
    /// transform). `inside`: the camera is in the bus, `saloon`: a passenger's camera.
    pub(crate) fn play(
        &mut self,
        audio: &AudioEngine,
        params: &SoundParams,
        carrier: &glam::Mat4,
        sounds: &[WireSound],
        inside: bool,
        saloon: bool,
    ) {
        if !audio.enabled {
            return;
        }
        let listener = audio.listener_position();
        for s in sounds {
            let at = s.position.as_vec3();
            let db = match s.kind {
                WireSoundKind::Spark => params.spark_volume_db,
                WireSoundKind::DewireSpark => params.dewire_volume_db,
                _ => params.volume_db,
            };
            let level = gain(db);
            let stem = match s.kind {
                WireSoundKind::Spark | WireSoundKind::DewireSpark => {
                    self.spark_recording(audio, s.kind.file_stem())
                }
                k => k.file_stem().to_string(),
            };
            let stem = stem.as_str();
            let distance = at.distance(listener);
            if inside {
                // from the interior source, as loud as the cab or the saloon hears it: the
                // `_int` recording, or the outside one through the bodywork
                let room = if saloon {
                    params.interior_salon_gain_db
                } else {
                    params.interior_cab_gain_db
                };
                let int = s
                    .kind
                    .has_interior()
                    .then(|| self.clip(audio, &format!("{stem}_int")))
                    .flatten();
                let (clip, lowpass_hz, name) = match int {
                    Some(c) => (Some(c), 0.0, format!("{stem}_int")),
                    None => (
                        self.clip(audio, stem),
                        THROUGH_THE_BODY_HZ,
                        stem.to_string(),
                    ),
                };
                let Some(clip) = clip else {
                    continue;
                };
                let clip = self.heard(&name, clip, s);
                let source = carrier.transform_point3(params.interior_source.as_vec3());
                let g = level * gain(room);
                log::debug!("trolleybus: sound {name} inside (gain {g:.2})");
                audio.play(
                    clip,
                    VoiceParams {
                        gain: g,
                        position: Some(source),
                        doppler: false,
                        range: (source - listener).length().max(1.0),
                        lowpass_hz,
                        ..Default::default()
                    },
                );
                continue;
            }
            if distance > params.max_distance as f32 {
                log::debug!("trolleybus: sound {stem} not heard ({distance:.0} m away)");
                continue;
            }
            let Some(clip) = self.clip(audio, stem) else {
                continue;
            };
            let clip = self.heard(stem, clip, s);
            log::debug!("trolleybus: sound {stem} outside, {distance:.1} m away (gain {level:.2})");
            audio.play(
                clip,
                VoiceParams {
                    gain: level,
                    position: Some(at),
                    range: params.min_distance as f32,
                    ..Default::default()
                },
            );
        }
    }
}
