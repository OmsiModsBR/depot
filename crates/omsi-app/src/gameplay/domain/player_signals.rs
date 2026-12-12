//! How the AI drivers read the signals of the player's vehicle: the indicator before a lane
//! change or a turn, and a flash of the high beam. The rules and their numbers are here; the
//! procedures on the traffic are in `implementation/player_signals.rs`.
//!
//! - **Indicator, lane change**: a driver on the lane the player indicates towards, behind
//!   the player's middle, falls back and keeps a following distance to the player as if it
//!   were ahead in his own lane already (braking gently, [`LANE_COURTESY_DECEL`]). One level
//!   with the player's front half, or too fast to fall back gently, drives on.
//! - **Indicator, junction without lights**: a driver who is not in the junction yet and can
//!   still stop gently lets the player, waiting or creeping close to it with the indicator
//!   on, go first.
//! - Both are a courtesy with an end: the drivers hold back for [`COURTESY_MAX`] seconds in
//!   all per indication, then drive on until the indicator has been off.
//! - **Flash from behind**: the driver ahead of the player on the same lane moves over to a
//!   lane beside when one is free, and drives faster for a while when not.
//! - **Flash at a driver who waits for the player** (at a junction, at a merge, behind the
//!   room it left for a lane change): the driver takes it as "go ahead" and goes, while the
//!   player stands or creeps. Only drivers who hold back for the player when it flashes are
//!   meant ([`PlayerSignals::held`]), ahead of it and within [`WAVE_REACH`] m.

use super::traffic::{Meeting, WayUser};
use hashbrown::{HashMap, HashSet};
use omsi_sim::traffic::{AiState, Crossing};

/// Seconds an indicator has to be on before the drivers act on it.
pub const SIGNAL_NOTICE: f32 = 0.5;
/// Seconds an indicator read from the lamps counts as still on (they are dark half the time).
pub const SIGNAL_DARK: f32 = 1.0;
/// Seconds the drivers hold back for one indication, counted while somebody does.
pub const COURTESY_MAX: f32 = 12.0;
/// How far behind the player a driver on the lane beside begins to make room (m, from the
/// player's rear to the driver's front).
pub const LANE_COURTESY_REACH: f32 = 60.0;
/// The hardest a driver brakes to make room for a lane change (m/s²).
pub const LANE_COURTESY_DECEL: f32 = 2.5;
/// Up to this speed (m/s) the player counts as waiting at a junction for somebody to let it go.
pub const TURN_COURTESY_SPEED: f32 = 4.0;
/// ... and from this close to the place where the ways meet (m, from its front).
pub const TURN_COURTESY_NEAR: f32 = 20.0;
/// The high beam on for at most this long (s) and off again is a flash; longer is the high
/// beam switched on.
pub const FLASH_MAX_ON: f32 = 1.5;
/// A flash reaches the driver ahead on the player's lane up to this far (m, from the
/// player's front to that car's rear).
pub const FLASH_REACH: f32 = 60.0;
/// Seconds the driver ahead looks for room on a lane beside after a flash.
pub const FLASH_MOVE_OVER_SECS: f32 = 6.0;
/// Seconds the driver ahead drives faster after a flash, and by how much (of the speed he
/// likes to drive at).
pub const FLASH_HURRY_SECS: f32 = 12.0;
pub const FLASH_HURRY: f32 = 1.2;
/// A flash tells the drivers waiting within this distance ahead of the player to go (m) ...
pub const WAVE_REACH: f64 = 50.0;
/// ... for this long (s), while the player is no faster than this (m/s): one who flashes and
/// drives on at speed is not waited for, but not driven in front of either.
pub const WAVE_SECS: f32 = 8.0;
pub const WAVE_MAX_SPEED: f32 = 3.0;

/// Tells a flash of the high beam from the high beam switched on: [`FlashWatch::step`]
/// is true in the frame the lamp goes dark again after at most [`FLASH_MAX_ON`] seconds.
#[derive(Debug, Clone, Copy, Default)]
pub struct FlashWatch {
    /// Seconds the lamp has been on (0 while dark).
    on_for: f32,
}

