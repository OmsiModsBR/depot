//! The Cargo page: weights the developer puts in the player's vehicle to see how it reacts
//! (a full bus, a crowd at the back, one heavy crate in the aisle) without a loaded line.
//!
//! A weight is a [`Mark`]: a mass in kg at a place of the cabin, in the cabin's frame (the
//! front section's, the vehicle unfolded straight; x right, y forward, z up, metres). A mark
//! sits on a passenger place of the cabin (a `[passpos]`) or is *free*: anywhere inside the
//! vehicle. The game hands the marks to the same place the people aboard are weighed
//! (`omsi_sim::people::payload_by_section`), so a mark behind an articulation joint weighs
//! on the rear section, and the physics treats it as it treats a person of that mass: the
//! mass, the centre of gravity and the inertia of each section (`Engine::Depot` only, see
//! [`CargoState::NotDepot`]).
//!
//! Nothing here is written to a vehicle file or to a save: the marks live in the tools'
//! state and are gone with the run (or with the vehicle, see [`SimCargo::vehicle_is`]).

use glam::{Vec2, Vec3};
use std::sync::Arc;

/// The weight of a new mark, in kg (a person).
pub const CARGO_KG_DEFAULT: f32 = 80.0;
/// The most a mark weighs, kg.
pub const CARGO_KG_MOST: f32 = 5000.0;
/// What the weight's +/- buttons change it by, kg.
pub const CARGO_KG_STEP: f32 = 10.0;
/// The most marks there are at once (a bi-articulated bus has about 250 places).
pub const CARGO_MARKS_MOST: usize = 512;
/// How far outside the outermost places and path points of the cabin a free mark may be
/// put, m: the walls are not known to the tools, the cabin is what they have of the inside.
pub const FREE_MARGIN_M: f32 = 0.35;

/// A passenger place of the cabin as the plan shows it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanSeat {
    /// Its place in the cabin's list.
    pub index: usize,
    /// Where a person's mass is centred on it: the place's point and the person's own
    /// centre of mass above it.
    pub at: Vec3,
    /// A seat (the person sits); otherwise a standing place.
    pub seated: bool,
}

/// The cabin as the Cargo page needs it: its places, the joints between its sections, and
/// the box a free mark may be put in.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub seats: Vec<PlanSeat>,
    /// The y of the joint in front of each section behind the first, front to back.
    pub joints: Vec<f32>,
    /// The corners of the box a free mark may be in (x, y, z of its centre of mass).
    pub min: Vec3,
    pub max: Vec3,
    /// Where the floor of the cabin is (the lowest of its standing places), m.
    pub floor: f32,
    /// How far above the floor a free mark's mass is centred, m (as a person standing: the
    /// game says where that is, as it does for the places).
    pub free_height: f32,
}

impl Default for Plan {
    /// No cabin: a box with nothing in it.
    fn default() -> Plan {
        Plan {
            seats: Vec::new(),
            joints: Vec::new(),
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
            floor: 0.0,
            free_height: 0.0,
        }
    }
}

impl Plan {
    /// The plan of a cabin from its places (each one's point, where the game centres the
    /// mass of a person kept on it, and whether the person sits), the cabin's path points,
    /// the joints, and how far above the floor the game centres a person standing
    /// (`free_height`). The tools keep no measure of a person of their own: the people's
    /// weighing has it.
    pub fn of(
        places: impl IntoIterator<Item = (Vec3, Vec3, bool)>,
        path: impl IntoIterator<Item = Vec3>,
        joints: Vec<f32>,
        free_height: f32,
    ) -> Plan {
        let mut seats = Vec::new();
        let mut floor = f32::INFINITY;
        let (mut min, mut max) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let mut grow = |p: Vec3| {
            if p.is_finite() {
                min = min.min(p);
                max = max.max(p);
            }
        };
        for (index, (pos, at, seated)) in places.into_iter().enumerate() {
            if !pos.is_finite() || !at.is_finite() {
                continue;
            }
            if !seated {
                floor = floor.min(pos.z);
            }
            grow(at);
            seats.push(PlanSeat { index, at, seated });
        }
        for p in path {
            floor = floor.min(p.z);
            grow(p);
        }
        if !min.is_finite() || !max.is_finite() {
            return Plan::default();
        }
        if !floor.is_finite() {
            floor = min.z;
        }
        let margin = Vec3::new(FREE_MARGIN_M, FREE_MARGIN_M, 0.0);
        Plan {
            seats,
            joints,
            min: min - margin,
            max: max + margin,
            floor,
            free_height: if free_height.is_finite() {
                free_height
            } else {
                0.0
            },
        }
    }

    /// The cabin has nothing to put a weight in or on.
    pub fn is_empty(&self) -> bool {
        !(self.max.x >= self.min.x && self.max.y >= self.min.y)
    }

