//! The scene and what it is made of: the ids, the render phases, `Instance` and `Scene`.
use super::bounds::InstanceBounds;
use crate::assets::{
    BindKey, GpuMesh, GpuTexture, Material, MaterialId, MeshId, MeshPage, PbrMaps, TextureId,
};
use crate::gpu::GpuArray;
use crate::lighting::{Corona, PointLight, SmokeParticle};
use glam::{DVec3, Mat4};
use std::collections::HashMap;

/// The ordered world passes used by OMSI for ground and scenery geometry.
///
/// Keep these phases separate in the main pass: a later phase must be able to sit over an
/// earlier blended surface, while depth testing still lets nearer geometry win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum RenderPhase {
    PreSurface = 0,
    Terrain = 1,
    Surface = 2,
    Spline = 3,
    OnSurface = 4,
    BeforeNormal = 5,
    #[default]
    Normal = 6,
    AfterNormal = 7,
    AfterVehicles = 8,
}

impl RenderPhase {
    pub const COUNT: usize = 9;
    pub const DRAW_ORDER: [Self; Self::COUNT] = [
        Self::PreSurface,
        Self::Terrain,
        Self::Surface,
        Self::Spline,
        Self::OnSurface,
        Self::BeforeNormal,
        Self::Normal,
        Self::AfterNormal,
        Self::AfterVehicles,
    ];
}

pub struct Instance {
    pub mesh: MeshId,
    /// Transform relative to `origin` (rotation/scale plus a small translation).
    pub transform: Mat4,
    /// World position of the instance's local frame.
    pub origin: DVec3,
    /// Material per mesh material slot.
    pub materials: Vec<MaterialId>,
    /// Dynamic parameters: per material slot alpha multiplier; per instance visibility and
    /// uv offset.
    pub slot_alpha: Vec<f32>,
    /// Per material slot `[matl_lightmap]` strength (script variable).
    pub slot_light: Vec<f32>,
    /// Per material slot: is the `[matl_item]` variant (night map) active (0/1).
    pub slot_night: Vec<f32>,
    pub visible: bool,
    /// `[texcoordtransX/Y]` offset per material slot: every band of the SD200's roller
    /// blind scrolls on its own, so one offset for the whole mesh is not enough.
    pub slot_uv: Vec<[f32; 2]>,
    /// Interior light brightness (0..1) added as warm ambient (`[interiorlight]`), for an
    /// instance without lamps of its own (a passenger standing in a lit bus).
    pub interior: f32,
    /// The `[interiorlight]` lamps that light this mesh (its `[illumination_interior]`): the
    /// first of its run of slots in `Scene::interior_lights` times `LAMP_CODE_STRIDE` plus
    /// how many; 0 = none, `interior` stands in.
    pub interior_lamps: u32,
    /// First entry of this instance in the per-draw storage buffers (set by `prepare`).
    pub base: u32,
    /// Transformed local bounds, refreshed with the GPU instance data. The floating
    /// render origin is applied per view, so changing it cannot leave stale spheres.
    pub bounds: InstanceBounds,
    /// Surface geometry classification (roads, markings, crossings), used for culling and
    /// weather/shading. `surface_bias` independently selects the vertex shader's depth pull.
    pub surface: bool,
    /// `[rendertype] presurface`: drawn before terrain, including blended materials whose
    /// transparent texels write depth to reveal excavations below the ground.
    pub presurface: bool,
    /// OMSI world-pass order. Most instances use `Normal`; road/surface assets are assigned
    /// their authored phase by the scene loader.
    pub render_phase: RenderPhase,
    /// Apply a planar view-space depth pull. Metric-lifted roads and ordered scenery phases skip
    /// it, so their placement does not change with the camera angle.
    pub surface_bias: bool,
    /// OMSI sorts blended spline pieces by their placement origin (horizontal distance), not
    /// the containing map tile's shared origin.
    pub blend_sort_origin: Option<DVec3>,
    /// Screen-size range [min, max) in which this instance is drawn (`[LOD]` levels).
    pub lod: (f32, f32),
    /// A vehicle's flat shadow blob (`[isshadow]`, a surface). It is drawn always, as OMSI
    /// draws it: it stood in for the sun shadow map only while that was off, and with the
    /// map on (the usual case, Enhanced always) no bus had anything under it - the sun's
    /// shadow falls beside the bus at any but a noon sun, while the blob is the sky light
    /// the body keeps off the road, which no shadow map and no screen-space AO supplies.
    pub blob: bool,
    /// A painted ground layer (`[groundtex]` through its brush mask): a surface that is the
    /// ground itself, so it does not get the roads' pull towards the camera (see vs_main).
    pub ground_layer: bool,
    /// A surface object (a crossing, markings) over the road splines. Legacy instances get a
    /// small view-space pull; ordered OMSI surfaces keep the flag for shading but skip it.
    pub decal: bool,
    /// The whole object this mesh belongs to (see `set_object_culling`): the radius of a
    /// sphere about `origin` that holds all of it (0 = the mesh is judged on its own sphere),
    /// its `[detail_factor]` and whether it is kept at any distance (`[noDistanceCheck]`).
    pub object_radius: f32,
    pub detail: f32,
    pub any_distance: bool,
    /// Drawn only while the camera stands in this area of the ground (world x0, y0, x1, y1):
    /// a stand-in for far tiles, which OMSI has loaded only around its own tile (see
    /// `set_near_only`).
    pub near_only: Option<[f64; 4]>,
    /// Seen only in the mirrors and other views drawn into textures, not in the window's
    /// picture: the driver at the wheel while the player looks from the driver's seat (the
    /// figure would fill the view, but the mirrors show him as OMSI does).
    pub mirror_only: bool,
    /// A part of the vehicle the player drives (its leading section or a section coupled
    /// behind it): the condensation in its cabin mists its rain-film panes (Enhanced).
    pub player: bool,
    /// A person (a pedestrian, a passenger, a driver): left out of the rain reflections when
    /// the picture asks for it ([`crate::Lighting::humans_hidden`]).
    pub human: bool,
    /// Part of a vehicle (any, the player's or the traffic's): it moves, so it is left out of
    /// what is drawn now and then and kept for many pictures (Enhanced's sky occlusion map).
    pub vehicle: bool,
    /// The model marks the mesh `[shadow]`: one OMSI casts a shadow from (with the
    /// option `omsi_shadow_casters` only these do).
    pub omsi_caster: bool,
    /// It may cast a sun shadow: every ordinary instance, no surface - a surface lies on
    /// the ground, and a caster in one plane with what it falls on paints dark patches into
    /// it - except a spline standing clear of the ground (a bridge deck, an elevated
    /// railway), which is raised with `set_casts_shadow`.
    pub casts_shadow: bool,
    /// Part of a vehicle whose roof lies this high over its origin (model frame): what faces
    /// up under the roof (the floor, the seats) is out of the weather - no snow nor wet on
    /// it. (Only the vehicle the camera is in was spared, by its box; every other bus showed
    /// its saloon under snow through the windows.)
    pub roof: Option<f32>,
    /// Drawn with every slot in model order among the blended draws, as Omsi.exe draws a
    /// model: mesh after mesh, each material subset with its own states and depth write
    /// (0x7c32c4 -> 0x7fd6c4, DrawSubset), not its opaque parts first. Set on the models
    /// where it matters: a blended slot that writes depth before an opaque one (a body with
    /// `[matl_alpha] 2` listed before its interior hides the interior as in the original,
    /// instead of showing it through the paint's alpha).
    pub ordered: bool,
    /// The sky volume record of the vehicle this instance belongs to or rides in
    /// (`vehicle_sky::NO_RECORD`: none, the open sky). Enhanced only.
    pub sky_record: u32,
}

