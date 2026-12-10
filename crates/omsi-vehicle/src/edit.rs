//! The values of a `.bus` / `.ovh` file the developer mode changes: what they are
//! ([`FileKey`]), how a running vehicle's definition takes a changed one
//! ([`FileKey::set`]), and the file written again with the changed values ([`rewrite`]).
//!
//! A rewrite touches only the lines the values stand on: every other byte (comments, blank
//! lines, the order of the blocks, the keys this module knows nothing of, the code page,
//! the line breaks, a last line without a break) is written back as it was read. The new
//! file is read again before it is handed back, and must give the definition the changes
//! asked for and nothing else; when it does not, nothing is written.

use crate::Vehicle;
use omsi_cfg::{CfgFile, CfgReader, TextEncoding};
use std::path::Path;

/// A value of an axle's block (`[newachse]`) the developer mode changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxleValue {
    Long,
    MaxWidth,
    MinWidth,
    WheelDiameter,
    Spring,
    MaxForce,
    Damper,
}

impl AxleValue {
    pub const ALL: [AxleValue; 7] = [
        AxleValue::Long,
        AxleValue::MaxWidth,
        AxleValue::MinWidth,
        AxleValue::WheelDiameter,
        AxleValue::Spring,
        AxleValue::MaxForce,
        AxleValue::Damper,
    ];

    /// The line that names the value in the axle's block.
    pub fn word(self) -> &'static str {
        match self {
            AxleValue::Long => "achse_long",
            AxleValue::MaxWidth => "achse_maxwidth",
            AxleValue::MinWidth => "achse_minwidth",
            AxleValue::WheelDiameter => "achse_raddurchmesser",
            AxleValue::Spring => "achse_feder",
            AxleValue::MaxForce => "achse_maxforce",
            AxleValue::Damper => "achse_daempfer",
        }
    }

    /// Its place in an axle block of the old kind, which lists the values without their
    /// words (`Vehicle::parse`).
    fn place(self) -> usize {
        AxleValue::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }

    fn get(self, a: &crate::Axle) -> f32 {
        match self {
            AxleValue::Long => a.long,
            AxleValue::MaxWidth => a.max_width,
            AxleValue::MinWidth => a.min_width,
            AxleValue::WheelDiameter => a.wheel_diameter,
            AxleValue::Spring => a.spring,
            AxleValue::MaxForce => a.max_force,
            AxleValue::Damper => a.damper,
        }
    }

    fn slot(self, a: &mut crate::Axle) -> &mut f32 {
        match self {
            AxleValue::Long => &mut a.long,
            AxleValue::MaxWidth => &mut a.max_width,
            AxleValue::MinWidth => &mut a.min_width,
            AxleValue::WheelDiameter => &mut a.wheel_diameter,
            AxleValue::Spring => &mut a.spring,
            AxleValue::MaxForce => &mut a.max_force,
            AxleValue::Damper => &mut a.damper,
        }
    }

    /// The least value the physics can take (`None`: any finite number), and whether it may
    /// be that value itself.
    fn least(self) -> Option<(f32, bool)> {
        match self {
            AxleValue::Long => None,
            AxleValue::MaxWidth | AxleValue::WheelDiameter => Some((0.0, false)),
            AxleValue::MinWidth | AxleValue::Spring | AxleValue::MaxForce | AxleValue::Damper => {
                Some((0.0, true))
            }
        }
    }
}

/// A value of the file: a block's lines, every one a number. Its text (`name`, `parse`) is
/// the block's keyword, and for an axle its number (from 1) and the value's word: `mass`,
/// `cog`, `newachse 2 achse_feder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKey {
    /// `[mass]`, tonnes.
    Mass,
    /// `[momentofintertia]`: x, y, z (kg m²).
    MomentOfInertia,
    /// `[boundingbox]`: the size across, along and up, then the centre (m).
    BoundingBox,
    /// `[cog]`: x right, y forward, z up (m).
    Cog,
    /// `[schwerpunkt]`: the height of the centre of gravity (m).
    CogHeight,
    /// `[rollwiderstand]`.
    RollingResistance,
    /// `[rot_pnt_long]` (m).
    RotPntLong,
    /// `[inv_min_turnradius]` (1/m).
    InvMinTurnRadius,
    /// A value of the axle at that place (from 0) of the file's `[newachse]` blocks.
    Axle(usize, AxleValue),
}

