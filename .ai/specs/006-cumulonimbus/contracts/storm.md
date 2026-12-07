# Contract: weather -> renderer (storm)

The renderer knows nothing of METARs, weather files or the setting's name; the weather side hands
it a finished `StormLight` each frame (constitution V: domain value passed as data).

```rust
pub struct StormLight {
    /// Up to 8 cells within 60 km, nearest first.
    pub cells: [StormCellLight; 8],
    pub count: u8,
    /// Whether Enhanced draws the cells' volume (the storm setting, FR-021).
    pub drawn: bool,
    // (the share of the sky the cells' bases cover, R-4, is worked out by the renderer from
    // the cells, the camera's height and the cloud base: `sky::StormCells::sky_cover`, p3)
    /// The flash of this frame, if any.
    pub flash: Option<FlashLight>,
}

#[derive(Clone, Copy)]
pub struct StormCellLight {
    /// Where the cell's axis stands from the camera, metres along the world's x and y (the
    /// cloud drift already taken in; recomputed each frame from 64-bit positions).
    pub centre: [f32; 2],
    pub base_radius: f32,
    /// Height of the top, metres above the map's height zero (8000-12000; absolute, not
    /// above the base).
    pub top: f32,
    pub anvil_radius: f32,
    /// Downwind lean of the anvil (unit xy).
    pub lean: [f32; 2],
    /// How grown the cell is, faded by its slot's presence (0..1); its distance does not
    /// fade it: the renderer sinks a cell into the haze from `STORM_HAZE_FROM` (45 km) to
    /// `STORM_REACH` (60 km, `storm_visibility`), as a far mountain, rather than thinning it.
    pub strength: f32,
}

#[derive(Clone, Copy)]
pub struct FlashLight {
    /// From the camera towards the flash (unit, world).
    pub dir: [f32; 3],
    /// Irradiance at the camera, scene units (1 = 10 000 lux).
    pub irradiance: f32,
    /// The flash's point, metres from the camera (world axes).
    pub point: [f32; 3],
    pub to_ground: bool,
    /// The flash's own number, which Enhanced draws the bolt's branches from (added in p5).
    pub seed: u32,
}
```

Rules:

- Positions are relative to the camera (changed in p1 from "clouds' frame before the drift"):
  the weather side holds the cells in 64 bits in the clouds' frame and the camera's world
  position, so the renderer needs neither the render origin's modulo nor the drift for them.

- `Lighting::storm == None`: no change from today in any mode.
- Vanilla+ and DX9 read only `flash` (the burst on the scene) and treat the sky as `Overcast 1`,
  which the weather side already set (FR-011).
- Enhanced with `drawn == false`: as Vanilla+ for the sky (FR-021).
- Enhanced with `drawn == true`: the weather side gives the sky between the cells as
  `Cumulus 2` (its cover, no closed deck; set in p2), and the renderer draws the cells in it.
- The flash is added after the exposure is metered (R-7): the picture meter does not run while
  a flash is lit (p5).
- `dir` points at where the flash's light comes from: a flash inside the cloud's point, a bolt's
  channel half way up from the ground to the base; `point` is the flash itself (a bolt's foot).
- Precipitation is not part of this contract: the weather side passes the rain at the camera
  through today's `Lighting` rain fields and the particle/glass/sound inputs (FR-018).
