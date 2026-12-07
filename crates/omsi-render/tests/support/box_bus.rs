//! Synthetic vehicles for the vehicle sky tests: a box bus 2.5 m wide, `LENGTH` m long and
//! 2.8 m high standing on its floor at 0.4 m, with a band of side windows, a windscreen and
//! (optionally) rows of seats; variants without a roof, with opaque glass, with tinted or
//! graded panes, with windows cut out of the body by a transparency map, and an open end at a
//! coupling face.
#![allow(dead_code)]

use glam::{Vec2, Vec3};
use omsi_geometry::MeshData;
use omsi_render::{BlockingSet, BlockingSlot, CouplingFace, SkyImage, SlotClass};
use std::sync::Arc;

pub const HALF_WIDTH: f32 = 1.25;
pub const LENGTH: f32 = 8.0;
pub const FLOOR: f32 = 0.4;
pub const ROOF: f32 = 3.2;
/// The side windows' band: a low-floor city bus's sill about 1.2 m above its floor.
pub const BAND: (f32, f32) = (1.6, 2.65);
/// The windscreen's bottom edge.
pub const SCREEN: f32 = 1.2;
/// The door in the right side (`moving_parts`), along y.
pub const DOOR: (f32, f32) = (0.8, 2.0);

/// How the panes are made.
#[derive(Clone)]
pub enum Panes {
    /// Glass of this alpha, tinted by this colour (sRGB).
    Glass { alpha: f32, tint: [u8; 3] },
    /// Glass whose alpha runs from `front` at the front end (+y) to `back` at the back.
    Graded { front: f32, back: f32 },
    /// Opaque: drawn without blending.
    Opaque,
}

#[derive(Clone)]
pub struct BoxBus {
    pub side: Panes,
    pub windscreen: Panes,
    pub roof: bool,
    pub seats: bool,
    /// The sides are one opaque body cut out by a transparency map where the windows are
    /// (no panes at all).
    pub cut_out_sides: bool,
    /// No back wall: the open end of an articulated section.
    pub open_back: bool,
    /// The open end is a coupling face (the section is coupled there).
    pub coupled: bool,
    /// The inside's colour (sRGB, every inside face).
    pub inside: [u8; 3],
    /// What a city bus in service has inside besides its seat cushions: seat backs, air ducts
    /// along the roof and passengers, seated and standing (boxes of a person's size).
    pub fittings: bool,
    /// Moving parts: an opaque door leaf over `DOOR` in the right side (part 1), the left
    /// side's panes a window that slides away (part 2) and a hatch lying on the floor, whose
    /// opening lets in nothing (part 3).
    pub moving_parts: bool,
    /// The doorway with no leaf at all (the door fully open, for comparison).
    pub doorway: bool,
}

impl Default for BoxBus {
    fn default() -> Self {
        BoxBus {
            side: Panes::Glass {
                alpha: 0.2,
                tint: [40, 40, 40],
            },
            windscreen: Panes::Glass {
                alpha: 0.1,
                tint: [40, 40, 40],
            },
            roof: true,
            seats: true,
            cut_out_sides: false,
            open_back: false,
            coupled: false,
            inside: [128, 128, 128],
            fittings: false,
            moving_parts: false,
            doorway: false,
        }
    }
}

impl BoxBus {
    /// A closed city bus in service (SC-001): the default bus with its fittings and riders.
    pub fn city() -> Self {
        BoxBus {
            fittings: true,
            ..Default::default()
        }
    }
}

/// A quad over the corners `a`, `b`, `c`, `a + c - b`, its texture 0..1 over it.
fn quad(a: Vec3, b: Vec3, c: Vec3) -> MeshData {
    let d = a + c - b;
    let n = (b - a).cross(c - a).normalize_or_zero();
    MeshData {
        positions: vec![a, b, c, d],
        normals: vec![n; 4],
        uvs: vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ranges: vec![(0, 6, 0)],
        one_sided: true,
    }
}

/// A closed box from `lo` to `hi`, its faces turned out.
fn cuboid(lo: Vec3, hi: Vec3) -> Vec<MeshData> {
    let p = |x: f32, y: f32, z: f32| {
        Vec3::new(
            if x > 0.0 { hi.x } else { lo.x },
            if y > 0.0 { hi.y } else { lo.y },
            if z > 0.0 { hi.z } else { lo.z },
        )
    };
    vec![
        quad(p(0., 0., 0.), p(0., 1., 0.), p(1., 1., 0.)),
        quad(p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.)),
        quad(p(0., 0., 0.), p(1., 0., 0.), p(1., 0., 1.)),
        quad(p(0., 1., 0.), p(0., 1., 1.), p(1., 1., 1.)),
        quad(p(0., 0., 0.), p(0., 0., 1.), p(0., 1., 1.)),
        quad(p(1., 0., 0.), p(1., 1., 0.), p(1., 1., 1.)),
    ]
}

