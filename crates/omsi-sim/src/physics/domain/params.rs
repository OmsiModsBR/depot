//! The rigid body's constants, each with where its value comes from:
//!
//! - *OMSI*: what OMSI 2 does, or reads where a file does not say;
//! - *physics*: a physical constant or a textbook value;
//! - *fallback*: what a `.bus` file without the value gets;
//! - *tuned*: chosen here, for the case its note gives.
//!
//! Left in the code are unit conversions (t to kg, kN to N, rad to deg), halves and doubles,
//! the envelope's own geometry (see `ground::tyre_line`) and the floors that keep a
//! division away from zero or a broken file's values in range.

// The step.

/// The longest frame stepped (s): a longer one (a hitch, a frame after loading) is cut to it.
/// *tuned*
pub const FRAME_DT_MAX: f32 = 0.25;
/// The frame's substeps are run in slices of at most this (s), each answering the obstacles
/// once (`collide`): a long frame (below 20 fps) covers the whole time the clock counts.
/// *tuned*
pub const SLICE_DT: f32 = 0.05;
/// Every substep is this long (s), at any frame rate: a frame runs as many as fit in the time
/// it brings and what the frames before it left over, and keeps the rest for the next one, so
/// that the motion does not depend on the frame rate. (Substeps cut from each frame were
/// 1.7 ms at 144 fps and 4.2 ms at 60, and the same drive came out differently; 12 ms ones
/// were too long for the stiff tyres.) *tuned*
pub const SUBSTEP_DT: f32 = 1.0 / 240.0;
/// Passes over the constraints of a substep: the tyres' alone take 8 (OMSI 2's hold across
/// converges within them); with joints the sections share their tyres through the joint, which
/// takes a few more. *tuned*
pub const PASSES: usize = 8;
pub const JOINT_PASSES: usize = 16;
/// How much of a joint's error a substep takes away (Baumgarte), and the fastest it does so
/// (m/s, rad/s): a part put down a little off its joint is drawn to it, not thrown. *tuned*
pub const BAUMGARTE: f32 = 0.2;
pub const MAX_BIAS: f32 = 1.0;
/// The joint's limits are looked at from this far (rad) inside them. *tuned*
pub const LIMIT_WINDOW: f32 = 0.3;

// The body.

/// Gravity (m/s²). *physics*
pub const GRAVITY: f32 = 9.81;
/// The air's push, ½ ρ cw A v²: its density (kg/m³) and a bus's drag coefficient. *physics*
pub const AIR_DENSITY: f32 = 1.2;
pub const DRAG_COEFFICIENT: f32 = 0.6;
/// The front the air pushes on, from the mass (kg per m²), between a car's and a bus's (m²).
/// Without the air a bus rolling downhill without its brakes ran on to any speed. *tuned*
pub const MASS_PER_FRONT_AREA: f32 = 2200.0;
pub const FRONT_AREA_MIN: f32 = 2.0;
pub const FRONT_AREA_MAX: f32 = 8.5;
/// The frame OMSI's per-frame damping of the body's pitch and roll is measured in (see
/// `RigidBus::step`): a thirtieth of a second, the rate its options.cfg caps OMSI at. *OMSI*
pub const OMSI_FRAME: f32 = 1.0 / 30.0;
/// OMSI damps the body's pitch and roll by sin(x)/x a frame, with x this many times the
/// body's frequency (`RigidBody::body_freq`) times the frame. *OMSI*
pub const BODY_DAMPING: f32 = 1.5;
/// The body is set back on its wheels when its up axis leans further than this (its z, the
/// cosine of 72.5°): the safety net against tipping over on bad ground. *tuned*
pub const TIP_OVER: f32 = 0.3;
/// The grip of a road (μ), the body's until the vehicle sets the road's own (`C-5`,
/// `RigidBody::set_road`). *tuned*
pub const DRY_GRIP: f32 = 0.85;

// Steering.

/// The range of the kinematic model's full lock (deg): a file's is held to it, and one
/// without a usable `[inv_min_turnradius]` gets the least, the old default. *fallback*
pub const LOCK_DEG_MIN: f32 = 10.0;
pub const LOCK_DEG_MAX: f32 = 60.0;

