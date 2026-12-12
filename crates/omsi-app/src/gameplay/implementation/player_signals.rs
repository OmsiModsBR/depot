//! The AI drivers and the signals of the player's vehicle (the rules and their numbers are in
//! `domain/player_signals.rs`): what the traffic reads of them once a tick, and what each
//! driver makes of them.

use crate::gameplay::domain::player_signals::*;
use crate::gameplay::implementation::traffic::*;
use hashbrown::HashMap;
use omsi_geometry::util::wrap_deg;
use omsi_sim::traffic::{LaneKind, Lead, Network};

/// Who is on which lane (`Traffic::tick`): (car, distance along the lane, lateral place,
/// a passing car's place on the oncoming lane).
type ByLane = HashMap<usize, Vec<(usize, f32, f32, bool)>>;

/// The lane change a vehicle at `b` asks for with its indicator on `side`: the street lane
/// it drives along and the lane beside it on that side going the same way. None off the
/// lanes, reversing, or with no lane on that side.
pub fn lane_wish(net: &Network, b: &PlayerBox, side: Side) -> Option<LaneWish> {
    let (pos, heading, half_len, _, speed) = *b;
    if speed < -0.3 {
        return None;
    }
    let (from, s, _) = net.lane_along(pos, heading, LaneKind::Street, 3.5, 45.0)?;
    let lane = &net.lanes[from];
    let to = match side {
        Side::Left => lane.left,
        Side::Right => lane.right,
    }?;
    if net.lanes.get(to)?.kind != LaneKind::Street {
        return None;
    }
    Some(LaneWish {
        from,
        to,
        s_to: net.beside_s(from, to, s),
        side,
        half_len,
        speed: speed.max(0.0),
    })
}

impl Traffic {
    /// The player's signals for this tick: the indicators' clocks, the lane change and the
    /// way at a junction the player asks for, a flash of the high beam and whom it is meant
    /// for, and the end of what earlier flashes started. Once a tick, before the cars plan.
    pub(super) fn read_player_signals(
        &mut self,
        dt: f32,
        player: Option<&PlayerBox>,
        by_lane: &ByLane,
    ) {
        let used = std::mem::take(&mut self.signals.used);
        let shown = Side::of_blinker(self.player_blinker).filter(|_| player.is_some());
        for (signal, side) in self.signals.sides.iter_mut().zip(Side::BOTH) {
            signal.step(shown == Some(side), used, dt);
        }
        // (who held back for the player in the tick before; the cars plan anew after this)
        std::mem::swap(&mut self.signals.holding, &mut self.signals.held);
        self.signals.holding.clear();
        self.signals.lane_wish = None;
        self.signals.asks_way = false;
        let lit = self.signals.high_beam && player.is_some();
        let flash = self.signals.flash.step(lit, dt);
        // what earlier flashes started and is over now
        let now = self.time;
        self.signals.cars.retain(|_, f| !f.over(now));
        let Some(p) = player else {
            return;
        };
        let asking = Side::BOTH
            .into_iter()
            .zip(&self.signals.sides)
            .find(|(_, signal)| signal.asks());
        if let Some((side, _)) = asking {
            self.signals.lane_wish = lane_wish(&self.net, p, side);
            self.signals.asks_way = (-0.3..TURN_COURTESY_SPEED).contains(&p.4);
        }
        if flash {
            self.signals.flashes += 1;
            self.flash_seen(p, by_lane);
        }
    }

