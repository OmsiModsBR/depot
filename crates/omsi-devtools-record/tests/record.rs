//! The run record: the lines a session's messages become, the cap and its last line.

use omsi_devtools_proto::{
    Command, Event, EventKind, Hello, PhysicsSnapshot, Snapshot, ToLauncher, TyreState, VarValue,
    WheelSnapshot, PROTOCOL_VERSION,
};
use omsi_devtools_record::{RunRecord, RECORD_CAP_BYTES, TRUNCATED_LINE};
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn hello() -> Hello {
    Hello {
        protocol: PROTOCOL_VERSION,
        build: "0.3.0 (test)".into(),
    }
}

/// 22 November 2026, 10:15:00 UTC.
fn started() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_795_342_500)
}

fn snapshot(frame: u64) -> Snapshot {
    Snapshot {
        frame,
        sim_time_s: 85.5,
        vars: vec![
            ("throttle_in".into(), VarValue::Float(0.5)),
            ("ibis_line".into(), VarValue::Text("92".into())),
        ],
        events: vec![Event {
            frame: frame - 2,
            kind: EventKind::Macro,
            name: "M_door_open".into(),
        }],
        physics: Some(PhysicsSnapshot {
            position: [1.234_56, 2.0, 3.0],
            heading_deg: 90.004,
            speed_ms: 10.0,
            accel: [0.0, -1.5, 0.0],
            controls: [0.0, 0.5, 0.0, 0.0],
            wheels: vec![[
                WheelSnapshot {
                    rpm: 120.04,
                    suspension_travel_m: 0.05,
                    load_n: Some(25000.4),
                    on_ground: Some(true),
                    tyre: Some(TyreState::Gripping),
                },
                WheelSnapshot {
                    rpm: 0.0,
                    suspension_travel_m: 0.123_456,
                    ..Default::default()
                },
            ]],
            ..Default::default()
        }),
    }
}

/// The record's lines, each read back as JSON.
fn lines(record: RunRecord<Vec<u8>>) -> Vec<Value> {
    let text = String::from_utf8(record.finish().unwrap()).unwrap();
    assert!(text.ends_with('\n'));
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{l}: {e}")))
        .collect()
}

fn record() -> RunRecord<Vec<u8>> {
    RunRecord::start(Vec::new(), RECORD_CAP_BYTES, &hello(), started()).unwrap()
}

#[test]
fn the_cap_is_50_mb() {
    assert_eq!(RECORD_CAP_BYTES, 50 * 1024 * 1024);
}

#[test]
fn the_first_line_says_the_protocol_the_build_and_the_start() {
    assert_eq!(
        lines(record()),
        vec![json!({
            "t": "run",
            "protocol": PROTOCOL_VERSION,
            "build": "0.3.0 (test)",
            "started": "2026-11-22T10:15:00Z",
        })]
    );
}

#[test]
fn a_snapshot_is_its_line_and_a_line_for_each_event() {
    let mut r = record();
    r.message(&ToLauncher::Snapshot(snapshot(5120))).unwrap();
    let l = lines(r);
    assert_eq!(l.len(), 3);
    assert_eq!(
        l[1],
        json!({
            "t": "snap",
            "frame": 5120,
            "sim_s": 85.5,
            "vars": { "throttle_in": 0.5, "ibis_line": "92" },
            "phys": {
                "position": [1.235, 2.0, 3.0],
                "heading_deg": 90.0,
                "pitch_deg": 0.0,
                "bank_deg": 0.0,
                "speed_ms": 10.0,
                "accel": [0.0, -1.5, 0.0],
                "steer_deg": 0.0,
                "controls": [0.0, 0.5, 0.0, 0.0],
                "grade_pct": null,
                "skidding": null,
                "wheels": [[
                    { "rpm": 120.0, "suspension_m": 0.05, "load_n": 25000.0,
                      "on_ground": true, "tyre": "grip" },
                    { "rpm": 0.0, "suspension_m": 0.1235, "load_n": null,
                      "on_ground": null, "tyre": null },
                ]],
                "joints_deg": [],
            },
        })
    );
    assert_eq!(
        l[2],
        json!({ "t": "ev", "frame": 5118, "kind": "macro", "name": "M_door_open" })
    );
}