// The wheels and their suspension.

/// How far a wheel may hang below its unloaded position (m). *tuned*
pub const DROOP: f32 = 0.15;
/// The bump stop (m): the most a spring is pressed when its rate does not say
/// (`achse_maxforce` over it), and where a deflated air suspension rests. *tuned*
pub const BUMP: f32 = 0.24;
/// Where the kinematic model's parts (the AI's copies) stand their tyres across, as a share of
/// half `achse_maxwidth`, when `achse_minwidth` does not say (with it, halfway between the two
/// widths). *fallback*
pub const TRACK_SHARE: f32 = 0.85;
/// `achse_inertia_inv` where a `[newachse]` does not say (OMSI LoadFromFile: 0.002). *OMSI*
pub const DEFAULT_INERTIA_INV: f32 = 0.002;
/// The least static load a wheel of the kinematic model (the AI's copies) takes, as a share of
/// an even split of the weight, however far the centre of gravity lies from its axle. *tuned*
pub const MIN_LOAD_SHARE: f32 = 0.2;
/// How high over the model origin's plane OMSI 2's ground query looks from (m): a wheel
/// that finds nothing within its climb looks again from there. *OMSI*
pub const OMSI_PROBE_HEIGHT: f64 = 3.0;
/// The most a tyre carries in the push that takes it up a kerb, in loads its strut is
/// built for (`achse_maxforce`). *tuned*
pub const STEP_LOAD_MAX: f32 = 2.0;

// The tyres.

/// Below this speed (m/s) at the contact a tyre stands and its brake holds statically.
/// *tuned*
pub const STANDING: f32 = 0.15;
/// A gripping wheel starts to slip when what it has to pass on is more than this times what
/// the road takes. *tuned*
pub const SLIP_MARGIN: f32 = 1.02;
/// The body follows its wheels while its speed across is under the first (m/s) and its speed
/// along over the second: holding, the tyres then take no roll. Holding, more than the first
/// across at the `[rot_pnt_long]` line is a knock from outside, which lets the tyres go. *tuned*
pub const GRIPPED_ACROSS: f32 = 0.5;
pub const GRIPPED_ALONG: f32 = 1.0;
/// The tyres hold again once the sideways speed at every tyre is under this (m/s). *OMSI*
pub const REHOLD_SPEED: f32 = 0.1;
/// How far a tyre rolls before the side force it builds follows a change of its slip (m, the
/// relaxation length of a bus tyre): Project Depot Physics smooths the turning the tyres must
/// start or stop over the time this takes (`D-3`), so a steering key that sets the full bend
/// in one step does not ask an endless force of them. *tuned*
pub const RELAXATION_LENGTH: f32 = 0.6;
/// How far a tyre of a section with steerable axles may point off the centre of the turn (rad,
/// 5°) before it takes the road's whole grip across while it scrubs (`D-7`): below it, the
/// share it takes grows with the angle, as a tyre's side force grows with its slip angle. With
/// the whole grip at any angle (Coulomb), a tag axle a fraction of a degree off the centre at
/// a slight steer dragged the bus as hard as a locked one in a tight turn. *tuned* on V2 with
/// its tag axle steering (spec 004, T040): from 1° to 12° no value kicks the body as the
/// steering is turned slowly through it (the yaw's jerk stays under the rigid bus's at 3, 7 and
/// 12 m/s); at 3° and below a tag axle pulling away in a turn costs more drive than a rigid
/// one; at 5° it does not, and with the tag axle locked the bus needs 3.5 times the drive at
/// full lock (SC-006).
pub const SCRUB_FULL_ANGLE: f32 = 0.087_266_46;

// Project Depot Physics' tyre forces from slip (`D-8`, spec 007).

