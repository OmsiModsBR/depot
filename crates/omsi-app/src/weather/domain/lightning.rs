//! A storm's lightning (spec 006, FR-013): when and where its cells flash, as pure functions
//! of the storm's seed and the game time, as the cells themselves are (`storm.rs`).
//!
//! Each slot's cell has its own rate, 2.5-5.5 flashes a minute once grown; the game time is cut
//! into windows of `WINDOW` seconds, and in each a cell flashes once or not at all, by a draw
//! from its seed, the slot and the window (the windows short enough that two flashes in one
//! hardly ever happen in nature at these rates). A cell flashes only while it is at least
//! half grown. A flash lasts 0.1-0.5 s and flickers one to three times (the return strokes
//! down one channel); about a third go to the ground, the rest stay inside the cloud.

use super::storm::{hash, NearCell, Storm, StormCell, MAX_CELLS, NEAR};

/// The game time is cut into windows of this many seconds; a cell flashes at most once in
/// each.
pub const WINDOW: f64 = 4.0;
/// A cell flashes only while it is at least this grown (FR-013: none while it grows or
/// dissolves).
pub const MIN_STRENGTH: f32 = 0.5;
/// The longest a flash lasts (s).
pub const LONGEST: f32 = 0.5;
/// The share of flashes that go to the ground.
const TO_GROUND: f32 = 0.35;
/// How long one stroke's light takes to fall by a factor of e (s).
const STROKE_DECAY: f32 = 0.045;

/// Where a flash is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlashKind {
    /// Inside the cloud: the cell glows from within.
    #[default]
    InCloud,
    /// A bolt from the cell's base to the ground.
    ToGround,
}

/// One flash of a storm's cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flash {
    /// The slot of the cell it is in.
    pub slot: usize,
    pub kind: FlashKind,
    /// Where it is from the cell's axis (m, x and y) and its height above the map's height
    /// zero (m): in the cloud for `InCloud`, the ground's zero for `ToGround`.
    pub offset: [f64; 2],
    pub height: f32,
    /// When it begins (s of game time).
    pub start: f64,
    /// How long it lasts (s, 0.1-0.5).
    pub length: f32,
    /// How many strokes flicker in it (1-3).
    pub strokes: u8,
    /// How bright it is (0..1: the cell's strength when it flashed).
    pub strength: f32,
    /// Its own number, which the renderer draws its bolt's shape from.
    pub seed: u32,
}

impl Flash {
    /// How bright it is at `time` (0..1 of its peak): each stroke a sudden peak that dies
    /// away within a few hundredths of a second, the later strokes a little weaker, the
    /// last of the light gone at the flash's end; 0 before and after.
    pub fn brightness(&self, time: f64) -> f32 {
        let u = (time - self.start) as f32;
        if !(0.0..self.length).contains(&u) {
            return 0.0;
        }
        let n = self.strokes.max(1);
        let mut b: f32 = 0.0;
        for k in 0..n {
            let at = self.length * 0.8 * k as f32 / n as f32;
            if u >= at {
                b = b.max((-(u - at) / STROKE_DECAY).exp() * (1.0 - 0.2 * k as f32));
            }
        }
        let tail = ((self.length - u) / (0.2 * self.length)).clamp(0.0, 1.0);
        b * tail
    }

    /// Whether it is lit at `time`.
    pub fn lit(&self, time: f64) -> bool {
        self.brightness(time) > 0.0
    }
}