fn image(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Arc<SkyImage> {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend(f(x, y));
        }
    }
    Arc::new(SkyImage {
        width: w,
        height: h,
        rgba,
    })
}

fn solid(albedo: [u8; 3]) -> BlockingSlot {
    let img = image(1, 1, |_, _| [albedo[0], albedo[1], albedo[2], 255]);
    BlockingSlot {
        class: SlotClass::Solid,
        albedo: Some(img.mean_linear_rgb()),
    }
}

fn pane(p: &Panes) -> BlockingSlot {
    match *p {
        Panes::Glass { alpha, tint } => {
            let img = image(1, 1, |_, _| {
                [tint[0], tint[1], tint[2], (alpha * 255.0).round() as u8]
            });
            BlockingSlot {
                class: SlotClass::Glass {
                    tint: Some(img.clone()),
                    alpha: Some(img),
                    colour: [1.0; 4],
                },
                albedo: None,
            }
        }
        Panes::Graded { front, back } => {
            // u runs along the pane from its back end (0) to its front end (1)
            let img = image(64, 1, |x, _| {
                let a = back + (front - back) * (x as f32 + 0.5) / 64.0;
                [0, 0, 0, (a * 255.0).round() as u8]
            });
            BlockingSlot {
                class: SlotClass::Glass {
                    tint: Some(img.clone()),
                    alpha: Some(img),
                    colour: [1.0; 4],
                },
                albedo: None,
            }
        }
        Panes::Opaque => solid([30, 30, 30]),
    }
}