/// A tyre's cornering stiffness per radian is `(CORNERING_LINEAR − CORNERING_FALL · F) · F` for
/// its load `F` (N): it grows less than the load, and stays at its largest above
/// `CORNERING_LINEAR / (2 CORNERING_FALL)` (about 45.4 kN). Fitted through the two published
/// points of a 16.00R20 tyre (4743 N/degree at 23 kN, 6101 N/degree at 53 kN). *physics*
pub const CORNERING_LINEAR: f32 = 15.8;
pub const CORNERING_FALL: f32 = 1.74e-4;
/// An axle side whose contact band, `(achse_maxwidth − achse_minwidth) / 2`, is wider than this
/// (m) has twin tyres, which share its load: a single 385 mm tyre is narrower. *physics*
pub const TWIN_WIDTH: f32 = 0.40;
/// The share of its tyres' cornering stiffness an axle turned by the steering wheel keeps: the
/// steering's compliance (heavy vehicles lose 15 to 30 %). *tuned*
pub const STEER_COMPLIANCE: f32 = 0.8;
/// A tyre's longitudinal stiffness per unit slip, over its load: a common ratio for truck tyres.
/// *physics*
pub const LONGITUDINAL_PER_LOAD: f32 = 12.0;
/// The share of its peak grip a tyre keeps sliding fast (0.72 sliding against 0.80 measured on
/// a large tyre), and the sliding speed (m/s) over which it falls towards it. *physics*, *tuned*
pub const SLIDING_SHARE: f32 = 0.9;
pub const SLIDING_SPEED: f32 = 3.0;
/// The scale on the road's grip that makes a fully sliding tyre pass `μ · F_z`, the force a
/// sliding tyre passes in `C-7`: `1 / SLIDING_SHARE`. *tuned*
pub const PEAK_SCALE: f32 = 1.0 / SLIDING_SHARE;
/// A tyre passing this share of the road's grip or more slides (`D-8`): its force hardly grows
/// with its slip any more. A body holds over the handover band while none of its tyres slides.
/// *tuned*
pub const SLIDING_GRIP: f32 = 0.95;
/// The distance (m) a tyre rolls while its slip angle follows a change (1.22 to 1.57 m measured
/// on a large tyre). *physics*
pub const TYRE_RELAXATION: f32 = 1.2;
/// The body's forward speeds (m/s) between which the tyre forces of `D-8` take over from `C-7`
/// and `D-3`: only the old rules under the low one, only `D-8` over the high one. *tuned*
pub const HANDOVER_LOW: f32 = 1.0;
pub const HANDOVER_HIGH: f32 = 3.0;
/// The least speed (m/s) a tyre's slips are measured against, so that they stay finite at a
/// standstill (where the handover gives `D-8` no weight anyway). *tuned*
pub const SLIP_SPEED_MIN: f32 = 1.0;
/// The tread speed (m/s) over which a wheel's spin step measures how its tyre's force along
/// grows with the spin (`D-8`). *tuned*
pub const SLOPE_STEP: f32 = 1e-3;
/// The least wheel radius (m) a wheel's turning divides by: a guard for a file without one.
/// *fallback*
pub const WHEEL_RADIUS_MIN: f32 = 0.05;

// The ground under a tyre.

