//! The tools' side of the game's frame.

use super::super::domain::tools::{Availability, DevFrame, DevTools};
use super::super::interface::output::{App, Backend};

impl DevTools {
    /// The tools of a game started with (`dev`) or without the developer mode's parameter,
    /// its window drawn by `backend`; the log says when the mode is on and what it gives.
    pub(crate) fn start(dev: bool, backend: Backend) -> Option<DevTools> {
        let availability = Availability::of(dev, backend == Backend::D3d9);
        match availability {
            Availability::Off => {}
            Availability::NotInVanilla => log::warn!(
                "developer mode: its tools are not drawn in Vanilla (DirectX 9); choose Vanilla+ to use them"
            ),
            Availability::On => log::info!("developer mode: on for this run"),
        }
        DevTools::for_run(availability)
    }
}

impl App {
    /// What the overlay draws of the developer tools this frame (none in a game that was
    /// not started in developer mode).
    pub(crate) fn dev_frame(&self) -> Option<DevFrame> {
        self.devtools.as_ref().map(DevTools::frame)
    }
}
