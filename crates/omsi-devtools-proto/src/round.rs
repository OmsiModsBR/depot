//! Numbers a run record writes rounded: to what a reading can tell apart (a millimetre, a
//! hundredth of a degree), so that a line stays short. Only a human-readable format (the
//! record's JSON) rounds; the wire's bytes carry the numbers as they are.

use serde::{Serialize, Serializer};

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