/// Tyre samples along the envelope's length (see [`tyre_line`]). *tuned*
///
/// [`tyre_line`]: super::ground::tyre_line
pub const TYRE_SAMPLES: usize = 13;
/// Samples taken: the lattice they stand on covers the envelope with one more to spare, and
/// two more beyond each end tell the edges near the ends from the grade.
pub const LATTICE: usize = TYRE_SAMPLES + 5;
/// How far the tyre reaches for the ground ahead and behind, in radii. A pneumatic tyre
/// wraps round an edge and climbs it over about twice the length a rigid disc would: a
/// 15 cm kerb then costs about half the wheel load in push, not all of it, and a lowered
/// kerb of 3 cm is a nudge instead of the wall a rigid disc makes of it. *tuned*
pub const ENVELOPE: f32 = 2.0;
/// How far (m) the rise between two samples may depart from the rises beside it before it
/// is an edge rather than the road's own grade or curve. *tuned*
pub const EDGE: f64 = 0.01;
/// Halvings that place an edge between two samples (to a 64th of their spacing) and a face
/// the tyre cannot climb (to a 128th of the bracket). *tuned*
pub const EDGE_HALVINGS: usize = 6;
pub const FACE_HALVINGS: usize = 7;
/// The highest step a tyre climbs, in radii over the ground it stands on; anything higher
/// is a wall. A step of the full radius would only give way to an infinite push (and the
/// hub and 5 cm, climbed before, took a bus over a 0.52 m step from 10 km/h). Up to 0.8 the
/// steepest slope the envelope meets (2.4) is still one the push takes in full (see
/// `step`), so a climb costs exactly the lift; and it keeps the stock maps' 30 cm gaps
/// between a side road and its junction something a bus drives over. *tuned*
pub const CLIMB: f32 = 0.8;
/// Right after `place`, which knows no ground, and when nothing lower is found, a tyre takes
/// the ground up to this far (m) over its hub: a body set down a little too low is lifted.
/// *tuned*
pub const HUB_REACH: f64 = 0.05;
/// Half the width of a tyre, in radii (a 275 mm bus tyre on a 0.47 m radius). *physics*
pub const HALF_WIDTH: f32 = 0.3;

// Walls and crashes.

/// How far beside the tyre (in half widths from the hub) a face is looked for. *tuned*
pub const SIDE_REACH: f32 = 2.0;
/// How far (m) either side of a face's first point its direction is measured. *tuned*
pub const FACE_SPAN: f32 = 0.2;
/// A face this far above the axle next to the tyre is a wall, not something far overhead.
/// *tuned*
pub const WALL_HEIGHT: f64 = 1.5;
/// A face is kept while the hub is less than this many radii from it, and while the ground
/// this far (m) behind its line is still the face and this far before it still clear.
/// *tuned*
pub const WALL_KEEP: f32 = 2.5;
pub const WALL_BEHIND: f64 = 0.05;
pub const WALL_BEFORE: f64 = 0.03;
/// A face kept already answers a direction when its normal points back along it by more
/// than this (the cosine of 60°). *tuned*
pub const WALL_FACING: f32 = 0.5;
/// A face whose normal points back along the line that found it by less than this is
/// grazed, not met: it pushes straight back along the line. *tuned*
pub const WALL_GRAZE: f32 = 0.1;
/// Stiffness (N/m) and damping (N s/m) of a tyre pressed into a wall it cannot climb.
/// *tuned*
pub const WALL_K: f32 = 1.5e6;
pub const WALL_C: f32 = 6.0e4;
/// Share of the closing speed an obstacle gives back, and the sliding friction along it.
/// *tuned*
pub const RESTITUTION: f32 = 0.2;
pub const SCRAPE_FRICTION: f32 = 0.4;
/// A blow gives some of the speed back only above this closing speed (m/s); a gentle push
/// is dead. *tuned*
pub const BOUNCE_SPEED: f32 = 1.0;
/// Below this closing speed (m/s) a touch is a push, not a crash. *tuned*
pub const CRASH_SPEED: f32 = 0.4;
/// How far (m) clear of an obstacle the body is put. *tuned*
pub const CLEARANCE: f32 = 0.001;
/// An obstacle the body overlaps by more than this (m), plus what it and its ends (this far
/// from its middle, m) could have moved in this many frames, is one it has been standing in
/// all along (spawned in a depot hall's box): it never pushes. *tuned*
pub const INSIDE_DEPTH: f64 = 0.5;
pub const INSIDE_REACH: f64 = 6.0;
pub const INSIDE_FRAMES: f64 = 2.0;

// The AI traffic and the kinematic model. (They stay as they are while the AI's physics is
// paused: see `crate::ai`.)

/// How fast an AI driver turns the front wheels (deg/s): a vehicle over `AI_HEAVY_MASS` (kg)
/// the slower rate. *tuned*
pub(crate) const AI_STEER_RATE_HEAVY: f32 = 25.0;
pub(crate) const AI_STEER_RATE: f32 = 40.0;
pub(crate) const AI_HEAVY_MASS: f32 = 6000.0;
/// The longest frame the kinematic model steps (s): a longer one is cut to it. *tuned*
pub(crate) const KINEMATIC_DT_MAX: f32 = 0.1;