#[test]
fn a_snapshot_with_nothing_changed_writes_only_its_events() {
    let mut r = record();
    let mut quiet = snapshot(7);
    quiet.vars.clear();
    quiet.physics = None;
    quiet.events = vec![
        Event {
            frame: 6,
            kind: EventKind::Trigger,
            name: "bus_doorfront0".into(),
        },
        Event {
            frame: 7,
            kind: EventKind::Toggle,
            name: "cp_light".into(),
        },
    ];
    r.message(&ToLauncher::Snapshot(quiet.clone())).unwrap();
    quiet.events.clear();
    r.message(&ToLauncher::Snapshot(quiet)).unwrap();
    let l = lines(r);
    assert_eq!(l.len(), 3);
    assert_eq!(l[1]["kind"], "trigger");
    assert_eq!(l[2]["kind"], "toggle");
}

#[test]
fn only_the_parts_a_snapshot_has_are_in_its_line() {
    let mut r = record();
    let mut vars_only = snapshot(9);
    vars_only.physics = None;
    vars_only.events.clear();
    r.message(&ToLauncher::Snapshot(vars_only)).unwrap();
    let l = lines(r);
    assert!(l[1].get("phys").is_none(), "{}", l[1]);
    assert_eq!(l[1]["vars"]["throttle_in"], 0.5);
}

#[test]
fn a_marker_is_a_line_with_its_time_kind_and_note() {
    let mut r = record();
    r.marker(5122, 85.4, "hard_brake", "3.4 m/s² at 42 km/h")
        .unwrap();
    // (a marker changes nothing: the run stays a 1:1 run)
    assert_eq!(r.commands(), 0);
    let l = lines(r);
    assert_eq!(
        l[1],
        json!({ "t": "mark", "frame": 5122, "sim_s": 85.4, "kind": "hard_brake",
            "note": "3.4 m/s² at 42 km/h" })
    );
}

#[test]
fn an_applied_command_is_a_line_and_marks_the_run() {
    let mut r = record();
    assert_eq!(r.commands(), 0);
    for (frame, command) in [
        (
            10,
            Command::SetVariable {
                name: "throttle_in".into(),
                value: VarValue::Float(1.0),
            },
        ),
        (11, Command::Reload { file_index: 3 }),
        (
            12,
            Command::Subscribe {
                names: vec!["a".into(), "b".into()],
            },
        ),
    ] {
        r.message(&ToLauncher::Applied { frame, command }).unwrap();
    }
    assert_eq!(r.commands(), 3);
    let l = lines(r);
    assert_eq!(
        l[1],
        json!({ "t": "cmd", "frame": 10, "cmd": { "set": "throttle_in", "value": 1.0 } })
    );
    assert_eq!(
        l[2],
        json!({ "t": "cmd", "frame": 11, "cmd": { "reload": 3 } })
    );
    assert_eq!(
        l[3],
        json!({ "t": "cmd", "frame": 12, "cmd": { "subscribe": ["a", "b"] } })
    );
}

#[test]
fn a_hello_and_a_rejected_command_are_no_part_of_the_record() {
    let mut r = record();
    r.message(&ToLauncher::Hello(hello())).unwrap();
    r.message(&ToLauncher::Rejected {
        reason: "no such variable".into(),
    })
    .unwrap();
    assert_eq!(r.commands(), 0);
    assert_eq!(lines(r).len(), 1);
}

