//! Starting, writing and ending the run record of a game in developer mode.

use super::super::domain::inspect::{Sample, Target};
use super::super::domain::markers::{Marker, MarkerInput, MarkerKind, MarkerSettings, MarkerWatch};
use super::super::domain::physics::PhysicsReading;
use super::super::domain::record::{physics_snapshot, snapshot, Recording};
use omsi_devtools_proto::{
    Command, Event, EventKind, Hello, Snapshot, ToLauncher, PROTOCOL_VERSION,
};
use std::path::Path;

impl Recording {
    /// Start a record in the folder `dir` (the one `game.log` is in), of the game build
    /// `build`. The oldest records there go so that five are kept with this one.
    pub fn start(dir: &Path, build: &str) -> std::io::Result<Recording> {
        let hello = Hello {
            protocol: PROTOCOL_VERSION,
            build: build.to_string(),
        };
        let (record, path) =
            omsi_devtools_record::start_in(dir, &hello, std::time::SystemTime::now())?;
        Ok(Recording {
            record,
            path,
            target: None,
            whole: false,
            physics_at: None,
            watch: MarkerWatch::default(),
            watched: None,
            watched_vehicle: None,
            by_hand: 0,
        })
    }

    /// Write the reading `sample` of the object `target` (shown as `label`), taken at `now`
    /// in the frame `frame`, `sim_s` seconds into the simulation, with the vehicle's
    /// `physics` when it was read for this snapshot ([`Recording::physics_due`]): the
    /// object's line when it is another one than before, with every value of it; otherwise
    /// what changed.
    #[allow(clippy::too_many_arguments)]
    pub fn write(
        &mut self,
        target: Target,
        label: &str,
        sample: &Sample,
        physics: Option<&PhysicsReading>,
        frame: u64,
        sim_s: f64,
        now: f64,
    ) -> std::io::Result<()> {
        self.name(target, label, frame)?;
        let first = !std::mem::replace(&mut self.whole, true);
        let mut snap = snapshot(sample, frame, sim_s, now, first);
        if let Some(physics) = physics {
            snap.physics = Some(physics_snapshot(physics));
            self.physics_at = Some(sim_s);
        }
        self.record.message(&ToLauncher::Snapshot(snap))
    }

    /// Write the triggers of the object `target` (shown as `label`) that ran, as the game
    /// took them at the start of the frame `frame`, `sim_s` seconds into the simulation: an
    /// event line each, after the object's line when it is another one than before.
    pub fn triggers(
        &mut self,
        target: Target,
        label: &str,
        frame: u64,
        sim_s: f64,
        ran: &[String],
    ) -> std::io::Result<()> {
        if ran.is_empty() {
            return Ok(());
        }
        self.name(target, label, frame)?;
        self.record.message(&ToLauncher::Snapshot(Snapshot {
            frame,
            sim_time_s: sim_s,
            vars: Vec::new(),
            events: ran
                .iter()
                .map(|name| Event {
                    frame,
                    kind: EventKind::Trigger,
                    name: name.clone(),
                })
                .collect(),
            physics: None,
        }))
    }

    /// Watch the reading `input` of the object `target` (shown as `label`) after the frame
    /// `frame`, `sim_s` seconds into the simulation, and write a `mark` line for each
    /// marker that `settings` asks for and it brings. Which markers were written.
    #[allow(clippy::too_many_arguments)]
    pub fn watch(
        &mut self,
        target: Target,
        label: &str,
        input: &MarkerInput,
        settings: &MarkerSettings,
        frame: u64,
        sim_s: f64,
    ) -> std::io::Result<Vec<Marker>> {
        // (the watch of another object starts afresh: its first reading marks nothing)
        if self.watched != Some(target) {
            self.watch = MarkerWatch::default();
            self.watched = Some(target);
        }
        let found = self.watch.step(input, settings);
        for marker in &found {
            self.mark(target, label, frame, sim_s, marker)?;
        }
        Ok(found)
    }

    /// The player's vehicle is now the one numbered `uid` (none: there is none). Another one
    /// than the watch was of starts the watch afresh, as another object does: switching to
    /// another vehicle of the same type keeps the same object and the same variables.
    pub fn player_vehicle_is(&mut self, uid: Option<u64>) {
        if self.watched_vehicle != uid {
            if self.watched == Some(Target::Player) {
                self.watched = None;
            }
            self.watched_vehicle = uid;
        }
    }

    /// Write a marker by hand of the object `target` (shown as `label`) at the frame `frame`,
    /// `sim_s` seconds into the simulation, numbered after those of this record before it.
    /// The marker written.
    pub fn mark_by_hand(
        &mut self,
        target: Target,
        label: &str,
        frame: u64,
        sim_s: f64,
    ) -> std::io::Result<Marker> {
        let marker = Marker {
            kind: MarkerKind::Manual,
            note: format!("#{}", self.by_hand + 1),
        };
        self.mark(target, label, frame, sim_s, &marker)?;
        self.by_hand += 1;
        Ok(marker)
    }

    /// Write the marker `marker` of the object `target` (shown as `label`) at the frame
    /// `frame`, `sim_s` seconds into the simulation: after the object's line when it is
    /// another one than before.
    pub fn mark(
        &mut self,
        target: Target,
        label: &str,
        frame: u64,
        sim_s: f64,
        marker: &Marker,
    ) -> std::io::Result<()> {
        self.name(target, label, frame)?;
        self.record
            .marker(frame, sim_s, marker.kind.code(), &marker.note)
    }

    /// The object's line, when the lines that follow are of another object than before.
    fn name(&mut self, target: Target, label: &str, frame: u64) -> std::io::Result<()> {
        if self.target != Some(target) {
            self.record.object(frame, label)?;
            self.target = Some(target);
            self.whole = false;
            self.physics_at = None;
        }
        Ok(())
    }

    /// Write the command the game applied to `target` (shown as `label`) at the start of
    /// the frame `frame`. A record with such a line is of a run that was changed.
    pub fn command(
        &mut self,
        target: Target,
        label: &str,
        frame: u64,
        command: &Command,
    ) -> std::io::Result<()> {
        self.name(target, label, frame)?;
        // (the next snapshot holds every value: one changed while the game stands still
        // would otherwise be in no snapshot)
        self.whole = false;
        self.record.message(&ToLauncher::Applied {
            frame,
            command: command.clone(),
        })
    }

    /// Mark the record as one of a run that `commands` commands had changed by the frame
    /// `frame`, before the record began.
    pub fn changed_before(&mut self, frame: u64, commands: u64) -> std::io::Result<()> {
        self.record.changed_before(frame, commands)
    }

    /// How many applied commands the record holds.
    pub fn commands(&self) -> u64 {
        self.record.commands()
    }

    /// The lines that follow are of another object although the inspector's choice is the
    /// same (the player's vehicle is another one now): it gets its line, and its values
    /// are written whole.
    pub fn another_object(&mut self) {
        self.target = None;
        self.physics_at = None;
        self.watched = None;
    }

    /// A reading was taken and not written (the game stands still): what changed in it
    /// would be in no snapshot, so the next one holds every value.
    pub fn stood_still(&mut self) {
        self.whole = false;
    }

    /// Whether the record reached its size limit: it takes no more lines.
    pub fn full(&self) -> bool {
        self.record.truncated()
    }

    /// End the record: what is still in memory goes to the file.
    pub fn end(self) -> std::io::Result<()> {
        self.record.finish().map(|_| ())
    }
}
