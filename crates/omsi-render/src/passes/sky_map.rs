//! Enhanced's sky occlusion map (spec 009 US3, research R-13): the scenery round the camera
//! drawn straight down into two orthographic depth maps side by side, the highest surface of
//! each column (left) and the lowest one facing down (right). A column is solid between the
//! two, or from its top down when nothing faces down there (a building's walls, which a view
//! from above does not see, stand under its roof). The ambient occlusion pass marches the
//! sky's directions through it: the roof of a bus shelter over the pavement, a house's eaves
//! and a tree's crown, which a screen-space AO sees at a grazing angle or not at all.
//! Vehicles and people are left out: a vehicle's inside has its own sky volume, and they move.
//!
//! The march is not run for every pixel: each time the map is drawn, it is run once for a grid
//! of points round the camera (`sky_grid.wgsl`, four layers a pass), and the AO pass reads
//! the grid between its eight nearest points. The cost then follows the grid, not the picture.

use super::draw::{encode_batches, Batch, PIPE_ALPHA_TEST};
use crate::gpu::{depth_texture_entry, pass_timer, target_2d, uniform_entry, DEPTH_FORMAT};
use crate::scene::Scene;
use glam::{DVec3, Mat4, Vec3, Vec4};

/// Texels a side of each half of the map.
pub const SKY_MAP_TEXELS: u32 = 256;

/// Half the side of the square the map covers round the camera (m): 0.25 m texels.
pub const SKY_MAP_HALF: f32 = 32.0;

/// Half the height the map holds, above and below the camera (m).
pub const SKY_MAP_HEIGHT: f32 = 60.0;

/// Points a side of the sky grid (over the map's square: half a metre apart).
pub const SKY_GRID: u32 = 128;

/// The sky grid's layers, `SKY_GRID_DZ` apart from its floor: `SKY_GRID_Z0` below the map's
/// centre (from 8 m below the camera to 16 m above it: a point above is under the open sky),
/// or lower, to `SKY_FLOOR_MARGIN` under the lowest top within `SKY_FLOOR_REACH` of the
/// centre, where the camera is high over the ground (`fs_sky_floor`).
pub const SKY_GRID_LAYERS: u32 = 24;
const SKY_GRID_Z0: f32 = -8.0;
const SKY_GRID_DZ: f32 = 1.0;
const SKY_FLOOR_MARGIN: f32 = 2.0;
const SKY_FLOOR_REACH: i32 = 8;

/// The layers one grid pass writes (its colour targets: four is what every adapter takes,
/// 32 bytes a sample, an Rgba8Unorm target counting eight).
const SKY_GRID_PASS: u32 = 4;

/// The sky grid's constants for its WGSL (the grid pass and the AO pass that reads it), and
/// its floor (binding 5 of both: the height of its bottom under the map's centre, m).
pub fn sky_grid_consts() -> String {
    format!(
        "const SKY_GRID: i32 = {SKY_GRID};\nconst SKY_GRID_LAYERS: i32 = {SKY_GRID_LAYERS};\n\
         const SKY_GRID_Z0: f32 = {SKY_GRID_Z0:?};\nconst SKY_GRID_DZ: f32 = {SKY_GRID_DZ:?};\n\
         const SKY_GRID_PASS: i32 = {SKY_GRID_PASS};\n\
         const SKY_FLOOR_MARGIN: f32 = {SKY_FLOOR_MARGIN:?};\n\
         const SKY_FLOOR_REACH: i32 = {SKY_FLOOR_REACH};\n\
         @group(0) @binding(5) var t_sky_floor: texture_2d<f32>;\n\
         fn sky_grid_floor() -> f32 {{ return textureLoad(t_sky_floor, vec2<i32>(0), 0).x; }}\n"
    )
}

/// The format of the sky grid's floor (one texel).
const SKY_FLOOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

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

/// Where the map was last drawn: its world centre, and the pictures since.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyMapState {
    pub centre: DVec3,
    pub frames: u32,
}

/// One step of the map's schedule: the new state, and whether the map is drawn anew this
/// picture (round `state.centre`, which the picture reads it round either way).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyMapStep {
    pub state: SkyMapState,
    pub redraw: bool,
}

/// How far ahead of a camera looking down the map's centre lies (m, horizontally): the map
/// fades to the open sky from 22 m off its centre, and a camera high over a bus looks at
/// it from about that far back.
const SKY_MAP_LEAD: f64 = 16.0;

