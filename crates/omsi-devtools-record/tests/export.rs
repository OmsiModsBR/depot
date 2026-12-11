//! A record handed to someone else: a copy in a folder of its own, each line redacted.

use omsi_devtools_record::{export_redacted, EXPORT_SUFFIX};
use std::borrow::Cow;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("depot_export_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The made-up user's folder, as a test's redaction replaces it (in a decoded text, whose
/// backslashes are single).
fn redact(text: &str) -> Cow<'_, str> {
    if text.contains("zq7fake") {
        Cow::Owned(text.replace(r"C:\Users\zq7fake", "USER_FOLDER"))
    } else {
        Cow::Borrowed(text)
    }
}

fn nothing_left(_: &str) -> bool {
    false
}

#[test]
fn a_copy_is_redacted_line_by_line_and_the_record_stays() {
    let d = dir("copy");
    let record = d.join("run-20261122-101500.jsonl");
    let text = concat!(
        "{\"t\":\"run\",\"protocol\":3,\"build\":\"0.3.0\",\"started\":\"2026-11-22T10:15:00Z\"}\n",
        "{\"t\":\"snap\",\"frame\":1,\"sim_s\":1.0,\"vars\":{\"path\":\"C:\\\\Users\\\\zq7fake\\\\Documents\\\\x.txt\"}}\n",
        "not json\n",
        "{\"t\":\"truncated\"}\n",
    );
    std::fs::write(&record, text).unwrap();
    let out = d.join("record-exports");
    let done = export_redacted(&record, &out, redact, nothing_left).unwrap();
    assert_eq!(
        done.path,
        out.join(format!("run-20261122-101500{EXPORT_SUFFIX}.jsonl"))
    );
    assert_eq!((done.changed_lines, done.left_out_lines), (1, 1));
    let copy = std::fs::read_to_string(&done.path).unwrap();
    assert!(!copy.contains("zq7fake"), "{copy}");
    let lines: Vec<serde_json::Value> = copy
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // (the line that was no JSON is left out; the rest keep their order and their `t` first)
    assert_eq!(lines.len(), 3);
    assert!(copy.lines().all(|l| l.starts_with("{\"t\":")));
    assert_eq!(lines[1]["vars"]["path"], "USER_FOLDER\\Documents\\x.txt");
    assert_eq!(std::fs::read_to_string(&record).unwrap(), text);
    assert!(!out.join("run-20261122-101500-shared.jsonl.part").exists());
    std::fs::remove_dir_all(&d).unwrap();
}

/// Each text is redacted as it reads, decoded: a path after an escape is found, an escape
/// is never taken for a separator, and keys are texts too.
#[test]
fn texts_are_redacted_decoded_and_encoded_again() {
    let d = dir("decoded");
    let record = d.join("run-1.jsonl");
    std::fs::write(
        &record,
        concat!(
            "{\"t\":\"snap\",\"vars\":{\"m\":\"err:\\nC:\\\\Users\\\\zq7fake\\\\a.txt\",",
            "\"C:\\\\Users\\\\zq7fake\\\\k\":1,\"n\":\"hello\\nbye\"}}\n",
        )
        .as_bytes()
        .iter()
        .copied()
        .chain([b'{', 0xff, b'}', b'\n'])
        .collect::<Vec<u8>>(),
    )
    .unwrap();
    let suspect = |line: &str| line.contains("hello");
    let done = export_redacted(&record, &d.join("out"), redact, suspect).unwrap();
    let copy = std::fs::read_to_string(&done.path).unwrap();
    assert!(!copy.contains("zq7fake"), "{copy}");
    let v: serde_json::Value = serde_json::from_str(copy.lines().next().unwrap()).unwrap();
    assert_eq!(v["vars"]["m"], "err:\nUSER_FOLDER\\a.txt");
    assert_eq!(v["vars"]["USER_FOLDER\\k"], 1);
    assert_eq!(v["vars"]["n"], "hello\nbye");
    // (the order of the line stays: `t` first)
    assert!(copy.starts_with("{\"t\":\"snap\""));
    // a line that is not UTF-8 is left out; a line still holding a name is counted
    assert_eq!((done.left_out_lines, done.suspect_lines), (1, 1));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_record_that_is_not_there_is_an_error() {
    let d = dir("missing");
    assert!(export_redacted(
        &d.join("run-none.jsonl"),
        &d.join("out"),
        redact,
        nothing_left
    )
    .is_err());
    std::fs::remove_dir_all(&d).unwrap();
}

/// A damaged line, cut anywhere (inside a text, after a backslash), gives none: it is
/// never a panic.
#[test]
fn a_damaged_line_gives_none_wherever_it_is_cut() {
    let whole = r#"{"t":"obj","name":"C:\\Users\\zq7fake\\a \"b\".bus","n":[1,"\u00e9"]}"#;
    assert!(omsi_devtools_record::redact_line(whole, &redact).is_some());
    for cut in (0..whole.len()).filter(|&n| whole.is_char_boundary(n)) {
        assert_eq!(
            omsi_devtools_record::redact_line(&whole[..cut], &redact),
            None,
            "{}",
            &whole[..cut]
        );
    }
}