/// The keys of the file's physics, in the order the file's blocks are written.
const BODY: [FileKey; 8] = [
    FileKey::Mass,
    FileKey::MomentOfInertia,
    FileKey::BoundingBox,
    FileKey::Cog,
    FileKey::CogHeight,
    FileKey::RollingResistance,
    FileKey::RotPntLong,
    FileKey::InvMinTurnRadius,
];

/// The most values a key has.
pub const VALUES_MOST: usize = 8;

impl FileKey {
    /// The block's keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            FileKey::Mass => "mass",
            FileKey::MomentOfInertia => "momentofintertia",
            FileKey::BoundingBox => "boundingbox",
            FileKey::Cog => "cog",
            FileKey::CogHeight => "schwerpunkt",
            FileKey::RollingResistance => "rollwiderstand",
            FileKey::RotPntLong => "rot_pnt_long",
            FileKey::InvMinTurnRadius => "inv_min_turnradius",
            FileKey::Axle(..) => "newachse",
        }
    }

    /// The key as text: the keyword, and an axle's number and word.
    pub fn name(self) -> String {
        match self {
            FileKey::Axle(i, v) => format!("newachse {} {}", i + 1, v.word()),
            k => k.keyword().to_string(),
        }
    }

    /// The key a text names ([`FileKey::name`]'s), any case.
    pub fn parse(text: &str) -> Option<FileKey> {
        let lower = text.trim().to_ascii_lowercase();
        let mut words = lower.split_whitespace();
        let first = words.next()?;
        if first == "newachse" {
            let n: usize = words.next()?.parse().ok()?;
            let word = words.next()?;
            if words.next().is_some() || n == 0 {
                return None;
            }
            let v = AxleValue::ALL.into_iter().find(|v| v.word() == word)?;
            return Some(FileKey::Axle(n - 1, v));
        }
        if words.next().is_some() {
            return None;
        }
        BODY.into_iter().find(|k| k.keyword() == first)
    }

    /// How many values (lines) it has.
    pub fn count(self) -> usize {
        match self {
            FileKey::MomentOfInertia | FileKey::Cog => 3,
            FileKey::BoundingBox => 6,
            _ => 1,
        }
    }

    /// What each value is, for the lines that show it: none for a key of one value.
    pub fn parts(self) -> &'static [&'static str] {
        match self {
            FileKey::MomentOfInertia | FileKey::Cog => &["x", "y", "z"],
            FileKey::BoundingBox => &[
                "size x", "size y", "size z", "centre x", "centre y", "centre z",
            ],
            _ => &[],
        }
    }

    /// Its values in `def`; none when the file does not give it (no `[cog]`, no `[mass]`,
    /// no such axle), as the file must have a line to write a value to.
    pub fn get(self, def: &Vehicle) -> Option<Vec<f32>> {
        Some(match self {
            FileKey::Mass if def.mass_missing => return None,
            FileKey::Mass => vec![def.mass],
            FileKey::MomentOfInertia => def.moment_of_inertia.to_vec(),
            FileKey::BoundingBox => def.bounding_box?.to_vec(),
            FileKey::Cog => def.cog?.to_vec(),
            FileKey::CogHeight => vec![def.cog_height],
            FileKey::RollingResistance => vec![def.rolling_resistance],
            FileKey::RotPntLong => vec![def.rot_pnt_long],
            FileKey::InvMinTurnRadius => vec![def.inv_min_turn_radius],
            FileKey::Axle(i, v) => vec![v.get(def.axles.get(i)?)],
        })
    }

    /// Why `values` are none the physics can take for this key, if they are not.
    pub fn check(self, values: &[f32]) -> Result<(), String> {
        let name = self.name();
        if values.len() != self.count() {
            return Err(format!("{name} takes {} values", self.count()));
        }
        if values.iter().any(|v| !v.is_finite()) {
            return Err(format!("{name}: not a number"));
        }
        let above_zero = |vs: &[f32]| vs.iter().all(|v| *v > 0.0);
        let ok = match self {
            FileKey::Mass | FileKey::MomentOfInertia => above_zero(values),
            FileKey::BoundingBox => above_zero(&values[..3]),
            FileKey::RollingResistance | FileKey::InvMinTurnRadius => values[0] >= 0.0,
            FileKey::Cog | FileKey::CogHeight | FileKey::RotPntLong => true,
            FileKey::Axle(_, v) => match v.least() {
                None => true,
                Some((least, true)) => values[0] >= least,
                Some((least, false)) => values[0] > least,
            },
        };
        if ok {
            Ok(())
        } else {
            Err(format!("{name}: out of range"))
        }
    }

    /// Give the key `values` in `def` (checked by [`FileKey::check`]); an error, and `def`
    /// as it was, when the file does not give the key or the values are none it takes.
    pub fn set(self, def: &mut Vehicle, values: &[f32]) -> Result<(), String> {
        self.check(values)?;
        if self.get(def).is_none() {
            return Err(format!("{}: not in the file", self.name()));
        }
        match self {
            FileKey::Mass => def.mass = values[0],
            FileKey::MomentOfInertia => def.moment_of_inertia.copy_from_slice(values),
            FileKey::BoundingBox => {
                if let Some(bb) = def.bounding_box.as_mut() {
                    bb.copy_from_slice(values);
                }
            }
            FileKey::Cog => {
                if let Some(cog) = def.cog.as_mut() {
                    cog.copy_from_slice(values);
                }
            }
            FileKey::CogHeight => def.cog_height = values[0],
            FileKey::RollingResistance => def.rolling_resistance = values[0],
            FileKey::RotPntLong => def.rot_pnt_long = values[0],
            FileKey::InvMinTurnRadius => def.inv_min_turn_radius = values[0],
            FileKey::Axle(i, v) => {
                if let Some(a) = def.axles.get_mut(i) {
                    *v.slot(a) = values[0];
                }
            }
        }
        Ok(())
    }
}

