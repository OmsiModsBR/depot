//! The Cargo page's side of the game's frame: the cabin's plan for the page, the weights taken
//! to the people's weighing (`Humans::set_sim_cargo`), and where the weights stand in the
//! picture.

use super::super::domain::cargo::{Plan, WorldFlag, CARGO_FLAGS_NAMED};
use super::super::domain::edit::command_text;
use super::super::domain::inspect::Target;
use super::super::domain::text::Title;
use super::super::interface::output::{App, BusId, Engine};
use glam::Vec2;

impl App {
    /// Once a frame, before the people are weighed: the weights follow the player's vehicle
    /// (another vehicle has none of them), the physics mode says whether they weigh, and a
    /// change reaches the people's weighing at once. Nothing in a game that was not started
    /// in developer mode.
    pub(crate) fn dev_cargo_sync(&mut self) {
        let Some(mut tools) = self.devtools.take() else {
            return;
        };
        let cabin = self
            .session
            .humans
            .as_ref()
            .and_then(|h| h.player_cabin().cloned());
        let uid = self
            .player
            .as_ref()
            .map(|p| p.uid)
            .filter(|_| cabin.is_some());
        let depot = self
            .player
            .as_ref()
            .and_then(|p| p.vehicle.rigid())
            .is_some_and(|rb| rb.engine() == Engine::Depot);
        let dropped = tools.cargo.vehicle_is(
            uid,
            || {
                let cabin = cabin.as_ref()?;
                // (where a person's mass is centred is the people's to say, as it is when
                // they weigh the passengers)
                let humans = self.session.humans.as_ref()?;
                Some(Plan::of(
                    cabin
                        .seats
                        .iter()
                        .map(|s| (s.pos, humans.weighed_at(s), s.seated)),
                    cabin.graph.points.iter().copied(),
                    cabin.parts.iter().skip(1).map(|p| p.joint_y).collect(),
                    humans.standing_weighed_height(),
                ))
            },
            depot,
        );
        if dropped {
            log::info!("developer mode: the weights went with the vehicle they were in");
        }
        if let Some(h) = self.session.humans.as_mut() {
            // (a game session made anew has people that were told no weights: they are told)
            if tools.cargo.take_changed() || !h.sim_cargo_told() {
                h.set_sim_cargo(&tools.cargo.points());
            }
        }
        // (the weights as they are from this frame on: one command in the count and in the
        // run record, as every other change of the run is)
        if let Some(command) = tools.cargo_settled() {
            let frame = u64::from(self.total_frames);
            let label = Title::player().to_string();
            log::info!(
                "developer mode: {label}: {} at frame {frame}",
                command_text(&command)
            );
            if let Some(recording) = tools.recording.as_mut() {
                if let Err(e) = recording.command(Target::Player, &label, frame, &command) {
                    log::warn!("developer mode: the cargo was not written to the run record: {e}");
                }
            }
        }
        self.devtools = Some(tools);
    }

    /// Where the weights stand in the picture now, for the overlay: a flag each over its place
    /// in the cabin, while the physics takes them.
    pub(crate) fn dev_cargo_flags(&self) -> Vec<WorldFlag> {
        let (Some(tools), Some(cam), Some(h), Some((size, _))) = (
            self.devtools.as_ref(),
            self.camera.as_ref(),
            self.session.humans.as_ref(),
            self.dev_units(),
        ) else {
            return Vec::new();
        };
        if !tools.cargo.usable() || size.y <= 0.0 {
            return Vec::new();
        }
        // (the shown weights are named when they are few, the chosen one always)
        let few = tools.cargo.marks().len() <= CARGO_FLAGS_NAMED;
        let vp = cam.view_proj(size.x / size.y, cam.position);
        let mut flags = Vec::new();
        for m in tools.cargo.marks() {
            let Some((world, _)) = h.cabin_world(BusId::Player, m.at) else {
                continue;
            };
            let clip = vp * (world - cam.position).as_vec3().extend(1.0);
            // (reversed depth: a point in front of the camera has a positive w)
            if clip.w <= 0.0 {
                continue;
            }
            let ndc = Vec2::new(clip.x, clip.y) / clip.w;
            if ndc.x.abs() > 1.1 || ndc.y.abs() > 1.1 {
                continue;
            }
            let chosen = tools.cargo.selected == Some(m.id);
            flags.push(WorldFlag {
                at: Vec2::new((ndc.x * 0.5 + 0.5) * size.x, (0.5 - ndc.y * 0.5) * size.y),
                kg: m.kg,
                chosen,
                named: few || chosen,
            });
        }
        flags
    }
}
