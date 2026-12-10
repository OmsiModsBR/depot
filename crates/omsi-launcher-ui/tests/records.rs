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
