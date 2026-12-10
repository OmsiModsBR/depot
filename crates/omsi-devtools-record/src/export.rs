//! A copy of a record to hand to someone else: every line goes through a redaction that
//! takes the computer's private names out of it (the user's folder, the account's and the
//! computer's names, the game's folder), and the copy goes to a folder of its own, so that
//! the records kept are never touched.

use std::borrow::Cow;
use std::io::{BufRead, BufWriter, Write};
use std::path::{Path, PathBuf};

/// The folder of the copies, in the records' folder.
pub const EXPORTS_DIR: &str = "record-exports";
/// What a copy's name ends with, before its extension (`run-20261122-101500-shared.jsonl`).
pub const EXPORT_SUFFIX: &str = "-shared";

/// What became of a copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    /// The copy's file.
    pub path: PathBuf,
    /// How many lines the redaction changed.
    pub changed_lines: u64,
}

/// Copy the record `record` into the folder `out_dir` (made when it is not there), each
/// line as `redact` gives it back. A line the redaction would leave as no JSON is written
/// as JSON again with each of its texts redacted; a line that was no JSON is left out (it
/// may hold anything). The copy is written beside its final name and renamed when whole, so
/// that a copy cut short never stands under that name.
pub fn export_redacted(
    record: &Path,
    out_dir: &Path,
    redact: impl Fn(&str) -> Cow<'_, str>,
) -> std::io::Result<Exported> {
    let stem = record
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name"))?;
    std::fs::create_dir_all(out_dir)?;
    let path = out_dir.join(format!("{stem}{EXPORT_SUFFIX}.jsonl"));
    let partial = out_dir.join(format!("{stem}{EXPORT_SUFFIX}.jsonl.part"));
    let input = std::io::BufReader::new(std::fs::File::open(record)?);
    let mut out = BufWriter::new(std::fs::File::create(&partial)?);
    let mut changed_lines = 0;
    let written = (|| {
        for line in input.lines() {
            let line = line?;
            if serde_json::from_str::<serde_json::Value>(&line).is_err() {
                continue;
            }
            let clean = redact(&line);
            let clean = if serde_json::from_str::<serde_json::Value>(&clean).is_ok() {
                clean.into_owned()
            } else {
                let mut v: serde_json::Value = serde_json::from_str(&line)?;
                redact_value(&mut v, &redact);
                v.to_string()
            };
            if clean != line {
                changed_lines += 1;
            }
            out.write_all(clean.as_bytes())?;
            out.write_all(b"\n")?;
        }
        out.flush()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    drop(out);
    std::fs::rename(&partial, &path)?;
    Ok(Exported {
        path,
        changed_lines,
    })
}

/// Every text of `v`, its keys included, through `redact`.
fn redact_value(v: &mut serde_json::Value, redact: &impl Fn(&str) -> Cow<'_, str>) {
    match v {
        serde_json::Value::String(s) => *s = redact(s).into_owned(),
        serde_json::Value::Array(items) => {
            for item in items {
                redact_value(item, redact);
            }
        }
        serde_json::Value::Object(map) => {
            let old = std::mem::take(map);
            for (k, mut item) in old {
                redact_value(&mut item, redact);
                map.insert(redact(&k).into_owned(), item);
            }
        }
        _ => {}
    }
}
