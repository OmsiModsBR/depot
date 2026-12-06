//! The depth prepass and the ambient occlusion (SSAO), with their pipelines and uniform.

use super::draw::{encode_batches, one_sided_primitive, Batch, PostPass};
use super::sky_map::{SkyMap, SkyMapParts, SkyMapPlan, SKY_MAP_HEIGHT, SKY_MAP_TEXELS};
use crate::gpu::{
    depth_texture_entry, fullscreen_pipeline, pass_timer, uniform_entry, DEPTH_FORMAT,
};
use crate::scene::{Camera, Scene};
use crate::shaders::with_fullscreen;
use crate::targets::TargetCache;
use glam::Mat4;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SsaoUniform {
    pub inv_proj: [[f32; 4]; 4],
    pub params: [f32; 4],
    /// xy: the projection's off-centre shift (0 for the window's own symmetric frustum;
    /// a headset eye or a triple screen's side panel has one)
    pub shift: [f32; 4],
    /// View to render-origin relative world (Enhanced's sky occlusion map is in world).
    pub inv_view: [[f32; 4]; 4],
    /// Render-origin relative world to the sky occlusion map (`passes::sky_map`).
    pub sky_map: [[f32; 4]; 4],
    /// x 1 when the map is read, y its centre's height (render-origin relative), z half the
    /// height it holds, w its texels a side.
    pub sky: [f32; 4],
}

/// Enhanced's own AO: its WGSL (`fs_gtao`), its reach (m) and what the sky occlusion map's
/// pipelines are built from.
pub struct Gtao<'a> {
    pub text: &'a str,
    pub radius: f32,
    pub sky_map: SkyMapParts<'a>,
}

/// The depth prepass's pipelines (`pipe_code` kinds 0-2, culled or not), single-sampled
/// and, with multisampling, multisampled.
pub fn prepass_pipelines(
    device: &wgpu::Device,
    camera_layout: &wgpu::BindGroupLayout,
    material_layout: &wgpu::BindGroupLayout,
    msaa: u32,
    shader: &wgpu::ShaderModule,
    vertex_layout: &wgpu::VertexBufferLayout<'_>,
) -> PrepassPipelines {
    let prepass_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("prepass"),
        bind_group_layouts: &[Some(&camera_layout), Some(&material_layout)],
        immediate_size: 0,
    });
    // the prepass culls exactly as the main pass does: a back face that wrote depth
    // here would hide what the main pass then draws behind it
    let make_prepass_samples = |kind: u8, cull: bool, samples: u32| {
        let fragment = match kind {
            0 => "fs_shadow",
            1 => "fs_shadow_test",
            2 => "fs_transmap_depth",
            _ => unreachable!(),
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("depth prepass"),
            layout: Some(&prepass_pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout.clone()],
                compilation_options: Default::default(),
            },
            primitive: one_sided_primitive(cull),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fragment),
                targets: &[],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let make_prepass = |kind: u8, cull: bool| make_prepass_samples(kind, cull, 1);
    let prepass_pipelines = [
        make_prepass(0, false),
        make_prepass(0, true),
        make_prepass(1, false),
        make_prepass(1, true),
        make_prepass(2, false),
        make_prepass(2, true),
    ];
    // Apple views with cutout/blended draws also need these pipelines: their
    // visibility depends on shading, unlike opaque hidden-surface removal.
    // Purely opaque Apple views still skip this pass below to avoid its cost.
    let prepass_msaa_pipelines = (msaa > 1).then(|| {
        [
            (0, false),
            (0, true),
            (1, false),
            (1, true),
            (2, false),
            (2, true),
        ]
        .map(|(kind, cull)| make_prepass_samples(kind, cull, msaa))
    });
    PrepassPipelines {
        prepass_pipelines,
        prepass_msaa_pipelines,
    }
}

/// The ambient occlusion: its bind group layout, uniform buffer and sampler, and the AO and
/// blur pipelines (none on OpenGL). `gtao`: the mode's own AO in place of the classic one,
/// with the sky occlusion map.
pub fn ao_pipelines(device: &wgpu::Device, gl: bool, gtao: Option<Gtao>) -> SsaoPass {
    // ambient occlusion: a depth prepass with the camera projection, then the AO and a blur
    log::info!("renderer: compiling the SSAO shaders");
    let ssao_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ssao"),
        source: wgpu::ShaderSource::Wgsl(
            with_fullscreen(&format!(
                "{}\n{}",
                include_str!("../shaders/post/ssao.wgsl"),
                gtao.as_ref().map(|g| g.text).unwrap_or("")
            ))
            .into(),
        ),
    });
    let ao_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ssao"),
        entries: &[
            uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
            depth_texture_entry(1),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            depth_texture_entry(3),
        ],
    });
    let ao_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ssao params"),
        size: std::mem::size_of::<SsaoUniform>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let ao_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let ao_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ssao"),
        bind_group_layouts: &[Some(&ao_layout)],
        immediate_size: 0,
    });
    let make_ao = |entry: &str| {
        fullscreen_pipeline(
            device,
            entry,
            &ao_pl,
            &ssao_shader,
            "vs_main",
            entry,
            wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rg16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
        )
    };
    let ssao_pipeline = (!gl).then(|| make_ao(if gtao.is_some() { "fs_gtao" } else { "fs_ssao" }));
    let blur_pipeline = (!gl).then(|| make_ao("fs_blur"));
    let radius = gtao.as_ref().map(|g| g.radius).unwrap_or(SSAO_RADIUS);
    let sky_map = SkyMap::new(device, gtao.filter(|_| !gl).map(|g| g.sky_map));
    SsaoPass {
        sky_map,
        ao_sampler,
        ao_layout,
        ao_buf,
        ssao_pipeline,
        blur_pipeline,
        radius,
    }
}

