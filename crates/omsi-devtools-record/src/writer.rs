//! A record being written: the messages of one session as lines, up to the cap.

use crate::line::{
    changed_line, command_line, event_line, header_line, mark_line, object_line, snapshot_line,
    TRUNCATED_LINE,
};
use omsi_devtools_proto::{Hello, ToLauncher};
use std::io::{Result, Write};
use std::time::SystemTime;

/// The most a run record file holds: 50 MB.
pub const RECORD_CAP_BYTES: u64 = 50 * 1024 * 1024;

/// One session's record. The first line that does not fit is replaced by the truncated line,
/// whose room is always kept free, and every line after it is dropped: a dropped line is no
/// error, the tools go on.
pub struct RunRecord<W: Write> {
    out: W,
    cap: u64,
    written: u64,
    truncated: bool,
    commands: u64,
}

impl<W: Write> RunRecord<W> {
    /// Starts a record on `out`, at most `cap` bytes long, with its header line: the game's
    /// hello and the time the record started.
    pub fn start(out: W, cap: u64, game: &Hello, started: SystemTime) -> Result<Self> {
        let mut record = Self {
            out,
            cap,
            written: 0,
            truncated: false,
            commands: 0,
        };
        record.line(&header_line(game, started))?;
        Ok(record)
    }

    /// Records a message of the game: a snapshot as its line and a line for each of its
    /// events, an applied command as its line. A hello and a rejected command are no part
    /// of the record.
    pub fn message(&mut self, message: &ToLauncher) -> Result<()> {
        match message {
            ToLauncher::Snapshot(snapshot) => {
                if let Some(line) = snapshot_line(snapshot) {
                    self.line(&line)?;
                }
                for event in &snapshot.events {
                    self.line(&event_line(event))?;
                }
            }
            ToLauncher::Applied { frame, command } => {
                self.line(&command_line(*frame, command))?;
                if !self.truncated {
                    self.commands += 1;
                }
            }
            ToLauncher::Hello(_) | ToLauncher::Rejected { .. } => {}
        }
        Ok(())
    }

    /// Records which object the snapshots that follow are of, from the frame `frame` on:
    /// `name` is the object as the tools show it. Written when a record starts and whenever
    /// another object is chosen.
    pub fn object(&mut self, frame: u64, name: &str) -> Result<()> {
        self.line(&object_line(frame, name))
    }

    /// Records a marker of the kind `kind` (`hard_brake`, `manual`, ...) at the frame
    /// `frame`, `sim_s` seconds into the simulation, with its note.
    pub fn marker(&mut self, frame: u64, sim_s: f64, kind: &str, note: &str) -> Result<()> {
        self.line(&mark_line(frame, sim_s, kind, note))
    }

    /// Marks the record as one of a run the tool changed before it began: `commands` were
    /// applied by the frame `frame`. Such a record is of no 1:1 comparison run although it
    /// may hold no command's line.
    pub fn changed_before(&mut self, frame: u64, commands: u64) -> Result<()> {
        self.line(&changed_line(frame, commands))
    }

    /// How many applied commands the record holds. A record with any is of a run the tool
    /// changed, which is no 1:1 comparison run.
    pub fn commands(&self) -> u64 {
        self.commands
    }

    /// Whether the record reached its cap and ends with the truncated line.
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// The output, flushed (what a test reads back).
    pub fn finish(mut self) -> Result<W> {
        self.out.flush()?;
        Ok(self.out)
    }

    fn line(&mut self, line: &str) -> Result<()> {
        if self.truncated {
            return Ok(());
        }
        let after = self.written + line.len() as u64 + TRUNCATED_LINE.len() as u64;
        if after <= self.cap {
            self.out.write_all(line.as_bytes())?;
            self.written += line.len() as u64;
        } else {
            self.truncated = true;
            self.out.write_all(TRUNCATED_LINE.as_bytes())?;
            self.written += TRUNCATED_LINE.len() as u64;
        }
        Ok(())
    }
}
