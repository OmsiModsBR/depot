//! The values of a `.bus` / `.ovh` file the developer mode changes: what they are
//! ([`FileKey`]), how a running vehicle's definition takes a changed one
//! ([`FileKey::set`]), and the file written again with the changed values ([`rewrite`]).
//!
//! A rewrite touches only the lines the values stand on: every other byte (comments, blank
//! lines, the order of the blocks, the keys this module knows nothing of, the code page,
//! the line breaks, a last line without a break) is written back as it was read. The new
//! file is read again before it is handed back, and must give the definition the changes
//! asked for and nothing else; when it does not, nothing is written.

use crate::{Vehicle, DESIGN_TRAVEL_KEY, DESIGN_TRAVEL_MAX};
use omsi_cfg::{CfgFile, CfgReader, TextEncoding};
use std::path::Path;

/// A value of an axle's block (`[newachse]`) the developer mode changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxleValue {
    // (each its place in the block, as `ALL` lists them)
    Long = 0,
    MaxWidth = 1,
    MinWidth = 2,
    WheelDiameter = 3,
    Spring = 4,
    MaxForce = 5,
    Damper = 6,
}

impl AxleValue {
    pub const ALL: [AxleValue; 7] = [
        AxleValue::Long,
        AxleValue::MaxWidth,
        AxleValue::MinWidth,
        AxleValue::WheelDiameter,
        AxleValue::Spring,
        AxleValue::MaxForce,
        AxleValue::Damper,
    ];

    /// The line that names the value in the axle's block.
    pub fn word(self) -> &'static str {
        match self {
            AxleValue::Long => "achse_long",
            AxleValue::MaxWidth => "achse_maxwidth",
            AxleValue::MinWidth => "achse_minwidth",
            AxleValue::WheelDiameter => "achse_raddurchmesser",
            AxleValue::Spring => "achse_feder",
            AxleValue::MaxForce => "achse_maxforce",
            AxleValue::Damper => "achse_daempfer",
        }
    }

    /// Its place in an axle block of the old kind, which lists the values without their
    /// words (`Vehicle::parse`).
    fn place(self) -> usize {
        self as usize
    }

    fn get(self, a: &crate::Axle) -> f32 {
        match self {
            AxleValue::Long => a.long,
            AxleValue::MaxWidth => a.max_width,
            AxleValue::MinWidth => a.min_width,
            AxleValue::WheelDiameter => a.wheel_diameter,
            AxleValue::Spring => a.spring,
            AxleValue::MaxForce => a.max_force,
            AxleValue::Damper => a.damper,
        }
    }

    fn slot(self, a: &mut crate::Axle) -> &mut f32 {
        match self {
            AxleValue::Long => &mut a.long,
            AxleValue::MaxWidth => &mut a.max_width,
            AxleValue::MinWidth => &mut a.min_width,
            AxleValue::WheelDiameter => &mut a.wheel_diameter,
            AxleValue::Spring => &mut a.spring,
            AxleValue::MaxForce => &mut a.max_force,
            AxleValue::Damper => &mut a.damper,
        }
    }
}

/// A value of an axle's block that only Project Depot Physics reads (`D-5`, `D-10`, `D-11`
/// of `docs/physics/depot-model.md`): OMSI 2 and OMSI Classic leave the words alone. A
/// vehicle has one only when its file gives it (the keys are listed for those, and only a
/// line the file has can be changed and written).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DepotAxleValue {
    /// `achse_steer_angle`: the lock each side (degrees).
    SteerAngle,
    /// `achse_steer_centring`: the most the axle turns per second (degrees).
    SteerCentring,
    /// `achse_steel_share`: the share of a mixed axle's load its steel spring carries.
    SteelShare,
    /// `achse_spring_track`: metres between the axle's two springs.
    SpringTrack,
    /// `achse_roll_centre`: metres over the road where the tyres' side forces reach the body.
    RollCentre,
    /// `achse_antiroll`: the anti-roll bar's roll stiffness (kN m/rad).
    AntiRoll,
    /// `achse_rebound_share`: the share of the damping that acts in rebound.
    ReboundShare,
}

impl DepotAxleValue {
    pub const ALL: [DepotAxleValue; 7] = [
        DepotAxleValue::SteerAngle,
        DepotAxleValue::SteerCentring,
        DepotAxleValue::SteelShare,
        DepotAxleValue::SpringTrack,
        DepotAxleValue::RollCentre,
        DepotAxleValue::AntiRoll,
        DepotAxleValue::ReboundShare,
    ];