/// The physics keys `def`'s file gives, in the file's order of blocks: the body's, then each
/// axle's.
pub fn physics_keys(def: &Vehicle) -> Vec<FileKey> {
    let mut keys: Vec<FileKey> = BODY.into_iter().filter(|k| k.get(def).is_some()).collect();
    for i in 0..def.axles.len() {
        keys.extend(AxleValue::ALL.into_iter().map(|v| FileKey::Axle(i, v)));
    }
    keys
}

/// A value as the file gets it: the shortest decimal that reads back as the same number.
pub fn value_text(v: f32) -> String {
    let t = format!("{v}");
    if t == "-0" {
        "0".to_string()
    } else {
        t
    }
}

/// Why a file is not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewriteError {
    /// Its bytes do not come back from its lines (broken UTF-16): it cannot be written
    /// without changing more than the values.
    NotExact,
    /// The file on the disk is not the one the game read: it was changed since.
    ChangedOnDisk,
    /// The file has no line for this key's value (the axle names it nowhere).
    NoLine(String),
    /// The written file does not read back as asked (it would change more, or less).
    ReadsOtherwise,
}

impl std::fmt::Display for RewriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RewriteError::NotExact => write!(f, "the file's text cannot be written back as it is"),
            RewriteError::ChangedOnDisk => {
                write!(
                    f,
                    "the file on the disk is not the one the vehicle was loaded from"
                )
            }
            RewriteError::NoLine(key) => write!(f, "{key} has no line of its own in the file"),
            RewriteError::ReadsOtherwise => {
                write!(f, "the written file would not read back as changed")
            }
        }
    }
}

impl std::error::Error for RewriteError {}