    /// The player flashed: the driver ahead on its lane (up to `FLASH_REACH` m) is asked to
    /// let it by, and the drivers ahead within `WAVE_REACH` m who hold back for it
    /// (`PlayerSignals::held`) are told not to wait for it.
    fn flash_seen(&mut self, p: &PlayerBox, by_lane: &ByLane) {
        let now = self.time;
        let (centre, heading, half_len, _, _) = *p;
        if let Some(j) = self.car_ahead_of(p, by_lane) {
            let car = &self.cars[j];
            // (one that stands for a light, a junction or its stop cannot do anything about it)
            let free = !car.light_hold
                && !car.yielding
                && !car.at_stop()
                && !car.is_rail()
                && !car.state.emergency;
            if free {
                let f = self.signals.cars.entry(car.id).or_default();
                f.move_over_until = now + FLASH_MOVE_OVER_SECS;
                f.hurry_until = now + FLASH_HURRY_SECS;
                if omsi_cfg::flags::DEBUG_TRAFFIC.is_set() {
                    log::info!(
                        "t={now:.1}: car {} is flashed at from behind: it lets the player by",
                        car.id
                    );
                }
            }
        }
        let h = heading.to_radians();
        let fwd = glam::DVec2::new(h.sin(), h.cos());
        for car in self
            .cars
            .iter()
            .filter(|c| self.signals.held.contains(&c.id))
        {
            let rel = (car.vehicle.position - centre).truncate();
            if rel.length() <= WAVE_REACH + half_len as f64 && rel.dot(fwd) > 0.0 {
                self.signals.cars.entry(car.id).or_default().waved_until = now + WAVE_SECS;
            }
        }
    }

    /// The car nearest ahead of the vehicle at `p` along the street lanes it drives on, its
    /// rear within `FLASH_REACH` m of the vehicle's front.
    fn car_ahead_of(&self, p: &PlayerBox, by_lane: &ByLane) -> Option<usize> {
        let (pos, heading, half_len, _, _) = *p;
        let (lane, s, _) = self
            .net
            .lane_along(pos, heading, LaneKind::Street, 3.5, 45.0)?;
        let mut best: Option<(f32, usize)> = None;
        // (lane, from the vehicle's middle to the lane's start)
        let mut open = vec![(lane, -s)];
        let mut seen = vec![lane];
        while let Some((l, start)) = open.pop() {
            for &(j, os, _, foreign) in by_lane.get(&l).map(|v| v.as_slice()).unwrap_or(&[]) {
                if foreign {
                    continue;
                }
                let d = start + os - self.cars[j].state.rear - half_len;
                if (-1.0..=FLASH_REACH).contains(&d) && best.is_none_or(|b| d < b.0) {
                    best = Some((d, j));
                }
            }
            let end = start + self.net.lanes[l].length();
            if end - half_len > FLASH_REACH || seen.len() > 32 {
                continue;
            }
            let end_heading = self.net.lanes[l].end_heading();
            for &n in &self.net.lanes[l].next {
                let nl = &self.net.lanes[n];
                // (straight on: the driver round the corner is not the one flashed at)
                if nl.kind != LaneKind::Street
                    || seen.contains(&n)
                    || wrap_deg((nl.start_heading() - end_heading) as f64).abs() > 30.0
                    || nl.turn != 0
                {
                    continue;
                }
                seen.push(n);
                open.push((n, end));
            }
        }
        best.map(|b| b.1)
    }

