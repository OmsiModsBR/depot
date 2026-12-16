//! What the inspector looks at: the object chosen ([`Target`]), the objects there are to
//! choose from ([`TargetInfo`]) and the chosen one's script variables as they stood after
//! the scripts of the last frame ([`Sample`]).

use super::text::{Kind, Title};
use omsi_script::Spot;
use std::sync::Arc;

/// An object of the running game whose scripts the inspector can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    /// The player's vehicle.
    Player,
    /// A vehicle the player placed or left (`Player::uid`).
    Placed(u64),
    /// A vehicle of the AI traffic (`AiCar::id`).
    Traffic(u64),
    /// A scenery object with scripts ([`scenery_key`]).
    Scenery(u64),
}

/// What tells one scripted scenery object from another for as long as its tile is loaded:
/// where it stands (two objects do not stand on the same spot).
pub fn scenery_key(pos: glam::DVec3) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for v in [pos.x, pos.y, pos.z] {
        h = (h ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// An object in the inspector's list.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetInfo {
    pub target: Target,
    /// What it is.
    pub kind: Kind,
    /// Its own name: the vehicle's or the object's folder and file.
    pub name: String,
    /// How far it is from the camera, in metres.
    pub distance_m: f32,
}

impl TargetInfo {
    /// How the panel, the log and the record name it.
    pub fn title(&self) -> Title {
        Title {
            kind: self.kind,
            name: self.name.clone(),
        }
    }
}

/// The list the panel offers: the player's vehicle first, then the placed vehicles, then the
/// nearest of the rest, nearest first, `most` at most of each kind.
pub fn order_targets(mut all: Vec<TargetInfo>, most: usize) -> Vec<TargetInfo> {
    let rank = |t: &Target| match t {
        Target::Player => 0,
        Target::Placed(_) => 1,
        Target::Traffic(_) => 2,
        Target::Scenery(_) => 3,
    };
    all.sort_by(|a, b| {
        rank(&a.target)
            .cmp(&rank(&b.target))
            .then(a.distance_m.total_cmp(&b.distance_m))
    });
    let mut kept = [0usize; 4];
    all.retain(|t| {
        let k = &mut kept[rank(&t.target)];
        *k += 1;
        *k <= most
    });
    all
}

/// The variables of an object as its scripts left them, borrowed from the object for the
/// time of one reading. `names` may be shorter than `values`: a value past its end has no
/// declared name (`extra_name` may know one).
pub struct Reading<'a> {
    /// What tells this set of variables from another object type's (the program's address).
    pub program: usize,
    pub names: &'a [String],
    pub values: &'a [f32],
    pub str_names: &'a [String],
    pub str_values: &'a [String],
}

/// For how long a variable that changed is shown as changed, in seconds.
pub const RECENT_S: f64 = 1.0;

/// The chosen object's variables, copied after the scripts of a frame ran: the inspector
/// shows this copy and never reads the object while it is drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    program: usize,
    /// The numeric variables' names, in the order of `values`.
    pub names: Arc<Vec<Arc<str>>>,
    pub values: Vec<f32>,
    /// When each value last changed (the run's seconds); negative: not since it is watched.
    pub changed_at: Vec<f64>,
    /// The string variables: name and text.
    pub strings: Vec<(Arc<str>, String)>,
    /// When each string last changed, as `changed_at`.
    pub str_changed_at: Vec<f64>,
    /// The system variables as the object's scripts read them (`(L.S.name)`), name and
    /// value: the game's own values (the frame's time, the clock, the weather, the
    /// vehicle's `wearlifespan`), which no varlist declares and the scripts only read.
    pub system: Vec<(&'static str, f32)>,
    /// How many readings were taken of this object.
    reading_no: u64,
    /// The reading each value last changed in (0: not since it is watched).
    changed_in: Vec<u64>,
    /// The reading each string last changed in, as `changed_in`.
    str_changed_in: Vec<u64>,
    /// Per value: where a script last wrote it while the object is traced, as the panel
    /// writes it (`cockpit.osc:120`); none when that is not known.
    pub written_at: Vec<Option<Arc<str>>>,
    /// Per string: the same.
    pub str_written_at: Vec<Option<Arc<str>>>,
    /// The places the texts above were made from (to make a text again only when its
    /// place changed).
    writer_spots: Vec<Option<Spot>>,
    str_writer_spots: Vec<Option<Spot>>,
}

/// Keep `texts` (one per place of `spots`, `n` long) up to date with the places `spot(i)`
/// says, making a text with `text` only for a place that changed.
fn follow_writers(
    spots: &mut Vec<Option<Spot>>,
    texts: &mut Vec<Option<Arc<str>>>,
    n: usize,
    spot: impl Fn(usize) -> Option<Spot>,
    text: &impl Fn(Spot) -> String,
) {
    if spots.len() != n || texts.len() != n {
        *spots = vec![None; n];
        *texts = vec![None; n];
    }
    for (i, (was, shown)) in spots.iter_mut().zip(texts.iter_mut()).enumerate() {
        let now = spot(i);
        if now != *was {
            *was = now;
            *shown = now
                .map(|s| text(s))
                .filter(|t| !t.is_empty())
                .map(Arc::from);
        }
    }
}