impl FlashWatch {
    /// One frame of `dt` seconds with the lamp `on` or dark; whether a flash just ended.
    pub fn step(&mut self, on: bool, dt: f32) -> bool {
        if on {
            self.on_for += dt.max(1e-4);
            return false;
        }
        let flash = self.on_for > 0.0 && self.on_for <= FLASH_MAX_ON;
        self.on_for = 0.0;
        flash
    }
}

/// One side's indicator as the drivers have seen it.
#[derive(Debug, Clone, Copy)]
pub struct SideSignal {
    /// Seconds since it was last lit.
    pub age: f32,
    /// Seconds it has been on (through the dark halves of the lamps' cycle).
    pub held: f32,
    /// Seconds drivers have held back for this indication, for a lane change and at a
    /// junction.
    pub spent: f32,
}

impl Default for SideSignal {
    fn default() -> SideSignal {
        SideSignal {
            age: f32::MAX,
            held: 0.0,
            spent: 0.0,
        }
    }
}

impl SideSignal {
    /// One frame: `lit` the indicator shows this side now, `used` a driver held back for it
    /// in the frame before.
    pub fn step(&mut self, lit: bool, used: bool, dt: f32) {
        self.age = if lit { 0.0 } else { self.age + dt };
        if self.age < SIGNAL_DARK {
            self.held += dt;
            if used {
                self.spent += dt;
            }
        } else {
            self.held = 0.0;
            self.spent = 0.0;
        }
    }

    /// The drivers act on it: on long enough to be noticed, and not used up.
    pub fn asks(&self) -> bool {
        self.age < SIGNAL_DARK && self.held >= SIGNAL_NOTICE && self.spent < COURTESY_MAX
    }
}

/// A side of a vehicle: the one its indicator shows, the one it moves over to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Left, Side::Right];

    /// The side an indicator state shows (`Traffic::player_blinker`: 1 left, 2 right;
    /// anything else, off or the hazard lights, shows no side).
    pub fn of_blinker(blinker: u8) -> Option<Side> {
        match blinker {
            1 => Some(Side::Left),
            2 => Some(Side::Right),
            _ => None,
        }
    }
}

/// The lane change the player indicates: from the lane it is on to the one beside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaneWish {
    pub from: usize,
    pub to: usize,
    /// Where the player's middle is along `to` (m).
    pub s_to: f32,
    pub side: Side,
    /// Half the player's length (m) and its speed (m/s).
    pub half_len: f32,
    pub speed: f32,
}

/// What a flash made of one AI driver.
#[derive(Debug, Clone, Copy, Default)]
pub struct Flashed {
    /// Until this time it looks for room on a lane beside to let the player by.
    pub move_over_until: f32,
    /// Until this time it drives faster (`FLASH_HURRY`).
    pub hurry_until: f32,
    /// Until this time it does not wait for the player (it was waved on).
    pub waved_until: f32,
}

impl Flashed {
    /// Nothing of it is left at `now`.
    pub fn over(&self, now: f32) -> bool {
        now >= self.move_over_until && now >= self.waved_until && now >= self.hurry_until
    }
}

/// The player's signals as the traffic keeps them from frame to frame.
#[derive(Debug, Clone, Default)]
pub struct PlayerSignals {
    /// The player's high beam is lit, set before each `Traffic::tick`.
    pub high_beam: bool,
    pub flash: FlashWatch,
    /// Flashes seen so far (the tests check that a flash was read as one).
    pub flashes: u32,
    /// The left and the right indicator (as `Side::BOTH`).
    pub sides: [SideSignal; 2],
    /// The lane change the player asks for, as of this tick.
    pub lane_wish: Option<LaneWish>,
    /// The player waits at a junction with the indicator on, as of this tick.
    pub asks_way: bool,
    /// A driver held back for the indicator in this tick: for a lane change, at a junction.
    pub used: bool,
    /// The cars that hold back for the player's own vehicle: at a junction, at a merge,
    /// behind the room for its lane change, for its bus leaving a stop. `holding` fills
    /// while the cars plan in this tick; `held` is the tick before, whole. A flash waves
    /// those on, and nobody else. (Two sets swapped each tick: neither is built anew.)
    pub holding: HashSet<u64>,
    pub held: HashSet<u64>,
    /// The drivers a flash was meant for, by car id.
    pub cars: HashMap<u64, Flashed>,
}

