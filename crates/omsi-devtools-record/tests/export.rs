//! A record handed to someone else: a copy in a folder of its own, each line redacted.

use omsi_devtools_record::{export_redacted, EXPORT_SUFFIX};
use std::borrow::Cow;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("depot_export_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The made-up user's folder, as a test's redaction replaces it.
fn redact(text: &str) -> Cow<'_, str> {
    if text.contains("zq7fake") {
        Cow::Owned(text.replace(r"C:\\Users\\zq7fake", "USER_FOLDER"))
    } else {
        Cow::Borrowed(text)
    }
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
    let done = export_redacted(&record, &out, redact).unwrap();
    assert_eq!(
        done.path,
        out.join(format!("run-20261122-101500{EXPORT_SUFFIX}.jsonl"))
    );
    assert_eq!(done.changed_lines, 1);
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

/// A redaction that would leave a line no JSON: the line is written again from its JSON,
/// each text redacted.
#[test]
fn a_line_the_redaction_breaks_is_redacted_text_by_text() {
    let d = dir("broken");
    let record = d.join("run-1.jsonl");
    std::fs::write(&record, "{\"t\":\"obj\",\"frame\":1,\"name\":\"secret\"}\n").unwrap();
    // (as text the name and a quote after it go; as one text, only the name)
    fn breaking(text: &str) -> Cow<'_, str> {
        Cow::Owned(text.replace("secret\"", "X").replace("secret", "X"))
    }
    let done = export_redacted(&record, &d.join("out"), breaking).unwrap();
    let copy = std::fs::read_to_string(&done.path).unwrap();
    let v: serde_json::Value = serde_json::from_str(copy.trim()).unwrap();
    assert_eq!(v["name"], "X");
    assert_eq!(v["t"], "obj");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_record_that_is_not_there_is_an_error() {
    let d = dir("missing");
    assert!(export_redacted(&d.join("run-none.jsonl"), &d.join("out"), redact).is_err());
    std::fs::remove_dir_all(&d).unwrap();
}
