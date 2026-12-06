//! The vehicles' sky volumes on the GPU, packed each frame (see `lighting::vehicle_sky`).

use super::state::Renderer;
use crate::gpu::GpuArray;
use crate::scene::Scene;
use glam::Vec3;

impl Renderer {
    /// The volumes' buffer, made (empty) when the scene has none yet.
    pub(crate) fn ensure_vehicle_sky_buffer(&self, scene: &mut Scene) {
        if scene.sky_buf.is_none() {
            let words = scene.vehicle_sky.pack_all(scene.render_origin, Vec3::Z);
            scene.sky_buf = Some(self.vehicle_sky_array(&words));
        }
    }

    fn vehicle_sky_array(&self, words: &[u32]) -> GpuArray {
        let bytes: &[u8] = bytemuck::cast_slice(words);
        // room for more types and records than now, so a new vehicle seldom rebinds
        let cap = ((bytes.len() as u64 * 3 / 2).max(4096)).div_ceil(256) * 256;
        let b = GpuArray::new(&self.device, "vehicle sky", cap, 4, false);
        b.write(&self.queue, 0, bytes);
        b
    }

    /// Write this frame's records (their poses and the light thrown back for the sun
    /// towards `sun`, world), and the cells too when a type came or went.
    pub(crate) fn prepare_vehicle_sky(&self, scene: &mut Scene, sun: Vec3) {
        let ro = scene.render_origin;
        let (_, records) = scene.vehicle_sky.counts();
        if scene.vehicle_sky.cells_dirty() || scene.sky_buf.is_none() {
            let words = scene.vehicle_sky.pack_all(ro, sun);
            let bytes: &[u8] = bytemuck::cast_slice(&words);
            match &scene.sky_buf {
                Some(b) if b.size() >= bytes.len() as u64 => b.write(&self.queue, 0, bytes),
                _ => {
                    scene.sky_buf = Some(self.vehicle_sky_array(&words));
                    self.rebuild_camera_bind_group(scene);
                }
            }
            return;
        }
        if records == 0 {
            return;
        }
        let at = scene.vehicle_sky.records_offset();
        let mut words = scene.vehicle_sky.pack_records(ro, sun);
        let header = [
            at as u32,
            (words.len() / crate::lighting::vehicle_sky::RECORD_WORDS) as u32,
        ];
        let end = (at + words.len()) as u64 * 4;
        match &scene.sky_buf {
            Some(b) if b.size() >= end => {
                b.write(&self.queue, 0, bytemuck::cast_slice(&header));
                b.write(&self.queue, at as u64 * 4, bytemuck::cast_slice(&words));
            }
            _ => {
                words = scene.vehicle_sky.pack_all(ro, sun);
                scene.sky_buf = Some(self.vehicle_sky_array(&words));
                self.rebuild_camera_bind_group(scene);
            }
        }
    }
}
