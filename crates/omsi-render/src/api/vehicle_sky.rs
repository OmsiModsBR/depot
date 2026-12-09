//! The public methods for the vehicles' sky volumes (Enhanced): register a baked volume,
//! give each vehicle body a record of it and its pose, and tie instances to their record.

use crate::lighting::vehicle_sky::{SkyVolume, MAX_PARTS as VEHICLE_SKY_PARTS, NO_RECORD};
use crate::renderer::lists::{shadow_caster, ShadowCaster};
use crate::renderer::Renderer;
use crate::scene::{mark_changed, MaterialId, Scene};
use glam::{DVec3, Mat4};
use std::sync::Arc;

impl Renderer {
    /// The volume registered under `key` (a vehicle type and its resolved textures), if any.
    pub fn vehicle_sky_type(&self, scene: &Scene, key: u64) -> Option<usize> {
        scene.vehicle_sky.type_of(key)
    }

    /// Register a baked volume under `key`; the one already registered under it if there is
    /// one. It stays while a record uses it.
    pub fn register_vehicle_sky(
        &self,
        scene: &mut Scene,
        key: u64,
        volume: Arc<SkyVolume>,
    ) -> usize {
        scene.vehicle_sky.register(key, volume)
    }

    /// A record of volume `ty` for one vehicle body (None for a type that is not registered).
    pub fn add_vehicle_sky_record(&self, scene: &mut Scene, ty: usize) -> Option<u32> {
        scene.vehicle_sky.add_record(ty)
    }

    /// Where record `rec`'s body stands this frame: its origin (world) and rotation.
    pub fn set_vehicle_sky_pose(&self, scene: &mut Scene, rec: u32, origin: DVec3, rotation: Mat4) {
        scene.vehicle_sky.set_pose(rec, origin, rotation);
    }

    /// The moving parts record `rec`'s volume holds the opening of: the part numbers given
    /// to `BlockingSet::add_moving_mesh`, in the order `set_vehicle_sky_open` takes them.
    pub fn vehicle_sky_parts<'a>(&self, scene: &'a Scene, rec: u32) -> &'a [u8] {
        scene.vehicle_sky.parts(rec)
    }

    /// How far each of record `rec`'s moving parts stands open this frame (0 closed, 1 fully),
    /// in the order of [`Renderer::vehicle_sky_parts`].
    pub fn set_vehicle_sky_open(
        &self,
        scene: &mut Scene,
        rec: u32,
        open: [f32; VEHICLE_SKY_PARTS],
    ) {
        scene.vehicle_sky.set_open(rec, open);
    }

    /// Let record `rec` go (its type goes with its last record). The instances tied to it
    /// must be untied first ([`Renderer::set_sky_record`] with None).
    pub fn remove_vehicle_sky_record(&self, scene: &mut Scene, rec: u32) {
        scene.vehicle_sky.remove_record(rec);
    }

    /// Tie an instance to a vehicle's record (its parts and the people riding in it), or
    /// untie it (None: the open sky).
    pub fn set_sky_record(&self, scene: &mut Scene, instance: usize, rec: Option<u32>) {
        let r = rec.unwrap_or(NO_RECORD);
        if let Some(i) = scene.instances.get_mut(instance) {
            if i.sky_record != r {
                i.sky_record = r;
                mark_changed(scene, instance);
            }
        }
    }

    /// How a material casts the sun's shadow, which is how it stops the sky in a vehicle's
    /// volume (None: it casts nothing).
    pub fn material_shadow_caster(
        &self,
        scene: &Scene,
        material: MaterialId,
    ) -> Option<ShadowCaster> {
        let m = scene.materials.get(material)?;
        shadow_caster(m.alpha, m.transmap.is_some(), m.no_z_write, m.no_z_check)
    }

    /// Whether an instance casts the sun's shadow (and so stops the sky): its own switch and
    /// the `omsi_shadow_casters` option.
    pub fn instance_casts_shadow(&self, scene: &Scene, instance: usize) -> bool {
        scene
            .instances
            .get(instance)
            .is_some_and(|i| i.casts_shadow && (!self.options.omsi_shadow_casters || i.omsi_caster))
    }
}
