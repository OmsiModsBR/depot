//! The render targets on the renderer: the target cache asked for a size with the parts it
//! builds its bind groups from.

use crate::renderer::Renderer;
use crate::targets::GroupParts;

impl Renderer {
    /// The smaller colour target of the render scale for this size, with its bind group.
    pub fn scale_target(&mut self, w: u32, h: u32) -> (wgpu::TextureView, wgpu::BindGroup) {
        let (presenter, device, sampler) = (&self.presenter, &self.device, &self.post.post_sampler);
        self.targets.scale_target(
            &self.device,
            self.gpu.format,
            |v| presenter.picture_group(device, sampler, v),
            w,
            h,
        )
    }

    /// The HDR colour targets of the enhanced path for this size.
    pub fn hdr_targets(&mut self, w: u32, h: u32) -> bool {
        let (presenter, device, sampler) = (&self.presenter, &self.device, &self.post.post_sampler);
        self.targets.hdr_targets(
            &self.device,
            self.options.msaa,
            GroupParts {
                layout: &self.post.post_layout,
                buf: &self.post.post_buf,
            },
            &self.post.post_sampler,
            &self.assets,
            &self.adaptation.adapt_views,
            |v| presenter.picture_group(device, sampler, v),
            w,
            h,
        )
    }

    /// The ambient-occlusion textures for a target of this size (rebuilt on resize).
    pub fn ensure_ao(&mut self, w: u32, h: u32) -> bool {
        self.targets.ensure_ao(
            &self.device,
            GroupParts {
                layout: &self.ssao.ao_layout,
                buf: &self.ssao.ao_buf,
            },
            self.own_mode.as_ref().and_then(|m| m.fog_lamps_group()),
            self.puddles.is_some(),
            &self.ssao.sky_map.grid_view,
            &self.ssao.sky_map.floor_view,
            w,
            h,
        )
    }
}