    /// The line that names the value in the axle's block.
    pub fn word(self) -> &'static str {
        match self {
            DepotAxleValue::SteerAngle => "achse_steer_angle",
            DepotAxleValue::SteerCentring => "achse_steer_centring",
            DepotAxleValue::SteelShare => "achse_steel_share",
            DepotAxleValue::SpringTrack => "achse_spring_track",
            DepotAxleValue::RollCentre => "achse_roll_centre",
            DepotAxleValue::AntiRoll => "achse_antiroll",
            DepotAxleValue::ReboundShare => "achse_rebound_share",
        }
    }

    /// Its number in `a`; none when the axle's block does not give it.
    fn get(self, a: &crate::Axle) -> Option<f32> {
        match self {
            DepotAxleValue::SteerAngle => a.steer.map(|s| s.lock_deg),
            DepotAxleValue::SteerCentring => a.steer.map(|s| s.centring_deg_s),
            DepotAxleValue::SteelShare => a.steel_share,
            DepotAxleValue::SpringTrack => a.roll.spring_track,
            DepotAxleValue::RollCentre => a.roll.roll_centre,
            DepotAxleValue::AntiRoll => a.roll.antiroll,
            DepotAxleValue::ReboundShare => a.roll.rebound_share,
        }
    }

    fn slot(self, a: &mut crate::Axle) -> Option<&mut f32> {
        match self {
            DepotAxleValue::SteerAngle => a.steer.as_mut().map(|s| &mut s.lock_deg),
            DepotAxleValue::SteerCentring => a.steer.as_mut().map(|s| &mut s.centring_deg_s),
            DepotAxleValue::SteelShare => a.steel_share.as_mut(),
            DepotAxleValue::SpringTrack => a.roll.spring_track.as_mut(),
            DepotAxleValue::RollCentre => a.roll.roll_centre.as_mut(),
            DepotAxleValue::AntiRoll => a.roll.antiroll.as_mut(),
            DepotAxleValue::ReboundShare => a.roll.rebound_share.as_mut(),
        }
    }
}

/// A list of cameras of the file: the driver's (`[add_camera_driver]`), the passengers'
/// (`[add_camera_pax]`) or the mirrors' (`[add_camera_reflexion]`, `_2` and `_static`,
/// numbered together in the file's order, as the game numbers them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraList {
    Driver,
    Pax,
    Mirror,
}

impl CameraList {
    pub const ALL: [CameraList; 3] = [CameraList::Driver, CameraList::Pax, CameraList::Mirror];

    /// The list's word in a key's text.
    pub fn word(self) -> &'static str {
        match self {
            CameraList::Driver => "camera_driver",
            CameraList::Pax => "camera_pax",
            CameraList::Mirror => "camera_reflexion",
        }
    }

    /// The keywords of the blocks that add a camera to the list.
    fn keywords(self) -> &'static [&'static str] {
        match self {
            CameraList::Driver => &["add_camera_driver"],
            CameraList::Pax => &["add_camera_pax"],
            CameraList::Mirror => &[
                "add_camera_reflexion",
                "add_camera_reflexion_2",
                "add_camera_reflexion_static",
            ],
        }
    }

    /// The list's cameras in `def`.
    pub fn of(self, def: &Vehicle) -> &[crate::Camera] {
        match self {
            CameraList::Driver => &def.cameras_driver,
            CameraList::Pax => &def.cameras_pax,
            CameraList::Mirror => &def.cameras_reflexion,
        }
    }

    fn of_mut(self, def: &mut Vehicle) -> &mut Vec<crate::Camera> {
        match self {
            CameraList::Driver => &mut def.cameras_driver,
            CameraList::Pax => &mut def.cameras_pax,
            CameraList::Mirror => &mut def.cameras_reflexion,
        }
    }
}

/// A value of a camera's block, in the block's order: the place (x right, y forward, z up,
/// m), the distance from it (m), the field of view, the heading and the pitch (degrees), and
/// the one more value of an `[add_camera_reflexion_2]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraValue {
    // (each its line in the block after the keyword, as `ALL` lists them)
    X = 0,
    Y = 1,
    Z = 2,
    Distance = 3,
    Fov = 4,
    Yaw = 5,
    Pitch = 6,
    Extra = 7,
}

