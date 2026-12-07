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
    /// Tied to this record of the renderer's store; its volume's key.
    Linked(u32, u64),
    /// None: the bake failed, nothing casts a shadow, or the mode draws no volumes.
    Off,
}

impl SkyLink {
    /// The record, when linked.
    pub fn record(self) -> Option<u32> {
        match self {
            SkyLink::Linked(r, _) => Some(r),
            _ => None,
        }
    }
}

/// A vehicle body's moving parts (doors, windows: meshes that its scripts move), part `p`
/// at index `p - 1`: the numbers its bake gave them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MovingParts {
    pub parts: Vec<MovingPart>,
}

/// One moving part: its meshes.
#[derive(Debug, Clone, PartialEq)]
pub struct MovingPart {
    pub meshes: Vec<MovingMesh>,
}

/// One mesh of a moving part: the centre of its box (mesh frame) and, at rest (body frame),
/// where that centre stands and the box's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovingMesh {
    pub mesh: usize,
    pub centre: glam::Vec3,
    pub rest_centre: glam::Vec3,
    pub size: glam::Vec3,
}

impl MovingMesh {
    /// How far the mesh has left its place at rest with its transform `xf`, against its
    /// width (the middle side of its box: a leaf's or a pane's width, not its thickness nor
    /// its height): 0 shut, 1 once it has moved 0.7 of its width (a door leaf swung a right
    /// angle round its hinge, a window slid most of its width).
    fn opening(&self, xf: glam::Mat4) -> f32 {
        let len = (xf.transform_point3(self.centre) - self.rest_centre).length();
        let mut d = self.size.to_array();
        d.sort_by(|a, b| a.total_cmp(b));
        (len / (0.7 * d[1]).max(0.05)).clamp(0.0, 1.0)
    }
}

impl MovingParts {
    /// How far part `part` stands open with the meshes at `transforms` (body frame): the
    /// mean of its meshes' openings (`MovingMesh::opening`).
    pub fn opening(&self, part: u8, transforms: &[glam::Mat4]) -> f32 {
        let Some(p) = (part as usize)
            .checked_sub(1)
            .and_then(|k| self.parts.get(k))
        else {
            return 0.0;
        };
        if p.meshes.is_empty() {
            return 0.0;
        }
        p.meshes
            .iter()
            .map(|m| {
                m.opening(
                    transforms
                        .get(m.mesh)
                        .copied()
                        .unwrap_or(glam::Mat4::IDENTITY),
                )
            })
            .sum::<f32>()
            / p.meshes.len() as f32
    }
}

/// A finished bake: the volume, or None when it failed (logged; never tried again in the
/// session).
pub type BakeResult = (u64, Option<Arc<SkyVolume>>);

/// The volumes baked in this session by key (kept after the last vehicle of a type has
/// gone, so the next one is linked at once) and the bakes still running.
pub struct SkyBakes {
    pub(crate) done: HashMap<u64, Option<Arc<SkyVolume>>>,
    /// The moving parts of the bodies linked to each volume.
    pub(crate) parts: HashMap<u64, Arc<MovingParts>>,
    pub(crate) running: HashSet<u64>,
    pub(crate) tx: Sender<BakeResult>,
    pub(crate) rx: Receiver<BakeResult>,
}

impl Default for SkyBakes {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        SkyBakes {
            done: HashMap::new(),
            parts: HashMap::new(),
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