pub struct Scene {
    pub meshes: Vec<GpuMesh>,
    pub textures: Vec<GpuTexture>,
    /// Texture slot read by procedural rain films.
    pub glass_slot: Option<TextureId>,
    pub materials: Vec<Material>,
    pub instances: Vec<Instance>,
    /// World position everything is expressed relative to on the GPU (updated per frame).
    pub render_origin: DVec3,
    /// Point lights and coronas for the next frame (set by the app every frame).
    pub lights: Vec<PointLight>,
    /// The vehicles' `[interiorlight]` lamps, in slots each vehicle keeps
    /// (`Renderer::alloc_interior_lights`): they light only the meshes that name them.
    pub interior_lights: Vec<PointLight>,
    pub interior_free: Vec<(u32, u32)>,
    pub coronas: Vec<Corona>,
    /// Smoke particles for the next frame (set by the app every frame).
    pub smoke: Vec<SmokeParticle>,
    /// Where the wiper of the vehicle the player drives is, 0..1 across its sweep (`None`: the
    /// vehicle has none or does not publish it). Only a second renderer reads it (the
    /// Direct3D 9 one clears the raindrops on glass with it).
    pub glass_wiper: Option<f32>,
    pub smoke_buf: Option<wgpu::Buffer>,
    pub smoke_count: u32,
    /// This frame's smoke as the sprite list the second renderer draws (kept only while it
    /// mirrors the frame: `Scene::frame_smoke`): OMSI's own particles, farthest first.
    pub last_smoke: Vec<[f32; 20]>,
    /// Runs of this frame's coronas by picture: (texture, first, count).
    /// (and whether the run belongs to the vehicle the camera is in, drawn after it)
    pub corona_runs: Vec<(u16, u32, u32, bool)>,
    /// This frame's coronas as the sprite list the runs index (kept only while a second
    /// renderer mirrors the frame: `Scene::frame_coronas`).
    pub last_coronas: Vec<[f32; 20]>,
    pub model_buf: Option<GpuArray>,
    pub params_buf: Option<GpuArray>,
    pub light_buf: Option<GpuArray>,
    pub grid_buf: Option<GpuArray>,
    /// The vehicles' sky volumes and their records (Enhanced), the buffer they are packed
    /// into, the per-entry record table and its CPU copy (see `lighting::vehicle_sky`).
    pub vehicle_sky: crate::lighting::vehicle_sky::VehicleSkyStore,
    pub sky_buf: Option<GpuArray>,
    pub sky_entry_buf: Option<GpuArray>,
    pub cpu_sky_entries: Vec<u32>,
    pub corona_buf: Option<wgpu::Buffer>,
    pub corona_count: u32,
    /// The frame's draw list (see `Batch`), shared by the shadow, prepass and main passes.
    pub draw_buf: Option<GpuArray>,
    pub camera_bind_group: Option<wgpu::BindGroup>,
    pub shadow_bind_group: Option<wgpu::BindGroup>,
    pub sky_bind_group: Option<wgpu::BindGroup>,
    /// The sky's day, twilight and night pictures, as set by `Renderer::set_sky_textures`.
    pub sky_textures: Option<[TextureId; 3]>,
    /// The picture of the weather's cloud type, as set by `Renderer::set_sky_cloud_picture`.
    pub sky_cloud_picture: Option<TextureId>,
    /// The tiling cloud texture the sky's bind group was made with (kept to make it again).
    pub sky_clouds: Option<TextureId>,
    /// The sun's and the moon's pictures (`Texture\sonne.bmp`, `Texture\mond.bmp`), as set
    /// by `Renderer::set_sky_bodies`; the classic sky draws them.
    pub sky_sun: Option<TextureId>,
    pub sky_moon: Option<TextureId>,
    /// The star map (`omsi_content::StarMap`) and its cells across a face, as set by
    /// `Renderer::set_star_map`; the sky shaders draw the stars from it.
    pub sky_stars: Option<TextureId>,
    pub star_cells: u32,
    /// The sun's glare's pictures, corona pictures (the glow's and the star's), as set by
    /// `Renderer::set_sun_glare`; `None`: no glare.
    pub sun_glare: Option<[u16; 2]>,
    /// HUD images drawn after the scene: (texture, rect in pixels x0,y0,x1,y1).
    pub overlays: Vec<(TextureId, [f32; 4])>,
    /// Overlay textures that hold premultiplied alpha (drawn by `omsi-ui`, e.g. the
    /// navigator) rather than straight alpha.
    pub premultiplied: std::collections::HashSet<TextureId>,
    /// Overlay textures drawn on their side (their u down the rectangle, v across it): the
    /// mirror panels of a glass whose mesh lays the picture so.
    pub transposed: std::collections::HashSet<TextureId>,
    /// Per overlay: the texture its bind group was made for, its rect buffer and the group
    /// (kept between frames; only the rect is rewritten).
    pub overlay_res: Vec<(TextureId, wgpu::Buffer, wgpu::BindGroup, [f32; 8])>,
    /// Structural change (render origin moved, buffers too small): everything is rebuilt.
    pub dirty: bool,
    /// How many instances (and per-draw entries) the buffers hold; instances added since
    /// are appended to the buffers instead of rebuilding them, as long as they fit.
    pub uploaded_instances: usize,
    pub uploaded_entries: u32,
    /// Instances whose transform or parameters changed since the last `prepare`: only
    /// their entries are rewritten. Rebuilding the whole per-draw buffer for 17 000 objects
    /// because one bus moved was the biggest single CPU cost of a frame.
    pub changed: Vec<usize>,
    pub mesh_pages: Vec<MeshPage>,
    pub changed_mark: Vec<bool>,
    pub origin_moved: bool,
    pub cache_bounds: bool,
    pub bounds_meshes: Vec<bool>,
    /// The meshes ever reshaped (skinned), and the instances drawing one of them, so that a
    /// new pose rescans those instead of the whole scene; stale when an instance's mesh changes.
    pub bounds_known: Vec<bool>,
    pub bounds_users: Vec<usize>,
    pub bounds_users_stale: bool,
    /// A mesh slot was freed or taken by another mesh: its instances' bounds are redone once
    /// by a scan of the whole scene, without counting the slot as reshaped.
    pub bounds_rescan: bool,
    pub block_bounds: Vec<(DVec3, DVec3)>,
    pub block_dirty: Vec<bool>,
    pub block_cursor: usize,
    pub bounds_dirty: bool,
    /// What the per-draw buffers hold, kept on the CPU: changed entries are written here
    /// and uploaded as a few merged ranges. Every `write_buffer` makes a new staging buffer
    /// on the GPU, and one per changed vehicle or person was a hundred of them a frame.
    pub cpu_models: Vec<[[f32; 4]; 4]>,
    pub cpu_params: Vec<[f32; 4]>,
    /// The light grid and lights as last uploaded, so that unchanged ones are not sent again.
    pub last_grid: Vec<u32>,
    /// The street lamps that had a shadow map last frame (their places in centimetres):
    /// they keep it against a lamp only a little stronger (`prepare_lights`).
    pub lamp_shadow_last: Vec<[i64; 3]>,
    pub last_lights: Vec<u8>,
    /// Material bind groups and uniform buffers made since the last `prepare`, by what they
    /// hold: materials made in one go with the same textures and values share them (a C2's
    /// 965 materials need about a tenth as many). Only for a frame, so that nothing keeps a
    /// freed or replaced texture alive.
    pub bind_groups: HashMap<BindKey, (wgpu::BindGroup, wgpu::Buffer)>,
    /// The number of each material look seen so far, by its key's hash (see `Material::look`).
    pub looks: hashbrown::HashMap<u64, u32>,
    /// The PBR maps of a diffuse texture (register them before making its materials).
    pub pbr_maps: HashMap<TextureId, PbrMaps>,
    /// Textures that are a season's snow pictures (`WinterSnow` folders): a material drawn
    /// with one shows its snow as the map made it, as OMSI 2 shows snow, and gets no snow
    /// laid over it (register them before making their materials).
    pub snow_textures: std::collections::HashSet<TextureId>,
}

