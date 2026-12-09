//! A storm's thunder (spec 006, FR-015, FR-016): each flash heard after its distance over the
//! speed of sound, quieter and duller the farther it was, a crack within a kilometre and a
//! rumble beyond. The flashes are the storm's own (`lightning.rs`), so the thunder is as
//! deterministic as they are; what is still to be heard waits in a small fixed ring.

use super::lightning::{Flash, FlashKind};
use super::storm::{NearCell, Storm, MAX_CELLS, NEAR};

/// The speed of sound in air (m/s).
pub const SOUND_SPEED: f64 = 343.0;
/// Within this distance (m) a flash is heard as a crack, beyond it as a rumble.
pub const CRACK_WITHIN: f32 = 1000.0;
/// At most this many thunders wait to be heard; a new one takes the oldest one's place.
pub const QUEUE: usize = 16;
/// The longest the game time may move on in one frame for the flashes between to be heard
/// (s): a longer step is a jump of the clock (a time skip, a loaded situation), whose flashes
/// and waiting thunders are left out.
const LONGEST_STEP: f64 = 5.0;

/// One thunder to be heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thunder {
    /// When it reaches the camera (s of game time).
    pub due: f64,
    /// How far its flash was (m).
    pub distance: f32,
    /// How strong its flash was (0..1: the cell's strength when it flashed).
    pub strength: f32,
    /// A bolt to the ground (else a flash inside the cloud, heard softer).
    pub to_ground: bool,
    /// Its flash's own number, which picks the recording.
    pub seed: u32,
}

impl Thunder {
    /// The thunder of `flash`, which stood `offset` m from a camera `camera_z` m above the
    /// map's height zero (world x and y). A bolt is heard from the nearest point of its
    /// channel, which runs straight up from where it struck to the cloud's base `base` m high;
    /// a flash inside the cloud from where it is.
    pub fn of(flash: &Flash, offset: [f64; 2], camera_z: f64, base: f32) -> Self {
        let across = offset[0].hypot(offset[1]);
        let up = match flash.kind {
            FlashKind::ToGround => {
                let channel = 0.0..=(base as f64).max(0.0);
                camera_z - camera_z.clamp(*channel.start(), *channel.end())
            }
            FlashKind::InCloud => flash.height as f64 - camera_z,
        };
        let distance = across.hypot(up).max(1.0);
        Self {
            due: flash.start + distance / SOUND_SPEED,
            distance: distance as f32,
            strength: flash.strength,
            to_ground: flash.kind == FlashKind::ToGround,
            seed: flash.seed,
        }
    }

    /// Whether it is heard as a crack (near) rather than a rumble.
    pub fn is_crack(&self) -> bool {
        self.distance < CRACK_WITHIN
    }

    /// How loud it is (0..1): full within a kilometre and a half, then falling as the
    /// pressure does, with the distance; a flash inside the cloud softer than a bolt.
    pub fn gain(&self) -> f32 {
        let fall = (1500.0 / self.distance.max(1.0)).min(1.0);
        let kind = if self.to_ground { 1.0 } else { 0.6 };
        self.strength.clamp(0.0, 1.0) * fall * kind
    }

    /// The cut-off (Hz) of the low-pass it is heard through: the air takes the high tones out
    /// of a far thunder (12 kHz at a kilometre, 800 Hz at fifteen, never under 200).
    pub fn lowpass_hz(&self) -> f32 {
        (12_000_000.0 / self.distance.max(1.0)).clamp(200.0, 12_000.0)
    }
}

/// The thunders still to be heard, in the order they are due, and how far the game time has
/// been listened through.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThunderQueue {
    waiting: [Option<Thunder>; QUEUE],
    /// The game time up to which the flashes have been taken in (None: from now on).
    heard_to: Option<f64>,
}

impl ThunderQueue {
    /// Take in the flashes of `storm` begun since the last call, up to game time `time`, for a
    /// camera at `camera` (world position, m); `drift` is the clouds' drift. Not `audible`
    /// (no sound, the clouds off) nothing is taken in and what waits is dropped; nor after a
    /// jump of the clock.
    pub fn listen(
        &mut self,
        storm: &Storm,
        time: f64,
        camera: [f64; 3],
        drift: [f64; 2],
        audible: bool,
    ) {
        let from = self.heard_to.replace(time);
        let step = from.map(|f| time - f);
        let steady = step.is_some_and(|s| (0.0..=LONGEST_STEP).contains(&s));
        let Some(from) = from.filter(|_| audible && steady) else {
            self.clear();
            return;
        };
        let mut near = [NearCell::default(); MAX_CELLS];
        let n = storm.cells_near(time, [camera[0], camera[1]], drift, NEAR, &mut near);
        for c in &near[..n] {
            storm.flashes_of(c, from, time, |f, offset| {
                self.push(Thunder::of(&f, offset, camera[2], storm.base))
            });
        }
    }

    /// Add `t`; full, the oldest waiting one is dropped for it.
    pub fn push(&mut self, t: Thunder) {
        let slot = match self.waiting.iter().position(Option::is_none) {
            Some(free) => free,
            None => self
                .waiting
                .iter()
                .enumerate()
                .min_by(|a, b| due_of(a.1).total_cmp(&due_of(b.1)))
                .map_or(0, |(i, _)| i),
        };
        self.waiting[slot] = Some(t);
    }

    /// Each thunder due by game time `time`, soonest first; they leave the queue.
    pub fn take_due(&mut self, time: f64, mut each: impl FnMut(Thunder)) {
        while let Some(i) = self
            .waiting
            .iter()
            .enumerate()
            .filter(|(_, t)| t.is_some_and(|t| t.due <= time))
            .min_by(|a, b| due_of(a.1).total_cmp(&due_of(b.1)))
            .map(|(i, _)| i)
        {
            if let Some(t) = self.waiting[i].take() {
                each(t);
            }
        }
    }

    /// Drop every waiting thunder.
    pub fn clear(&mut self) {
        self.waiting = [None; QUEUE];
    }
}

/// When a slot's thunder is due (an empty slot never).
fn due_of(t: &Option<Thunder>) -> f64 {
    t.map_or(f64::INFINITY, |t| t.due)
}