impl Sample {
    /// Take `reading` at the time `now` (the run's seconds). The same object type read
    /// again keeps its names, and a value that differs from the one before is marked as
    /// changed now; another object type starts afresh, with nothing marked.
    pub fn take(&mut self, reading: &Reading, now: f64, extra_name: impl Fn(usize) -> String) {
        let n = reading.values.len();
        let same = self.program == reading.program && self.values.len() == n;
        self.reading_no = if same { self.reading_no + 1 } else { 1 };
        if !same {
            // (each name is kept once, shared with the panel's frame and the run record)
            let mut names: Vec<Arc<str>> = reading
                .names
                .iter()
                .take(n)
                .map(|name| Arc::from(name.as_str()))
                .collect();
            for i in names.len()..n {
                names.push(Arc::from(extra_name(i)));
            }
            self.names = Arc::new(names);
            self.program = reading.program;
            self.changed_at = vec![-1.0; n];
            self.changed_in = vec![0; n];
            // (a place of another program is no place of this one)
            self.forget_writers();
            self.values = reading.values.to_vec();
        } else {
            for (i, (old, new)) in self.values.iter_mut().zip(reading.values).enumerate() {
                // (by bits: a NaN that stays a NaN did not change)
                if old.to_bits() != new.to_bits() {
                    *old = *new;
                    self.changed_at[i] = now;
                    self.changed_in[i] = self.reading_no;
                }
            }
        }
        // (the strings: few, and compared whole)
        let m = reading.str_names.len().min(reading.str_values.len());
        if self.strings.len() != m || !same {
            self.strings = (0..m)
                .map(|i| {
                    (
                        Arc::from(reading.str_names[i].as_str()),
                        reading.str_values[i].clone(),
                    )
                })
                .collect();
            self.str_changed_at = vec![-1.0; m];
            self.str_changed_in = vec![0; m];
        } else {
            for (i, (_, text)) in self.strings.iter_mut().enumerate() {
                if *text != reading.str_values[i] {
                    text.clone_from(&reading.str_values[i]);
                    self.str_changed_at[i] = now;
                    self.str_changed_in[i] = self.reading_no;
                }
            }
        }
    }

    /// Take the system variables `values` (name and value) of the same reading.
    pub fn take_system(&mut self, values: impl IntoIterator<Item = (&'static str, f32)>) {
        self.system.clear();
        self.system.extend(values);
    }

    /// Forget the object: the next reading starts afresh.
    pub fn clear(&mut self) {
        *self = Sample::default();
    }

    /// Where the scripts last wrote each value and each string of the last reading:
    /// `spot(i)` and `str_spot(i)` say the place (a block and an instruction of the
    /// object's program, none when not known), and `text` how the panel writes a place.
    pub fn take_writers(
        &mut self,
        spot: impl Fn(usize) -> Option<Spot>,
        str_spot: impl Fn(usize) -> Option<Spot>,
        text: impl Fn(Spot) -> String,
    ) {
        let (n, m) = (self.values.len(), self.strings.len());
        follow_writers(&mut self.writer_spots, &mut self.written_at, n, spot, &text);
        follow_writers(
            &mut self.str_writer_spots,
            &mut self.str_written_at,
            m,
            str_spot,
            &text,
        );
    }

    /// Forget where the values were written: the object's program was exchanged, and a
    /// place of the one before may be another line of this one.
    pub fn forget_writers(&mut self) {
        self.writer_spots.clear();
        self.written_at.clear();
        self.str_writer_spots.clear();
        self.str_written_at.clear();
    }

    /// Whether value `i` changed in the reading taken last.
    pub fn changed_now(&self, i: usize) -> bool {
        self.changed_in.get(i) == Some(&self.reading_no)
    }

    /// Whether string `i` changed in the reading taken last.
    pub fn str_changed_now(&self, i: usize) -> bool {
        self.str_changed_in.get(i) == Some(&self.reading_no)
    }

    /// Whether value `i` changed within the last [`RECENT_S`] before `now`.
    pub fn recent(&self, i: usize, now: f64) -> bool {
        self.changed_at
            .get(i)
            .is_some_and(|&t| t >= 0.0 && now - t <= RECENT_S)
    }
}

/// Whether the variable `name` passes the panel's filter `filter` (any case, anywhere in
/// the name; an empty filter passes everything).
pub fn passes(name: &str, filter: &str) -> bool {
    let filter = filter.trim();
    filter.is_empty() || name.to_lowercase().contains(&filter.to_lowercase())
}

/// The system variables of the Variables page that pass `filter`, as places in `system`.
pub fn system_rows(system: &[(&'static str, f32)], filter: &str) -> Vec<usize> {
    (0..system.len())
        .filter(|&i| passes(system[i].0, filter))
        .collect()
}

/// The lines of the Variables page, as places in the values: the pinned variables first, in
/// the values' order and whatever the filter says, then the others that pass `filter`.
/// `names[i]` names value `i` of `values` many; `pinned[i]` says it is pinned.
pub fn variable_rows(
    names: &[Arc<str>],
    pinned: &[bool],
    filter: &str,
    values: usize,
) -> Vec<usize> {
    let n = values.min(names.len());
    let is_pinned = |i: usize| pinned.get(i).copied().unwrap_or(false);
    let mut rows: Vec<usize> = (0..n).filter(|&i| is_pinned(i)).collect();
    rows.extend((0..n).filter(|&i| !is_pinned(i) && passes(&names[i], filter)));
    rows
}

/// A value as the panel writes it: whole numbers without decimals, others with up to four,
/// very large and very small ones in exponent form.
pub fn value_text(v: f32) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    let a = v.abs();
    if v == v.trunc() && a < 1.0e9 {
        format!("{v:.0}")
    } else if a >= 1.0e6 || (a > 0.0 && a < 1.0e-3) {
        format!("{v:.3e}")
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