/// The values the player's physics once gave a `.bus` file that leaves one out or gives one
/// out of range. The player's vehicle now reads its file as OMSI does (`spec`); these are kept,
/// unused, behind the `model-fallbacks` feature until the physics is validated in game, and
/// then deleted.
#[cfg(feature = "model-fallbacks")]
#[allow(dead_code)]
pub(in crate::physics) mod fallbacks {
    /// The axle's spring (kN/m), damper (kN s/m) and the load its strut is built for (kN) when
    /// `achse_feder`, `achse_daempfer` or `achse_maxforce` is missing or zero. *fallback*
    pub const DEFAULT_SPRING: f32 = 150.0;
    pub const DEFAULT_DAMPER: f32 = 12.0;
    pub const DEFAULT_MAX_FORCE: f32 = 200.0;
    /// Rolling resistance as a share of the weight when `[rollwiderstand]` gives none.
    /// *physics* (a bus tyre on asphalt), *fallback*
    pub const ROLLING_COEFFICIENT: f32 = 0.008;
    /// Height (m) of the centre of gravity when `[schwerpunkt]` gives none (the `[cog]`'s
    /// height first). *fallback*
    pub const DEFAULT_COG_HEIGHT: f32 = 1.0;
}

/// `D-9`: the damping of a pusher's joint against its bending rate (N m s/rad), the hydraulic
/// damper at a pusher's turntable. *tuned*
pub const JOINT_DAMPING: f32 = 250_000.0;
/// `D-9`: the speeds (m/s) between which the joint's damper grows from nothing to
/// `JOINT_DAMPING` (20 and 40 km/h): a manoeuvring bus bends freely. *tuned*
pub const JOINT_DAMPING_SPEEDS: (f32, f32) = (5.56, 11.1);
/// `D-9`: the most the joint's damper adds against bending further once the bend passes the
/// one the track asks for (N m s/rad): the damper's hardening against jackknifing. *tuned*
pub const JOINT_BLOCK_DAMPING: f32 = 10_000_000.0;
/// `D-9`: how far (rad) the bend may pass the one the track asks for before the damper hardens
/// (3 degrees), and over how much more (rad) it hardens fully (5 degrees). *tuned*
pub const JOINT_BLOCK_MARGIN: f32 = 3.0_f32.to_radians();
pub const JOINT_BLOCK_RAMP: f32 = 5.0_f32.to_radians();

// Project Depot Physics' unsprung axles on tyre springs (`D-10`, spec 008).