/// Where the map is centred for a camera at `position` looking along `forward`: ahead of it,
/// by `SKY_MAP_LEAD` for a camera looking down at 30 degrees or more and less as it levels
/// (none for a level one: a mirror reads the street behind from the same map), at the
/// camera's height.
pub fn sky_map_focus(position: DVec3, forward: Vec3) -> DVec3 {
    let along = glam::DVec2::new(forward.x as f64, forward.y as f64).normalize_or_zero();
    let lead = SKY_MAP_LEAD * (-2.0 * forward.z as f64).clamp(0.0, 1.0);
    position + (along * lead).extend(0.0)
}

/// One step of the map's schedule from where it was last drawn (`last`), where the camera
/// would centre it (`sky_map_focus`) and whether this is the leading view. None for a view
/// other than the leading one before the map was first drawn. `hold`: drawn again only when
/// the camera has moved (`OMSI_SKY_MAP_HOLD`).
pub fn sky_map_step(
    last: Option<SkyMapState>,
    camera: DVec3,
    lead: bool,
    hold: bool,
) -> Option<SkyMapStep> {
    let moved = last.is_none_or(|l| {
        (camera.truncate() - l.centre.truncate()).length() > SKY_MAP_MOVE
            || (camera.z - l.centre.z).abs() > SKY_MAP_MOVE
    });
    let step = |centre, frames, redraw| {
        Some(SkyMapStep {
            state: SkyMapState { centre, frames },
            redraw,
        })
    };
    match last {
        Some(l) if !lead => step(l.centre, l.frames, false),
        None if !lead => None,
        // drawn again where it was: a camera that shakes by a few centimetres (on a bus
        // idling) must not move the map by a texel or a metre between two drawings, or the
        // shade on the scenery flips with each of them
        Some(l) if !moved => {
            if l.frames >= SKY_MAP_FRAMES && !hold {
                step(l.centre, 0, true)
            } else {
                step(l.centre, l.frames + 1, false)
            }
        }
        _ => {
            // (on the texel grid: the scenery falls on the same texels from one drawing to
            // the next, and the shading does not shimmer)
            let t = 2.0 * SKY_MAP_HALF as f64 / SKY_MAP_TEXELS as f64;
            let c = DVec3::new(
                (camera.x / t).round() * t,
                (camera.y / t).round() * t,
                camera.z.round(),
            );
            step(c, 0, true)
        }
    }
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

/// The pass that works out the sky grid from the map, and its bind group.
struct SkyGridPass {
    /// The pass that finds the grid's floor, and its bind group (the map alone: the floor is
    /// its target).
    floor_pipeline: wgpu::RenderPipeline,
    floor_group: wgpu::BindGroup,
    /// One pipeline for each pass, its first layer a constant of the pipeline.
    pipelines: Vec<wgpu::RenderPipeline>,
    bind_group: wgpu::BindGroup,
    /// Each layer of the grid, as a target.
    layers: Vec<wgpu::TextureView>,
    /// The grid's floor, as a target.
    floor: wgpu::TextureView,
}

/// The map, its sky grid, their pipelines (none outside Enhanced) and where the map was last
/// drawn.
pub struct SkyMap {
    /// The sky grid as the AO pass reads it (a stand-in texel outside Enhanced).
    pub grid_view: wgpu::TextureView,
    /// The grid's floor as the AO pass reads it (`sky_grid_consts`).
    pub floor_view: wgpu::TextureView,
    map_view: wgpu::TextureView,
    map_texture: wgpu::Texture,
    /// The map's depths at its last dump (`OMSI_SKY_MAP_DUMP`).
    last_dump: std::cell::RefCell<Vec<f32>>,
    pipelines: Option<(SkyMapPipelines, SkyGridPass)>,
    /// The world centre it was last drawn round and the pictures since.
    last: std::cell::Cell<Option<SkyMapState>>,
}

/// What the map's pipelines are built from: the scene shader and the shadow pass's layouts,
/// and the mode's grid pass (`fs_sky_grid`).
pub struct SkyMapParts<'a> {
    pub grid_text: &'a str,
    pub shader: &'a wgpu::ShaderModule,
    pub shadow_layout: &'a wgpu::BindGroupLayout,
    pub material_layout: &'a wgpu::BindGroupLayout,
    pub vertex_layout: &'a wgpu::VertexBufferLayout<'a>,
}

