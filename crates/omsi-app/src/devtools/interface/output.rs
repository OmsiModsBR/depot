//! What the developer tools take from the rest of the game: the game itself (their
//! `impl App` parts) and the
//! interface's scale, its place in the window and its window input.

pub(in crate::devtools) use crate::core::app::App;
pub(in crate::devtools) use crate::core::startup::BUILD;
pub(in crate::devtools) use crate::output::Backend;
pub(in crate::devtools) use crate::ui::domain::menu::{scale_for, Area};
pub(in crate::devtools) use crate::ui::WinInput;
/// The renderer may time its passes when the Perf page asks (developer mode only).
pub(in crate::devtools) use omsi_render::allow_pass_timers;
/// The graphics card's own memory (MB) where the system tells it, for the Perf page.
pub(in crate::devtools) use omsi_render::ADAPTER_VRAM_MB;

/// The folder the run records go to: the one the game's log is in.
pub(in crate::devtools) fn records_dir() -> Option<std::path::PathBuf> {
    omsi_cfg::paths::data_dir()
}
