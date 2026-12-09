//! A storm's cells (spec 006, the `Cumulonimbus` weather): where they stand, how big they
//! are and how grown, as pure functions of the storm's seed and the game time, moving with
//! the clouds' drift.
//!
//! The cells are placed in a square of `STORM_TILE` (about 120 km) that repeats over the
//! map, in the clouds' frame (the world plus the drift, as the cloud layer's patterns): one
//! cell per slot, each slot in its own ninth of the square, so no two cells crowd. A slot's
//! cell is born, grows over the first fifth of its life, dissolves over the last quarter
//! and gives way to the next one somewhere else in its ninth. A slot the weather no longer
//! asks for (or a storm just begun) fades out (in) over `PRESENCE_SECS`: no cell appears or
//! vanishes at once.
//!
//! A storm set by hand (the manual weather) puts slot 0's cell over the camera, just grown
//! (`Storm::anchor_over`): its rain and lightning can be seen at once, rather than after a
//! search through the 120 km square.

use omsi_content::weather::{CloudKind, Weather};
use omsi_geometry::util::smoothstep;

/// The side of the square the cells repeat over (m): a 23rd of the drift's period, so the
/// storm stays where it is when the drift wraps round.
pub const STORM_TILE: f64 = omsi_render::clouds::DRIFT_PERIOD / 23.0;
/// At most this many cells reach the renderer (nearest first).
pub const MAX_CELLS: usize = 8;
/// The renderer gets the cells within this distance of the camera (m); it hides them in
/// the haze before they reach it, so none pops up at the edge.
pub const NEAR: f64 = omsi_render::STORM_REACH as f64;
/// A slot's cell lives inside a period of this many seconds of game time.
const SLOT_SECS: f64 = 3600.0;
/// How long (s) a slot takes to fade in or out when the storm's cover changes.
const PRESENCE_SECS: f32 = 120.0;
/// The cover rank of a storm whose weather does not say it (a broken one).
const DEFAULT_COVER: u8 = 3;
/// A cell's rain shaft, as the renderer draws it: its radius against the cell's base
/// radius, how far its foot leans downwind per metre of height, the width of its edge (m).
pub const SHAFT_RADIUS: f32 = omsi_render::STORM_SHAFT_RADIUS;
pub const SHAFT_LEAN: f64 = omsi_render::STORM_SHAFT_LEAN as f64;
pub const SHAFT_EDGE: f32 = omsi_render::STORM_SHAFT_EDGE;

/// One storm cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StormCell {
    /// Where its axis stands in the clouds' frame (m, within `0..STORM_TILE`).
    pub centre: [f64; 2],
    /// Radius of its base (m, 3000-6000).
    pub base_radius: f32,
    /// Height of its top above the map's height zero (m, 10 000-12 000; at least 3000 above
    /// the base).
    pub top: f32,
    /// Radius of its anvil (m, 1.5-3 x the base radius).
    pub anvil_radius: f32,
    /// When it is born (s of game time).
    pub born: f64,
    /// How long it lives (s, 1800-3600).
    pub life: f32,
}

impl StormCell {
    /// How grown it is at `time` (0..1): up over the first 20 % of its life, mature, down
    /// over the last 25 %; 0 before and after.
    pub fn strength(&self, time: f64) -> f32 {
        let age = ((time - self.born) / self.life as f64) as f32;
        if !(0.0..=1.0).contains(&age) {
            return 0.0;
        }
        smoothstep(0.0, 0.2, age) * (1.0 - smoothstep(0.75, 1.0, age))
    }

    /// Its rain shaft's radius (m).
    pub fn shaft_radius(&self) -> f32 {
        self.base_radius * SHAFT_RADIUS
    }
}

/// A cell near the camera (see `Storm::cells_near`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NearCell {
    pub cell: StormCell,
    /// Where it stands from the camera (m, world x and y).
    pub offset: [f64; 2],
    pub distance: f64,
    /// How grown it is, faded by its slot's presence (0..1).
    pub strength: f32,
    /// Its slot, and how far the slot is faded in (0..1).
    pub slot: usize,
    pub presence: f32,
}

/// The storm of a `Cumulonimbus` weather.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Storm {
    /// From the weather's identity (see `seed_of`).
    pub seed: u32,
    /// The cover rank (1 FEW .. 4 OVC); 0 when the weather has no storm.
    pub cover: u8,
    /// The weather's cloud base (m): the cells stand from it.
    pub base: f32,
    /// Every slot's cell at the last `advance`.
    pub cells: [StormCell; MAX_CELLS],
    /// How many slots are in use (some may still be fading out).
    pub count: u8,
    /// How far each slot is faded in (0..1).
    presence: [f32; MAX_CELLS],
    /// The game time of the last `advance` (None before the first).
    last: Option<f64>,
    /// Slot 0's cell put over the camera by hand, and the storm (seed) it is for.
    anchor: Option<(u32, StormCell)>,
}