    /// The section a point at `y` is in (0: the front one), as the people are counted.
    pub fn section_of(&self, y: f32) -> usize {
        self.joints.iter().take_while(|joint| y < **joint).count()
    }
}

/// How many weights there may be for each to be named (with its kg) in the picture; more
/// are shown as flags only, the chosen one named.
pub const CARGO_FLAGS_NAMED: usize = 12;

/// A weight in the picture of the game: where its flag stands (the interface's units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldFlag {
    pub at: Vec2,
    pub kg: f32,
    pub chosen: bool,
    pub named: bool,
}

/// One weight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub id: u32,
    /// The passenger place it stands for (none: a free mark).
    pub seat: Option<usize>,
    /// Where its mass is centred, in the cabin's frame.
    pub at: Vec3,
    pub kg: f32,
}

/// Why the weights do or do not reach the vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CargoState {
    /// The weights weigh on the vehicle.
    Active,
    /// The player is in no vehicle with a passenger cabin.
    NoCabin,
    /// The game runs on OMSI Classic physics: a weight would change the mass but not where it
    /// is, which no OMSI 2 vehicle does, so the page puts none and says so.
    NotDepot,
}

/// The weights of a run.
#[derive(Clone, Debug)]
pub struct SimCargo {
    /// The vehicle (`Player::uid`) the weights are in.
    vehicle: Option<u64>,
    plan: Arc<Plan>,
    marks: Vec<Mark>,
    next_id: u32,
    /// What the weight field shows: the weight of the chosen mark, or of the next one.
    pub kg: f32,
    pub selected: Option<u32>,
    pub state: CargoState,
    /// Something changed since the game last took the weights.
    changed: bool,
}

impl Default for SimCargo {
    fn default() -> SimCargo {
        SimCargo {
            vehicle: None,
            plan: Arc::default(),
            marks: Vec::new(),
            next_id: 1,
            kg: CARGO_KG_DEFAULT,
            selected: None,
            state: CargoState::NoCabin,
            changed: false,
        }
    }
}

/// What the Cargo page draws.
#[derive(Clone, Debug, PartialEq)]
pub struct CargoFrame {
    pub state: CargoState,
    pub plan: Arc<Plan>,
    pub marks: Vec<Mark>,
    pub kg: f32,
    pub selected: Option<u32>,
    /// What the marks weigh in all, and in each section (front first), kg.
    pub total_kg: f32,
    pub sections_kg: Vec<f32>,
}

impl SimCargo {
    /// The weights are of this vehicle: kept; another vehicle (or none) empties them.
    /// `plan` makes the cabin's plan when the vehicle is a new one. True when the weights
    /// were dropped.
    pub fn vehicle_is(
        &mut self,
        uid: Option<u64>,
        plan: impl FnOnce() -> Option<Plan>,
        depot: bool,
    ) -> bool {
        let mut dropped = false;
        if self.vehicle != uid {
            dropped = !self.marks.is_empty();
            self.vehicle = uid;
            self.marks.clear();
            self.selected = None;
            self.plan = Arc::new(uid.and_then(|_| plan()).unwrap_or_default());
            self.changed = true;
        }
        let state = if self.plan.is_empty() {
            CargoState::NoCabin
        } else if depot {
            CargoState::Active
        } else {
            CargoState::NotDepot
        };
        if state != self.state {
            self.state = state;
            self.changed = true;
        }
        dropped
    }

