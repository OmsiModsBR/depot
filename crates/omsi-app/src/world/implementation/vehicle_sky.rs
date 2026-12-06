//! The vehicles' sky volumes (Enhanced, spec 009): a vehicle's meshes as they stand, each
//! material slot by how it casts the sun's shadow, handed to the renderer's bake; the volume
//! registered under the vehicle type and its textures, and one record per vehicle body.

use crate::world::domain::scene::World;
use crate::world::domain::vehicle_sky::{SkyBakes, SkyLink};
use glam::{DVec3, Mat4, Vec3};
use omsi_render::{
    BlockingSet, BlockingSlot, CouplingFace, Renderer, Scene, ShadingPath, ShadowCaster, SkyImage,
    SkyVolume, SlotClass, TextureId,
};
use parking_lot::Mutex;
use rayon::prelude::*;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

/// The side a texture is thinned to for the bake: its texels a few centimetres across on a
/// pane, far finer than the volume's cells.
const IMAGE_SIDE: u32 = 128;

/// One body of a vehicle (the vehicle, or a coupled section of it) as it stands.
pub struct SkyBody<'a> {
    pub ty: &'a Arc<omsi_sim::VehicleType>,
    /// Each mesh's transform in the body's frame.
    pub mesh_transforms: &'a [Mat4],
    /// Each mesh's visibility.
    pub visible: Vec<bool>,
    /// Each mesh's instance.
    pub instances: &'a [usize],
    /// The faces it is coupled to its neighbours at.
    pub coupling: Vec<CouplingFace>,
    /// Where it stands: position and the body's rotation.
    pub pose: (DVec3, Mat4),
}

/// Whether the renderer draws the vehicles' sky volumes (Enhanced only).
pub fn sky_volumes_on(renderer: &Renderer) -> bool {
    renderer.options.path == ShadingPath::Hdr
}

impl World {
    /// The file each vehicle texture on the GPU was read from.
    pub fn vehicle_texture_paths(&self) -> HashMap<TextureId, PathBuf> {
        self.vehicle_textures
            .lock()
            .iter()
            .map(|(p, (id, _))| (*id, p.clone()))
            .collect()
    }
}

/// The coupling faces of body `k` of `n` coupled bodies: the front of every body after the
/// first, the back of every body before the last.
pub fn coupling_faces(def: &omsi_vehicle::Vehicle, k: usize, n: usize) -> Vec<CouplingFace> {
    let mut faces = Vec::new();
    if k > 0 {
        if let Some(c) = &def.coupling_front {
            faces.push(CouplingFace {
                y: c.pos[1],
                front: true,
            });
        }
    }
    if k + 1 < n {
        if let Some(c) = &def.coupling_back {
            faces.push(CouplingFace {
                y: c.pos[1],
                front: false,
            });
        }
    }
    faces
}

/// The slot's textures (diffuse, transparency map with its alpha flag) as files.
struct SlotFiles {
    caster: ShadowCaster,
    colour: [f32; 4],
    diffuse: Option<Option<PathBuf>>,
    transmap: Option<(Option<PathBuf>, bool)>,
}

/// What a body's bake reads, gathered on the main thread: the type, the drawn meshes with
/// their transforms and slots, the coupling faces and the texture files. Run on any thread.
pub struct BakeJob {
    key: u64,
    ty: Arc<omsi_sim::VehicleType>,
    meshes: Vec<(usize, Mat4, Vec<Option<SlotFiles>>)>,
    coupling: Vec<CouplingFace>,
    files: Vec<PathBuf>,
    /// The disk cache's folder (None: no cache).
    cache: Option<PathBuf>,
}

impl BakeJob {
    /// Gather body `body`'s bake; None when none of its meshes casts a shadow. `paths`: the
    /// files of the vehicle textures (`World::vehicle_texture_paths`).
    pub fn of(
        renderer: &Renderer,
        scene: &Scene,
        body: &SkyBody,
        paths: &HashMap<TextureId, PathBuf>,
    ) -> Option<BakeJob> {
        let mut meshes = Vec::new();
        for (i, &inst) in body.instances.iter().enumerate() {
            if !body.visible.get(i).copied().unwrap_or(false)
                || !renderer.instance_casts_shadow(scene, inst)
                || body
                    .ty
                    .meshes
                    .get(i)
                    .is_none_or(|m| m.data.indices.is_empty())
            {
                continue;
            }
            let Some(instance) = scene.instances.get(inst) else {
                continue;
            };
            let slots: Vec<Option<SlotFiles>> = instance
                .materials
                .iter()
                .map(|&mat| {
                    let caster = renderer.material_shadow_caster(scene, mat)?;
                    let m = scene.materials.get(mat)?;
                    Some(SlotFiles {
                        caster,
                        colour: m.color,
                        diffuse: m.texture.map(|t| paths.get(&t).cloned()),
                        transmap: m.transmap.map(|(t, a)| (paths.get(&t).cloned(), a)),
                    })
                })
                .collect();
            let xf = body
                .mesh_transforms
                .get(i)
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            meshes.push((i, xf, slots));
        }
        if meshes.is_empty() {
            return None;
        }
        let mut files: Vec<PathBuf> = meshes
            .iter()
            .flat_map(|(_, _, s)| s.iter().flatten())
            .flat_map(|s| {
                [
                    s.diffuse.clone().flatten(),
                    s.transmap.as_ref().and_then(|t| t.0.clone()),
                ]
            })
            .flatten()
            .collect();
        files.sort();
        files.dedup();
        Some(BakeJob {
            key: volume_key(body.ty, &files),
            ty: body.ty.clone(),
            meshes,
            coupling: body.coupling.clone(),
            files,
            cache: crate::world::implementation::vehicle_sky_cache::cache_dir(),
        })
    }

