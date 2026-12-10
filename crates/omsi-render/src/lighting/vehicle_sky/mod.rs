//! Sky light inside vehicles (Enhanced): per vehicle type, a baked volume of how much of the
//! sky each point round and inside the vehicle sees through its glass, and the light its
//! inside throws back; the Enhanced scene shader lights vehicle surfaces and the people
//! riding in them with it instead of the open sky.

pub mod domain;
pub mod implementation;
pub mod interface;

#[cfg(feature = "test-support")]
pub use domain::{
    pack_cell, unpack_cell, Cell, CELL, CELL_WORDS, MARGIN, MAX_CELLS, RAYS, SUN_DIRS,
};
pub use domain::{
    BakeError, BlockingSet, BlockingSlot, BounceModel, CouplingFace, SkyImage, SkyVolume,
    SlotClass, BAKE_VERSION, MAX_CANDIDATES, MAX_PARTS,
};
pub use implementation::file::{
    from_bytes as volume_from_bytes, to_bytes as volume_to_bytes, FileError,
};
#[cfg(feature = "test-support")]
pub use implementation::store::HEADER_WORDS;
pub use implementation::store::RECORD_WORDS;
pub use interface::input::{bake, VehicleSkyStore, NO_RECORD};