    pub fn plan(&self) -> &Arc<Plan> {
        &self.plan
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Whether the page lets a weight be put (the cabin is there and the physics takes it).
    pub fn usable(&self) -> bool {
        self.state == CargoState::Active
    }

    /// The weights changed since the last call (the game takes them to the vehicle then).
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// The weights as the game puts them in the vehicle: (centre, kg). None while the
    /// physics does not take them.
    pub fn points(&self) -> Vec<(Vec3, f32)> {
        if !self.usable() {
            return Vec::new();
        }
        self.marks.iter().map(|m| (m.at, m.kg)).collect()
    }

    pub fn total_kg(&self) -> f32 {
        self.marks.iter().map(|m| m.kg).sum()
    }

    /// What the marks weigh in each section, front first (a section with none: 0).
    pub fn sections_kg(&self) -> Vec<f32> {
        let mut by = vec![0.0; self.plan.joints.len() + 1];
        for m in &self.marks {
            by[self.plan.section_of(m.at.y)] += m.kg;
        }
        by
    }

    pub fn frame(&self) -> CargoFrame {
        CargoFrame {
            state: self.state,
            plan: self.plan.clone(),
            marks: self.marks.clone(),
            kg: self.kg,
            selected: self.selected,
            total_kg: self.total_kg(),
            sections_kg: self.sections_kg(),
        }
    }

    fn mark_of_seat(&self, seat: usize) -> Option<usize> {
        self.marks.iter().position(|m| m.seat == Some(seat))
    }

    fn push(&mut self, seat: Option<usize>, at: Vec3) -> Option<u32> {
        if self.marks.len() >= CARGO_MARKS_MOST {
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.marks.push(Mark {
            id,
            seat,
            at,
            kg: self.kg,
        });
        self.changed = true;
        Some(id)
    }

    /// The weight in the field: of the chosen mark at once, else of the next ones. A number
    /// that is no weight (not finite, under 1 kg) is left out; a big one is cut to
    /// [`CARGO_KG_MOST`].
    pub fn set_kg(&mut self, kg: f32) -> bool {
        if !kg.is_finite() || kg < 1.0 {
            return false;
        }
        let kg = kg.min(CARGO_KG_MOST);
        self.kg = kg;
        if let Some(m) = self.selected.and_then(|id| self.mark_mut(id)) {
            m.kg = kg;
            self.changed = true;
        }
        true
    }

    fn mark_mut(&mut self, id: u32) -> Option<&mut Mark> {
        self.marks.iter_mut().find(|m| m.id == id)
    }

    /// Every passenger place takes the field's weight (a place that has a mark takes the
    /// weight as its own).
    pub fn fill_all(&mut self) -> bool {
        if !self.usable() {
            return false;
        }
        let plan = self.plan.clone();
        for s in &plan.seats {
            match self.mark_of_seat(s.index) {
                Some(i) => self.marks[i].kg = self.kg,
                None => {
                    if self.push(Some(s.index), s.at).is_none() {
                        break;
                    }
                }
            }
        }
        self.changed = true;
        true
    }

    /// A click on a passenger place: it takes a mark; a click on one that has a mark chooses
    /// it.
    pub fn click_seat(&mut self, seat: usize) -> bool {
        if !self.usable() {
            return false;
        }
        match self.mark_of_seat(seat) {
            Some(i) => self.select(self.marks[i].id),
            None => {
                let Some(at) = self
                    .plan
                    .seats
                    .iter()
                    .find(|s| s.index == seat)
                    .map(|s| s.at)
                else {
                    return false;
                };
                self.selected = self.push(Some(seat), at);
                self.selected.is_some()
            }
        }
    }

    /// A free mark at `xy` (x right, y forward): inside the box the cabin gives. The mark is
    /// chosen.
    pub fn put_free(&mut self, xy: Vec2) -> bool {
        if !self.usable() || !self.inside(xy) {
            return false;
        }
        let at = Vec3::new(xy.x, xy.y, self.plan.floor + self.plan.free_height);
        self.selected = self.push(None, at);
        self.selected.is_some()
    }

    /// A free mark moved by `by` (x right, y forward; kept inside the box when it is dragged
    /// out of it). A mark on a passenger place stays on it.
    pub fn move_by(&mut self, id: u32, by: Vec2) -> bool {
        match self.marks.iter().find(|m| m.id == id) {
            Some(m) if by.is_finite() => self.move_to(id, Vec2::new(m.at.x, m.at.y) + by),
            _ => false,
        }
    }

    /// A free mark moved to `xy` (put back inside the box when it was dragged out of it). A
    /// mark on a passenger place stays on it.
    pub fn move_to(&mut self, id: u32, xy: Vec2) -> bool {
        if !self.usable() {
            return false;
        }
        let (lo, hi) = (self.plan.min, self.plan.max);
        let clamped = Vec2::new(xy.x.clamp(lo.x, hi.x), xy.y.clamp(lo.y, hi.y));
        match self.mark_mut(id) {
            Some(m) if m.seat.is_none() && (m.at.x != clamped.x || m.at.y != clamped.y) => {
                m.at.x = clamped.x;
                m.at.y = clamped.y;
                self.changed = true;
                true
            }
            _ => false,
        }
    }

    /// Whether a free mark may stand at `xy`.
    pub fn inside(&self, xy: Vec2) -> bool {
        let (lo, hi) = (self.plan.min, self.plan.max);
        xy.is_finite() && xy.x >= lo.x && xy.x <= hi.x && xy.y >= lo.y && xy.y <= hi.y
    }

    pub fn select(&mut self, id: u32) -> bool {
        match self.marks.iter().find(|m| m.id == id) {
            Some(m) => {
                self.selected = Some(id);
                self.kg = m.kg;
                true
            }
            None => false,
        }
    }

    /// The chosen mark goes.
    pub fn remove_selected(&mut self) -> bool {
        let Some(id) = self.selected.take() else {
            return false;
        };
        let before = self.marks.len();
        self.marks.retain(|m| m.id != id);
        self.changed = self.changed || self.marks.len() != before;
        self.marks.len() != before
    }

    /// Every mark goes.
    pub fn clear(&mut self) -> bool {
        self.selected = None;
        let had = !self.marks.is_empty();
        self.marks.clear();
        self.changed = self.changed || had;
        had
    }
}
