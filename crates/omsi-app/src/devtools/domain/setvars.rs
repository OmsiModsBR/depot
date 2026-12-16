//! The Setvar page: the variables the paint schemes of the chosen vehicle set with their
//! `[setvar]` lines, what the vehicle's own scheme sets each to, and what the variable holds
//! now, to change in the running vehicle as any variable is (the files are not written).

/// A variable some paint scheme of the vehicle sets.
#[derive(Clone, Debug, PartialEq)]
pub struct SetvarRow {
    /// The variable's name as the scheme's `[setvar]` writes it.
    pub name: String,
    /// What the vehicle's own scheme sets it to (none: its scheme does not set it).
    pub scheme: Option<f32>,
    /// What the variable holds now (none: the scripts have no variable of this name, so
    /// the `[setvar]` sets nothing).
    pub value: Option<f32>,
}

impl SetvarRow {
    /// The variable holds something else than its scheme set (a script, or a change from
    /// the panel, wrote it since).
    pub fn differs(&self) -> bool {
        matches!((self.scheme, self.value), (Some(s), Some(v)) if s.to_bits() != v.to_bits())
    }
}

/// The Setvar page of a vehicle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetvarReading {
    /// The vehicle's own paint scheme's name (none: it wears the model's own textures).
    pub scheme: Option<String>,
    /// How many paint schemes the vehicle has.
    pub schemes: usize,
    pub rows: Vec<SetvarRow>,
}

impl SetvarReading {
    /// The rows whose variable holds something else than its scheme set.
    pub fn differing(&self) -> impl Iterator<Item = &SetvarRow> {
        self.rows.iter().filter(|r| r.differs())
    }
}

/// The Setvar page of a vehicle whose paint schemes are `schemes` (name and `[setvar]`
/// lines), `own` the place of its own among them, `value_of` reading a variable of it. The
/// own scheme's variables come first, in its order, then those only other schemes set, in
/// theirs; a name is listed once, in any case. Where a scheme sets a name twice the later
/// line holds, as when the vehicle is made.
pub fn setvar_reading<'a>(
    schemes: impl IntoIterator<Item = (&'a str, &'a [(String, f32)])>,
    own: Option<usize>,
    value_of: impl Fn(&str) -> Option<f32>,
) -> SetvarReading {
    let schemes: Vec<(&str, &[(String, f32)])> = schemes.into_iter().collect();
    let own = own.and_then(|i| schemes.get(i).map(|s| (i, s)));
    let mut rows: Vec<SetvarRow> = Vec::new();
    let order = own
        .map(|(i, _)| i)
        .into_iter()
        .chain((0..schemes.len()).filter(|k| Some(*k) != own.map(|(i, _)| i)));
    for k in order {
        for (name, value) in schemes[k].1 {
            let mine = Some(k) == own.map(|(i, _)| i);
            match rows.iter_mut().find(|r| r.name.eq_ignore_ascii_case(name)) {
                Some(row) if mine => row.scheme = Some(*value),
                Some(_) => {}
                None => rows.push(SetvarRow {
                    name: name.clone(),
                    scheme: mine.then_some(*value),
                    value: value_of(name),
                }),
            }
        }
    }
    SetvarReading {
        scheme: own.map(|(_, s)| s.0.to_string()),
        schemes: schemes.len(),
        rows,
    }
}
