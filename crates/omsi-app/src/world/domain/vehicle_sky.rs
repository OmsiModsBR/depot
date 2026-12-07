//! The vehicles' sky volumes as the world keeps them (Enhanced, spec 009): what each vehicle
//! body is linked to, and the volumes baked so far by their key.

use omsi_render::SkyVolume;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

/// A vehicle body's link to a sky volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkyLink {
    /// Not asked for yet (asked when the vehicle first comes near).
    #[default]
    Unasked,
    /// Its volume (this key) is being baked on a worker; drawn in the open sky's light
    /// meanwhile.
    Waiting(u64),
    /// Tied to this record of the renderer's store.
    Linked(u32),
    /// None: the bake failed, nothing casts a shadow, or the mode draws no volumes.
    Off,
}

impl SkyLink {
    /// The record, when linked.
    pub fn record(self) -> Option<u32> {
        match self {
            SkyLink::Linked(r) => Some(r),
            _ => None,
        }
    }
}

/// A finished bake: the volume, or None when it failed (logged; never tried again in the
/// session).
pub type BakeResult = (u64, Option<Arc<SkyVolume>>);

/// The volumes baked in this session by key (kept after the last vehicle of a type has
/// gone, so the next one is linked at once) and the bakes still running.
pub struct SkyBakes {
    pub(crate) done: HashMap<u64, Option<Arc<SkyVolume>>>,
    pub(crate) running: HashSet<u64>,
    pub(crate) tx: Sender<BakeResult>,
    pub(crate) rx: Receiver<BakeResult>,
}

impl Default for SkyBakes {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        SkyBakes {
            done: HashMap::new(),
            running: HashSet::new(),
            tx,
            rx,
        }
    }
}

/// Where a vehicle's sky volumes come from: the world's bakes, and the files of the vehicle
/// textures (taken on the first link; None afterwards or when the world has them).
pub type SkySource = (
    Arc<parking_lot::Mutex<SkyBakes>>,
    Option<HashMap<omsi_render::TextureId, std::path::PathBuf>>,
);