impl CameraValue {
    pub const ALL: [CameraValue; 8] = [
        CameraValue::X,
        CameraValue::Y,
        CameraValue::Z,
        CameraValue::Distance,
        CameraValue::Fov,
        CameraValue::Yaw,
        CameraValue::Pitch,
        CameraValue::Extra,
    ];

    /// The value's word in a key's text, and the page's label of it.
    pub fn word(self) -> &'static str {
        match self {
            CameraValue::X => "x",
            CameraValue::Y => "y",
            CameraValue::Z => "z",
            CameraValue::Distance => "distance",
            CameraValue::Fov => "fov",
            CameraValue::Yaw => "yaw",
            CameraValue::Pitch => "pitch",
            CameraValue::Extra => "extra",
        }
    }

    /// Its line in the block, from the keyword's next line.
    fn place(self) -> usize {
        self as usize
    }

    /// Its number in `c`; none for the one more value of a block that has none.
    fn get(self, c: &crate::Camera) -> Option<f32> {
        Some(match self {
            CameraValue::X => c.pos[0],
            CameraValue::Y => c.pos[1],
            CameraValue::Z => c.pos[2],
            CameraValue::Distance => c.dist,
            CameraValue::Fov => c.fov,
            CameraValue::Yaw => c.yaw,
            CameraValue::Pitch => c.pitch,
            CameraValue::Extra => return c.extra,
        })
    }

    fn slot(self, c: &mut crate::Camera) -> Option<&mut f32> {
        Some(match self {
            CameraValue::X => &mut c.pos[0],
            CameraValue::Y => &mut c.pos[1],
            CameraValue::Z => &mut c.pos[2],
            CameraValue::Distance => &mut c.dist,
            CameraValue::Fov => &mut c.fov,
            CameraValue::Yaw => &mut c.yaw,
            CameraValue::Pitch => &mut c.pitch,
            CameraValue::Extra => return c.extra.as_mut(),
        })
    }
}

/// A value of the file: a block's lines, every one a number. Its text (`name`, `parse`) is
/// the block's keyword, and for an axle its number (from 1) and the value's word: `mass`,
/// `cog`, `newachse 2 achse_feder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKey {
    /// `[mass]`, tonnes.
    Mass,
    /// `[momentofintertia]`: x, y, z (kg m²).
    MomentOfInertia,
    /// `[boundingbox]`: the size across, along and up, then the centre (m).
    BoundingBox,
    /// `[cog]`: x right, y forward, z up (m).
    Cog,
    /// `[schwerpunkt]`: the height of the centre of gravity (m).
    CogHeight,
    /// `[rollwiderstand]`.
    RollingResistance,
    /// `[rot_pnt_long]` (m).
    RotPntLong,
    /// `[inv_min_turnradius]` (1/m).
    InvMinTurnRadius,
    /// A value of the axle at that place (from 0) of the file's `[newachse]` blocks.
    Axle(usize, AxleValue),
    /// A value of the camera at that place (from 0) of a list of the file's cameras.
    Camera(CameraList, usize, CameraValue),
    /// A value of the axle at that place (from 0) that only Project Depot Physics reads.
    DepotAxle(usize, DepotAxleValue),
    /// `[depot_design_travel]` (m), read by Project Depot Physics only.
    DepotDesignTravel,
}

/// The keys of the file's physics, in the order the file's blocks are written.
const BODY: [FileKey; 8] = [
    FileKey::Mass,
    FileKey::MomentOfInertia,
    FileKey::BoundingBox,
    FileKey::Cog,
    FileKey::CogHeight,
    FileKey::RollingResistance,
    FileKey::RotPntLong,
    FileKey::InvMinTurnRadius,
];

/// The most values a key has.
pub const VALUES_MOST: usize = 8;

/// The rest of a key of a numbered block, `<n> <value>` (`newachse 2 achse_feder`,
/// `camera_reflexion 1 fov`): the block's place, counted from 0, and the value of `all`
/// whose word (`word_of`) it names. None for a block 0, an unknown word or more words.
fn numbered<'a, V: Copy>(
    mut words: impl Iterator<Item = &'a str>,
    all: &[V],
    word_of: fn(V) -> &'static str,
) -> Option<(usize, V)> {
    let n: usize = words.next()?.parse().ok()?;
    let word = words.next()?;
    if words.next().is_some() || n == 0 {
        return None;
    }
    let v = all.iter().copied().find(|v| word_of(*v) == word)?;
    Some((n - 1, v))
}