    /// Car `i` was flashed at from behind: it moves over to a lane beside as soon as one is
    /// free (the kerb side first), and is done with hurrying once it does. A timetable
    /// vehicle keeps to its route, a car in its turn lane to that.
    pub(super) fn flash_move_over(&mut self, i: usize, by_lane: &ByLane) {
        let (id, now) = (self.cars[i].id, self.time);
        if !self
            .signals
            .cars
            .get(&id)
            .is_some_and(|f| now < f.move_over_until)
        {
            return;
        }
        let car = &self.cars[i];
        let st = &car.state;
        if st.change.is_some() {
            // (on its way over already)
            if let Some(f) = self.signals.cars.get_mut(&id) {
                f.move_over_until = now;
                f.hurry_until = now;
            }
            return;
        }
        if !st.route.is_empty()
            || car.passing.is_some()
            || car.park.is_some()
            || car.light_hold
            || st.speed < 2.0
        {
            return;
        }
        let lane = &self.net.lanes[st.lane];
        let left_of_lane = lane.length() - st.s;
        let turn = st.planned_next.map(|n| self.net.lanes[n].turn).unwrap_or(0);
        if left_of_lane < (st.speed * 4.0 + 10.0).max(30.0) || (left_of_lane < 150.0 && turn != 0) {
            return;
        }
        let frac = st.s / lane.length().max(1.0);
        let sides = if self.net.left_hand {
            [(lane.left, 1), (lane.right, 2)]
        } else {
            [(lane.right, 2), (lane.left, 1)]
        };
        for (side, dir) in sides {
            let Some(side) = side.filter(|&l| self.open_to(i, l)) else {
                continue;
            };
            let s_side = frac * self.net.lanes[side].length();
            if self.net.lanes[side].length() - s_side > 30.0
                && self.can_merge(i, side, s_side, by_lane)
            {
                let net = &self.net;
                self.cars[i].state.start_change(net, side, dir);
                if let Some(f) = self.signals.cars.get_mut(&id) {
                    f.move_over_until = now;
                    f.hurry_until = now;
                }
                if omsi_cfg::flags::DEBUG_TRAFFIC.is_set() {
                    log::info!(
                        "t={now:.1}: car {id} moves over for the player's flash: lane {} -> {side}",
                        self.cars[i].state.lane
                    );
                }
                return;
            }
        }
    }

    /// The most car `i` accelerates while it makes room for the lane change the player
    /// indicates (see `lane_courtesy_gap`): the acceleration that keeps its distance behind
    /// the player, never a harder brake than `LANE_COURTESY_DECEL`. None for a car that is
    /// not asked, or that drives no slower for it. (Whoever applies it marks the indication
    /// as used, `PlayerSignals::used`.)
    pub(super) fn lane_courtesy(&self, i: usize) -> Option<f32> {
        let w = self.signals.lane_wish?;
        let car = &self.cars[i];
        let st = &car.state;
        if st.emergency || car.is_rail() || self.signals.waved(car.id, self.time) {
            return None;
        }
        let reach = LANE_COURTESY_REACH + w.half_len + st.front + 10.0;
        // (most of the fleet is nowhere near: as the crow flies the player is never further
        // than along the lanes, the lane beside it a lane's width more)
        let far = (reach + 10.0) as f64;
        if (car.vehicle.position - self.player?.0).length_squared() > far * far {
            return None;
        }
        let way = self.way_lanes(st, reach);
        let along = way.iter().find(|x| x.0 == w.to)?.1 + w.s_to;
        let gap = lane_courtesy_gap(along, st.front, st.speed, &w)?;
        let lead = Lead {
            gap,
            speed: w.speed,
            acc: 0.0,
        };
        let free = st.desired_accel(&self.net, None, None);
        let acc = st
            .desired_accel(&self.net, Some(lead), None)
            .max(-LANE_COURTESY_DECEL);
        if acc >= free - 0.05 {
            return None;
        }
        Some(acc)
    }

    /// The player's vehicle, moving, is on `lane` where car `i` would come out at `s` on
    /// it, without the room the cars leave each other (`merge_clear_of`): the car does not
    /// start to move over. (Standing, its box in the car's way holds the car as before.)
    pub(super) fn player_blocks_merge(&self, i: usize, lane: usize, s: f32) -> bool {
        let Some((centre, heading, half_len, _, speed)) = self.player else {
            return false;
        };
        if speed.abs() < 0.5 {
            return false;
        }
        let l = &self.net.lanes[lane];
        let Some((sp, d)) = l.nearest_point(centre) else {
            return false;
        };
        if d > 2.0 || wrap_deg(l.at(sp).1 as f64 - heading).abs() > 60.0 {
            return false;
        }
        let me = &self.cars[i].state;
        !merge_clear_of(
            sp - s,
            half_len,
            speed.max(0.0),
            me.front,
            me.rear,
            me.speed,
        )
    }
}
