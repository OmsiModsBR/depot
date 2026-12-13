//! The ambient-occlusion pass's textures for one target size, and the lamps' light in the
//! fog worked out beside them.

use super::{GroupParts, TargetCache};
use crate::gpu::{target_2d, DEPTH_FORMAT};

/// The textures of the ambient-occlusion pass for one target size.
pub struct AoTargets {
    pub size: (u32, u32),
    pub depth_view: wgpu::TextureView,
    pub ao_view: wgpu::TextureView,
    pub blur_view: wgpu::TextureView,
    pub ssao_bg: wgpu::BindGroup,
    pub blur_bg: wgpu::BindGroup,
    /// The lamps' light in the fog (`fog_lamps.wgsl`): worked out at half size into
    /// `fog_view`, then added onto the picture (bind groups of the two passes).
    pub fog_view: wgpu::TextureView,
    pub fog_bg: Option<[wgpu::BindGroup; 2]>,
}

impl TargetCache {
    /// The ambient-occlusion textures for a target of this size (rebuilt on resize).
    /// `ssao`: the SSAO passes' layout and parameters; `fog_lamps`: the lamps-in-the-fog
    /// pass's, when it has its pipelines; `puddles`: the puddles' reflections are on (they
    /// copy the prepass depth); `sky_map`, `sky_floor`: Enhanced's sky grid and its floor
    /// (`passes::sky_map`).
    #[allow(clippy::too_many_arguments)]
    pub fn ensure_ao(
        &mut self,
        device: &wgpu::Device,
        ssao: GroupParts,
        fog_lamps: Option<GroupParts>,
        puddles: bool,
        sky_map: &wgpu::TextureView,
        sky_floor: &wgpu::TextureView,
        w: u32,
        h: u32,
    ) -> bool {
        if self.ao.as_ref().map(|a| a.size == (w, h)).unwrap_or(false) {
            return false;
        }
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let depth = target_2d(
            device,
            "prepass depth",
            size,
            1,
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | if puddles {
                    wgpu::TextureUsages::COPY_SRC
                } else {
                    wgpu::TextureUsages::empty()
                },
        );
        let mk = |label: &str| {
            target_2d(
                device,
                label,
                // the AO at the picture's own size: at half size its edges stood in 2x2-pixel
                // steps and its shade was a soft blot beside the sharp shadows
                size,
                1,
                // r the occlusion, g the view depth (m) it was worked out at: the main
                // pass matches it by depth (see `ao_at` in shader.wgsl)
                wgpu::TextureFormat::Rg16Float,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            )
        };
        let ao = mk("ssao");
        let blur = mk("ssao blur");
        let depth_view = depth.create_view(&Default::default());
        let ao_view = ao.create_view(&Default::default());
        let blur_view = blur.create_view(&Default::default());

        let bg = |label: &str, tex: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: ssao.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ssao.buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&depth_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(tex),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(sky_map),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(sky_floor),
                    },
                ],
            })
        };
        // the SSAO pass reads no AO texture, but the layout wants one: bind the blur target
        let ssao_bg = bg("ssao", &blur_view);
        let blur_bg = bg("ssao blur", &ao_view);
        let half = wgpu::Extent3d {
            width: w.div_ceil(2),
            height: h.div_ceil(2),
            depth_or_array_layers: 1,
        };
        let fog_view = target_2d(
            device,
            "fog lamps",
            // (one row more: the sun's visibility, see fog_lamps.wgsl)
            wgpu::Extent3d {
                height: half.height + 1,
                ..half
            },
            1,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let fog_bg = fog_lamps.map(|fog_lamps| {
            // (the half-size pass reads no result: the layout wants one, the AO's is bound)
            [&ao_view, &fog_view].map(|read| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("fog lamps"),
                    layout: fog_lamps.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: fog_lamps.buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&depth_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(read),
                        },
                    ],
                })
            })
        });
        self.ao = Some(AoTargets {
            size: (w, h),
            depth_view,
            ao_view,
            blur_view,
            ssao_bg,
            blur_bg,
            fog_view,
            fog_bg,
        });
        true
    }
}
