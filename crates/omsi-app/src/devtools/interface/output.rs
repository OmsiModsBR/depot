//! What the developer tools take from the rest of the game: the game itself (their
//! `impl App` parts) and the
//! interface's scale, its place in the window and its window input.

pub(in crate::devtools) use crate::core::app::App;
pub(in crate::devtools) use crate::core::applog::profile_window;
pub(in crate::devtools) use crate::core::startup::BUILD;
pub(in crate::devtools) use crate::gameplay::domain::traffic::Traffic;
/// (whether a vehicle's passenger doors are open, as the passengers see them)
pub(in crate::devtools) use crate::gameplay::schedule::PlayerDuty;
pub(in crate::devtools) use crate::output::Backend;
pub(in crate::devtools) use crate::ui::domain::menu::{scale_for, Area};
pub(in crate::devtools) use crate::ui::WinInput;
pub(in crate::devtools) use crate::world::domain::scene::ScriptedObject;

/// The folder the run records go to: the one the game's log is in.
pub(in crate::devtools) fn records_dir() -> Option<std::path::PathBuf> {
    omsi_cfg::paths::data_dir()
}