impl PlayerSignals {
    /// Was car `id` waved on, and is the wave still good at `now`?
    pub fn waved(&self, id: u64, now: f32) -> bool {
        self.cars.get(&id).is_some_and(|f| now < f.waved_until)
    }

    /// The factor on the speed car `id` likes to drive at, at `now`: `FLASH_HURRY` while it
    /// hurries for a flash from behind, 1 otherwise.
    pub fn hurry(&self, id: u64, now: f32) -> f32 {
        if self.cars.get(&id).is_some_and(|f| now < f.hurry_until) {
            FLASH_HURRY
        } else {
            1.0
        }
    }
}

/// The room a driver makes for the player's lane change: what he follows, as if the player
/// were ahead in his own lane. `along` is the distance from the driver's origin to the
/// player's middle along the lane the player moves to, `front` from his origin to his front
/// bumper, `speed` his speed. None for a driver level with the player's front half or ahead
/// (he drives on), out of reach behind, or too fast to fall back with gentle braking.
pub fn lane_courtesy_gap(along: f32, front: f32, speed: f32, wish: &LaneWish) -> Option<f32> {
    if along - front <= 0.0 {
        return None;
    }
    let gap = (along - wish.half_len - front).max(0.0);
    if gap > LANE_COURTESY_REACH {
        return None;
    }
    let closing = (speed - wish.speed).max(0.0);
    // (alongside the player's rear half there is no gap yet: he falls back unless he is
    // passing at more than walking pace)
    (closing * closing / (2.0 * LANE_COURTESY_DECEL) <= gap + 1.0).then_some(gap)
}

/// May car `me` (its rear `rear` and front `front` metres from its origin, at `speed`) move
/// over to a lane where a vehicle the AI does not drive is, `ahead` metres further along
/// (negative: behind), `half_len` long each way and moving at `their_speed`? The rule the
/// cars keep among themselves (`Traffic::can_merge`): room ahead that grows with the speed
/// it closes at, and behind room for the other to keep its time gap and brake gently.
pub fn merge_clear_of(
    ahead: f32,
    half_len: f32,
    their_speed: f32,
    front: f32,
    rear: f32,
    speed: f32,
) -> bool {
    if ahead >= 0.0 {
        let gap = ahead - half_len - front;
        gap > 2.0 + (speed - their_speed).max(0.0) * 1.5
    } else {
        let gap = -ahead - half_len - rear;
        gap > 2.0 + their_speed * 0.8 + (their_speed - speed).max(0.0).powi(2) / 4.0
    }
}

/// From how far before a meeting place (m, from its front) a car weighs a vehicle the AI does
/// not drive: 25 m, and its stopping distance from the speed it has more (so that a place
/// weighed once stays weighed while the car brakes for it). With 25 m
/// alone a car coming at 35 km/h and more had claimed its way through before it ever looked
/// at the player's bus, and could not stop gently any more once it did: it gave way only
/// when it came slowly.
pub fn weigh_reach(st: &AiState) -> f32 {
    (st.speed * st.speed / (2.0 * st.decel.max(0.5)) + 25.0).clamp(25.0, 70.0)
}

/// Does car `st` let the player's vehicle `u` go first at the meeting place `c` of its
/// junction lane (`at`), out of courtesy (the arguments as for `way_user_verdict`)? Only a
/// car that has not decided to go yet, near enough to weigh it (`weigh_reach`), for a
/// vehicle that asks (`WayUser::courtesy`), is not through and has its front within
/// `TURN_COURTESY_NEAR` m of the meeting place.
pub fn turn_courtesy(st: &AiState, u: &WayUser, dm: f32, c: &Crossing, at: &Meeting) -> bool {
    if !u.courtesy || at.inside || at.decided || at.prio {
        return false;
    }
    let dj = dm + c.other_at;
    if dj + c.other_after < -u.half_len - 0.3 || at.point - c.before - st.front > weigh_reach(st) {
        return false;
    }
    dj - c.other_before - u.half_len < TURN_COURTESY_NEAR
}