impl FileKey {
    /// The block's keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            FileKey::Mass => "mass",
            FileKey::MomentOfInertia => "momentofintertia",
            FileKey::BoundingBox => "boundingbox",
            FileKey::Cog => "cog",
            FileKey::CogHeight => "schwerpunkt",
            FileKey::RollingResistance => "rollwiderstand",
            FileKey::RotPntLong => "rot_pnt_long",
            FileKey::InvMinTurnRadius => "inv_min_turnradius",
            FileKey::Axle(..) | FileKey::DepotAxle(..) => "newachse",
            FileKey::Camera(list, ..) => list.keywords()[0],
            FileKey::DepotDesignTravel => DESIGN_TRAVEL_KEY,
        }
    }

    /// The key changes the vehicle's body: its physics are made again when it does.
    pub fn is_physics(self) -> bool {
        // (the Depot values change the body too)
        !matches!(self, FileKey::Camera(..))
    }

    /// The key as text: the keyword, and an axle's number and word.
    pub fn name(self) -> String {
        match self {
            FileKey::Axle(i, v) => format!("newachse {} {}", i + 1, v.word()),
            FileKey::Camera(list, i, v) => format!("{} {} {}", list.word(), i + 1, v.word()),
            FileKey::DepotAxle(i, v) => format!("newachse {} {}", i + 1, v.word()),
            k => k.keyword().to_string(),
        }
    }

    /// The key a text names ([`FileKey::name`]'s), any case.
    pub fn parse(text: &str) -> Option<FileKey> {
        let lower = text.trim().to_ascii_lowercase();
        let mut words = lower.split_whitespace();
        let first = words.next()?;
        if first == "newachse" {
            let words: Vec<&str> = words.collect();
            if let Some((n, v)) = numbered(words.iter().copied(), &AxleValue::ALL, AxleValue::word)
            {
                return Some(FileKey::Axle(n, v));
            }
            let (n, v) = numbered(
                words.iter().copied(),
                &DepotAxleValue::ALL,
                DepotAxleValue::word,
            )?;
            return Some(FileKey::DepotAxle(n, v));
        }
        if let Some(list) = CameraList::ALL.into_iter().find(|l| l.word() == first) {
            let (n, v) = numbered(words, &CameraValue::ALL, CameraValue::word)?;
            return Some(FileKey::Camera(list, n, v));
        }
        if words.next().is_some() {
            return None;
        }
        if first == DESIGN_TRAVEL_KEY {
            return Some(FileKey::DepotDesignTravel);
        }
        BODY.into_iter().find(|k| k.keyword() == first)
    }

    /// How many values (lines) it has.
    pub fn count(self) -> usize {
        match self {
            FileKey::MomentOfInertia | FileKey::Cog => 3,
            FileKey::BoundingBox => 6,
            _ => 1,
        }
    }

    /// What each value is, for the lines that show it: none for a key of one value.
    pub fn parts(self) -> &'static [&'static str] {
        match self {
            FileKey::MomentOfInertia | FileKey::Cog => &["x", "y", "z"],
            FileKey::BoundingBox => &[
                "size x", "size y", "size z", "centre x", "centre y", "centre z",
            ],
            _ => &[],
        }
    }

    /// Its values in `def`; none when the file does not give it (no `[cog]`, no `[mass]`,
    /// no such axle), as the file must have a line to write a value to.
    pub fn get(self, def: &Vehicle) -> Option<Vec<f32>> {
        Some(match self {
            FileKey::Mass if def.mass_missing => return None,
            FileKey::Mass => vec![def.mass],
            FileKey::MomentOfInertia => def.moment_of_inertia.to_vec(),
            FileKey::BoundingBox => def.bounding_box?.to_vec(),
            FileKey::Cog => def.cog?.to_vec(),
            FileKey::CogHeight => vec![def.cog_height],
            FileKey::RollingResistance => vec![def.rolling_resistance],
            FileKey::RotPntLong => vec![def.rot_pnt_long],
            FileKey::InvMinTurnRadius => vec![def.inv_min_turn_radius],
            FileKey::Axle(i, v) => vec![v.get(def.axles.get(i)?)],
            FileKey::Camera(list, i, v) => vec![v.get(list.of(def).get(i)?)?],
            FileKey::DepotAxle(i, v) => vec![v.get(def.axles.get(i)?)?],
            FileKey::DepotDesignTravel => vec![def.design_travel?],
        })
    }

    /// The values the key's number `part` may be given here (both ends included): what a
    /// vehicle can plausibly have, wide enough for any bus, tram or car, so that a slip of
    /// the keyboard (a number far too small or far too large) is not put in the running
    /// vehicle nor written into its file. A size, a mass or a radius is above zero.
    pub fn bounds(self, part: usize) -> (f32, f32) {
        // Each range is an envelope around every vehicle there is, not a rule of the game:
        // its ends lie one to three orders of magnitude past the values vehicles have, so
        // they only stop a number typed wrong (a digit too many, a comma for a point).
        match self {
            // (t) a car is about 1 t, a bus 10 to 20, a long tram or a train some 100: 1000 t
            // is a train no file describes; 10 kg, a part lighter than any vehicle
            FileKey::Mass => (0.01, 1000.0),
            // (as the file gives it, the mass's unit times m²) a bus's three are in the tens
            // to hundreds; a million is far past a train's
            FileKey::MomentOfInertia => (0.001, 1.0e6),
            // (m) sizes: 1 cm to 200 m, longer than any train set; then the box's place
            FileKey::BoundingBox if part < 3 => (0.01, 200.0),
            FileKey::BoundingBox => (-200.0, 200.0),
            // (m) points on or near the vehicle: half of 200 m either way
            FileKey::Cog | FileKey::CogHeight | FileKey::RotPntLong => (-100.0, 100.0),
            // (N, a force its wheels share) a million newtons is more than holds a train
            FileKey::RollingResistance => (0.0, 1.0e6),
            // (1/m) a full lock's curvature: a bus turns on about 10 m (0.1), a tight car on
            // 5 m; 10 is a turn on 10 cm
            FileKey::InvMinTurnRadius => (0.0, 10.0),
            FileKey::Axle(_, v) => match v {
                // (m) an axle's place along the vehicle, as the points above
                AxleValue::Long => (-100.0, 100.0),
                // (m) track widths: 2 to 3 m for road and rail; 20 m is none
                AxleValue::MaxWidth => (0.1, 20.0),
                AxleValue::MinWidth => (0.0, 20.0),
                // (m) a wheel: a tram's small wheels are about 0.6 m, a bus's 1 m; 5 cm to 10 m
                AxleValue::WheelDiameter => (0.05, 10.0),
                // (N/m, N s/m, N) a bus's spring is some 10⁵ to 10⁶ N/m, its damper and strut
                // load of the same order or below: 10⁹ is a thousand times past them
                AxleValue::Spring | AxleValue::MaxForce | AxleValue::Damper => (0.0, 1.0e9),
            },
            // (degrees) a steerable axle's lock is above 0 and below 90, and the rate it turns
            // at positive: the file's own validity, which a file that breaks it loses the pair
            FileKey::DepotAxle(_, DepotAxleValue::SteerAngle) => (0.01, 89.99),
            FileKey::DepotAxle(_, DepotAxleValue::SteerCentring) => (0.01, 1000.0),
            // (a share, 0 to 1)
            FileKey::DepotAxle(_, DepotAxleValue::SteelShare | DepotAxleValue::ReboundShare) => {
                (0.0, 1.0)
            }
            // (m) the springs of an axle: 1 cm to 10 m apart; the roll centre over the road
            FileKey::DepotAxle(_, DepotAxleValue::SpringTrack) => (0.01, 10.0),
            FileKey::DepotAxle(_, DepotAxleValue::RollCentre) => (0.0, 5.0),
            // (kN m/rad) a bar's stiffness: a bus's is some hundreds; a million is past a train
            FileKey::DepotAxle(_, DepotAxleValue::AntiRoll) => (0.0, 1.0e6),
            // (m) short of the stop the axle meets the body at
            FileKey::DepotDesignTravel => (0.0, DESIGN_TRAVEL_MAX - 0.001),
            // (a field of view a picture is drawn with: the game draws one of 1° or less
            // with its own 50° instead; angles in degrees, a few turns)
            FileKey::Camera(_, _, CameraValue::Fov) => (1.1, 179.9),
            // (degrees) a heading or a pitch is read whatever its turns; three turns either way
            // hold any file's way of writing one (-180..180, 0..360, a turn added) and stop
            // a slip of the keyboard
            FileKey::Camera(_, _, CameraValue::Yaw | CameraValue::Pitch) => (-1080.0, 1080.0),
            // (m) a camera's place and distance, on or near the vehicle as the points above
            FileKey::Camera(..) => (-100.0, 100.0),
        }
    }

    /// Why `values` are none the physics can take for this key, if they are not.
    pub fn check(self, values: &[f32]) -> Result<(), String> {
        let name = self.name();
        if values.len() != self.count() {
            return Err(format!("{name} takes {} values", self.count()));
        }
        if values.iter().any(|v| !v.is_finite()) {
            return Err(format!("{name}: not a number"));
        }
        for (part, v) in values.iter().enumerate() {
            let (least, most) = self.bounds(part);
            if !(least..=most).contains(v) {
                let (least, most) = (value_text(least), value_text(most));
                return Err(format!("{name}: out of range ({least} to {most})"));
            }
        }
        Ok(())
    }

    /// Give the key `values` in `def` (checked by [`FileKey::check`]); an error, and `def`
    /// as it was, when the file does not give the key or the values are none it takes.
    pub fn set(self, def: &mut Vehicle, values: &[f32]) -> Result<(), String> {
        self.check(values)?;
        if self.get(def).is_none() {
            return Err(format!("{}: not in the file", self.name()));
        }
        match self {
            FileKey::Mass => def.mass = values[0],
            FileKey::MomentOfInertia => def.moment_of_inertia.copy_from_slice(values),
            FileKey::BoundingBox => {
                if let Some(bb) = def.bounding_box.as_mut() {
                    bb.copy_from_slice(values);
                }
            }
            FileKey::Cog => {
                if let Some(cog) = def.cog.as_mut() {
                    cog.copy_from_slice(values);
                }
            }
            FileKey::CogHeight => def.cog_height = values[0],
            FileKey::RollingResistance => def.rolling_resistance = values[0],
            FileKey::RotPntLong => def.rot_pnt_long = values[0],
            FileKey::InvMinTurnRadius => def.inv_min_turn_radius = values[0],
            FileKey::Axle(i, v) => {
                if let Some(a) = def.axles.get_mut(i) {
                    *v.slot(a) = values[0];
                }
            }
            FileKey::Camera(list, i, v) => {
                if let Some(slot) = list.of_mut(def).get_mut(i).and_then(|c| v.slot(c)) {
                    *slot = values[0];
                }
            }
            FileKey::DepotAxle(i, v) => {
                if let Some(slot) = def.axles.get_mut(i).and_then(|a| v.slot(a)) {
                    *slot = values[0];
                }
            }
            FileKey::DepotDesignTravel => def.design_travel = Some(values[0]),
        }
        Ok(())
    }
}