impl Scene {
    /// The look number of a material bind group made of `key` (numbers start at 1; 0 is the
    /// shared look of the opaque depth-only draws).
    pub fn look(&mut self, key: &BindKey) -> u32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        self.intern_look(h.finish())
    }

    pub fn intern_look(&mut self, hash: u64) -> u32 {
        let next = self.looks.len() as u32 + 1;
        *self.looks.entry(hash).or_insert(next)
    }
}

impl Scene {
    /// Bytes of one texture on the GPU (0 for a freed slot or an unknown id).
    pub fn texture_bytes_of(&self, id: TextureId) -> u64 {
        self.textures.get(id).map(|t| t.bytes).unwrap_or(0)
    }

    /// The size of one texture.
    pub fn texture_size_of(&self, id: TextureId) -> Option<(u32, u32)> {
        self.textures.get(id).map(|t| t.size)
    }

    /// The GPU format of one texture, for statistics.
    pub fn texture_format_of(&self, id: TextureId) -> String {
        self.textures
            .get(id)
            .map(|t| format!("{:?}", t.texture.format()))
            .unwrap_or_default()
    }

    /// Bytes the meshes' pages take on the GPU, each page once, whatever share of it is in use.
    pub fn mesh_page_bytes(&self) -> u64 {
        let shared: u64 = self
            .mesh_pages
            .iter()
            .map(|p| p.vertex.size() + p.index.size())
            .sum();
        // (a set: without base vertices every mesh has buffers of its own, thousands of them)
        let mut own: std::collections::HashSet<&wgpu::Buffer> = std::collections::HashSet::new();
        for m in self
            .meshes
            .iter()
            .filter(|m| m.page == u32::MAX && !m.ranges.is_empty())
        {
            if own.insert(&m.vertex_buf) {
                own.insert(&m.index_buf);
            }
        }
        shared + own.iter().map(|b| b.size()).sum::<u64>()
    }

    /// Bytes on the GPU: (textures, mesh buffers, per-draw and light buffers). Freed slots
    /// share one small placeholder, which is not counted.
    pub fn gpu_bytes(&self) -> (u64, u64, u64) {
        let tex = self.textures.iter().map(|t| t.bytes).sum();
        let mesh = self.mesh_page_bytes();
        let other = [
            &self.model_buf,
            &self.params_buf,
            &self.light_buf,
            &self.grid_buf,
            &self.draw_buf,
        ]
        .iter()
        .filter_map(|b| b.as_ref())
        .map(|b| b.gpu_bytes())
        .sum::<u64>()
            + self.corona_buf.as_ref().map_or(0, |b| b.size());
        (tex, mesh, other)
    }
}
