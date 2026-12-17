//! What the developer tools take from the rest of the game: the game itself (their
//! `impl App` parts) and the
//! interface's scale, its place in the window and its window input.

pub(in crate::devtools) use crate::core::app::App;
pub(in crate::devtools) use crate::core::applog::profile_window;
pub(in crate::devtools) use crate::core::startup::BUILD;
pub(in crate::devtools) use crate::gameplay::humans::BusId;
pub(in crate::devtools) use crate::gameplay::player::driver_camera_choice;
/// (whether a vehicle's passenger doors are open, as the passengers see them)
pub(in crate::devtools) use crate::gameplay::schedule::PlayerDuty;
pub(in crate::devtools) use crate::gameplay::traffic::Traffic;
pub(in crate::devtools) use crate::output::Backend;
pub(in crate::devtools) use crate::ui::domain::menu::{scale_for, Area};
pub(in crate::devtools) use crate::ui::WinInput;
pub(in crate::devtools) use crate::world::scene::ScriptedObject;
pub(in crate::devtools) use omsi_sim::physics::Engine;

/// The folder the run records go to: the one the game's log is in.
pub(in crate::devtools) fn records_dir() -> Option<std::path::PathBuf> {
    omsi_cfg::paths::data_dir()
}

/// Where copies of the vehicle files the tools write are kept, one folder per vehicle:
/// `~/.depot/backups/vehicles`, never the vehicles' own folders.
pub(in crate::devtools) fn vehicle_backups_dir() -> Option<std::path::PathBuf> {
    omsi_cfg::paths::data_dir().map(|d| d.join("backups").join("vehicles"))
}

/// A copy's folder name for now, as the map editor's backups are named.
pub(in crate::devtools) fn backup_stamp() -> String {
    match omsi_launcher_lib::local_now() {
        Some((y, m, d, h, min)) => omsi_map::backup::stamp(y, m, d, h, min),
        None => "backup".into(),
    }
}

pub(in crate::devtools) use omsi_cfg::{write_atomic, CfgFile};

/// A sound configuration read from its file again, as the game reads one at load.
pub(in crate::devtools) fn read_sound_cfg(
    path: &std::path::Path,
) -> Result<omsi_vehicle::SoundCfg, omsi_cfg::CfgError> {
    omsi_vehicle::SoundCfg::load(path)
}

/// A sound file read again (none: not there, or not a sound the game can play).
pub(in crate::devtools) fn read_sound_clip(
    path: &std::path::Path,
) -> Option<std::sync::Arc<omsi_audio::Clip>> {
    omsi_audio::mixer::read_clip(path)
}
pub(in crate::devtools) use omsi_map::backup::writable;

/// Start a run record's file in the folder `dir`: the backend that names the file, keeps
/// the newest records and writes the lines.
pub(in crate::devtools) use omsi_devtools_record::start_in as start_record_in;
pub(in crate::devtools) use omsi_devtools_record::RunRecord;