    /// Every file the bake reads: the vehicle's file, its model, the drawn meshes and the
    /// textures.
    fn read_files(&self) -> Vec<PathBuf> {
        let mut out = vec![self.ty.def.path.clone(), self.ty.model.path.clone()];
        out.extend(
            self.meshes
                .iter()
                .map(|(i, _, _)| self.ty.meshes[*i].file.clone()),
        );
        out.extend(self.files.iter().cloned());
        out
    }

    /// The key the volume is shared under (type, texture files, bake version).
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Read the textures and bake; the failure logged (the body is then drawn in the open
    /// sky's light).
    pub fn run(self) -> Option<Arc<SkyVolume>> {
        use crate::world::implementation::vehicle_sky_cache as cache;
        let started = std::time::Instant::now();
        let disk = self
            .cache
            .clone()
            .map(|d| (d, cache::disk_key(&self.read_files())));
        if let Some((dir, key)) = &disk {
            if let Some(v) = cache::read(dir, *key) {
                log::debug!(
                    "vehicle sky: {} read from the cache in {:.0} ms",
                    self.ty.def.path.display(),
                    started.elapsed().as_secs_f64() * 1000.0
                );
                return Some(Arc::new(v));
            }
        }
        let images: HashMap<PathBuf, Option<Arc<SkyImage>>> = self
            .files
            .par_iter()
            .map(|p| {
                let img = omsi_texture::decode_file(p)
                    .map(|i| Arc::new(SkyImage::thinned(i.width, i.height, &i.rgba, IMAGE_SIDE)));
                if let Err(e) = &img {
                    log::warn!("vehicle sky: {e}: the slot is taken by its material alone");
                }
                (p.clone(), img.ok())
            })
            .collect();
        let image = |p: &Option<PathBuf>| p.as_ref().and_then(|p| images.get(p).cloned().flatten());
        let mut set = BlockingSet::new();
        for (i, xf, slots) in &self.meshes {
            let slots: Vec<Option<BlockingSlot>> = slots
                .iter()
                .map(|s| s.as_ref().map(|s| blocking_slot(s, &image)))
                .collect();
            set.add_mesh(&self.ty.meshes[*i].data, *xf, &slots);
        }
        for f in &self.coupling {
            set.add_coupling(*f);
        }
        match omsi_render::bake_vehicle_sky(&set) {
            Ok(v) => {
                log::debug!(
                    "vehicle sky: {} baked, {} triangles, {} x {} x {} cells of {:.2} m, {} textures, in {:.0} ms",
                    self.ty.def.path.display(),
                    set.triangles(),
                    v.dims[0],
                    v.dims[1],
                    v.dims[2],
                    v.cell,
                    self.files.len(),
                    started.elapsed().as_secs_f64() * 1000.0
                );
                if let Some((dir, key)) = &disk {
                    cache::write(dir, *key, &v);
                }
                Some(Arc::new(v))
            }
            Err(e) => {
                log::warn!(
                    "vehicle sky: {}: {e}; drawn in the open sky's light",
                    self.ty.def.path.display()
                );
                None
            }
        }
    }
}

impl SkyBakes {
    /// Take in the bakes finished since the last call.
    pub fn collect(&mut self) {
        while let Ok((key, volume)) = self.rx.try_recv() {
            self.running.remove(&key);
            self.done.insert(key, volume);
        }
    }

    /// Bake `job` on the background pool, unless it is baked or baking already.
    pub fn start(&mut self, job: BakeJob) {
        self.start_with(job.key(), move || job.run());
    }

    /// Run `bake` for `key` on the background pool, unless the key is baked or baking
    /// already; its volume comes in with a later `collect`. Returns at once.
    pub fn start_with(
        &mut self,
        key: u64,
        bake: impl FnOnce() -> Option<Arc<SkyVolume>> + Send + 'static,
    ) {
        if self.done.contains_key(&key) || !self.running.insert(key) {
            return;
        }
        let tx = self.tx.clone();
        crate::core::threads::background_pool().spawn(move || {
            // (the receiver lives as long as the world; a send after it is gone is moot)
            let _ = tx.send((key, bake()));
        });
    }

