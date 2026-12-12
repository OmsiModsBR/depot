//! The Diagnostics page's Developer tab: the run records listed newest first, and a copy to
//! share without the computer's private names.

use omsi_launcher_ui::window::{copy_redactor, records_of, RecordFile};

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