/// A tyre's vertical stiffness (N/m): a single bus tyre and a pair of twin tyres (the means of the
/// loading and unloading rates measured on a 385/65 R22.5 and a pair of 315/80 R22.5, Magweba
/// 2019). *physics*
pub const TYRE_K_SINGLE: f32 = 1.7e6;
pub const TYRE_K_TWIN: f32 = 2.3e6;
/// A tyre's damping as a share of the critical damping of its side's mass on it (Cebon 1999:
/// small for a radial tyre). *estimate*
pub const TYRE_ZETA: f32 = 0.05;
/// The unsprung mass (kg) of a typical axle of each kind and the rated load (kg) it is typical
/// for: a driven axle, a steered one, a free one with twin tyres and one with single tyres (the
/// maintainer's calculator: wheels, tyres, hubs, brakes, beam, half the springs and dampers). An
/// axle's own is scaled by its rated load within `UNSPRUNG_SCALE`. *estimate*
pub const UNSPRUNG_DRIVEN: (f32, f32) = (1800.0, 11500.0);
pub const UNSPRUNG_STEERED: (f32, f32) = (800.0, 7500.0);
pub const UNSPRUNG_FREE_TWIN: (f32, f32) = (1500.0, 10000.0);
pub const UNSPRUNG_FREE_SINGLE: (f32, f32) = (900.0, 7500.0);
pub const UNSPRUNG_SCALE: (f32, f32) = (0.6, 1.4);
/// The range (kg) an axle's unsprung mass is kept in (reported when it is not). *fallback*
pub const UNSPRUNG_MIN: f32 = 200.0;
pub const UNSPRUNG_MAX: f32 = 2500.0;
/// The most of a body's mass its axles may take; a body lighter than its axles keeps the rest
/// sprung. *fallback*
pub const UNSPRUNG_BODY_MAX_SHARE: f32 = 0.9;
/// The least share of the file's pitch and roll inertia the sprung body keeps when the axles'
/// share is taken out. *fallback*
pub const INERTIA_FLOOR_SHARE: f32 = 0.3;
/// The design travel (m) an air or mixed side stands at with its nominal pressure when the file
/// has no `[depot_design_travel]`: the sag of a 1.45 Hz spring under `C-3`, as a bus tuned for
/// OMSI stood. *reference look*
pub const DESIGN_TRAVEL_REF: f32 = 0.118;
/// The leaves' friction at breakaway as a share of the side's strut load at rest, and the travel
/// (m) over which it turns round (Fancher et al., SAE 800905, 1980; Hryciów et al. 2018). The
/// values are a bus's few-leaf (parabolic) pack: with a multi-leaf lorry pack's 0.10 over 2 mm the
/// leaves stuck through a bus's whole pitch and roll, which ran at about twice the springs' own
/// frequency and stopped in one swing. *estimate*
pub const LEAF_FRICTION_SHARE: f32 = 0.05;
pub const LEAF_BETA: f32 = 0.010;
/// The steel spring's share of the load of a mixed side at rest without `achse_steel_share`.
/// *estimate*
pub const MIXED_STEEL_SHARE: f32 = 0.5;

// Project Depot Physics' beam axles (`D-11`, spec 010).

/// The least spring track (m) an axle's `achse_spring_track` is kept at (up to its tyre track).
/// *fallback*
pub const SPRING_TRACK_MIN: f32 = 0.3;
/// How far (m) under `[cog]` an axle's `achse_roll_centre` is kept at most (from the road up).
/// *fallback*
pub const ROLL_CENTRE_BELOW_COG: f32 = 0.1;
/// The stiffest anti-roll bar (N m/rad) an axle's `achse_antiroll` is kept at. *fallback*
pub const ANTIROLL_MAX: f32 = 1.0e7;
/// The range an axle's `achse_rebound_share` is kept in. *fallback*
pub const REBOUND_SHARE: (f32, f32) = (0.5, 0.95);

// The defaults of an axle without its `D-11` entries (spec 010 research R-4 to R-7, revised by the
// phase 3 checks: with the springs alone at their track and the first bars, a leaf V1 rolled
// 10°/g and an air one 9°/g, above the 3 to 8°/g of a real bus). *estimated*

/// A steel spring's track (m): the steered axle's and the others' (the generic steer and drive
/// suspension track widths of the Main Roads WA SRT Calculator).
pub const STEEL_SPRING_TRACK: (f32, f32) = (0.80, 0.97);
/// How far inboard (m) of the tyre track air bellows stand: by a tyre's width and, behind twin
/// tyres, by their pair's (a bellows between the frame and the inner tyre).
pub const AIR_SPRING_INSET: (f32, f32) = (0.75, 0.80);
/// How far over the hub (m) the roll centre of an axle other than the steered one stands (its
/// links or V-rod over the axle; the steered axle's at the hub).
pub const ROLL_CENTRE_OVER_HUB: f32 = 0.20;
/// The anti-roll bar as a share of the axle's springs' own roll stiffness, steel and air: the
/// steered axle, a driven one, another rigid one (a steerable axle has none). Set so that a 4x2
/// and a 6x2 bus with calculator springs roll about 5°/g.
pub const STEEL_BAR: (f32, f32, f32) = (3.0, 2.0, 2.0);
pub const AIR_BAR: (f32, f32, f32) = (2.4, 1.8, 1.0);
/// The share of the damping in rebound (Dixon: rebound 2 to 3 times bump).
pub const REBOUND_SHARE_DEFAULT: f32 = 0.75;