    /// The volume baked for `key`: None while unknown or baking, Some(None) when it failed.
    pub fn result(&self, key: u64) -> Option<Option<&Arc<SkyVolume>>> {
        self.done.get(&key).map(Option::as_ref)
    }

    /// Whether the bake of `key` is still running.
    pub fn running(&self, key: u64) -> bool {
        self.running.contains(&key)
    }
}

/// Link body `body` to its volume, or follow it with the record it has. `wait`: bake on
/// this thread when the volume is not there yet (the player's vehicle at load), instead of
/// on the background pool. `paths` is filled by `all_paths` on first need
/// (`World::vehicle_texture_paths`).
#[allow(clippy::too_many_arguments)]
pub fn link_body(
    renderer: &Renderer,
    scene: &mut Scene,
    bakes: &Mutex<SkyBakes>,
    paths: &mut Option<HashMap<TextureId, PathBuf>>,
    all_paths: impl FnOnce() -> HashMap<TextureId, PathBuf>,
    body: &SkyBody,
    link: &mut SkyLink,
    wait: bool,
) {
    if *link == SkyLink::Unasked {
        *link = if sky_volumes_on(renderer) {
            let paths = paths.get_or_insert_with(all_paths);
            match BakeJob::of(renderer, scene, body, paths) {
                None => SkyLink::Off,
                Some(job) => {
                    let key = job.key();
                    let mut bakes = bakes.lock();
                    if renderer.vehicle_sky_type(scene, key).is_none()
                        && !bakes.done.contains_key(&key)
                    {
                        if wait {
                            bakes.done.insert(key, job.run());
                        } else {
                            bakes.start(job);
                        }
                    }
                    SkyLink::Waiting(key)
                }
            }
        } else {
            SkyLink::Off
        };
    }
    if let SkyLink::Waiting(key) = *link {
        let ty = match renderer.vehicle_sky_type(scene, key) {
            Some(t) => Some(t),
            None => {
                let mut bakes = bakes.lock();
                bakes.collect();
                match bakes.done.get(&key) {
                    None => return,
                    Some(None) => None,
                    Some(Some(v)) => Some(renderer.register_vehicle_sky(scene, key, v.clone())),
                }
            }
        };
        *link = match ty.and_then(|t| renderer.add_vehicle_sky_record(scene, t)) {
            Some(rec) => {
                for &inst in body.instances {
                    renderer.set_sky_record(scene, inst, Some(rec));
                }
                SkyLink::Linked(rec)
            }
            None => SkyLink::Off,
        };
    }
    if let SkyLink::Linked(rec) = *link {
        renderer.set_vehicle_sky_pose(scene, rec, body.pose.0, body.pose.1);
    }
}

fn blocking_slot(
    s: &SlotFiles,
    image: &impl Fn(&Option<PathBuf>) -> Option<Arc<SkyImage>>,
) -> BlockingSlot {
    let rgb = Vec3::new(s.colour[0], s.colour[1], s.colour[2]);
    // the diffuse texture's mean times the material's colour; none for a texture that
    // could not be read (left out of the inside's reflectance, nothing made up)
    let albedo = match &s.diffuse {
        None => Some(rgb),
        Some(p) => image(p).map(|img| img.mean_linear_rgb() * rgb),
    };
    let diffuse = s.diffuse.clone().flatten();
    // the coverage: the transparency map's alpha where it has one (a map without alpha
    // covers everything), else the diffuse texture's
    let (coverage, covers_all) = match &s.transmap {
        Some((p, true)) => (image(p), false),
        Some((_, false)) => (None, true),
        None => (image(&diffuse), false),
    };
    let class = match s.caster {
        ShadowCaster::Solid => SlotClass::Solid,
        ShadowCaster::CutOut => SlotClass::CutOut {
            coverage: if covers_all { None } else { coverage },
        },
        ShadowCaster::Glass => SlotClass::Glass {
            tint: image(&diffuse),
            alpha: if covers_all { None } else { coverage },
            colour: s.colour,
        },
    };
    BlockingSlot {
        albedo: if matches!(class, SlotClass::Glass { .. }) {
            None
        } else {
            albedo
        },
        class,
    }
}

/// The key a type's volume is shared under: its file, the textures the bake read and the
/// bake's version.
fn volume_key(ty: &omsi_sim::VehicleType, files: &[PathBuf]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ty.def.path.hash(&mut h);
    files.hash(&mut h);
    omsi_render::BAKE_VERSION.hash(&mut h);
    h.finish()
}

/// A vehicle body has gone: its record goes back to the store (its type with its last user).
pub fn unlink(renderer: &Renderer, scene: &mut Scene, link: &mut SkyLink) {
    if let SkyLink::Linked(rec) = *link {
        renderer.remove_vehicle_sky_record(scene, rec);
    }
    *link = SkyLink::Off;
}
