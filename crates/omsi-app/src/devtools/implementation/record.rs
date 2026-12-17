//! Starting, writing and ending the run record of a game in developer mode.

use super::super::domain::inspect::{Sample, Target};
use super::super::domain::markers::{Marker, MarkerInput, MarkerKind, MarkerSettings, MarkerWatch};
use super::super::domain::physics::PhysicsReading;
use super::super::domain::record::{
    physics_snapshot, sim_ms, snapshot, RecordAt, RecordOut, Recording,
};
use super::super::interface::output::{start_record_in, RunRecord};
use omsi_devtools_proto::{
    Command, Event, EventKind, Hello, Snapshot, ToLauncher, PROTOCOL_VERSION,
};
use std::path::Path;

/// The run record package's writer is where a record's lines go, whatever it writes to.
impl<W: std::io::Write> RecordOut for RunRecord<W> {
    fn message(&mut self, message: &ToLauncher) -> std::io::Result<()> {
        RunRecord::message(self, message)
    }

    fn object(&mut self, frame: u64, name: &str) -> std::io::Result<()> {
        RunRecord::object(self, frame, name)
    }

    fn marker(&mut self, frame: u64, sim_s: f64, kind: &str, note: &str) -> std::io::Result<()> {
        RunRecord::marker(self, frame, sim_s, kind, note)
    }

    fn changed_before(&mut self, frame: u64, commands: u64) -> std::io::Result<()> {
        RunRecord::changed_before(self, frame, commands)
    }

    fn commands(&self) -> u64 {
        RunRecord::commands(self)
    }

    fn truncated(&self) -> bool {
        RunRecord::truncated(self)
    }

    fn finish(self: Box<Self>) -> std::io::Result<()> {
        RunRecord::finish(*self).map(|_| ())
    }
}

impl Recording {
    /// Start a record in the folder `dir` (the one `game.log` is in), of the game build
    /// `build`. The oldest records there go so that five are kept with this one.
    pub fn start(dir: &Path, build: &str) -> std::io::Result<Recording> {
        let hello = Hello {
            protocol: PROTOCOL_VERSION,
            build: build.to_string(),
        };
        let (record, path) = start_record_in(dir, &hello, std::time::SystemTime::now())?;
        Ok(Recording {
            record: Box::new(record),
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

    /// Write the reading `sample` of the object at `at`, with the vehicle's `physics` when
    /// it was read for this snapshot ([`Recording::physics_due`]): the object's line when it
    /// is another one than before (only then is
    /// `at.label` called), with every value of it; otherwise what changed.
    pub fn write(
        &mut self,
        at: RecordAt,
        sample: &Sample,
        physics: Option<&PhysicsReading>,
    ) -> std::io::Result<()> {
        self.name(at.target, at.label, at.frame)?;
        let first = !std::mem::replace(&mut self.whole, true);
        let mut snap = snapshot(sample, at.frame, at.sim_s, first);
        if let Some(physics) = physics {
            snap.physics = Some(physics_snapshot(physics));
            self.physics_at = Some(sim_ms(at.sim_s));
        }
        self.record.message(&ToLauncher::Snapshot(snap))
    }

    /// Whether the next reading written of `target` begins with the object's line.
    pub fn names_next(&self, target: Target) -> bool {
        self.target != Some(target)
    }

    /// Write the triggers of the object at `at` that ran, as the game took them at the
    /// start of its frame, each with the macros its block ran: an event line each, in order
    /// (a trigger, then its macros), after the object's line when it is another one than
    /// before (only then is `at.label` called).
    pub fn triggers<'a, M: IntoIterator<Item = &'a str>>(
        &mut self,
        at: RecordAt,
        ran: impl IntoIterator<Item = (&'a str, M)>,
    ) -> std::io::Result<()> {
        let frame = at.frame;
        let event = |kind, name: &str| Event {
            frame,
            kind,
            name: name.to_string(),
        };
        let events: Vec<Event> = ran
            .into_iter()
            .flat_map(|(name, macros)| {
                std::iter::once(event(EventKind::Trigger, name))
                    .chain(macros.into_iter().map(|m| event(EventKind::Macro, m)))
            })
            .collect();
        if events.is_empty() {
            return Ok(());
        }
        self.name(at.target, at.label, frame)?;
        self.record.message(&ToLauncher::Snapshot(Snapshot {
            frame,
            sim_time_s: at.sim_s,
            vars: Vec::new(),
            events,
            physics: None,
        }))
    }

    /// Watch the reading `input` of the object at `at` after its frame, and write a `mark`
    /// line for each marker that `settings` asks for and it brings. Which markers were
    /// written.
    pub fn watch(
        &mut self,
        at: RecordAt,
        input: &MarkerInput<'_>,
        settings: &MarkerSettings,
    ) -> std::io::Result<Vec<Marker>> {
        // (the watch of another object starts afresh: its first reading marks nothing)
        if self.watched != Some(at.target) {
            self.watch = MarkerWatch::default();
            self.watched = Some(at.target);
        }
        let found = self.watch.step(input, settings);
        for marker in &found {
            self.mark(at, marker)?;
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

    /// Write a marker by hand of the object at `at`, numbered after those of this record
    /// before it. The marker written.
    pub fn mark_by_hand(&mut self, at: RecordAt) -> std::io::Result<Marker> {
        let marker = Marker {
            kind: MarkerKind::Manual,
            note: format!("#{}", self.by_hand + 1),
        };
        self.mark(at, &marker)?;
        self.by_hand += 1;
        Ok(marker)
    }

    /// Write the marker `marker` of the object at `at`: after the object's line when it is
    /// another one than before.
    pub fn mark(&mut self, at: RecordAt, marker: &Marker) -> std::io::Result<()> {
        self.name(at.target, at.label, at.frame)?;
        self.record
            .marker(at.frame, at.sim_s, marker.kind.code(), &marker.note)
    }

    /// The object's line, when the lines that follow are of another object than before.
    fn name(
        &mut self,
        target: Target,
        label: impl FnOnce() -> String,
        frame: u64,
    ) -> std::io::Result<()> {
        if self.names_next(target) {
            self.record.object(frame, &label())?;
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
        self.name(target, || label.to_string(), frame)?;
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
        self.record.finish()
    }
}
