//! Reading a run record back for the viewer: the values of each object over time, the
//! markers, triggers and commands by time, and what a record cut short still holds.

use omsi_devtools_proto::{
    Command, Event, EventKind, Hello, PhysicsSnapshot, Snapshot, ToLauncher, VarValue,
    PROTOCOL_VERSION,
};
use omsi_devtools_record::{
    read_record, read_record_file, RunRecord, Series, LINE_MOST_BYTES, READ_MOST_BYTES,
    RECORD_CAP_BYTES,
};
use std::time::{Duration, UNIX_EPOCH};

fn snapshot(frame: u64, sim_s: f64, throttle: f32, speed_ms: f32) -> ToLauncher {
    ToLauncher::Snapshot(Snapshot {
        frame,
        sim_time_s: sim_s,
        vars: vec![
            ("throttle_in".into(), VarValue::Float(throttle)),
            ("ibis_line".into(), VarValue::Text(format!("9{frame}"))),
        ],
        events: if frame == 20 {
            vec![Event {
                frame: 19,
                kind: EventKind::Trigger,
                name: "kw_doors".into(),
            }]
        } else {
            Vec::new()
        },
        physics: Some(PhysicsSnapshot {
            speed_ms,
            accel: [0.0, -2.0, 0.0],
            controls: [throttle, 0.25, 0.0, -0.5],
            road_grade_pct: Some(4.0),
            ..Default::default()
        }),
    })
}

/// A record of two objects: the player's bus from 10 s to 12 s, then a tram at 13 s, with
/// a marker, a trigger and a command.
fn record() -> Vec<u8> {
    let hello = Hello {
        protocol: PROTOCOL_VERSION,
        build: "0.3.0 (test)".into(),
    };
    let started = UNIX_EPOCH + Duration::from_secs(1_795_342_500);
    let mut rec = RunRecord::start(Vec::new(), RECORD_CAP_BYTES, &hello, started).unwrap();
    rec.object(10, "Player's vehicle: bus.bus").unwrap();
    rec.message(&snapshot(10, 10.0, 0.0, 0.0)).unwrap();
    rec.message(&snapshot(20, 11.0, 0.5, 5.0)).unwrap();
    rec.marker(25, 11.5, "hard_brake", "3.5 m/s² at 18 km/h")
        .unwrap();
    rec.message(&ToLauncher::Applied {
        frame: 28,
        command: Command::SetVariable {
            name: "throttle_in".into(),
            value: VarValue::Float(1.0),
        },
    })
    .unwrap();
    rec.message(&snapshot(30, 12.0, 1.0, 10.0)).unwrap();
    rec.object(40, "Tram: tram.ovh").unwrap();
    rec.message(&snapshot(40, 13.0, 0.2, 1.0)).unwrap();
    rec.finish().unwrap()
}

#[test]
fn each_object_has_its_values_over_time() {
    let view = read_record(&record()[..]).unwrap();
    assert_eq!(view.build, "0.3.0 (test)");
    assert_eq!(view.started, "2026-11-22T10:15:00Z");
    assert_eq!(view.parts.len(), 2);
    let bus = &view.parts[0];
    assert_eq!(bus.name, "Player's vehicle: bus.bus");
    assert_eq!((bus.from_s, bus.to_s), (10.0, 12.0));
    let names: Vec<&str> = bus.numbers.iter().map(|(n, _)| n.as_str()).collect();
    // the physics first (a vehicle without a value has no series of it), then the variables
    assert_eq!(
        names,
        [
            "Speed (km/h)",
            "Acceleration forward (m/s²)",
            "Throttle",
            "Brake",
            "Clutch",
            "Steering",
            "Steering angle (°)",
            "Road grade (%)",
            "throttle_in"
        ]
    );
    let speed = &bus.numbers[0].1;
    assert_eq!(speed.points, [(10.0, 0.0), (11.0, 18.0), (12.0, 36.0)]);
    assert_eq!(bus.texts["ibis_line"][1], (11.0, "920".to_string()));
    assert_eq!((view.parts[1].from_s, view.parts[1].to_s), (13.0, 13.0));
    assert_eq!((view.from_s, view.to_s), (10.0, 13.0));
}