/// The text of a file as its lines, each with the line break it ends with.
struct Lines {
    lines: Vec<(String, &'static str)>,
    encoding: TextEncoding,
}

impl Lines {
    fn from_bytes(bytes: &[u8]) -> Lines {
        let (text, encoding) = omsi_cfg::decode_with_encoding(bytes);
        let mut lines = Vec::new();
        let mut cur = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' => {
                    let eol = if chars.peek() == Some(&'\n') {
                        chars.next();
                        "\r\n"
                    } else {
                        "\r"
                    };
                    lines.push((std::mem::take(&mut cur), eol));
                }
                '\n' => lines.push((std::mem::take(&mut cur), "\n")),
                _ => cur.push(c),
            }
        }
        if !cur.is_empty() {
            lines.push((cur, ""));
        }
        Lines { lines, encoding }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let text: String = self
            .lines
            .iter()
            .flat_map(|(l, e)| [l.as_str(), e])
            .collect();
        omsi_cfg::encode_like(&text, self.encoding)
    }

    /// The lines as the loaders see them (the same lines, by the same breaks).
    fn cfg(&self, path: &Path) -> CfgFile {
        let mut text = String::new();
        for (l, _) in &self.lines {
            text.push_str(l);
            text.push('\n');
        }
        CfgFile::from_str(path, &text)
    }

    /// Line `i`'s number (its first word) becomes `text`: what stands before and after it
    /// stays.
    fn set_number(&mut self, i: usize, text: &str) {
        let Some((line, _)) = self.lines.get_mut(i) else {
            return;
        };
        let start = line.len() - line.trim_start().len();
        let end = line[start..]
            .find(char::is_whitespace)
            .map_or(line.len(), |e| start + e);
        line.replace_range(start..end, text);
    }
}

/// The lines (0-based) the values of `key` are read from in `file`, read as
/// `Vehicle::parse` reads them: the block in effect (the last one of a keyword given twice,
/// the last word of an axle that names a value twice). None when the file has none.
fn lines_of(file: &CfgFile, key: FileKey) -> Option<Vec<usize>> {
    let mut r: CfgReader = file.reader().disabled_blocks();
    let mut found = None;
    let mut axle = 0usize;
    while let Some(k) = r.next_keyword() {
        let at = r.pos();
        match key {
            FileKey::Axle(i, v) if k == "newachse" => {
                if axle == i {
                    found = axle_line(file, at, v).map(|l| vec![l]);
                }
                axle += 1;
            }
            FileKey::Axle(..) => {}
            _ if k == key.keyword() => found = Some((at..at + key.count()).collect()),
            _ => {}
        }
    }
    found
}