/// The flash cell `cell` of slot `slot`, standing on a cloud base `base` m high, makes in
/// window `window` (`time / WINDOW`, floored), if any; `presence` is how far its slot is faded
/// in. Pure: the same storm gives the same flashes.
pub fn flash_in(
    seed: u32,
    slot: usize,
    cell: &StormCell,
    base: f32,
    presence: f32,
    window: i64,
) -> Option<Flash> {
    let w = window as u64;
    let key =
        seed ^ (w as u32).wrapping_mul(0x9E37_79B9) ^ ((w >> 32) as u32).wrapping_mul(0x85EB_CA6B);
    let h = |k: u32| hash(key, slot as u32, k);
    // (the cell's own rate, 2.5-5.5 a minute - inside 2-6 over an hour's chance - from its
    // slot's generation: its birth)
    let rate = 2.5 + 3.0 * hash(seed ^ cell.born.to_bits() as u32, slot as u32, 0x31);
    if h(1) >= rate / 60.0 * WINDOW as f32 {
        return None;
    }
    let start = window as f64 * WINDOW + h(2) as f64 * (WINDOW - LONGEST as f64);
    let strength = cell.strength(start) * presence;
    if strength < MIN_STRENGTH {
        return None;
    }
    let kind = if h(3) < TO_GROUND {
        FlashKind::ToGround
    } else {
        FlashKind::InCloud
    };
    let angle = h(4) * std::f32::consts::TAU;
    let (reach, height) = match kind {
        // (inside the column, a third to two thirds of the way up)
        FlashKind::InCloud => (
            cell.base_radius * 0.5 * h(5).sqrt(),
            base + (cell.top - base).max(0.0) * (0.3 + 0.35 * h(6)),
        ),
        // (under the base, where the rain falls)
        FlashKind::ToGround => (cell.shaft_radius() * 0.8 * h(5).sqrt(), 0.0),
    };
    Some(Flash {
        slot,
        kind,
        offset: [(angle.cos() * reach) as f64, (angle.sin() * reach) as f64],
        height,
        start,
        length: 0.1 + 0.4 * h(7),
        strokes: 1 + (h(8) * 3.0).min(2.0) as u8,
        strength,
        seed: (h(9) * 16_777_216.0) as u32,
    })
}

/// A flash lit now, with where its cell stands (`Storm::flash_now`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LitFlash {
    pub flash: Flash,
    /// Where it is from the camera (m, world x and y).
    pub offset: [f64; 2],
    pub distance: f64,
    /// How bright it is now (0..1: its brightness by its strength).
    pub level: f32,
}

impl Storm {
    /// Each flash of the cells near the camera (as `cells_near` takes them) that began in
    /// the windows `windows`, with its cell.
    fn flashes_in(
        &self,
        near: &[NearCell],
        windows: std::ops::RangeInclusive<i64>,
        mut each: impl FnMut(&NearCell, Flash),
    ) {
        for c in near {
            for w in windows.clone() {
                if let Some(f) = flash_in(self.seed, c.slot, &c.cell, self.base, c.presence, w) {
                    each(c, f);
                }
            }
        }
    }

    /// The flash lit at `time` that lights the camera (world position, m) the most, of the
    /// cells within `NEAR`: `drift` is the clouds' drift. None when no cell flashes now.
    pub fn flash_now(&self, time: f64, camera: [f64; 2], drift: [f64; 2]) -> Option<LitFlash> {
        let mut near = [NearCell::default(); MAX_CELLS];
        let n = self.cells_near(time, camera, drift, NEAR, &mut near);
        let now = (time / WINDOW).floor() as i64;
        let mut best: Option<(f64, LitFlash)> = None;
        // (a flash lasts at most `LONGEST`, under a window: it began in this one or the last)
        self.flashes_in(&near[..n], now - 1..=now, |c, f| {
            let level = f.brightness(time) * f.strength;
            if level <= 0.0 {
                return;
            }
            let offset = [c.offset[0] + f.offset[0], c.offset[1] + f.offset[1]];
            let distance = offset[0].hypot(offset[1]).hypot(f.height as f64);
            // (what lights the camera: the level over the distance squared)
            let light = level as f64 / distance.max(300.0).powi(2);
            if best.is_none_or(|(b, _)| light > b) {
                best = Some((
                    light,
                    LitFlash {
                        flash: f,
                        offset,
                        distance,
                        level,
                    },
                ));
            }
        });
        best.map(|(_, f)| f)
    }

    /// Each flash the cells near the camera (world position, m) began from `from` to `to`
    /// (s of game time).
    pub fn flashes_between(
        &self,
        from: f64,
        to: f64,
        camera: [f64; 2],
        drift: [f64; 2],
        mut each: impl FnMut(Flash),
    ) {
        let mut near = [NearCell::default(); MAX_CELLS];
        let n = self.cells_near(to, camera, drift, NEAR, &mut near);
        let windows = (from / WINDOW).floor() as i64..=(to / WINDOW).floor() as i64;
        self.flashes_in(&near[..n], windows, |_, f| {
            if f.start >= from && f.start < to {
                each(f);
            }
        });
    }
}
