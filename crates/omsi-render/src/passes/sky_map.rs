//! Enhanced's sky occlusion map (spec 009 US3, research R-13): the scenery round the camera
//! drawn straight down into two orthographic depth maps side by side, the highest surface of
//! each column (left) and the lowest one facing down (right). A column is solid between the
//! two, or from its top down when nothing faces down there (a building's walls, which a view
//! from above does not see, stand under its roof). The ambient occlusion pass marches the
//! sky's directions through it: the roof of a bus shelter over the pavement, a house's eaves
//! and a tree's crown, which a screen-space AO sees at a grazing angle or not at all.
//! Vehicles and people are left out: a vehicle's inside has its own sky volume, and they move.

use super::draw::{encode_batches, Batch, PIPE_ALPHA_TEST};
use crate::gpu::{pass_timer, target_2d, DEPTH_FORMAT};
use crate::scene::Scene;
use glam::{DVec3, Mat4, Vec3, Vec4};

/// Texels a side of each half of the map.
pub const SKY_MAP_TEXELS: u32 = 256;

/// Half the side of the square the map covers round the camera (m): 0.25 m texels.
pub const SKY_MAP_HALF: f32 = 32.0;

/// Half the height the map holds, above and below the camera (m).
pub const SKY_MAP_HEIGHT: f32 = 60.0;

/// The map is drawn again when the camera has left its centre by this much (m), or after
/// `SKY_MAP_FRAMES` pictures (scenery that has come or changed its detail level).
const SKY_MAP_MOVE: f64 = 4.0;
const SKY_MAP_FRAMES: u32 = 30;

/// The map's matrix: render-origin relative world to the box round `centre` (x, y across the
/// map, depth 0 at the top of the box and 1 at its bottom).
pub fn sky_map_matrix(centre: Vec3) -> Mat4 {
    let (h, d) = (SKY_MAP_HALF, SKY_MAP_HEIGHT);
    Mat4::from_cols(
        Vec4::new(1.0 / h, 0.0, 0.0, 0.0),
        Vec4::new(0.0, 1.0 / h, 0.0, 0.0),
        Vec4::new(0.0, 0.0, -0.5 / d, 0.0),
        Vec4::new(-centre.x / h, -centre.y / h, (centre.z + d) * 0.5 / d, 1.0),
    )
}

/// One picture's use of the map.
#[derive(Clone, Copy, Debug)]
pub struct SkyMapPlan {
    /// The map's matrix for this picture's render origin.
    pub matrix: Mat4,
    /// The map's centre, render-origin relative.
    pub centre: Vec3,
    /// It is drawn anew this picture.
    pub redraw: bool,
}

/// The pipelines that draw the map: top and underside, each indexed `kind * 2 + culled`
/// (the depth prepass's codes; a culled mesh is one-sided, and only its faces turned down
/// count as an underside).
struct SkyMapPipelines {
    top: Vec<wgpu::RenderPipeline>,
    under: Vec<wgpu::RenderPipeline>,
}

/// The map, its pipelines (none outside Enhanced) and where it was last drawn.
pub struct SkyMap {
    pub view: wgpu::TextureView,
    pipelines: Option<SkyMapPipelines>,
    /// The world centre it was last drawn round and the pictures since.
    last: std::cell::Cell<Option<(DVec3, u32)>>,
}

/// What the map's pipelines are built from: the scene shader and the shadow pass's layouts.
pub struct SkyMapParts<'a> {
    pub shader: &'a wgpu::ShaderModule,
    pub shadow_layout: &'a wgpu::BindGroupLayout,
    pub material_layout: &'a wgpu::BindGroupLayout,
    pub vertex_layout: &'a wgpu::VertexBufferLayout<'a>,
}

