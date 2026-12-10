//! The player's vehicle's file values in the running game: read for the Physics page,
//! changed and put back at the start of a frame (the commands' one place), and written into
//! the file when Save is clicked, after a copy of the file is kept.

use super::super::domain::file_values::{changes, file_rows, FileBase, FileView};
use super::super::domain::inspect::Target;
use super::super::interface::output::App;
use omsi_vehicle::edit::{keys_in_file, physics_keys, rewrite, FileKey};
use omsi_vehicle::Vehicle;
use std::path::{Path, PathBuf};

/// What a backup's list says of the file it holds.
const MANIFEST: &str = "backup.txt";

/// The last folder and the file of `path`.
fn short_name(path: &Path) -> String {
    let file = path.file_name().map(|f| f.to_string_lossy().to_string());
    let folder = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|f| f.to_string_lossy().to_string());
    match (folder, file) {
        (Some(folder), Some(file)) => format!("{folder}/{file}"),
        (None, Some(file)) => file,
        _ => String::new(),
    }
}

/// Keep a copy of the vehicle file `path` as it is now, before it is written over: in
/// `store/<stamp>/` (a stamp of its own: a copy is never replaced), with a list that names
/// the file it is of. Nothing is put into the vehicle's folder, so a vehicle zipped up to be
/// shared carries no copies. The copy's path.
pub fn back_up(store: &Path, stamp: &str, path: &Path) -> std::io::Result<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("the file has no name"))?;
    let mut dir = store.join(stamp);
    let mut n = 2;
    while dir.exists() {
        dir = store.join(format!("{stamp}-{n}"));
        n += 1;
    }
    std::fs::create_dir_all(&dir)?;
    let copy = dir.join(name);
    std::fs::copy(path, &copy)?;
    std::fs::write(
        dir.join(MANIFEST),
        format!("copy\t{}\n", path.to_string_lossy()),
    )?;
    Ok(copy)
}

/// Where the copies of the files of the vehicle in `dir` go:
/// `~/.depot/backups/vehicles/<vehicle folder>`.
fn store_of(dir: &Path) -> Option<PathBuf> {
    let name = dir.file_name()?;
    Some(
        omsi_cfg::paths::data_dir()?
            .join("backups")
            .join("vehicles")
            .join(name),
    )
}

fn stamp_now() -> String {
    match omsi_launcher_lib::local_now() {
        Some((y, m, d, h, min)) => omsi_map::backup::stamp(y, m, d, h, min),
        None => "backup".into(),
    }
}

/// The Physics page's file values of a vehicle of definition `def`; `base` is the file as
/// it is on the disk, once a value was changed; `given`, the keys the file gives a line of
/// their own, when known (`omsi_vehicle::edit::keys_in_file`).
pub fn file_view(def: &Vehicle, base: Option<&FileBase>, given: Option<&[FileKey]>) -> FileView {
    let keys = physics_keys(def);
    let rows = file_rows(def, base, &keys, given);
    let changed = base.map_or(0, |b| changes(def, b, &keys).len());
    FileView::Rows {
        file: short_name(&def.path),
        rows,
        changed,
    }
}

/// Give the file value `key` of the vehicle `v` the numbers `values`, from now on: its type
/// takes a definition with them (every vehicle of the type), and its body is made again
/// from it where it stands. `base` keeps the file as it was before its first change.
/// Nothing changes when the key is none of the file's, the numbers none it takes, or the
/// body cannot be made again; the error says why.
pub fn set_file_value(
    v: &mut omsi_sim::VehicleInstance,
    key: &str,
    values: &[f32],
    base: &mut Option<FileBase>,
) -> Result<(), String> {
    let key = FileKey::parse(key).ok_or("no such file value")?;
    let before = (*v.ty.def).clone();
    let mut def = before.clone();
    key.set(&mut def, values)?;
    if base.as_ref().is_none_or(|b| b.path != before.path) {
        *base = Some(FileBase {
            path: before.path.clone(),
            def: before.clone(),
        });
    }
    v.ty.def.replace(def);
    if !v.refit_rigid_body() {
        v.ty.def.replace(before);
        return Err("the body could not be made again".into());
    }
    Ok(())
}

/// Put the file values of the vehicle `v` back as its file gives them (`base`).
pub fn revert_file_values(
    v: &mut omsi_sim::VehicleInstance,
    base: Option<&FileBase>,
) -> Result<(), String> {
    let base = base
        .filter(|b| b.path == v.ty.def.path)
        .ok_or("no value is changed")?;
    let before = (*v.ty.def).clone();
    v.ty.def.replace(base.def.clone());
    if !v.refit_rigid_body() {
        v.ty.def.replace(before);
        return Err("the body could not be made again".into());
    }
    Ok(())
}