/// The physics keys `def`'s file gives, in the file's order of blocks: the body's, then each
/// axle's.
pub fn physics_keys(def: &Vehicle) -> Vec<FileKey> {
    let mut keys: Vec<FileKey> = BODY.into_iter().filter(|k| k.get(def).is_some()).collect();
    for i in 0..def.axles.len() {
        keys.extend(AxleValue::ALL.into_iter().map(|v| FileKey::Axle(i, v)));
    }
    keys
}

/// The keys of the values only Project Depot Physics reads that `def`'s file gives: each
/// axle's, then `[depot_design_travel]`.
pub fn depot_keys(def: &Vehicle) -> Vec<FileKey> {
    let mut keys = Vec::new();
    for i in 0..def.axles.len() {
        keys.extend(
            DepotAxleValue::ALL
                .into_iter()
                .map(|v| FileKey::DepotAxle(i, v))
                .filter(|k| k.get(def).is_some()),
        );
    }
    if FileKey::DepotDesignTravel.get(def).is_some() {
        keys.push(FileKey::DepotDesignTravel);
    }
    keys
}

/// Every key that changes the vehicle's body: the physics' and the Depot's.
pub fn body_keys(def: &Vehicle) -> Vec<FileKey> {
    let mut keys = physics_keys(def);
    keys.extend(depot_keys(def));
    keys
}