impl SkyMap {
    /// The map with its pipelines, or (`parts` None) a texel of a stand-in for the AO pass's
    /// layout.
    pub fn new(device: &wgpu::Device, parts: Option<SkyMapParts>) -> Self {
        let (w, h) = if parts.is_some() {
            (SKY_MAP_TEXELS * 2, SKY_MAP_TEXELS)
        } else {
            (2, 1)
        };
        let view = target_2d(
            device,
            "sky occlusion map",
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            1,
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let pipelines = parts.map(|parts| {
            log::info!("renderer: compiling the sky occlusion map pipelines");
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sky occlusion map"),
                bind_group_layouts: &[Some(parts.shadow_layout), Some(parts.material_layout)],
                immediate_size: 0,
            });
            let make = |vs: &str, code: u8| {
                let (kind, culled) = (code / 2, code % 2 == 1);
                let fs = match (vs == "vs_sky_map_under" && culled, kind == PIPE_ALPHA_TEST) {
                    (false, false) => "fs_shadow",
                    (false, true) => "fs_shadow_test",
                    (true, false) => "fs_sky_map_under",
                    (true, true) => "fs_sky_map_under_test",
                };
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("sky occlusion map"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: parts.shader,
                        entry_point: Some(vs),
                        buffers: &[parts.vertex_layout.clone()],
                        compilation_options: Default::default(),
                    },
                    // (both sides: a face's winding says nothing of which way it faces here,
                    // the underside's fragment shader asks the normal)
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: parts.shader,
                        entry_point: Some(fs),
                        targets: &[],
                        compilation_options: Default::default(),
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            };
            SkyMapPipelines {
                top: (0..4).map(|c| make("vs_sky_map_top", c)).collect(),
                under: (0..4).map(|c| make("vs_sky_map_under", c)).collect(),
            }
        });
        Self {
            view,
            pipelines,
            last: std::cell::Cell::new(None),
        }
    }

    /// This picture's use of the map: none where there is no map or no AO, else its matrix
    /// round the camera (world position `camera`) and whether it is drawn anew. Only the
    /// leading view moves the map; the others read it where it is.
    pub fn plan(&self, on: bool, camera: DVec3, ro: DVec3, lead: bool) -> Option<SkyMapPlan> {
        if !on || self.pipelines.is_none() {
            return None;
        }
        let last = self.last.get();
        let stale = last.is_none_or(|(c, frames)| {
            (camera.truncate() - c.truncate()).length() > SKY_MAP_MOVE
                || (camera.z - c.z).abs() > SKY_MAP_MOVE
                || frames >= SKY_MAP_FRAMES
        });
        let (centre, redraw) = match last {
            Some((c, frames)) if !(lead && stale) => {
                if lead {
                    self.last.set(Some((c, frames + 1)));
                }
                (c, false)
            }
            _ if !lead => return None,
            _ => {
                // (on the texel grid: the scenery falls on the same texels from one drawing
                // to the next, and the shading does not shimmer)
                let t = 2.0 * SKY_MAP_HALF as f64 / SKY_MAP_TEXELS as f64;
                let c = DVec3::new(
                    (camera.x / t).round() * t,
                    (camera.y / t).round() * t,
                    camera.z.round(),
                );
                self.last.set(Some((c, 0)));
                if crate::gpu::debug().debug_draws {
                    log::info!("sky map: redraw round {c:?} (camera {camera:?}, origin {ro:?})");
                }
                (c, true)
            }
        };
        let centre = (centre - ro).as_vec3();
        Some(SkyMapPlan {
            matrix: sky_map_matrix(centre),
            centre,
            redraw,
        })
    }

    /// Draw the map: the tops in the left half, the undersides in the right.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &Scene,
        batches: &[Batch],
        tset: &Option<wgpu::QuerySet>,
        timed: &mut Vec<&'static str>,
    ) {
        let Some(pipelines) = &self.pipelines else {
            return;
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sky occlusion map"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: pass_timer(tset.as_ref(), timed, "sky occlusion map"),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let n = SKY_MAP_TEXELS as f32;
        for (k, set) in [&pipelines.top, &pipelines.under].into_iter().enumerate() {
            pass.set_viewport(k as f32 * n, 0.0, n, n, 0.0, 1.0);
            pass.set_bind_group(0, scene.shadow_bind_group.as_ref().unwrap(), &[]);
            encode_batches(&mut pass, scene, batches, |pipe| &set[pipe as usize]);
        }
    }
}
