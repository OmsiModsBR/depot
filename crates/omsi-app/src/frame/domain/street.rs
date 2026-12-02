//! The speed limit of the street under a vehicle, from the map's lanes. A pure rule over the
//! traffic network; the window reads it for the information bar.

/// The limit the map gives the street lane a vehicle at `pos` facing `heading` (degrees) is
/// on, to five km/h: the lane that runs the way it faces within eight metres (so not the
/// cross street in a junction; backing up, the way it came from), and only a limit the map
/// itself gives - a street without one has the traffic's default, which is no sign.
pub fn street_limit(
    net: &omsi_sim::traffic::Network,
    pos: glam::DVec3,
    heading: f64,
) -> Option<f32> {
    use omsi_sim::traffic::LaneKind;
    let lane = net
        .lane_along(pos, heading, LaneKind::Street, 8.0, 45.0)
        .or_else(|| net.lane_along(pos, heading + 180.0, LaneKind::Street, 8.0, 45.0))?
        .0;
    let lane = net.lanes.get(lane)?;
    let v = lane.speed_limit_kmh;
    (lane.limit_from_map && v > 1.0 && v < 200.0).then(|| (v / 5.0).round() * 5.0)
}