/// The values of `def`'s cameras of `list`, camera by camera in the file's order.
pub fn camera_keys(def: &Vehicle, list: CameraList) -> Vec<FileKey> {
    let mut keys = Vec::new();
    for (i, c) in list.of(def).iter().enumerate() {
        keys.extend(
            CameraValue::ALL
                .into_iter()
                .filter(|v| v.get(c).is_some())
                .map(|v| FileKey::Camera(list, i, v)),
        );
    }
    keys
}

/// Every value of `def`'s file the developer mode changes: the physics', the Depot's, then
/// the cameras'.
pub fn file_keys(def: &Vehicle) -> Vec<FileKey> {
    let mut keys = body_keys(def);
    for list in CameraList::ALL {
        keys.extend(camera_keys(def, list));
    }
    keys
}

/// A value as the file gets it: the shortest decimal that reads back as the same number.
pub fn value_text(v: f32) -> String {
    let t = format!("{v}");
    if t == "-0" {
        "0".to_string()
    } else {
        t
    }
}

/// Why a file is not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewriteError {
    /// Its bytes do not come back from its lines (broken UTF-16): it cannot be written
    /// without changing more than the values.
    NotExact,
    /// The file on the disk is not the one the game read: it was changed since.
    ChangedOnDisk,
    /// The file has no line for this key's value (the axle names it nowhere).
    NoLine(String),
    /// The written file does not read back as asked (it would change more, or less).
    ReadsOtherwise,
}

