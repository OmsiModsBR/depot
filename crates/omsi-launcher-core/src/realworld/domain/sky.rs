//! The rules an answer is read by: its cloud cover as one of the game's cloud types, a rain
//! or snow amount as a strength, a condition code as a kind of precipitation. The weather of
//! the game made of them is in `implementation::weather`.

/// The cloud types of the game, thinnest to thickest (a storm comes from the condition code).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ladder {
    Clear,
    Cumulus1,
    Cumulus2,
    Cumulus3,
    Overcast,
}

impl Ladder {
    /// The `[clouds]` type it is written as.
    pub fn name(self) -> &'static str {
        match self {
            Ladder::Clear => "-1",
            Ladder::Cumulus1 => "Cumulus 1",
            Ladder::Cumulus2 => "Cumulus 2",
            Ladder::Cumulus3 => "Cumulus 3",
            Ladder::Overcast => "Overcast 1",
        }
    }

    fn up(self) -> Ladder {
        match self {
            Ladder::Clear => Ladder::Cumulus1,
            Ladder::Cumulus1 => Ladder::Cumulus2,
            Ladder::Cumulus2 => Ladder::Cumulus3,
            _ => Ladder::Overcast,
        }
    }

    /// The lowest cover (0..1) of this type.
    fn floor(self) -> f32 {
        match self {
            Ladder::Clear => 0.0,
            Ladder::Cumulus1 => 0.10,
            Ladder::Cumulus2 => 0.30,
            Ladder::Cumulus3 => 0.55,
            Ladder::Overcast => 0.82,
        }
    }

    /// The type of a cover 0..1. With `prev`, a cover that has just crossed into the next
    /// type keeps the old one until it is 0.03 past the edge: a cover that wobbles on an edge
    /// does not switch the sky back and forth.
    pub fn of_cover(c: f32, prev: Option<Ladder>) -> Ladder {
        const HYST: f32 = 0.03;
        let all = [
            Ladder::Overcast,
            Ladder::Cumulus3,
            Ladder::Cumulus2,
            Ladder::Cumulus1,
        ];
        let raw = all
            .into_iter()
            .find(|l| c >= l.floor())
            .unwrap_or(Ladder::Clear);
        match prev {
            Some(p) if raw > p && c < p.up().floor() + HYST => p,
            Some(p) if raw < p && c > p.floor() - HYST => p,
            _ => raw,
        }
    }
}

/// mm/h as a `[precip]` strength 0..255: 1, 4 and 10 mm/h land near METAR's light (70),
/// moderate (150) and heavy (230).
pub fn intensity_of_mm_h(mm: f32) -> f32 {
    (255.0 * (mm.max(0.0) / 12.0).sqrt()).clamp(0.0, 255.0)
}

/// The kind (1 rain, 2 snow) and strength when the answer gives a condition code but no
/// amount (it happens).
pub(crate) fn of_code(code: u32) -> (f32, f32) {
    match code {
        200..=232 => (1.0, 150.0),
        300..=321 => (1.0, 40.0),
        500 | 520 => (1.0, 70.0),
        501 | 521 => (1.0, 120.0),
        502 | 522 => (1.0, 200.0),
        503 | 504 | 531 => (1.0, 235.0),
        511 => (1.0, 90.0),
        600 | 620 => (2.0, 70.0),
        601 | 621 => (2.0, 150.0),
        602 | 622 => (2.0, 230.0),
        611..=616 => (2.0, 100.0),
        _ => (0.0, 0.0),
    }
}
