//! The Constants page: the constfiles of the chosen object's scripts, file by file in the
//! order they were read, with every `[const]` and `[newcurve]` each gives. The values are
//! those the scripts were compiled with (the files as they were at the load or the last
//! reload of the scripts), not the files as they are on the disk now.

use omsi_script::Program;
use std::sync::Arc;

/// One constfile as the scripts were compiled with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConstFileShown {
    /// Its name as the panel writes it: its folder and its file.
    pub file: String,
    /// False when the file could not be read (the scripts have none of its values).
    pub read: bool,
    /// Its `[const]` lines, name and value, in the file's order.
    pub consts: Vec<(String, f32)>,
    /// Its curves, name and points `(x, y)`, in the file's order.
    pub curves: Vec<(String, Vec<(f32, f32)>)>,
}

/// A line of the Constants page.
#[derive(Clone, Debug, PartialEq)]
pub enum ConstRow {
    /// A file's head: its name, and whether it was read.
    File { file: String, read: bool },
    /// A constant. `replaced`: a later line gives a value of the same name, which is the
    /// one the scripts use.
    Const {
        name: String,
        value: f32,
        replaced: bool,
    },
    /// A curve and how many points it has; `replaced` as for a constant.
    Curve {
        name: String,
        points: usize,
        replaced: bool,
    },
    /// A point of the curve above it.
    Point { x: f32, y: f32 },
}

impl ConstRow {
    /// The name the filter looks at: a constant's or a curve's (a file's head and a point
    /// have none of their own).
    pub fn name(&self) -> Option<&str> {
        match self {
            ConstRow::Const { name, .. } | ConstRow::Curve { name, .. } => Some(name),
            ConstRow::File { .. } | ConstRow::Point { .. } => None,
        }
    }
}

/// The page's lines for `files`: each file's head, then its constants, then its curves,
/// each followed by its points. A name given again later (in the same file or a later one,
/// its ASCII letters in any case, as the compiler compares names) marks the earlier line as
/// replaced, as the compiler keeps the last value.
pub fn const_rows(files: &[ConstFileShown]) -> Vec<ConstRow> {
    let last = |names: &mut dyn Iterator<Item = &str>| {
        let mut last = std::collections::HashMap::new();
        for (i, name) in names.enumerate() {
            last.insert(name.to_ascii_lowercase(), i);
        }
        last
    };
    let const_last = last(
        &mut files
            .iter()
            .flat_map(|f| f.consts.iter().map(|(n, _)| n.as_str())),
    );
    let curve_last = last(
        &mut files
            .iter()
            .flat_map(|f| f.curves.iter().map(|(n, _)| n.as_str())),
    );
    let (mut const_no, mut curve_no) = (0usize, 0usize);
    let mut rows = Vec::new();
    for f in files {
        rows.push(ConstRow::File {
            file: f.file.clone(),
            read: f.read,
        });
        for (name, value) in &f.consts {
            rows.push(ConstRow::Const {
                name: name.clone(),
                value: *value,
                replaced: const_last.get(&name.to_ascii_lowercase()) != Some(&const_no),
            });
            const_no += 1;
        }
        for (name, points) in &f.curves {
            rows.push(ConstRow::Curve {
                name: name.clone(),
                points: points.len(),
                replaced: curve_last.get(&name.to_ascii_lowercase()) != Some(&curve_no),
            });
            curve_no += 1;
            rows.extend(points.iter().map(|&(x, y)| ConstRow::Point { x, y }));
        }
    }
    rows
}

/// The places in `rows` the page shows with the filter `filter`: everything when it is
/// empty; otherwise the constants and curves whose name has it (any case), a curve with its
/// points, each under its file's head.
pub fn const_rows_shown(rows: &[ConstRow], filter: &str) -> Vec<usize> {
    if filter.trim().is_empty() {
        return (0..rows.len()).collect();
    }
    let mut shown = Vec::new();
    let mut head: Option<usize> = None;
    let mut in_curve = false;
    for (i, row) in rows.iter().enumerate() {
        match row {
            ConstRow::File { .. } => {
                head = Some(i);
                in_curve = false;
            }
            ConstRow::Point { .. } => {
                if in_curve {
                    shown.push(i);
                }
            }
            ConstRow::Const { name, .. } | ConstRow::Curve { name, .. } => {
                let passes = super::inspect::passes(name, filter);
                in_curve = passes && matches!(row, ConstRow::Curve { .. });
                if passes {
                    if let Some(h) = head.take() {
                        shown.push(h);
                    }
                    shown.push(i);
                }
            }
        }
    }
    shown
}

/// The Constants page's lines of the object last read, and what they are of.
#[derive(Clone, Debug, Default)]
pub struct ConstPage {
    /// The object and its program the lines were made from: another object, or the program
    /// a reload put in place, makes them again. The program is held, so that it stays the
    /// one it is while the page shows it (an address alone could be another program's
    /// after a reload dropped this one).
    of: Option<(super::inspect::Target, Arc<Program>)>,
    pub rows: Arc<Vec<ConstRow>>,
}

impl ConstPage {
    /// The lines of `target`'s program `program`, made by `files` when they are not those
    /// already kept.
    pub fn take(
        &mut self,
        target: super::inspect::Target,
        program: &Arc<Program>,
        files: impl FnOnce() -> Vec<ConstFileShown>,
    ) {
        let kept = self
            .of
            .as_ref()
            .is_some_and(|(t, p)| *t == target && Arc::ptr_eq(p, program));
        if !kept {
            self.of = Some((target, Arc::clone(program)));
            self.rows = Arc::new(const_rows(&files()));
        }
    }

    /// The object has no program to show (it is not there): no lines.
    pub fn clear(&mut self) {
        *self = ConstPage::default();
    }
}
