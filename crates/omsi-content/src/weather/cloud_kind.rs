//! The cloud type of a weather (`[clouds]`'s first value), read once into a type.

/// A weather's cloud type: OMSI's `-1`, `Cumulus 1..3` and `Overcast 1` from
/// `Weather/clouds.cfg`, Depot's `Cumulonimbus` (a storm), or a name of another sky pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloudKind {
    /// `-1` or nothing: a clear sky.
    Clear,
    /// `Cumulus n`, scattered (1) to broken (3) heaps; the number as written (1 when none).
    Cumulus(u8),
    /// `Overcast ...`: a closed grey deck, no sun.
    Overcast,
    /// `Cumulonimbus`: storm cells, shown as `Overcast 1` where no cells are drawn.
    Cumulonimbus,
    /// Any other name (a sky pack's own type), as written.
    Other(String),
}

impl CloudKind {
    /// The type named `text`, its case and surrounding spaces ignored.
    pub fn parse(text: &str) -> CloudKind {
        let t = text.trim();
        let lower = t.to_ascii_lowercase();
        if t.is_empty() || t.starts_with("-1") {
            CloudKind::Clear
        } else if lower.starts_with("cumulonimbus") {
            CloudKind::Cumulonimbus
        } else if let Some(n) = lower.strip_prefix("cumulus") {
            CloudKind::Cumulus(n.trim().parse().unwrap_or(1))
        } else if lower.starts_with("overcast") {
            CloudKind::Overcast
        } else {
            CloudKind::Other(t.to_string())
        }
    }

    /// How much of the sky the type covers (0 clear .. 1 closed): Cumulus 1 0.35, 2 0.55,
    /// any other number 0.75; an overcast or a storm sky 1; another type 0.5.
    pub fn cover(&self) -> f32 {
        match self {
            CloudKind::Clear => 0.0,
            CloudKind::Cumulus(1) => 0.35,
            CloudKind::Cumulus(2) => 0.55,
            CloudKind::Cumulus(_) => 0.75,
            CloudKind::Overcast | CloudKind::Cumulonimbus => 1.0,
            CloudKind::Other(_) => 0.5,
        }
    }

    /// Whether the sky is closed and grey with no sun (OMSI's `ovc` types; the storm shows
    /// the same sky where its cells are not drawn).
    pub fn is_overcast(&self) -> bool {
        matches!(self, CloudKind::Overcast | CloudKind::Cumulonimbus)
    }

    /// The `Weather/clouds.cfg` type whose texture draws this sky: the storm's is
    /// `Overcast 1`, a clear sky has none.
    pub fn texture_type<'a>(&self, written: &'a str) -> Option<&'a str> {
        match self {
            CloudKind::Clear => None,
            CloudKind::Cumulonimbus => Some("Overcast 1"),
            _ => Some(written.trim()),
        }
    }
}
