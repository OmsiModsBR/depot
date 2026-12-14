//! A copy of a record to hand to someone else: every text of every line goes through a
//! redaction that takes the computer's private names out of it (the user's folder, the
//! account's and the computer's names, the game's folder), and the copy goes to a folder of
//! its own, so that the records kept are never touched.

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
    /// How many lines were left out: no JSON, or not UTF-8 (a line may then hold anything).
    pub left_out_lines: u64,
    /// How many lines of the copy still hold a private name where the redaction does not
    /// look for one (a script's text, say): the copy wants a look before it is sent.
    pub suspect_lines: u64,
}

/// Copy the record `record` into the folder `out_dir` (made when it is not there). Each
/// line that is JSON is copied with every text in it, keys included, as `redact` gives it
/// back, decoded first (a path after an escape such as `\n` is a path like any other) and
/// encoded again; the rest of the line stays as it was, in its order. A line that is no
/// JSON is left out. `still_private` says whether a line of the copy still holds a private
/// name. The copy is written beside its final name and renamed when whole, so that a copy
/// cut short never stands under that name.
pub fn export_redacted(
    record: &Path,
    out_dir: &Path,
    redact: impl Fn(&str) -> Cow<'_, str>,
    still_private: impl Fn(&str) -> bool,
) -> std::io::Result<Exported> {
    let stem = record
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "no file name"))?;
    std::fs::create_dir_all(out_dir)?;
    let path = out_dir.join(format!("{stem}{EXPORT_SUFFIX}.jsonl"));
    let partial = out_dir.join(format!("{stem}{EXPORT_SUFFIX}.jsonl.part"));
    let mut input = std::io::BufReader::new(std::fs::File::open(record)?);
    let mut out = BufWriter::new(std::fs::File::create(&partial)?);
    let mut done = Exported {
        path: path.clone(),
        changed_lines: 0,
        left_out_lines: 0,
        suspect_lines: 0,
    };
    let written = (|| {
        let mut raw = Vec::new();
        loop {
            raw.clear();
            if input.read_until(b'\n', &mut raw)? == 0 {
                break;
            }
            let Ok(line) = std::str::from_utf8(&raw) else {
                done.left_out_lines += 1;
                continue;
            };
            let line = line.trim_end_matches(['\n', '\r']);
            if line.trim().is_empty() {
                continue;
            }
            let Some(clean) = redact_line(line, &redact) else {
                done.left_out_lines += 1;
                continue;
            };
            if clean != line {
                done.changed_lines += 1;
            }
            if still_private(&clean) {
                done.suspect_lines += 1;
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
    Ok(done)
}

/// The JSON line `line` with each of its texts (keys too) decoded, passed through `redact`
/// and encoded again, everything between them as it was; none when it is no JSON. The scan
/// checks every index itself, so a damaged line gives none rather than a panic, whatever
/// was checked before it.
pub fn redact_line(line: &str, redact: &impl Fn(&str) -> Cow<'_, str>) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(line).ok()?;
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len());
    let mut copied = 0;
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b != b'"' {
            i += 1;
            continue;
        }
        // (a quote outside a text starts one, which ends at the next quote that no
        // backslash escapes; a line that ends first is no JSON)
        let start = i;
        i += 1;
        loop {
            match *bytes.get(i)? {
                b'"' => break,
                b'\\' => i += 2,
                _ => i += 1,
            }
        }
        i += 1;
        let literal = line.get(start..i)?;
        let text: String = serde_json::from_str(literal).ok()?;
        let clean = redact(&text);
        if clean != text {
            out.push_str(line.get(copied..start)?);
            out.push_str(&serde_json::to_string(clean.as_ref()).ok()?);
            copied = i;
        }
    }
    out.push_str(line.get(copied..)?);
    Some(out)
}