#[test]
fn a_name_with_quotes_or_a_line_break_stays_one_line() {
    let mut r = record();
    let mut odd = snapshot(3);
    odd.physics = None;
    odd.events.clear();
    odd.vars = vec![("a \"b\"\nc".into(), VarValue::Text("x\ny".into()))];
    r.message(&ToLauncher::Snapshot(odd)).unwrap();
    let l = lines(r);
    assert_eq!(l.len(), 2);
    assert_eq!(l[1]["vars"]["a \"b\"\nc"], "x\ny");
}

#[test]
fn a_number_that_is_none_is_written_as_null() {
    let mut r = record();
    let mut odd = snapshot(3);
    odd.physics = None;
    odd.events.clear();
    odd.vars = vec![("nan".into(), VarValue::Float(f32::NAN))];
    r.message(&ToLauncher::Snapshot(odd)).unwrap();
    assert_eq!(lines(r)[1]["vars"]["nan"], Value::Null);
}

#[test]
fn a_record_at_its_cap_ends_with_the_truncated_line_and_takes_no_more() {
    let cap = 600;
    let mut r = RunRecord::start(Vec::new(), cap, &hello(), started()).unwrap();
    for frame in 10..200 {
        // (a dropped line is no error)
        r.message(&ToLauncher::Snapshot(snapshot(frame))).unwrap();
        r.message(&ToLauncher::Applied {
            frame,
            command: Command::Reload { file_index: 1 },
        })
        .unwrap();
    }
    assert!(r.truncated());
    let kept_commands = r.commands();
    let text = String::from_utf8(r.finish().unwrap()).unwrap();
    assert!(text.len() as u64 <= cap, "{} bytes", text.len());
    assert!(text.ends_with(TRUNCATED_LINE), "{text}");
    assert_eq!(text.matches("\"truncated\"").count(), 1);
    // every line is whole, and the commands counted are the ones written
    let l: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(l.last().unwrap(), &json!({ "t": "truncated" }));
    assert_eq!(
        l.iter().filter(|v| v["t"] == "cmd").count() as u64,
        kept_commands
    );
}

#[test]
fn a_record_too_small_for_its_header_is_only_the_truncated_line() {
    let r = RunRecord::start(Vec::new(), 30, &hello(), started()).unwrap();
    assert!(r.truncated());
    assert_eq!(
        String::from_utf8(r.finish().unwrap()).unwrap(),
        TRUNCATED_LINE
    );
}

#[test]
fn every_line_starts_with_its_kind() {
    let mut r = record();
    r.message(&ToLauncher::Snapshot(snapshot(5120))).unwrap();
    r.message(&ToLauncher::Applied {
        frame: 5121,
        command: Command::Reload { file_index: 0 },
    })
    .unwrap();
    let text = String::from_utf8(r.finish().unwrap()).unwrap();
    let starts: Vec<&str> = text.lines().map(|l| &l[..l.find(',').unwrap()]).collect();
    assert_eq!(
        starts,
        [
            "{\"t\":\"run\"",
            "{\"t\":\"snap\"",
            "{\"t\":\"ev\"",
            "{\"t\":\"cmd\""
        ]
    );
}

/// A record begun in a run that was changed before says so in a line of its own.
#[test]
fn a_run_changed_before_the_record_is_marked() {
    let mut r = record();
    r.changed_before(5120, 2).unwrap();
    assert_eq!(r.commands(), 0);
    let lines = lines(r);
    assert_eq!(
        lines.last().unwrap(),
        &json!({"t": "changed", "frame": 5120, "commands": 2})
    );
}

/// The object the snapshots are of has a line of its own, and is no command: the run stays
/// a 1:1 run.
#[test]
fn the_object_watched_has_its_line() {
    let mut record = record();
    record
        .object(5120, "Player's vehicle: MAN_SD200/MAN_SD80.bus")
        .unwrap();
    assert_eq!(record.commands(), 0);
    let lines = lines(record);
    assert_eq!(
        lines[1],
        json!({"t": "obj", "frame": 5120, "name": "Player's vehicle: MAN_SD200/MAN_SD80.bus"})
    );
}