impl std::fmt::Display for RewriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RewriteError::NotExact => write!(f, "the file's text cannot be written back as it is"),
            RewriteError::ChangedOnDisk => {
                write!(
                    f,
                    "the file on the disk is not the one the vehicle was loaded from"
                )
            }
            RewriteError::NoLine(key) => write!(f, "{key} has no line of its own in the file"),
            RewriteError::ReadsOtherwise => {
                write!(f, "the written file would not read back as changed")
            }
        }
    }
}

impl std::error::Error for RewriteError {}

/// The text of a file as its lines, each with the line break it ends with.
struct Lines {
    lines: Vec<(String, &'static str)>,
    encoding: TextEncoding,
}

impl Lines {
    fn from_bytes(bytes: &[u8]) -> Lines {
        let (text, encoding) = omsi_cfg::decode_with_encoding(bytes);
        let mut lines = Vec::new();
        let mut cur = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' => {
                    let eol = if chars.peek() == Some(&'\n') {
                        chars.next();
                        "\r\n"
                    } else {
                        "\r"
                    };
                    lines.push((std::mem::take(&mut cur), eol));
                }
                '\n' => lines.push((std::mem::take(&mut cur), "\n")),
                _ => cur.push(c),
            }
        }
        if !cur.is_empty() {
            lines.push((cur, ""));
        }
        Lines { lines, encoding }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let text: String = self
            .lines
            .iter()
            .flat_map(|(l, e)| [l.as_str(), e])
            .collect();
        omsi_cfg::encode_like(&text, self.encoding)
    }

    /// The lines as the loaders see them (the same lines, by the same breaks).
    fn cfg(&self, path: &Path) -> CfgFile {
        let mut text = String::new();
        for (l, _) in &self.lines {
            text.push_str(l);
            text.push('\n');
        }
        CfgFile::from_str(path, &text)
    }

    /// Line `i`'s number (its first word) becomes `text`: what stands before and after it
    /// stays.
    fn set_number(&mut self, i: usize, text: &str) {
        let Some((line, _)) = self.lines.get_mut(i) else {
            return;
        };
        let start = line.len() - line.trim_start().len();
        let end = line[start..]
            .find(char::is_whitespace)
            .map_or(line.len(), |e| start + e);
        line.replace_range(start..end, text);
    }
}

/// The lines (0-based) the values of `key` are read from in `file`, read as
/// `Vehicle::parse` reads them: the block in effect (the last one of a keyword given twice,
/// the last word of an axle that names a value twice). None when the file has none.
fn lines_of(file: &CfgFile, key: FileKey) -> Option<Vec<usize>> {
    let mut r: CfgReader = file.reader().disabled_blocks();
    let mut found = None;
    let mut axle = 0usize;
    let mut camera = 0usize;
    while let Some(k) = r.next_keyword() {
        let at = r.pos();
        match key {
            FileKey::Camera(list, i, v) if list.keywords().contains(&k.as_str()) => {
                if camera == i {
                    found = Some(vec![at + v.place()]);
                }
                camera += 1;
            }
            FileKey::Camera(..) => {}
            FileKey::Axle(i, v) if k == "newachse" => {
                if axle == i {
                    found = axle_line(file, at, v).map(|l| vec![l]);
                }
                axle += 1;
            }
            FileKey::Axle(..) => {}
            FileKey::DepotAxle(i, v) if k == "newachse" => {
                if axle == i {
                    found = axle_word_line(file, at, v.word()).map(|l| vec![l]);
                }
                axle += 1;
            }
            FileKey::DepotAxle(..) => {}
            _ if k == key.keyword() => found = Some((at..at + key.count()).collect()),
            _ => {}
        }
    }
    found
}

