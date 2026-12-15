//! The strut laws of Project Depot Physics (`D-10`): what pushes a side of an axle against the
//! body for a travel `s`, by the axle's `achse_suspension`.

/// A side's strut law (`D-10`). Classic sides, and Depot sides with coil springs, are `Linear`; a
/// Depot side without a type entry is `Air` (`D-11`). The laws work from the strut's load at rest, the side's share
/// of the empty vehicle (`rest_load`, which a train's joints change after the body is built)
/// less its own weight.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SuspensionLaw {
    /// A steel spring from zero travel, `k · s_f · s`, less the side's own weight.
    #[default]
    Linear,
    /// `Linear` with the leaves' friction.
    Leaf,
    /// An air spring: its nominal pressure carries the strut's load at the design travel.
    Air,
    /// A steel spring from zero travel carrying `steel_share` of the strut's load at the design
    /// travel, beside an air spring carrying the rest.
    Mixed { steel_share: f32 },
}