#[test]
fn markers_triggers_and_commands_are_moments_by_time() {
    let view = read_record(&record()[..]).unwrap();
    let moments: Vec<(f64, &str, &str)> = view
        .moments
        .iter()
        .map(|m| (m.sim_s, m.kind.as_str(), m.text.as_str()))
        .collect();
    assert_eq!(
        moments,
        [
            // (a trigger is timed by the snapshot that brought it)
            (11.0, "trigger", "kw_doors"),
            (11.0, "cmd", "throttle_in = 1.0"),
            (11.5, "hard_brake", "3.5 m/s² at 18 km/h"),
        ]
    );
    // a command was applied: the run is no 1:1 comparison run
    assert!(view.changed);
    assert!(!view.truncated);
}

#[test]
fn a_value_at_a_time_is_the_last_one_written_by_then() {
    let s = Series {
        points: vec![(1.0, 5.0), (2.0, 7.0), (3.0, f32::NAN)],
    };
    assert_eq!(s.at(0.5), None);
    assert_eq!(s.at(1.0), Some(5.0));
    assert_eq!(s.at(2.9), Some(7.0));
    // a value that is none is no bound of the range
    assert_eq!(s.range(), Some((5.0, 7.0)));
    assert_eq!(Series::default().range(), None);
}

#[test]
fn a_record_cut_short_is_read_up_to_its_last_whole_line() {
    let mut bytes = record();
    // a crash in the middle of a line, and a line of a later build
    bytes.extend_from_slice(b"{\"t\":\"future\",\"frame\":50}\n{\"t\":\"snap\",\"fra");
    let view = read_record(&bytes[..]).unwrap();
    assert_eq!(view.parts.len(), 2);
    assert_eq!(view.unread, 2);
    let watched = "{\"t\":\"cmd\",\"frame\":3,\"cmd\":{\"subscribe\":[\"a\",\"b\"]}}\n";
    let view = read_record(watched.as_bytes()).unwrap();
    // choosing what is watched changes nothing of the run
    assert!(!view.changed);
    assert_eq!(view.moments[0].text, "watch a, b");
    assert!(view.parts.is_empty());
    assert_eq!((view.from_s, view.to_s), (0.0, 0.0));
}

#[test]
fn a_record_cut_inside_a_character_or_with_a_huge_line_is_read_up_to_there() {
    let mut bytes = record();
    // a line far too long, then a crash in the middle of a two-byte character
    bytes.extend(std::iter::repeat_n(b'x', LINE_MOST_BYTES + 1));
    bytes.push(b'\n');
    bytes.extend_from_slice(b"{\"t\":\"obj\",\"frame\":50,\"name\":\"Bus ");
    bytes.push(0xC3);
    let view = read_record(&bytes[..]).unwrap();
    assert_eq!(view.parts.len(), 2);
    assert_eq!(view.unread, 2);
}

#[test]
fn a_clock_that_goes_back_runs_on_in_the_view() {
    let text = concat!(
        "{\"t\":\"obj\",\"frame\":1,\"name\":\"bus\"}\n",
        "{\"t\":\"snap\",\"frame\":1,\"sim_s\":100.0,\"vars\":{\"a\":1.0}}\n",
        "{\"t\":\"snap\",\"frame\":2,\"sim_s\":101.0,\"vars\":{\"a\":2.0}}\n",
        // (the session is loaded anew: the clock starts again)
        "{\"t\":\"snap\",\"frame\":3,\"sim_s\":5.0,\"vars\":{\"a\":3.0}}\n",
        "{\"t\":\"mark\",\"frame\":4,\"sim_s\":6.0,\"kind\":\"manual\",\"note\":\"#1\"}\n",
        "{\"t\":\"snap\",\"frame\":5,\"sim_s\":7.0,\"vars\":{\"a\":4.0}}\n",
    );
    let view = read_record(text.as_bytes()).unwrap();
    assert_eq!(view.clock_back, 1);
    let a = &view.parts[0].numbers[0].1;
    assert_eq!(
        a.points,
        [(100.0, 1.0), (101.0, 2.0), (101.0, 3.0), (103.0, 4.0)]
    );
    // the latest value at a time is the one written last by then
    assert_eq!(a.at(101.0), Some(3.0));
    assert_eq!(view.moments[0].sim_s, 102.0);
    assert_eq!((view.from_s, view.to_s), (100.0, 103.0));
}

#[test]
fn a_file_larger_than_a_record_can_be_is_refused() {
    let path = std::env::temp_dir().join(format!("depot_read_big_{}.jsonl", std::process::id()));
    let f = std::fs::File::create(&path).unwrap();
    f.set_len(READ_MOST_BYTES + 1).unwrap();
    drop(f);
    let err = read_record_file(&path).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    std::fs::remove_file(&path).unwrap();
}
