//! The Diagnostics page's Developer tab: the run records listed newest first, and a copy to
//! share without the computer's private names, and the viewer of one.

use omsi_devtools_record::{RecordPart, RecordView, Series};
use omsi_launcher_ui::window::{
    clock_text, copy_redactor, graph_columns, number_text, records_of, start_reading, take_reading,
    GraphColumn, OpenRecord, RecordFile, RecordsView,
};

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("depot_records_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn the_records_are_listed_newest_first_and_other_files_are_not() {
    let d = dir("list");
    for name in [
        "run-20261122-101500.jsonl",
        "run-20261123-090000.jsonl",
        "run-20261122-101500-2.jsonl",
        "game.log",
        "other.jsonl",
    ] {
        std::fs::write(d.join(name), "{}\n").unwrap();
    }
    let names: Vec<String> = records_of(&d).into_iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        [
            "run-20261123-090000.jsonl",
            "run-20261122-101500-2.jsonl",
            "run-20261122-101500.jsonl"
        ]
    );
    assert_eq!(records_of(&d)[0].bytes, 3);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_record_s_start_is_read_from_its_name() {
    let rec = |name: &str| RecordFile {
        path: name.into(),
        name: name.into(),
        bytes: 0,
    };
    assert_eq!(
        rec("run-20261122-101500.jsonl").started(),
        "2026-11-22 10:15:00 UTC"
    );
    assert_eq!(
        rec("run-20261122-101500-2.jsonl").started(),
        "2026-11-22 10:15:00 UTC (2)"
    );
    assert_eq!(rec("run-odd.jsonl").started(), "run-odd.jsonl");
}

