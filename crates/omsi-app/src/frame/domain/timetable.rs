//! The timetable window's rows: the current trip's stops with their times, served, next and
//! to come, and the delay. A pure view of the duty; no window or world.

/// OMSI's timetable window: the current trip's stops with their times, the ones served
/// greyed, the next one marked.
pub fn timetable_rows(
    duty: Option<&crate::gameplay::schedule::PlayerDuty>,
    delay: Option<f64>,
) -> Option<(String, Vec<(String, String, u8)>)> {
    let d = duty?;
    let trip = d.trips.get(d.trip_index)?;
    let hm = |t: f64| {
        format!(
            "{:02}:{:02}",
            ((t / 3600.0) as i64).rem_euclid(24),
            ((t % 3600.0) / 60.0) as i64
        )
    };
    let delay = delay.unwrap_or(0.0);
    let title = format!(
        "{} › {}   {}{}:{:02}   ({}/{})",
        if trip.line.trim().is_empty() {
            d.line.trim()
        } else {
            trip.line.trim()
        },
        trip.terminus.trim(),
        if delay < 0.0 { "−" } else { "+" },
        (delay.abs() / 60.0) as i64,
        (delay.abs() % 60.0) as i64,
        d.trip_index + 1,
        d.trips.len()
    );
    // (as a driver's paper timetable: the departure, the arrival at the last stop; a stop
    // with a wait shows both)
    let last = trip.stops.iter().rposition(|s| s.stops);
    let mut rows: Vec<(String, String, u8)> = trip
        .stops
        .iter()
        .enumerate()
        .filter(|(_, s)| s.stops)
        .map(|(k, s)| {
            let time = if Some(k) == last {
                hm(s.arr)
            } else if s.dep - s.arr >= 60.0 {
                format!("{}-{}", hm(s.arr), &hm(s.dep)[3..])
            } else {
                hm(s.dep)
            };
            (
                s.name.trim().to_string(),
                time,
                if k < d.next_stop {
                    0
                } else if k == d.next_stop {
                    1
                } else {
                    2
                },
            )
        })
        .collect();
    // the trip after this one
    if let Some(next) = d.trips.get(d.trip_index + 1) {
        let name = format!(
            "› {} {}",
            if next.line.trim().is_empty() {
                d.line.trim()
            } else {
                next.line.trim()
            },
            next.terminus.trim()
        );
        rows.push((name, hm(next.departure), 0));
    }
    Some((title, rows))
}