/// The line of value `v` in the axle block whose first line is `at`, as `parse_axle` reads
/// the block: the values without their words, one a line, or each after its word.
fn axle_line(file: &CfgFile, at: usize, v: AxleValue) -> Option<usize> {
    axle_value_line(file, at, v.word(), Some(v.place()))
}

/// The line of the word `word` in the axle block whose first line is `at`: a word of the
/// Depot's has none in a block of the old kind.
fn axle_word_line(file: &CfgFile, at: usize, word: &str) -> Option<usize> {
    axle_value_line(file, at, word, None)
}

fn axle_value_line(file: &CfgFile, at: usize, word: &str, place: Option<usize>) -> Option<usize> {
    let lines = &file.lines;
    let first = lines.get(at).map(|l| l.trim()).unwrap_or("");
    if omsi_cfg::keyword_of(first).is_none() && first.parse::<f32>().is_ok() {
        // (the old kind: as many lines as are numbers, up to nine)
        let numbers = lines[at..]
            .iter()
            .take(9)
            .take_while(|l| l.trim().parse::<f32>().is_ok())
            .count();
        return place.filter(|p| *p < numbers).map(|p| at + p);
    }
    let mut found = None;
    let mut i = at;
    while i < lines.len() {
        let l = lines[i].trim_end();
        let w = l.trim().to_ascii_lowercase();
        if omsi_cfg::keyword_of(l).is_some() {
            break;
        }
        // (each word takes its value line, whatever it is: the reader steps over both)
        if AxleValue::ALL.iter().any(|x| x.word() == w)
            || matches!(
                w.as_str(),
                "achse_antrieb" | "achse_inertia_inv" | "achse_suspension"
            )
            || DepotAxleValue::ALL.iter().any(|x| x.word() == w)
        {
            if w == word && i + 1 < lines.len() {
                found = Some(i + 1);
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    found
}

/// Those of `keys` the file `file` gives a line of their own (a value an axle block leaves
/// out has none: the vehicle runs with its default, and a save cannot write it).
pub fn keys_in_file(file: &CfgFile, keys: &[FileKey]) -> Vec<FileKey> {
    keys.iter()
        .copied()
        .filter(|k| lines_of(file, *k).is_some())
        .collect()
}

/// `bytes`, the file at `path` the game read as `loaded`, with the values `changes` asks for
/// written in place of the file's; everything else as it was. Refused, and nothing to write,
/// when the file is not `loaded` any more, when a value has no line of its own, or when the
/// result would not read back as `loaded` with the changes.
pub fn rewrite(
    path: &Path,
    bytes: &[u8],
    loaded: &Vehicle,
    changes: &[(FileKey, Vec<f32>)],
) -> Result<Vec<u8>, RewriteError> {
    let mut lines = Lines::from_bytes(bytes);
    if lines.to_bytes() != bytes {
        return Err(RewriteError::NotExact);
    }
    // (read as the game reads the file, `CfgFile::read`)
    if Vehicle::parse(&CfgFile::from_bytes(path, bytes)) != *loaded {
        return Err(RewriteError::ChangedOnDisk);
    }
    let file = lines.cfg(path);
    let mut wanted = loaded.clone();
    for (key, values) in changes {
        key.set(&mut wanted, values)
            .map_err(|_| RewriteError::NoLine(key.name()))?;
        let at = lines_of(&file, *key).ok_or_else(|| RewriteError::NoLine(key.name()))?;
        for (line, v) in at.into_iter().zip(values) {
            lines.set_number(line, &value_text(*v));
        }
    }
    let written = lines.to_bytes();
    if Vehicle::parse(&CfgFile::from_bytes(path, &written)) != wanted {
        return Err(RewriteError::ReadsOtherwise);
    }
    Ok(written)
}
