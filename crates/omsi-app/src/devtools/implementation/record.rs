//! Starting, writing and ending the run record of a game in developer mode.

use super::super::domain::inspect::{Sample, Target};
use super::super::domain::record::{snapshot, Recording};
use omsi_devtools_proto::{Hello, ToLauncher, PROTOCOL_VERSION};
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
        })
    }

    /// Write the reading `sample` of the object `target` (shown as `label`), taken at `now`
    /// in the frame `frame`, `sim_s` seconds into the simulation: the object's line when it
    /// is another one than before, with every value of it; otherwise what changed.
    pub fn write(
        &mut self,
        target: Target,
        label: &str,
        sample: &Sample,
        frame: u64,
        sim_s: f64,
        now: f64,
    ) -> std::io::Result<()> {
        let first = self.target != Some(target);
        if first {
            self.record.object(frame, label)?;
            self.target = Some(target);
        }
        self.record.message(&ToLauncher::Snapshot(snapshot(
            sample, frame, sim_s, now, first,
        )))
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