/// Write into the file of `def` the values it has other numbers for than the file (`base`),
/// after a copy of the file is kept in `store` (at `stamp`). How many values were written,
/// and where the copy is. Nothing is written, and no copy kept, when the file cannot be
/// written as asked (`omsi_vehicle::edit::rewrite`).
pub fn write_file(
    def: &Vehicle,
    base: &FileBase,
    store: &Path,
    stamp: &str,
) -> Result<(usize, PathBuf), String> {
    if base.path != def.path {
        return Err("no value is changed".into());
    }
    let changed = changes(def, base, &physics_keys(def));
    if changed.is_empty() {
        return Err("no value is changed".into());
    }
    let path = &def.path;
    if !omsi_map::backup::writable(path) {
        return Err("the file cannot be written (read only, or in an archive)".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let written = rewrite(path, &bytes, &base.def, &changed).map_err(|e| e.to_string())?;
    let copy = back_up(store, stamp, path).map_err(|e| e.to_string())?;
    omsi_cfg::write_atomic(path, &written).map_err(|e| e.to_string())?;
    Ok((changed.len(), copy))
}

impl App {
    /// The Physics page's file values of `target`: the player's vehicle's only. `given`
    /// keeps which of its file's keys have a line of their own in the file, read from the
    /// file once for each file.
    pub(in crate::devtools) fn dev_file_view(
        &self,
        target: Target,
        base: Option<&FileBase>,
        given: &mut Option<(PathBuf, Vec<FileKey>)>,
    ) -> FileView {
        if target != Target::Player {
            return FileView::NotPlayers;
        }
        let Some(p) = self.player.as_ref() else {
            return FileView::NoVehicle;
        };
        let def = &p.vehicle.ty.def;
        if given.as_ref().is_none_or(|(path, _)| *path != def.path) {
            // (a file that cannot be read: every value counts as given; a save says why not)
            let keys = omsi_cfg::CfgFile::read(&def.path)
                .map(|f| keys_in_file(&f, &physics_keys(def)))
                .unwrap_or_else(|_| physics_keys(def));
            *given = Some((def.path.clone(), keys));
        }
        file_view(def, base, given.as_ref().map(|(_, k)| k.as_slice()))
    }

    /// [`set_file_value`] of the player's vehicle, the only one whose file is changed here.
    pub(in crate::devtools) fn dev_set_file_value(
        &mut self,
        target: Target,
        key: &str,
        values: &[f32],
        base: &mut Option<FileBase>,
    ) -> Result<(), String> {
        if target != Target::Player {
            return Err("only the player's vehicle's file".into());
        }
        let p = self.player.as_mut().ok_or("no vehicle")?;
        set_file_value(&mut p.vehicle, key, values, base)
    }

    /// [`revert_file_values`] of the player's vehicle.
    pub(in crate::devtools) fn dev_revert_file_values(
        &mut self,
        target: Target,
        base: Option<&FileBase>,
    ) -> Result<(), String> {
        if target != Target::Player {
            return Err("only the player's vehicle's file".into());
        }
        let p = self.player.as_mut().ok_or("no vehicle")?;
        revert_file_values(&mut p.vehicle, base)
    }

    /// The Save button: write the player's vehicle's changed file values into its file,
    /// after a copy of the file is kept in `~/.depot/backups/vehicles/<folder>/<stamp>/`.
    /// The status line and the log say what was written, and where the copy is, or why
    /// nothing was.
    pub(in crate::devtools) fn dev_save_file(&mut self) {
        let result = (|| {
            let tools = self.devtools.as_ref().ok_or("no tools")?;
            let p = self.player.as_ref().ok_or("no vehicle")?;
            let def = &p.vehicle.ty.def;
            let base = tools.file_base.as_ref().ok_or("no value is changed")?;
            let store = store_of(def.dir()).ok_or("no folder for the copy")?;
            let (n, copy) = write_file(def, base, &store, &stamp_now())?;
            Ok::<_, String>((def.path.clone(), (**def).clone(), n, copy))
        })();
        let Some(tools) = self.devtools.as_mut() else {
            return;
        };
        match result {
            Ok((file, saved, n, copy)) => {
                log::info!(
                    "developer mode: {n} value(s) written to {}; the file as it was is kept as {}",
                    file.display(),
                    copy.display()
                );
                tools.command_note = Some(format!("Saved {}", short_name(&file)));
                tools.save_note = Some(copy.to_string_lossy().into_owned());
                // (the file holds the running vehicle's values now: nothing is changed)
                tools.file_base = Some(FileBase {
                    path: file,
                    def: saved,
                });
            }
            Err(why) => {
                log::warn!("developer mode: the file was not written: {why}");
                tools.command_note = Some(format!("Not saved: {why}"));
            }
        }
    }
}