impl BoxBus {
    pub fn blocking_set(&self) -> BlockingSet {
        let (w, l) = (HALF_WIDTH, LENGTH * 0.5);
        let mut set = BlockingSet::new();
        let inside = solid(self.inside);
        let mut moving: Vec<(MeshData, BlockingSlot, u8)> = Vec::new();
        let gap = self.moving_parts || self.doorway;
        let mut add = |m: MeshData, slot: &BlockingSlot| {
            set.add_mesh(&m, glam::Mat4::IDENTITY, &[Some(slot.clone())]);
        };
        // floor and roof
        add(
            quad(
                Vec3::new(-w, -l, FLOOR),
                Vec3::new(w, -l, FLOOR),
                Vec3::new(w, l, FLOOR),
            ),
            &inside,
        );
        if self.roof {
            add(
                quad(
                    Vec3::new(-w, -l, ROOF),
                    Vec3::new(-w, l, ROOF),
                    Vec3::new(w, l, ROOF),
                ),
                &inside,
            );
        }
        // the sides
        for x in [-w, w] {
            if self.cut_out_sides {
                // one body face, the windows cut out of it by its transparency map: the
                // map's v runs from the floor (0) to the roof (1), u along the side
                let (b0, b1) = (
                    (BAND.0 - FLOOR) / (ROOF - FLOOR),
                    (BAND.1 - FLOOR) / (ROOF - FLOOR),
                );
                let map = image(64, 64, |px, py| {
                    let v = (py as f32 + 0.5) / 64.0;
                    let u = (px as f32 + 0.5) / 64.0;
                    // three windows along the side, posts between them
                    let window =
                        v > b0 && v < b1 && (u * 3.0).fract() > 0.1 && (u * 3.0).fract() < 0.9;
                    [128, 128, 128, if window { 0 } else { 255 }]
                });
                let slot = BlockingSlot {
                    class: SlotClass::CutOut {
                        coverage: Some(map),
                    },
                    albedo: Some(Vec3::splat(0.2)),
                };
                add(
                    quad(
                        Vec3::new(x, -l, FLOOR),
                        Vec3::new(x, l, FLOOR),
                        Vec3::new(x, l, ROOF),
                    ),
                    &slot,
                );
            } else {
                // the right side leaves the doorway out
                let spans: &[(f32, f32)] = if x > 0.0 && gap {
                    &[(-l, DOOR.0), (DOOR.1, l)]
                } else {
                    &[(-l, l)]
                };
                for &(y0, y1) in spans {
                    add(
                        quad(
                            Vec3::new(x, y0, FLOOR),
                            Vec3::new(x, y1, FLOOR),
                            Vec3::new(x, y1, BAND.0),
                        ),
                        &inside,
                    );
                    add(
                        quad(
                            Vec3::new(x, y0, BAND.1),
                            Vec3::new(x, y1, BAND.1),
                            Vec3::new(x, y1, ROOF),
                        ),
                        &inside,
                    );
                    let band = quad(
                        Vec3::new(x, y0, BAND.0),
                        Vec3::new(x, y1, BAND.0),
                        Vec3::new(x, y1, BAND.1),
                    );
                    if x < 0.0 && self.moving_parts {
                        moving.push((band, pane(&self.side), 2));
                    } else {
                        add(band, &pane(&self.side));
                    }
                }
            }
        }
        // the front: a wall under the windscreen, the windscreen up to the roof
        add(
            quad(
                Vec3::new(-w, l, FLOOR),
                Vec3::new(w, l, FLOOR),
                Vec3::new(w, l, SCREEN),
            ),
            &inside,
        );
        add(
            quad(
                Vec3::new(-w, l, SCREEN),
                Vec3::new(w, l, SCREEN),
                Vec3::new(w, l, ROOF),
            ),
            &pane(&self.windscreen),
        );
        // the back
        if !self.open_back {
            add(
                quad(
                    Vec3::new(-w, -l, FLOOR),
                    Vec3::new(-w, -l, ROOF),
                    Vec3::new(w, -l, ROOF),
                ),
                &inside,
            );
        }
        // seats: a row of closed boxes along each side
        if self.seats {
            let mut y = -l + 1.0;
            while y < l - 1.5 {
                for (x0, x1) in [(-w + 0.1, -0.35), (0.35, w - 0.1)] {
                    for m in cuboid(Vec3::new(x0, y, 0.85), Vec3::new(x1, y + 0.45, 0.9)) {
                        add(m, &inside);
                    }
                }
                y += 0.8;
            }
        }
        if self.fittings {
            // a back to every seat, at its rear edge
            let mut y = -l + 1.0;
            while y < l - 1.5 {
                for (x0, x1) in [(-w + 0.1, -0.35), (0.35, w - 0.1)] {
                    for m in cuboid(Vec3::new(x0, y, 0.9), Vec3::new(x1, y + 0.06, 1.55)) {
                        add(m, &inside);
                    }
                }
                y += 0.8;
            }
            // air ducts along both sides under the roof
            for (x0, x1) in [(-w, -w + 0.4), (w - 0.4, w)] {
                for m in cuboid(Vec3::new(x0, -l, ROOF - 0.3), Vec3::new(x1, l, ROOF)) {
                    add(m, &inside);
                }
            }
            // riders: seated (on a cushion, up to the head) and standing in the aisle
            let seated = [
                (-0.8, -1.4),
                (-0.8, 1.0),
                (0.8, -2.2),
                (0.8, 1.8),
                (-0.8, -3.0),
            ];
            for (x, y) in seated {
                for m in cuboid(
                    Vec3::new(x - 0.22, y + 0.06, 0.9),
                    Vec3::new(x + 0.22, y + 0.4, 1.75),
                ) {
                    add(m, &inside);
                }
            }
            for y in [-2.4, 0.9, 2.6] {
                for m in cuboid(
                    Vec3::new(-0.22, y, FLOOR),
                    Vec3::new(0.22, y + 0.3, FLOOR + 1.72),
                ) {
                    add(m, &inside);
                }
            }
        }
        if self.moving_parts {
            moving.push((
                quad(
                    Vec3::new(w, DOOR.0, FLOOR),
                    Vec3::new(w, DOOR.1, FLOOR),
                    Vec3::new(w, DOOR.1, ROOF),
                ),
                inside.clone(),
                1,
            ));
            moving.push((
                quad(
                    Vec3::new(-0.3, -0.3, FLOOR + 0.01),
                    Vec3::new(0.3, -0.3, FLOOR + 0.01),
                    Vec3::new(0.3, 0.3, FLOOR + 0.01),
                ),
                inside.clone(),
                3,
            ));
        }
        for (m, slot, part) in moving {
            set.add_moving_mesh(&m, glam::Mat4::IDENTITY, &[Some(slot)], part);
        }
        if self.coupled {
            set.add_coupling(CouplingFace {
                y: -l,
                front: false,
            });
        }
        set
    }
}
