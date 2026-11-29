//! Playing the wire's sounds: a switch or crossing passed, a spark under a shoe. Outside
//! they come from where they happen, heard up to the parameter file's `max_distance`; with
//! the camera in the bus a switch or crossing is its `_int` recording, coming from the
//! convention's interior source and as loud as the cab or the saloon hears it.
//! A spark is heard only as long as it flashes: an excerpt of its recording.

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

/// `seconds` of `clip` from `start` (0..1 of where an excerpt that long can start), faded in
/// and out; the whole clip when it is no longer than that.
pub fn excerpt(clip: &Arc<Clip>, seconds: f64, start: f64) -> Arc<Clip> {
    let ch = usize::from(clip.channels.max(1));
    let total = clip.frames();
    let len = ((seconds * f64::from(clip.sample_rate)).round() as usize).max(1);
    if len >= total {
        return clip.clone();
    }
    let first = ((total - len) as f64 * start.clamp(0.0, 1.0)) as usize;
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
        self.clips
            .entry(name.to_string())
            .or_insert_with(|| {
                let rel = format!("{SOUND_DIR}/{name}.wav");
                let found = omsi_cfg::find_in_roots(&rel).and_then(|(_, p)| audio.load_clip(&p));
                if found.is_none() {
                    log::warn!("trolleybus: no sound {rel}");
                }
                // the spark recording is very quiet (its peak some 30 dB under full scale):
                // brought up to full scale, as loud as the switches' recordings
                if name == WireSoundKind::Spark.file_stem() {
                    found.map(|c| full_scale(&c))
                } else {
                    found
                }
            })
            .clone()
    }

    /// The recording `s` plays: the whole of `clip`, or the excerpt its length asks for.
    fn heard(&mut self, clip: Arc<Clip>, s: &WireSound) -> Arc<Clip> {
        match s.length {
            Some(len) => {
                let start = self.next_excerpt;
                self.next_excerpt = (self.next_excerpt + 0.618_034).fract();
                excerpt(&clip, len, start)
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
            let stem = s.kind.file_stem();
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
                let clip = self.heard(clip, s);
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
            let clip = self.heard(clip, s);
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
