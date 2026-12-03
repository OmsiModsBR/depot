//! The conformance matrix's shape: one test per standard vehicle (`support::vehicles`) for
//! each check, so that a vehicle added to the list of a check runs through it, and a failure
//! names the check and the vehicle (`braking::v7_articulated_6x2_puller`).

// (the binaries that hold no matrix leave the macro unused)
#![allow(unused_macros, unused_imports)]

/// A module named after the check holding one test per vehicle, each named after the function
/// of `support::vehicles` that builds it and running `$body` with its sections bound to
/// `$defs`. The module sees the items of the file that calls it.
///
/// ```ignore
/// per_vehicle! {
///     /// Checks: C-4, C-5, C-8
///     braking(v1_solo_4x2, v2_rigid_6x2) => |defs| braking_distance(defs, Engine::Classic)
/// }
/// ```
macro_rules! per_vehicle {
    ($(#[$doc:meta])* $check:ident($($vehicle:ident),+ $(,)?) => |$defs:ident| $body:expr) => {
        $(#[$doc])*
        mod $check {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[test]
                fn $vehicle() {
                    let $defs = $crate::support::vehicles::$vehicle();
                    $body;
                }
            )+
        }
    };
}

pub(crate) use per_vehicle;