/// A file value given and the file values put back are `cmd` lines of their own, read back
/// as the same commands and said as the panel says them.
#[test]
fn a_cargo_is_a_line_read_back_alike() {
    use omsi_devtools_record::Line;
    let mut r = record();
    let given = Command::SetCargo {
        weights: vec![[0.2, 3.3, 0.96, 120.0], [-0.9, -3.0, 0.22, 80.0]],
    };
    r.message(&ToLauncher::Applied {
        frame: 10,
        command: given.clone(),
    })
    .unwrap();
    assert_eq!(r.commands(), 1, "a cargo marks the run as changed");
    let l = lines(r);
    let line = serde_json::from_value::<Line>(l[1].clone()).unwrap();
    assert_eq!(l[1]["t"], "cmd");
    assert!(l[1]["cmd"]["cargo"].is_array());
    match line {
        Line::Cmd { cmd, .. } => assert_eq!(cmd.command(), Some(given.clone())),
        other => panic!("{other:?}"),
    }
    assert_eq!(given.text(|v| v.to_string()), "cargo = 200 kg in 2 weights");
}

#[test]
fn a_file_value_and_its_revert_are_lines_read_back_alike() {
    use omsi_devtools_record::Line;
    let mut r = record();
    let given = Command::SetFileValue {
        key: "newachse 2 achse_feder".into(),
        values: vec![210000.0, -0.0, 0.25],
    };
    for (frame, command) in [(10, given.clone()), (11, Command::RevertFileValues)] {
        r.message(&ToLauncher::Applied { frame, command }).unwrap();
    }
    assert_eq!(r.commands(), 2);
    let l = lines(r);
    assert_eq!(
        l[1],
        json!({ "t": "cmd", "frame": 10,
                "cmd": { "file_value": "newachse 2 achse_feder", "values": [210000.0, -0.0, 0.25] } })
    );
    assert_eq!(
        l[2],
        json!({ "t": "cmd", "frame": 11, "cmd": { "revert": "file_values" } })
    );
    let back = |v: &serde_json::Value| match serde_json::from_value::<Line>(v.clone()).unwrap() {
        Line::Cmd { cmd, .. } => cmd.command(),
        other => panic!("{other:?}"),
    };
    assert_eq!(back(&l[1]), Some(given.clone()));
    assert_eq!(back(&l[2]), Some(Command::RevertFileValues));
    assert_eq!(
        given.text(|v| v.to_string()),
        "newachse 2 achse_feder = 210000 0 0.25"
    );
    // (a revert of something this build does not know is no command)
    let other = json!({ "t": "cmd", "frame": 12, "cmd": { "revert": "sounds" } });
    assert_eq!(back(&other), None);
}

/// A script reload and a sound reload are `cmd` lines `{"reload":"scripts"}` and
/// `{"reload":"sounds"}`, read back as the same commands and said as the panel says them.
#[test]
fn the_reloads_are_lines_read_back_alike() {
    use omsi_devtools_record::Line;
    let mut r = record();
    for (frame, command) in [(7, Command::ReloadScripts), (8, Command::ReloadSounds)] {
        r.message(&ToLauncher::Applied { frame, command }).unwrap();
    }
    let l = lines(r);
    assert_eq!(
        l[1],
        json!({ "t": "cmd", "frame": 7, "cmd": { "reload": "scripts" } })
    );
    assert_eq!(
        l[2],
        json!({ "t": "cmd", "frame": 8, "cmd": { "reload": "sounds" } })
    );
    let back = |v: &serde_json::Value| match serde_json::from_value::<Line>(v.clone()).unwrap() {
        Line::Cmd { cmd, .. } => cmd.command(),
        other => panic!("{other:?}"),
    };
    assert_eq!(back(&l[1]), Some(Command::ReloadScripts));
    assert_eq!(back(&l[2]), Some(Command::ReloadSounds));
    assert_eq!(
        Command::ReloadSounds.text(|v| v.to_string()),
        "reload sounds"
    );
}
