//! What the developer tools take from the rest of the game: the game itself (their
//! `impl App` parts) and the
//! interface's scale, its place in the window and its window input.

pub(in crate::devtools) use crate::core::app::App;
pub(in crate::devtools) use crate::core::applog::profile_window;
pub(in crate::devtools) use crate::core::startup::BUILD;
/// (whether a vehicle's passenger doors are open, as the passengers see them)
pub(in crate::devtools) use crate::gameplay::schedule::PlayerDuty;
pub(in crate::devtools) use crate::gameplay::traffic::Traffic;
pub(in crate::devtools) use crate::ui::domain::menu::{scale_for, Area};
pub(in crate::devtools) use crate::ui::WinInput;
pub(in crate::devtools) use crate::world::scene::ScriptedObject;

/// The folder the run records go to: the one the game's log is in.
pub(in crate::devtools) fn records_dir() -> Option<std::path::PathBuf> {
    omsi_cfg::paths::data_dir()
}

/// Start a run record's file in the folder `dir`: the backend that names the file, keeps
/// the newest records and writes the lines.
pub(in crate::devtools) use omsi_devtools_record::start_in as start_record_in;