impl Storm {
    /// Go on to game time `time`, `secs` after the last call, with the weather `w`: its
    /// storm's seed and cover, every slot's cell, the slots fading in or out. (The first
    /// call, and one after the clock jumped, finds the storm as it stands, faded in.)
    pub fn advance(&mut self, w: &Weather, time: f64, secs: f32) {
        let jumped = self
            .last
            .is_none_or(|last| !(0.0..=PRESENCE_SECS as f64).contains(&(time - last)));
        self.last = Some(time);
        let seed = seed_of(w);
        if seed != self.seed && !jumped {
            // (another storm: it grows in from nothing)
            self.presence = [0.0; MAX_CELLS];
        }
        self.seed = seed;
        self.cover = cover_of(w);
        self.base = w.clouds.1;
        let wanted = cell_count(seed, self.cover) as usize;
        let step = if jumped {
            1.0
        } else {
            (secs / PRESENCE_SECS).max(0.0)
        };
        let mut count = 0;
        for (slot, p) in self.presence.iter_mut().enumerate() {
            let target = if slot < wanted { 1.0 } else { 0.0 };
            *p = if *p < target {
                (*p + step).min(target)
            } else {
                (*p - step).max(target)
            };
            if *p > 0.0 {
                count = slot + 1;
                self.cells[slot] = cell(seed, slot, time, self.base);
            }
        }
        self.count = count as u8;
        self.keep_anchor();
    }

    /// Put slot 0's cell over the camera (world position, m) at game time `time`, just grown,
    /// for the rest of its life: it then grows old and dissolves where it stands, drifting
    /// with the clouds, and the slot's next cell is born elsewhere as any other. `drift` is
    /// the clouds' drift. Nothing for a weather without a storm.
    pub fn anchor_over(&mut self, time: f64, camera: [f64; 2], drift: [f64; 2]) {
        if self.cover == 0 {
            return;
        }
        let d = drift_metres(drift);
        let mut c = cell(self.seed, 0, time, self.base);
        c.centre = [
            (camera[0] + d[0]).rem_euclid(STORM_TILE),
            (camera[1] + d[1]).rem_euclid(STORM_TILE),
        ];
        // (grown at once: the end of its first fifth)
        c.born = time - 0.2 * c.life as f64;
        self.anchor = Some((self.seed, c));
        self.keep_anchor();
    }

    /// Whether this storm's slot 0 has been put over the camera (`anchor_over`).
    pub fn is_anchored(&self) -> bool {
        self.anchor.is_some_and(|(seed, _)| seed == self.seed)
    }

    /// Slot 0's cell while the cell put over the camera has not given way: the slot's own
    /// cells born before it ended are left out, so none pops up when it is gone.
    fn keep_anchor(&mut self) {
        let Some((seed, a)) = self.anchor else {
            return;
        };
        if seed != self.seed {
            self.anchor = None;
        } else if self.count > 0 && self.cells[0].born < a.born + a.life as f64 {
            self.cells[0] = a;
        }
    }

    /// The cells within `reach` of the camera (world position, m), nearest first, into
    /// `out`; how many. `drift` is the clouds' drift (`Lighting::cloud_offset`'s units).
    pub fn cells_near(
        &self,
        time: f64,
        camera: [f64; 2],
        drift: [f64; 2],
        reach: f64,
        out: &mut [NearCell; MAX_CELLS],
    ) -> usize {
        let d = drift_metres(drift);
        let q = [camera[0] + d[0], camera[1] + d[1]];
        let wrap = |v: f64| (v + STORM_TILE * 0.5).rem_euclid(STORM_TILE) - STORM_TILE * 0.5;
        let mut n = 0;
        for slot in 0..self.count as usize {
            let cell = self.cells[slot];
            let offset = [wrap(cell.centre[0] - q[0]), wrap(cell.centre[1] - q[1])];
            let distance = offset[0].hypot(offset[1]);
            let presence = self.presence[slot];
            let strength = cell.strength(time) * presence;
            if distance > reach || strength <= 0.0 {
                continue;
            }
            // (insertion by distance: at most eight)
            let near = NearCell {
                cell,
                offset,
                distance,
                strength,
                slot,
                presence,
            };
            let mut at = n.min(MAX_CELLS - 1);
            if n == MAX_CELLS && out[at].distance <= distance {
                continue;
            }
            while at > 0 && out[at - 1].distance > distance {
                out[at] = out[at - 1];
                at -= 1;
            }
            out[at] = near;
            n = (n + 1).min(MAX_CELLS);
        }
        n
    }

