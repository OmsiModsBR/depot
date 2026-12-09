//! The sound of thunder (spec 006, FR-016), made by Depot's own code rather than read from a
//! recording: a rumble is low-passed noise swelling in a few rolls and dying away, a crack
//! (a bolt within a kilometre) starts with a few sharp broadband claps over a low thump and
//! rolls on shorter. Each is the same for the same variant, so a storm sounds the same twice.

use omsi_audio::Clip;

/// The clips' sample rate (Hz): thunder has little above a few kilohertz.
pub const RATE: u32 = 22_050;
/// How many different rumbles and cracks there are; a thunder's seed picks one.
pub const VARIANTS: u32 = 2;
/// How long a rumble lasts (s).
const RUMBLE_LENGTH: f32 = 9.0;
/// How long a crack lasts (s).
const CRACK_LENGTH: f32 = 7.0;
/// The loudest sample, of full scale.
const PEAK: f32 = 0.9;
/// The fade at the end (s), so that it stops on silence.
const FADE: f32 = 0.3;

/// The thunder clip `variant` (taken modulo `VARIANTS`): a crack, or a rumble.
pub fn thunder_clip(crack: bool, variant: u32) -> Clip {
    let mut rng =
        Noise(0x7A3C_91E5 ^ (variant % VARIANTS).wrapping_mul(0x9E37_79B9) ^ crack as u32);
    let length = if crack { CRACK_LENGTH } else { RUMBLE_LENGTH };
    let n = (length * RATE as f32) as usize;
    let mut out = vec![0.0f32; n];
    // (the rolls: when each swells, how loud, how slowly it dies away; a crack's rumble
    // starts once the claps are over and is shorter)
    let (rolls, from, over, decay) = if crack {
        (3 + rng.below(3), 0.2, 2.0, (0.5, 1.0))
    } else {
        (4 + rng.below(4), 0.0, 4.0, (0.8, 1.6))
    };
    let rolls: Vec<(f32, f32, f32)> = (0..rolls)
        .map(|i| {
            let at = if i == 0 {
                from
            } else {
                from + over * rng.unit()
            };
            let loud = if i == 0 { 1.0 } else { 0.4 + 0.6 * rng.unit() };
            (at, loud, decay.0 + (decay.1 - decay.0) * rng.unit())
        })
        .collect();
    // (two one-pole low-passes in a row on white noise: the rumble's band, around 120 Hz;
    // a slower one under it for the flutter of the rolls)
    let low = alpha(120.0);
    let slow = alpha(4.0);
    let (mut a, mut b, mut flutter) = (0.0f32, 0.0f32, 0.0f32);
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        a += low * (rng.signed() - a);
        b += low * (a - b);
        flutter += slow * (rng.signed() - flutter);
        let env: f32 = rolls
            .iter()
            .filter(|(at, _, _)| t >= *at)
            .map(|(at, loud, tau)| {
                let u = t - at;
                loud * (1.0 - (-u / 0.08).exp()) * (-u / tau).exp()
            })
            .sum();
        *s = b * env * (1.0 + 6.0 * flutter).clamp(0.3, 1.7);
    }
    if crack {
        add_claps(&mut out, &mut rng);
    }
    finish(out)
}

/// The claps of a crack: a few sharp bursts of the whole band in the first 0.3 s, and a low
/// thump under them.
fn add_claps(out: &mut [f32], rng: &mut Noise) {
    let thump_hz = 40.0 + 20.0 * rng.unit();
    let claps: Vec<(f32, f32)> = (0..3 + rng.below(4))
        .map(|i| {
            let at = if i == 0 { 0.0 } else { 0.3 * rng.unit() };
            (at, if i == 0 { 1.0 } else { 0.4 + 0.5 * rng.unit() })
        })
        .collect();
    // (the claps' level against the rumble's: noise filtered to 120 Hz is some twenty times
    // quieter than white noise)
    let level = 0.08;
    for (i, s) in out
        .iter_mut()
        .enumerate()
        .take((0.9 * RATE as f32) as usize)
    {
        let t = i as f32 / RATE as f32;
        let clap: f32 = claps
            .iter()
            .filter(|(at, _)| t >= *at)
            .map(|(at, loud)| loud * (-(t - at) / 0.025).exp())
            .sum();
        let thump = (std::f32::consts::TAU * thump_hz * t).sin() * (-t / 0.3).exp();
        *s += level * (clap * rng.signed() + 0.6 * thump);
    }
}

/// Scale to `PEAK`, fade the end out, and make the clip.
fn finish(mut out: Vec<f32>) -> Clip {
    let loudest = out.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-9);
    let fade = (FADE * RATE as f32) as usize;
    let n = out.len();
    for (i, s) in out.iter_mut().enumerate() {
        let tail = ((n - i) as f32 / fade as f32).min(1.0);
        *s *= PEAK / loudest * tail;
    }
    Clip {
        sample_rate: RATE,
        channels: 1,
        samples: out.iter().map(|s| (s * i16::MAX as f32) as i16).collect(),
    }
}

/// The step of a one-pole low-pass at `hz`.
fn alpha(hz: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * hz / RATE as f32).exp()
}

/// A small fixed generator (xorshift32): the same variant gives the same sound.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> u32 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// 0..1.
    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    /// -1..1.
    fn signed(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }

    /// 0..n.
    fn below(&mut self, n: u32) -> usize {
        (self.next() % n) as usize
    }
}