/// The line of value `v` in the axle block whose first line is `at`, as `parse_axle` reads
/// the block: the values without their words, one a line, or each after its word.
fn axle_line(file: &CfgFile, at: usize, v: AxleValue) -> Option<usize> {
    let lines = &file.lines;
    let first = lines.get(at).map(|l| l.trim()).unwrap_or("");
    if omsi_cfg::keyword_of(first).is_none() && first.parse::<f32>().is_ok() {
        // (the old kind: as many lines as are numbers, up to nine)
        let numbers = lines[at..]
            .iter()
            .take(9)
            .take_while(|l| l.trim().parse::<f32>().is_ok())
            .count();
        return (v.place() < numbers).then_some(at + v.place());
    }
    let mut found = None;
    let mut i = at;
    while i < lines.len() {
        let l = lines[i].trim_end();
        let w = l.trim().to_ascii_lowercase();
        if omsi_cfg::keyword_of(l).is_some() {
            break;
        }
        // (each word takes its value line, whatever it is: the reader steps over both)
        if AxleValue::ALL.iter().any(|x| x.word() == w)
            || matches!(
                w.as_str(),
                "achse_antrieb"
                    | "achse_inertia_inv"
                    | "achse_steer_angle"
                    | "achse_steer_centring"
                    | "achse_suspension"
                    | "achse_steel_share"
            )
        {
            if w == v.word() && i + 1 < lines.len() {
                found = Some(i + 1);
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    found
}

/// Those of `keys` the file `file` gives a line of their own (a value an axle block leaves
/// out has none: the vehicle runs with its default, and a save cannot write it).
pub fn keys_in_file(file: &CfgFile, keys: &[FileKey]) -> Vec<FileKey> {
    keys.iter()
        .copied()
        .filter(|k| lines_of(file, *k).is_some())
        .collect()
}

/// `bytes`, the file at `path` the game read as `loaded`, with the values `changes` asks for
/// written in place of the file's; everything else as it was. Refused, and nothing to write,
/// when the file is not `loaded` any more, when a value has no line of its own, or when the
/// result would not read back as `loaded` with the changes.
pub fn rewrite(
    path: &Path,
    bytes: &[u8],
    loaded: &Vehicle,
    changes: &[(FileKey, Vec<f32>)],
) -> Result<Vec<u8>, RewriteError> {
    let mut lines = Lines::from_bytes(bytes);
    if lines.to_bytes() != bytes {
        return Err(RewriteError::NotExact);
    }
    // (read as the game reads the file, `CfgFile::read`)
    if Vehicle::parse(&CfgFile::from_bytes(path, bytes)) != *loaded {
        return Err(RewriteError::ChangedOnDisk);
    }
    let file = lines.cfg(path);
    let mut wanted = loaded.clone();
    for (key, values) in changes {
        key.set(&mut wanted, values)
            .map_err(|_| RewriteError::NoLine(key.name()))?;
        let at = lines_of(&file, *key).ok_or_else(|| RewriteError::NoLine(key.name()))?;
        for (line, v) in at.into_iter().zip(values) {
            lines.set_number(line, &value_text(*v));
        }
    }
    let written = lines.to_bytes();
    if Vehicle::parse(&CfgFile::from_bytes(path, &written)) != wanted {
        return Err(RewriteError::ReadsOtherwise);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUS: &str = "Made-up bus for the tests\r\n\
        \r\n\
        [friendlyname]\r\n\
        Maker\r\n\
        Bus\r\n\
        Paint\r\n\
        \r\n\
        [mass]\r\n\
        11.2\r\n\
        \r\n\
        [momentofintertia]\r\n\
        14\r\n\
        61\r\n\
        58\r\n\
        \r\n\
        'a comment the game skips\r\n\
        [cog]\r\n\
        0\r\n\
        5.4\r\n\
        0.92\r\n\
        \r\n\
        [newachse]\r\n\
        achse_long\r\n\
        1.25\r\n\
        achse_maxwidth\r\n\
        2.5\r\n\
        achse_minwidth\r\n\
        1.8\r\n\
        achse_raddurchmesser\r\n\
        1\r\n\
        achse_feder\r\n\
        300000\r\n\
        achse_maxforce\r\n\
        100000\r\n\
        achse_daempfer\r\n\
        30000\r\n\
        achse_antrieb\r\n\
        0\r\n\
        \r\n\
        [newachse]\r\n\
        achse_long\r\n\
        -4.5\r\n\
        achse_feder\r\n\
        400000\r\n\
        achse_antrieb\r\n\
        1\r\n";

    fn loaded(text: &str) -> Vehicle {
        Vehicle::parse(&CfgFile::from_str("bus.bus", text))
    }

    #[test]
    fn a_key_reads_back_from_its_name() {
        for key in [
            FileKey::Mass,
            FileKey::BoundingBox,
            FileKey::Axle(1, AxleValue::Spring),
        ] {
            assert_eq!(FileKey::parse(&key.name()), Some(key));
        }
        assert_eq!(FileKey::parse("newachse 0 achse_feder"), None);
        assert_eq!(FileKey::parse("model"), None);
    }

    #[test]
    fn the_file_s_keys_are_those_it_gives() {
        let def = loaded(BUS);
        let keys = physics_keys(&def);
        assert!(keys.contains(&FileKey::Mass));
        assert!(keys.contains(&FileKey::Cog));
        assert!(!keys.contains(&FileKey::BoundingBox));
        assert_eq!(
            keys.iter()
                .filter(|k| matches!(k, FileKey::Axle(..)))
                .count(),
            14
        );
    }

    #[test]
    fn values_the_physics_cannot_take_are_refused() {
        let mut def = loaded(BUS);
        assert!(FileKey::Mass.set(&mut def, &[0.0]).is_err());
        assert!(FileKey::Mass.set(&mut def, &[f32::NAN]).is_err());
        assert!(FileKey::Cog.set(&mut def, &[1.0]).is_err());
        assert!(FileKey::BoundingBox.set(&mut def, &[1.0; 6]).is_err());
        assert_eq!(def, loaded(BUS));
        FileKey::Axle(0, AxleValue::Damper)
            .set(&mut def, &[0.0])
            .unwrap();
        assert_eq!(def.axles[0].damper, 0.0);
    }

    #[test]
    fn a_rewrite_changes_the_values_lines_only() {
        let def = loaded(BUS);
        let changes = vec![
            (FileKey::Mass, vec![11.45]),
            (FileKey::Cog, vec![0.0, 5.5, 0.9]),
            (FileKey::Axle(1, AxleValue::Spring), vec![420000.0]),
        ];
        let out = rewrite(Path::new("bus.bus"), BUS.as_bytes(), &def, &changes).unwrap();
        let text = String::from_utf8(out).unwrap();
        let want = BUS
            .replace("[mass]\r\n11.2", "[mass]\r\n11.45")
            .replace("0\r\n5.4\r\n0.92", "0\r\n5.5\r\n0.9")
            .replace("400000", "420000");
        assert_eq!(text, want);
    }

    #[test]
    fn a_value_the_axle_does_not_name_has_no_line() {
        let def = loaded(BUS);
        let file = CfgFile::from_str("bus.bus", BUS);
        let keys = physics_keys(&def);
        let given = keys_in_file(&file, &keys);
        assert!(given.contains(&FileKey::Axle(1, AxleValue::Spring)));
        assert!(!given.contains(&FileKey::Axle(1, AxleValue::Damper)));
        // (the four body values the file leaves out, the five the second axle does)
        assert_eq!(given.len(), keys.len() - 4 - 5);
        let changes = vec![(FileKey::Axle(1, AxleValue::Damper), vec![1.0])];
        assert_eq!(
            rewrite(Path::new("bus.bus"), BUS.as_bytes(), &def, &changes),
            Err(RewriteError::NoLine("newachse 2 achse_daempfer".into()))
        );
    }

    #[test]
    fn a_file_changed_since_it_was_loaded_is_not_written() {
        let def = loaded(BUS);
        let other = BUS.replace("11.2", "12");
        let changes = vec![(FileKey::Mass, vec![13.0])];
        assert_eq!(
            rewrite(Path::new("bus.bus"), other.as_bytes(), &def, &changes),
            Err(RewriteError::ChangedOnDisk)
        );
    }

    #[test]
    fn the_last_block_of_a_keyword_given_twice_is_written() {
        let text = format!("{BUS}\r\n[mass]\r\n9\r\n");
        let def = loaded(&text);
        assert_eq!(def.mass, 9.0);
        let out = rewrite(
            Path::new("bus.bus"),
            text.as_bytes(),
            &def,
            &[(FileKey::Mass, vec![10.0])],
        )
        .unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.contains("[mass]\r\n11.2\r\n"));
        assert!(out.ends_with("[mass]\r\n10\r\n"));
    }

    #[test]
    fn an_old_axle_block_is_written_by_place() {
        let text = "[newachse]\n1.2\n2.4\n1.6\n0.9\n200000\n80000\n20000\n1\n";
        let def = loaded(text);
        let out = rewrite(
            Path::new("bus.bus"),
            text.as_bytes(),
            &def,
            &[(FileKey::Axle(0, AxleValue::WheelDiameter), vec![0.95])],
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            text.replace("0.9\n", "0.95\n")
        );
    }

    #[test]
    fn a_code_page_and_a_last_line_without_a_break_stay() {
        // (Windows-1252: an "ü" as one byte, and no break after the last line)
        let mut bytes = b"[friendlyname]\r\nM\xfcller\r\nBus\r\nX\r\n[mass]\r\n8".to_vec();
        let def = Vehicle::parse(&CfgFile::from_bytes("bus.bus", &bytes));
        let out = rewrite(
            Path::new("bus.bus"),
            &bytes,
            &def,
            &[(FileKey::Mass, vec![8.5])],
        )
        .unwrap();
        bytes.truncate(bytes.len() - 1);
        bytes.extend_from_slice(b"8.5");
        assert_eq!(out, bytes);
    }

    #[test]
    fn a_value_is_written_short() {
        assert_eq!(value_text(7.3), "7.3");
        assert_eq!(value_text(300000.0), "300000");
        assert_eq!(value_text(-0.0), "0");
    }
}