    /// How much of its weather's precipitation falls at the camera (world position, m) at
    /// `time` (0..1): the most any cell's rain shaft gives there (`shaft_rain`), by how grown
    /// the cell is. The shafts' feet stand `SHAFT_LEAN` x the cloud base along `downwind` (a
    /// unit vector, zero in no wind) from under their cells.
    pub fn precip_share(
        &self,
        time: f64,
        camera: [f64; 2],
        drift: [f64; 2],
        downwind: [f64; 2],
    ) -> f32 {
        let mut near = [NearCell::default(); MAX_CELLS];
        let n = self.cells_near(time, camera, drift, NEAR, &mut near);
        let lean = self.base as f64 * SHAFT_LEAN;
        near[..n]
            .iter()
            .map(|c| {
                let off = [
                    c.offset[0] + downwind[0] * lean,
                    c.offset[1] + downwind[1] * lean,
                ];
                shaft_rain(c.cell.shaft_radius(), off[0].hypot(off[1]) as f32) * c.strength
            })
            .fold(0.0, f32::max)
    }
}

/// How much of the rain of a shaft of radius `radius` falls `distance` m from its axis
/// (0..1): all of it in the core, none beyond the edge, smoothly between over the outer
/// quarter of the radius but no less than `SHAFT_EDGE` (all of a narrow shaft).
pub fn shaft_rain(radius: f32, distance: f32) -> f32 {
    let edge = (radius * 0.25).max(SHAFT_EDGE).min(radius);
    1.0 - smoothstep(radius - edge, radius, distance)
}

/// The clouds' drift in metres: `Lighting::cloud_offset` counts it in units of 2500 m.
pub fn drift_metres(drift: [f64; 2]) -> [f64; 2] {
    [drift[0] * 2500.0, drift[1] * 2500.0]
}

/// The storm's cover rank of a weather: its METAR's (or the weather model's), a broken one
/// when it does not say; 0 when the weather is no storm.
pub fn cover_of(w: &Weather) -> u8 {
    if w.cloud_kind() == CloudKind::Cumulonimbus {
        w.storm_cover.unwrap_or(DEFAULT_COVER).clamp(1, 4)
    } else {
        0
    }
}

/// The seed of a weather's storm: from its identity (its file, else its name), so the same
/// weather shows the same storm every session.
pub fn seed_of(w: &Weather) -> u32 {
    let id = w.path.to_string_lossy();
    let id = if id.is_empty() { &w.name[..] } else { &id[..] };
    // (FNV-1a)
    id.bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    })
}

/// How many cells a storm of cover rank `cover` has in the square: FEW 1, SCT 2-3, BKN 4-5,
/// OVC 5-6.
pub fn cell_count(seed: u32, cover: u8) -> u8 {
    let more = (hash(seed, 0x51, 0) > 0.5) as u8;
    match cover {
        0 => 0,
        1 => 1,
        2 => 2 + more,
        3 => 4 + more,
        _ => 5 + more,
    }
}

/// The cell of `slot` at game time `time`, under a cloud base of `base` m.
pub fn cell(seed: u32, slot: usize, time: f64, base: f32) -> StormCell {
    let s = slot as u32;
    // (the slots are out of step with each other)
    let phase = hash(seed, s, 0x7a) as f64 * SLOT_SECS;
    let generation = ((time - phase) / SLOT_SECS).floor();
    let g = generation as i64 as u32;
    let h = |k: u32| hash(seed ^ g.wrapping_mul(0x9E37_79B9), s, k);
    // the slot's ninth of the square (every slot its own), the cell somewhere inside it
    let start = (seed % 9) as usize;
    let stride = [1, 2, 4, 5, 7, 8][(seed / 9 % 6) as usize];
    let ninth = (start + slot * stride) % 9;
    let side = STORM_TILE / 3.0;
    let at = |i: usize, k: u32| (i as f64 + 0.1 + 0.8 * h(k) as f64) * side;
    let centre = [at(ninth % 3, 1), at(ninth / 3, 2)];
    let base_radius = 3000.0 + 3000.0 * h(3);
    let life = 1800.0 + 1800.0 * h(4);
    StormCell {
        centre,
        base_radius,
        top: (10_000.0 + 2000.0 * h(5)).max(base + 3000.0),
        anvil_radius: base_radius * (1.5 + 1.5 * h(6)),
        born: generation * SLOT_SECS + phase + h(7) as f64 * (SLOT_SECS - life as f64),
        life,
    }
}

/// The game's continuous time in seconds: days since year 1 (with the leap years) and the
/// time of day, so the storm goes on over midnight and the new year.
pub fn storm_time(year: i32, day_of_year: i32, time: f64) -> f64 {
    let y = (year - 1) as i64;
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
    (days + day_of_year as i64) as f64 * 86_400.0 + time
}

/// A number 0..1 from a seed and two keys.
pub(crate) fn hash(seed: u32, a: u32, b: u32) -> f32 {
    let mut x =
        seed.wrapping_mul(0x9E37_79B9) ^ a.wrapping_mul(0x85EB_CA6B) ^ b.wrapping_mul(0xC2B2_AE35);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0xFF_FFFF) as f32 / 16_777_216.0
}
