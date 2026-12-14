//! Numbers a run record writes rounded: to what a reading can tell apart (a millimetre, a
//! hundredth of a degree), so that a line stays short. Only a human-readable format (the
//! record's JSON) rounds; the wire's bytes carry the numbers as they are.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A number, or numbers, that can be rounded to a scale (`100.0`: hundredths). An `f32` is
/// rounded as an `f64`: widened after it is rounded, it would write its binary tail
/// (`0.05000000074505806`).
pub(crate) trait Rounded {
    type Out: Serialize;
    fn rounded(&self, scale: f64) -> Self::Out;
}

impl Rounded for f64 {
    type Out = f64;
    fn rounded(&self, scale: f64) -> f64 {
        (self * scale).round() / scale
    }
}

impl Rounded for f32 {
    type Out = f64;
    fn rounded(&self, scale: f64) -> f64 {
        f64::from(*self).rounded(scale)
    }
}

impl<T: Rounded> Rounded for Option<T> {
    type Out = Option<T::Out>;
    fn rounded(&self, scale: f64) -> Self::Out {
        self.as_ref().map(|x| x.rounded(scale))
    }
}

impl<T: Rounded, const N: usize> Rounded for [T; N] {
    // (a list: serde writes no array of any length, and JSON writes both alike)
    type Out = Vec<T::Out>;
    fn rounded(&self, scale: f64) -> Self::Out {
        self.iter().map(|x| x.rounded(scale)).collect()
    }
}

impl<T: Rounded> Rounded for Vec<T> {
    type Out = Vec<T::Out>;
    fn rounded(&self, scale: f64) -> Self::Out {
        self.iter().map(|x| x.rounded(scale)).collect()
    }
}

/// `value` written to `DECIMALS` places in a human-readable format, as it is otherwise (a
/// field's `serialize_with`). A number that is none (not finite) stays none.
pub(crate) fn round<const DECIMALS: i32, T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: Rounded + Serialize,
    S: Serializer,
{
    if serializer.is_human_readable() {
        value.rounded(10f64.powi(DECIMALS)).serialize(serializer)
    } else {
        value.serialize(serializer)
    }
}

/// A number, or numbers, that a human-readable format may hold as `null` where a number
/// was none (not finite): [`round`] writes it so. Read back, such a `null` is none again
/// (NaN), so that the rest of the line is kept.
pub(crate) trait Nullable: Sized {
    /// What the human-readable format holds: each number possibly `null`.
    type Text: serde::de::DeserializeOwned;
    fn from_text(text: Self::Text) -> Self;
}

impl Nullable for f32 {
    type Text = Option<f32>;
    fn from_text(text: Option<f32>) -> f32 {
        text.unwrap_or(f32::NAN)
    }
}

impl Nullable for f64 {
    type Text = Option<f64>;
    fn from_text(text: Option<f64>) -> f64 {
        text.unwrap_or(f64::NAN)
    }
}

impl<T: Nullable> Nullable for Vec<T> {
    type Text = Vec<T::Text>;
    fn from_text(text: Vec<T::Text>) -> Vec<T> {
        text.into_iter().map(T::from_text).collect()
    }
}

/// (serde reads arrays of the lengths it knows, not of any length)
macro_rules! nullable_array {
    ($($n:literal),*) => {$(
        impl<T: Nullable> Nullable for [T; $n] {
            type Text = [T::Text; $n];
            fn from_text(text: [T::Text; $n]) -> [T; $n] {
                text.map(T::from_text)
            }
        }
    )*};
}
nullable_array!(3, 4);

/// Read a field that [`round`] wrote: in a human-readable format a `null` is none (NaN);
/// otherwise the value as it is.
pub(crate) fn nullable<'de, T, D>(deserializer: D) -> Result<T, D::Error>
where
    T: Nullable + Deserialize<'de>,
    D: Deserializer<'de>,
{
    if deserializer.is_human_readable() {
        T::Text::deserialize(deserializer).map(T::from_text)
    } else {
        T::deserialize(deserializer)
    }
}
