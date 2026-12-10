//! The World page: where the chosen object stands in the world and what is around it, as
//! the game read it after a frame ([`WorldReading`]), and the lines the panel writes of it
//! ([`world_lines`]). A reading is a copy; nothing here writes to the world.

use super::physics::PhysicsLine;

/// The street lane nearest to the object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaneReading {
    /// The lane's number in the traffic's network (of the tiles loaded).
    pub lane: usize,
    /// How far along the lane the nearest point is, and the lane's length, m.
    pub along_m: f32,
    pub length_m: f32,
    /// How far the object is from the lane's line, m.
    pub away_m: f64,
    pub width_m: f32,
    pub limit_kmh: f32,
    /// The map gave the limit; false: the street's default.
    pub limit_from_map: bool,
    /// How many lanes go on from this one's end.
    pub next: usize,
    /// The traffic light at the lane's entry: its controller, its light there, the state it
    /// shows (the phase value of its lamps) and the seconds it keeps showing it.
    pub light: Option<(usize, usize, Option<(i32, f32)>)>,
}

/// The player's duty, when the chosen object is the player's vehicle on one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DutyReading {
    pub line: String,
    pub tour: String,
    /// The trip being driven (from 1) of how many.
    pub trip: usize,
    pub trips: usize,
    /// The next stop's name, when the trip has one left.
    pub next_stop: Option<String>,
    /// How far the next stop is, m, where the map places it.
    pub next_stop_m: Option<f32>,
    pub at_stop: bool,
}

/// The world around the chosen object after a frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldReading {
    /// The object's place, m.
    pub position: [f64; 3],
    /// The tile it stands on (the map's grid).
    pub tile: (i32, i32),
    /// The nearest street lane, when the traffic has a network and one is near.
    pub lane: Option<LaneReading>,
    /// The vehicles of the AI traffic there are.
    pub ai_vehicles: usize,
    /// The nearest other vehicle in front of the object (a vehicle only): its name and how
    /// far its origin is, m.
    pub ahead: Option<(String, f32)>,
    /// How many ride in the player's bus (the player's vehicle only, with passengers on).
    pub passengers: Option<usize>,
    pub duty: Option<DutyReading>,
}

fn line(label: &str, value: impl Into<String>) -> PhysicsLine {
    PhysicsLine {
        label: label.to_string(),
        value: value.into(),
    }
}

fn head(label: &str) -> PhysicsLine {
    line(label, "")
}

/// The lines the page writes of `r`, each value with its unit.
pub fn world_lines(r: &WorldReading) -> Vec<PhysicsLine> {
    let mut all = vec![
        head("Place"),
        line(
            "Position",
            format!(
                "{:.2}  {:.2}  {:.2} m",
                r.position[0], r.position[1], r.position[2]
            ),
        ),
        line("Tile", format!("{}  {}", r.tile.0, r.tile.1)),
        head("Street lane"),
    ];
    match &r.lane {
        None => all.push(line("Nearest", "none near")),
        Some(l) => {
            all.push(line("Lane", format!("#{}", l.lane)));
            all.push(line(
                "Along it",
                format!("{:.1} of {:.1} m", l.along_m, l.length_m),
            ));
            all.push(line("Away from its line", format!("{:.2} m", l.away_m)));
            all.push(line("Width", format!("{:.2} m", l.width_m)));
            all.push(line(
                "Speed limit",
                format!(
                    "{:.0} km/h ({})",
                    l.limit_kmh,
                    if l.limit_from_map {
                        "map"
                    } else {
                        "street default"
                    }
                ),
            ));
            all.push(line("Lanes after it", l.next.to_string()));
            match l.light {
                None => all.push(line("Traffic light", "none")),
                Some((controller, light, state)) => {
                    all.push(line(
                        "Traffic light",
                        format!("controller {controller}, light {light}"),
                    ));
                    if let Some((state, left)) = state {
                        all.push(line("Light state", format!("{state}, {left:.1} s left")));
                    }
                }
            }
        }
    }
    all.push(head("Traffic"));
    all.push(line("AI vehicles", r.ai_vehicles.to_string()));
    all.push(line(
        "Vehicle ahead",
        match &r.ahead {
            Some((name, far)) => format!("{name}, {far:.1} m"),
            None => "none".to_string(),
        },
    ));
    if let Some(n) = r.passengers {
        all.push(head("Passengers"));
        all.push(line("Aboard", n.to_string()));
    }
    if let Some(d) = &r.duty {
        all.push(head("Duty"));
        all.push(line("Line", d.line.clone()));
        all.push(line("Tour", d.tour.clone()));
        all.push(line("Trip", format!("{} of {}", d.trip, d.trips)));
        all.push(line(
            "Next stop",
            match (&d.next_stop, d.next_stop_m) {
                (Some(name), Some(far)) => format!("{name}, {far:.0} m"),
                (Some(name), None) => name.clone(),
                (None, _) => "none".to_string(),
            },
        ));
        all.push(line("At the stop", if d.at_stop { "yes" } else { "no" }));
    }
    all
}

/// How far in front of an object at the ground-plan point `from`, heading `heading_deg`
/// (clockwise from north), the point `to` is, when it lies within `reach_m` and no more
/// than `half_width_m` to either side of the object's line of travel. None otherwise.
pub fn ahead_m(
    from: [f64; 2],
    heading_deg: f64,
    to: [f64; 2],
    reach_m: f64,
    half_width_m: f64,
) -> Option<f32> {
    let h = heading_deg.to_radians();
    let (fx, fy) = (h.sin(), h.cos());
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let along = dx * fx + dy * fy;
    let across = dx * fy - dy * fx;
    (along > 0.0 && along <= reach_m && across.abs() <= half_width_m).then_some(along as f32)
}