impl SsaoPass {
    /// The depth prepass and the ambient occlusion (single-sampled, with the camera's
    /// projection), into the targets' AO textures.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_prepass_and_ao(
        &self,
        queue: &wgpu::Queue,
        prepass: &PrepassPipelines,
        targets: &TargetCache,
        scene: &Scene,
        prepass_encoder: &mut wgpu::CommandEncoder,
        prepass_batches: &[Batch],
        camera: &Camera,
        projection: Option<Mat4>,
        vp_mat: Mat4,
        sky_map: Option<(&SkyMapPlan, &[Batch])>,
        aspect: f32,
        width: u32,
        height: u32,
        prepass_on: bool,
        ao_on: bool,
        tset: &Option<wgpu::QuerySet>,
        timed: &mut Vec<&'static str>,
    ) {
        // --- depth prepass + ambient occlusion (single-sampled, camera projection)
        if prepass_on {
            let proj = projection.unwrap_or_else(|| {
                Mat4::perspective_rh(camera.fov_deg.to_radians(), aspect, camera.far, camera.near)
            });
            let u = SsaoUniform {
                inv_proj: proj.inverse().to_cols_array_2d(),
                params: [
                    self.radius,
                    1.4,
                    width.div_ceil(2) as f32,
                    height.div_ceil(2) as f32,
                ],
                shift: [proj.z_axis.x, proj.z_axis.y, 0.0, 0.0],
                inv_view: (proj.inverse() * vp_mat).inverse().to_cols_array_2d(),
                sky_map: sky_map.map_or(Mat4::IDENTITY, |m| m.0.matrix).to_cols_array_2d(),
                sky: match sky_map {
                    Some((plan, _)) => [
                        1.0,
                        plan.centre.z,
                        SKY_MAP_HEIGHT,
                        SKY_MAP_TEXELS as f32,
                    ],
                    None => [0.0; 4],
                },
            };
            if let Some((_, batches)) = sky_map.filter(|m| m.0.redraw && ao_on) {
                self.sky_map
                    .encode(prepass_encoder, scene, batches, tset, timed);
            }
            queue.write_buffer(&self.ao_buf, 0, bytemuck::bytes_of(&u));
            let ao = targets.ao.as_ref().unwrap();
            {
                let mut pass = prepass_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("depth prepass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &ao.depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: pass_timer(tset.as_ref(), timed, "depth prepass"),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_bind_group(0, scene.camera_bind_group.as_ref().unwrap(), &[]);
                encode_batches(&mut pass, scene, &prepass_batches, |pipe| {
                    &prepass.prepass_pipelines[pipe as usize]
                });
            }
            for (pipe, bg, target, pass_label) in [
                (&self.ssao_pipeline, &ao.ssao_bg, &ao.ao_view, "ssao"),
                (&self.blur_pipeline, &ao.blur_bg, &ao.blur_view, "ssao blur"),
            ] {
                let Some(pipe) = pipe.as_ref().filter(|_| ao_on) else {
                    break;
                };
                PostPass::new("ssao", target)
                    .load(wgpu::LoadOp::Clear(wgpu::Color::WHITE))
                    .timer(pass_timer(tset.as_ref(), timed, pass_label))
                    .draw(prepass_encoder, pipe, &[bg]);
            }
        }
    }
}

/// The depth prepass's pipelines.
pub struct PrepassPipelines {
    /// Depth prepass pipelines (plain, alpha-tested; each two-sided and culled),
    /// single-sampled, camera projection.
    /// Plain opaque, alpha-tested, and the opaque portions of blended transmap materials;
    /// each has a two-sided and a culled variant.
    pub prepass_pipelines: [wgpu::RenderPipeline; 6],
    /// The same, multisampled: the enhanced main pass's own depth laid first (see
    /// `render_inner`), so that its costly shading runs once per visible surface.
    pub prepass_msaa_pipelines: Option<[wgpu::RenderPipeline; 6]>,
}

/// Ambient occlusion: its sampler, bind group layout, parameters and pipelines.
pub struct SsaoPass {
    pub ao_sampler: wgpu::Sampler,
    pub ao_layout: wgpu::BindGroupLayout,
    pub ao_buf: wgpu::Buffer,
    /// Ambient occlusion and its blur; none on OpenGL (GLES), whose shading language cannot
    /// read a depth texture texel by texel - the pipelines failed there, AO off or not (#422).
    pub ssao_pipeline: Option<wgpu::RenderPipeline>,
    pub blur_pipeline: Option<wgpu::RenderPipeline>,
    /// The AO's reach (m).
    pub radius: f32,
    /// Enhanced's sky occlusion map (a stand-in texel elsewhere).
    pub sky_map: SkyMap,
}

/// The classic AO's reach (m).
const SSAO_RADIUS: f32 = 1.0;
