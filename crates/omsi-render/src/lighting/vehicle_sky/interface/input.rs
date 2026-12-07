//! What the game uses: the bake of a blocking set and the store of the volumes on the GPU
//! (reached through the renderer's `api`).

pub use crate::lighting::vehicle_sky::implementation::bake::bake;
pub use crate::lighting::vehicle_sky::implementation::store::{VehicleSkyStore, NO_RECORD};
