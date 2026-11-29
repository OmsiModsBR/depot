//! Type-1 trips (`[station]` records) on a map whose `StnLinks.cfg` holds only its header:
//! the legs are timed by the distances the `.ttp` itself gives, not 500 m each.
//! Synthetic data only.

use omsi_cfg::CfgFile;
use omsi_timetable::{station_along, Trip, TripTimes, MISSING_LINK_LENGTH};

/// A `[station]` record: object, track entry, name, three numbers, the distance along the
/// trip (m), one more number and the dwell.
fn station(id: i64, entry: usize, along: f64) -> String {
    format!("[station]\r\n{id}\r\n{entry}\r\nStop {id}\r\n261\r\n1.500\r\n{along:.3}\r\n10.0\r\n0.000\r\n\r\n")
}

fn trip(stations: &[(i64, f64)]) -> Trip {
    let mut text = String::from("[trip]\r\ntrack\r\nTerminus\r\n12\r\n\r\n");
    for (k, (id, along)) in stations.iter().enumerate() {
        text.push_str(&station(*id, k * 10, *along));
    }
    text.push_str("[profile]\r\nstd\r\n10.0\r\n");
    Trip::parse(&CfgFile::from_str("t.ttp", &text))
}

fn no_links(_: i64, _: i64) -> Option<f64> {
    None
}

#[test]
fn type_1_trip_reads_its_station_distances() {
    let t = trip(&[(10, 12.5), (20, 312.5), (30, 1212.5)]);
    assert_eq!(t.station_ids(), vec![10, 20, 30]);
    assert_eq!(t.station_distances(), Some(vec![12.5, 312.5, 1212.5]));
}

#[test]
fn legs_without_links_are_timed_by_the_trip_distances() {
    // 300 m, then 900 m: a quarter of the 10 minutes to the second stop, not half
    let t = trip(&[(10, 12.5), (20, 312.5), (30, 1212.5)]);
    let times = TripTimes::per_profile(&t, &no_links);
    let arr: Vec<f64> = times[0].stations.iter().map(|s| s.0).collect();
    assert_eq!(arr, vec![0.0, 150.0, 600.0]);
}

#[test]
fn a_station_link_still_wins_over_the_trip_distance() {
    let t = trip(&[(10, 0.0), (20, 300.0), (30, 1200.0)]);
    let link = |a: i64, b: i64| ((a, b) == (20, 30)).then_some(300.0);
    let times = TripTimes::per_profile(&t, &link);
    let arr: Vec<f64> = times[0].stations.iter().map(|s| s.0).collect();
    // 300 m from the trip, 300 m from the link: half way each
    assert_eq!(arr, vec![0.0, 300.0, 600.0]);
}

#[test]
fn unreadable_or_backward_distances_fall_back_to_the_missing_link_length() {
    let along = station_along(&[1, 2, 3], Some(&[0.0, -5.0, 100.0]), &no_links);
    assert_eq!(along[1], MISSING_LINK_LENGTH);
    // a list that does not match the stations is not used at all
    let along = station_along(&[1, 2, 3], Some(&[0.0, 100.0]), &no_links);
    assert_eq!(
        along,
        vec![0.0, MISSING_LINK_LENGTH, 2.0 * MISSING_LINK_LENGTH]
    );
}

#[test]
fn station_typ2_trips_have_no_distances_of_their_own() {
    let text = "[trip]\r\n\r\nTerminus\r\n12\r\n\r\n[station_typ2]\r\n1\r\n[station_typ2]\r\n2\r\n";
    let t = Trip::parse(&CfgFile::from_str("t.ttp", text));
    assert_eq!(t.station_ids(), vec![1, 2]);
    assert_eq!(t.station_distances(), None);
}