#[test]
fn the_copy_s_redaction_takes_the_game_folder_out_too() {
    let r = copy_redactor(r"E:\GameLibrary\OMSI");
    assert_eq!(
        r.redact(r#"{"name":"E:\\GameLibrary\\OMSI\\Vehicles\\x.bus"}"#),
        r#"{"name":"GAME_FOLDER\\Vehicles\\x.bus"}"#
    );
    // (no folder chosen: the user's folder and names only)
    let plain = copy_redactor("  ");
    assert_eq!(plain.redact(r"E:\GameLibrary\OMSI"), r"E:\GameLibrary\OMSI");
}

fn file(name: &str) -> RecordFile {
    RecordFile {
        path: name.into(),
        name: name.into(),
        bytes: 0,
    }
}

fn series(points: &[(f64, f32)]) -> Series {
    Series {
        points: points.to_vec(),
    }
}

/// A record of a bus from 10 s to 20 s with the physics' speed and two variables, then a
/// tram with one variable.
fn two_objects() -> RecordView {
    RecordView {
        parts: vec![
            RecordPart {
                name: "bus".into(),
                from_s: 10.0,
                to_s: 20.0,
                numbers: vec![
                    ("Speed (km/h)".into(), series(&[(10.0, 0.0), (15.0, 30.5)])),
                    ("Throttle".into(), series(&[(10.0, 0.25)])),
                    ("engine_n".into(), series(&[(12.0, 700.0)])),
                    ("door_0".into(), series(&[(10.0, 1.0)])),
                ],
                texts: [("ibis_line".to_string(), vec![(11.0, "92".to_string())])].into(),
            },
            RecordPart {
                name: "tram".into(),
                from_s: 20.0,
                to_s: 25.0,
                numbers: vec![("pantograph".into(), series(&[(20.0, 1.0)]))],
                ..Default::default()
            },
        ],
        from_s: 10.0,
        to_s: 25.0,
        ..Default::default()
    }
}

#[test]
fn an_opened_record_graphs_speed_and_throttle_first_with_the_cursor_at_its_start() {
    let mut open = OpenRecord::new(file("run.jsonl"), two_objects());
    assert_eq!(open.part, 0);
    assert_eq!(open.cursor_s, 10.0);
    // speed, throttle (no brake in this record), then the first value left
    assert_eq!(open.graphs, [Some(0), Some(1), Some(2)]);
    open.show_part(1);
    assert_eq!((open.cursor_s, open.graphs), (20.0, [Some(0), None, None]));
}

#[test]
fn a_graph_keeps_its_place_and_a_second_click_takes_it_away() {
    let mut open = OpenRecord::new(file("run.jsonl"), two_objects());
    // every place taken: the first place first, then the next
    open.toggle_graph(3);
    assert_eq!(open.graphs, [Some(3), Some(1), Some(2)]);
    open.toggle_graph(1);
    assert_eq!(open.graphs, [Some(3), None, Some(2)]);
    assert_eq!(open.graph_of(2), Some(2));
    // a free place is taken before any other
    open.toggle_graph(0);
    assert_eq!(open.graphs, [Some(3), Some(0), Some(2)]);
}

#[test]
fn the_values_at_the_cursor_are_the_last_written_by_then() {
    let mut open = OpenRecord::new(file("run.jsonl"), two_objects());
    open.cursor_to(11.5);
    let rows = open.values_at_cursor();
    assert_eq!(
        rows,
        [
            ("Speed (km/h)".to_string(), "0".to_string()),
            ("Throttle".to_string(), "0.25".to_string()),
            // not yet written at 11.5 s
            ("engine_n".to_string(), "–".to_string()),
            ("door_0".to_string(), "1".to_string()),
            ("ibis_line".to_string(), "\"92\"".to_string()),
        ]
    );
    // the cursor stays inside the record
    open.cursor_to(99.0);
    assert_eq!(open.cursor_s, 25.0);
    open.cursor_to(f64::NAN);
    assert_eq!(open.cursor_s, 10.0);
    assert_eq!(open.length_s(), 15.0);
}

#[test]
fn numbers_and_times_are_written_short() {
    assert_eq!(number_text(30.5), "30.5");
    assert_eq!(number_text(0.12345), "0.123");
    assert_eq!(number_text(-0.0001), "0");
    assert_eq!(number_text(f32::NAN), "none");
    assert_eq!(clock_text(0.0), "00:00.0");
    assert_eq!(clock_text(83.44), "01:23.4");
    assert_eq!(clock_text(3_723.0), "1:02:03.0");
}

#[test]
fn a_record_is_read_on_a_thread_of_its_own_and_opened() {
    let d = dir("view");
    let path = d.join("run-20261122-101500.jsonl");
    std::fs::write(
        &path,
        concat!(
            "{\"t\":\"run\",\"protocol\":3,\"build\":\"0.3.0\",\"started\":\"2026-11-22T10:15:00Z\"}\n",
            "{\"t\":\"obj\",\"frame\":1,\"name\":\"bus\"}\n",
            "{\"t\":\"snap\",\"frame\":1,\"sim_s\":5.0,\"vars\":{\"a\":1.0}}\n",
            "{\"t\":\"mark\",\"frame\":2,\"sim_s\":5.5,\"kind\":\"manual\",\"note\":\"1\"}\n",
        ),
    )
    .unwrap();
    let mut view = RecordsView::default();
    start_reading(&mut view, &records_of(&d)[0]);
    for _ in 0..200 {
        take_reading(&mut view);
        if view.open.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let open = view.open.as_ref().expect("the record was opened");
    assert_eq!(open.file.name, "run-20261122-101500.jsonl");
    assert_eq!(open.view.parts[0].name, "bus");
    assert_eq!(open.view.moments[0].kind, "manual");
    let mut open = view.open.take().unwrap();
    assert_eq!(open.moment_at_cursor(), None);
    open.cursor_to(6.0);
    assert_eq!(open.moment_at_cursor(), Some(0));
    std::fs::remove_dir_all(&d).unwrap();
}

/// A copy made with the real redaction: none of the made-up machine's private names is left
/// wherever a path stands in a text, and a name that is no piece of a path is counted.
#[test]
fn a_copy_keeps_no_private_path_wherever_it_stands() {
    use omsi_cfg::logfile::{Redactor, GAME_FOLDER};
    let d = dir("e2e");
    let r = Redactor::new(
        &[r"C:\Users\zq7fakeaccount"],
        Some("zq7fakeaccount"),
        Some("ZQ7PCNAME"),
    )
    .with_folder(r"D:\Games\OMSI 2", GAME_FOLDER);
    let texts = [
        r"C:\Users\zq7fakeaccount\a.txt",
        "err:\nC:\\Users\\zq7fakeaccount\\a.txt",
        "a\tC:\\Users\\zq7fakeaccount",
        "say \"C:\\Users\\zq7fakeaccount\\x\"",
        r"C:\\Users\\zq7fakeaccount\\x",
        r"\\ZQ7PCNAME\share\x",
        r"\\?\C:\Users\zq7fakeaccount\x",
        r"C:\Users\ZQ7FAK~1\x",
        "C:/Users/zq7fakeaccount/x",
        "file:///C:/Users/zq7fakeaccount/x",
        r"D:\Games\OMSI 2\Vehicles\x.bus",
        r"d:/games/omsi 2/Maps/x",
    ];
    let mut text = String::new();
    for (i, t) in texts.iter().enumerate() {
        let line = serde_json::json!({"t": "snap", "frame": i, "vars": {"s": t}});
        text.push_str(&line.to_string());
        text.push('\n');
    }
    // a path as a key, and a name that is no piece of a path
    text.push_str("{\"t\":\"snap\",\"vars\":{\"C:\\\\Users\\\\zq7fakeaccount\\\\k\":1}}\n");
    text.push_str("{\"t\":\"snap\",\"vars\":{\"s\":\"made by zq7fakeaccount\"}}\n");
    let record = d.join("run-20261122-101500.jsonl");
    std::fs::write(&record, &text).unwrap();
    let done = omsi_devtools_record::export_redacted(
        &record,
        &d.join("out"),
        |t| r.redact(t),
        |l| r.holds_a_name(l),
    )
    .unwrap();
    let copy = std::fs::read_to_string(&done.path).unwrap();
    let lines: Vec<&str> = copy.lines().collect();
    assert_eq!(lines.len(), texts.len() + 2);
    for (i, line) in lines[..texts.len() + 1].iter().enumerate() {
        let low = line.to_lowercase();
        for private in ["zq7fakeaccount", "zq7fak~1", "zq7pcname", "omsi 2"] {
            assert!(!low.contains(private), "line {i} keeps {private}: {line}");
        }
    }
    assert!(lines[10].contains("GAME_FOLDER"), "{}", lines[10]);
    // the name in plain text stays, and is counted for a look
    assert_eq!(done.suspect_lines, 1);
    assert_eq!(done.changed_lines, texts.len() as u64 + 1);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_graph_shows_the_last_value_and_breaks_where_values_are_none() {
    let values = |first: f32, lowest: f32, highest: f32, last: Option<f32>| GraphColumn::Values {
        first,
        lowest,
        highest,
        last,
    };
    // the value at the record's end is in the last column
    let s = series(&[(0.0, 0.0), (1.0, 10.0)]);
    assert_eq!(
        graph_columns(&s, 0.0, 1.0, 2),
        [
            values(0.0, 0.0, 0.0, Some(0.0)),
            values(10.0, 10.0, 10.0, Some(10.0))
        ]
    );
    // a value that is none breaks the line until a value comes again
    let s = series(&[(0.0, 1.0), (1.0, f32::NAN), (3.0, 2.0)]);
    assert_eq!(
        graph_columns(&s, 0.0, 4.0, 4),
        [
            values(1.0, 1.0, 1.0, Some(1.0)),
            GraphColumn::Breaks,
            GraphColumn::Holds,
            values(2.0, 2.0, 2.0, Some(2.0)),
        ]
    );
    // values as far apart as f32 goes keep their bounds
    let s = series(&[(0.0, f32::MAX), (0.5, -f32::MAX)]);
    assert_eq!(
        graph_columns(&s, 0.0, 1.0, 1),
        [values(f32::MAX, -f32::MAX, f32::MAX, Some(-f32::MAX))]
    );
}