impl SkyMap {
    /// The map and its grid with their pipelines, or (`parts` None) a texel of a stand-in for
    /// the AO pass's layout. `params`: the AO pass's uniform, which the grid pass reads too.
    pub fn new(device: &wgpu::Device, parts: Option<SkyMapParts>, params: &wgpu::Buffer) -> Self {
        let (w, h) = if parts.is_some() {
            (SKY_MAP_TEXELS * 2, SKY_MAP_TEXELS)
        } else {
            (2, 1)
        };
        let map_texture = target_2d(
            device,
            "sky occlusion map",
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            1,
            DEPTH_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        let view = map_texture.create_view(&Default::default());
        let (side, layers) = if parts.is_some() {
            (SKY_GRID, SKY_GRID_LAYERS)
        } else {
            (1, 1)
        };
        let grid = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky grid"),
            size: wgpu::Extent3d {
                width: side,
                height: side,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let grid_view = grid.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let floor_view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sky grid floor"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SKY_FLOOR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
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
                        buffers: std::slice::from_ref(parts.vertex_layout),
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
            let map = SkyMapPipelines {
                top: (0..4).map(|c| make("vs_sky_map_top", c)).collect(),
                under: (0..4).map(|c| make("vs_sky_map_under", c)).collect(),
            };
            (
                map,
                SkyGridPass::new(device, &parts, params, &view, &grid, &floor_view),
            )
        });
        Self {
            map_view: view,
            map_texture,
            last_dump: Default::default(),
            grid_view,
            floor_view,
            pipelines,
            last: std::cell::Cell::new(None),
        }
    }

    /// This picture's use of the map: none where there is no map or no AO, else its matrix
    /// round `camera` (world position: the `sky_map_focus` of the camera) and whether it is drawn anew. Only the
    /// leading view moves the map; the others read it where it is.
    pub fn plan(&self, on: bool, camera: DVec3, ro: DVec3, lead: bool) -> Option<SkyMapPlan> {
        if !on || self.pipelines.is_none() {
            // (switched back on, the map is drawn anew: the world may have changed meanwhile)
            self.last.set(None);
            return None;
        }
        let hold = crate::gpu::debug().sky_map_hold;
        let step = sky_map_step(self.last.get(), camera, lead, hold)?;
        self.last.set(Some(step.state));
        let (centre, redraw) = (step.state.centre, step.redraw);
        if redraw && crate::gpu::debug().debug_draws {
            log::info!("sky map: redraw round {centre:?} (camera {camera:?}, origin {ro:?})");
        }
        let centre = (centre - ro).as_vec3();
        Some(SkyMapPlan {
            matrix: sky_map_matrix(centre),
            centre,
            redraw,
        })
    }

    /// The map's texture, for a diagnosis that reads it back (`OMSI_SKY_MAP_DUMP`); none
    /// outside Enhanced.
    pub fn texture(&self) -> Option<&wgpu::Texture> {
        self.pipelines.as_ref().map(|_| &self.map_texture)
    }

    /// Log what the map holds and what changed since the last drawing (`OMSI_SKY_MAP_DUMP`),
    /// from its depths as read back (`bytes`). `centre`: the world centre.
    pub fn dump(&self, bytes: &[u8], centre: DVec3) {
        let n = SKY_MAP_TEXELS as usize;
        // (copied, not cast in place: the bytes read back need not be aligned to a float)
        let depths: Vec<f32> = bytes
            .chunks_exact(4)
            .map(|b| f32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        if depths.len() < 2 * n * n {
            log::warn!(
                "sky map dump: {} depths read back, {} expected",
                depths.len(),
                2 * n * n
            );
            return;
        }
        let t = 2.0 * SKY_MAP_HALF / SKY_MAP_TEXELS as f32;
        let (cz, d) = (centre.z as f32, SKY_MAP_HEIGHT);
        // a texel's height (m) and its place round the centre (m, x east, y north)
        let height = |k: usize, v: f32| {
            if k == 0 {
                cz + d * (1.0 - 2.0 * v)
            } else {
                cz - d * (1.0 - 2.0 * v)
            }
        };
        let place = |col: usize, row: usize| {
            (
                (col as f32 + 0.5) * t - SKY_MAP_HALF,
                SKY_MAP_HALF - (row as f32 + 0.5) * t,
            )
        };
        let mut last = self.last_dump.borrow_mut();
        for (k, half) in ["tops", "undersides"].iter().enumerate() {
            let (mut solid, mut sum) = (0usize, 0.0f64);
            let (mut changed, mut worst, mut worst_at) = (0usize, 0.0f32, (0.0, 0.0, 0.0, 0.0));
            let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for row in 0..n {
                for col in 0..n {
                    let i = row * 2 * n + k * n + col;
                    let v = depths[i];
                    if v < 1.0 {
                        solid += 1;
                        sum += height(k, v) as f64;
                    }
                    let Some(&was) = last.get(i) else {
                        continue;
                    };
                    if was != v {
                        changed += 1;
                        let (x, y) = place(col, row);
                        bounds = [
                            bounds[0].min(x),
                            bounds[1].min(y),
                            bounds[2].max(x),
                            bounds[3].max(y),
                        ];
                        let (a, b) = (
                            if was < 1.0 { height(k, was) } else { f32::NAN },
                            if v < 1.0 { height(k, v) } else { f32::NAN },
                        );
                        let gap = if a.is_nan() || b.is_nan() {
                            f32::INFINITY
                        } else {
                            (a - b).abs()
                        };
                        if gap > worst || worst == 0.0 {
                            worst = gap;
                            worst_at = (x, y, a, b);
                        }
                    }
                }
            }
            let mean = if solid > 0 { sum / solid as f64 } else { 0.0 };
            if changed == 0 {
                log::info!(
                    "sky map dump {half} round {centre:?}: {solid} texels drawn, mean height \
                     {mean:.2} m; none changed since the last drawing"
                );
            } else {
                log::info!(
                    "sky map dump {half} round {centre:?}: {solid} texels drawn, mean height \
                     {mean:.2} m; {changed} changed since the last drawing within x {:.1}..{:.1} \
                     y {:.1}..{:.1} m, biggest at ({:.2}, {:.2}): {:.2} -> {:.2} m",
                    bounds[0],
                    bounds[2],
                    bounds[1],
                    bounds[3],
                    worst_at.0,
                    worst_at.1,
                    worst_at.2,
                    worst_at.3
                );
            }
        }
        *last = depths;
    }

    /// Draw the map (the tops in the left half, the undersides in the right), then work out
    /// the sky grid from it.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        scene: &Scene,
        batches: &[Batch],
        tset: &Option<wgpu::QuerySet>,
        timed: &mut Vec<&'static str>,
    ) {
        let Some((pipelines, grid)) = &self.pipelines else {
            return;
        };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky occlusion map"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.map_view,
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
        grid.encode(encoder, tset, timed);
    }
}

impl SkyGridPass {
    fn new(
        device: &wgpu::Device,
        parts: &SkyMapParts,
        params: &wgpu::Buffer,
        map: &wgpu::TextureView,
        grid: &wgpu::Texture,
        floor: &wgpu::TextureView,
    ) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky grid"),
            source: wgpu::ShaderSource::Wgsl(
                crate::shaders::with_fullscreen(&format!(
                    "{}\n{}\n{}",
                    include_str!("../shaders/post/ssao.wgsl"),
                    sky_grid_consts(),
                    parts.grid_text
                ))
                .into(),
            ),
        });
        let floor_entry = sky_floor_entry(5);
        let (floor_pipeline, floor_group) = {
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("sky grid floor"),
                entries: &[
                    uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                    depth_texture_entry(4),
                ],
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("sky grid floor"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(map),
                    },
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("sky grid floor"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sky grid floor"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_sky_grid"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs_sky_floor"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: SKY_FLOOR_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            });
            (pipeline, group)
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky grid"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                depth_texture_entry(4),
                floor_entry,
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky grid"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(map),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(floor),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky grid"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let target = Some(wgpu::ColorTargetState {
            format: wgpu::TextureFormat::Rgba8Unorm,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        });
        let targets = vec![target; SKY_GRID_PASS as usize];
        let pipelines = (0..SKY_GRID_LAYERS.div_ceil(SKY_GRID_PASS))
            .map(|k| {
                let constants = [("SKY_GRID_FIRST", f64::from(k * SKY_GRID_PASS))];
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("sky grid"),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs_sky_grid"),
                        buffers: &[],
                        compilation_options: Default::default(),
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs_sky_grid"),
                        targets: &targets,
                        compilation_options: wgpu::PipelineCompilationOptions {
                            constants: &constants,
                            ..Default::default()
                        },
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        let layers = (0..SKY_GRID_LAYERS)
            .map(|l| {
                grid.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: l,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self {
            floor_pipeline,
            floor_group,
            floor: floor.clone(),
            pipelines,
            bind_group,
            layers,
        }
    }

    /// Work out the grid: its floor, then one pass for each `SKY_GRID_PASS` layers.
    fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        tset: &Option<wgpu::QuerySet>,
        timed: &mut Vec<&'static str>,
    ) {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky grid floor"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.floor,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.floor_pipeline);
            pass.set_bind_group(0, &self.floor_group, &[]);
            pass.draw(0..3, 0..1);
        }
        for (k, chunk) in self.layers.chunks(SKY_GRID_PASS as usize).enumerate() {
            let attachments: Vec<_> = chunk
                .iter()
                .map(|view| {
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                })
                .collect();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sky grid"),
                color_attachments: &attachments,
                depth_stencil_attachment: None,
                timestamp_writes: if k == 0 {
                    pass_timer(tset.as_ref(), timed, "sky grid")
                } else {
                    None
                },
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipelines[k]);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

/// The layout entry of the sky grid's floor (`sky_grid_consts`), for the passes that read it.
pub fn sky_floor_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
