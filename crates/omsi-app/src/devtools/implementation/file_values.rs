//! The player's vehicle's file values in the running game: read for the Physics page,
//! changed and put back at the start of a frame (the commands' one place), and written into
//! the file when Save is clicked, after a copy of the file is kept.

use super::super::domain::file_values::{
    changes, file_rows, DepotWords, FileBase, FileBases, FileSet, FileView,
};
use super::super::domain::inspect::Target;
use super::super::domain::text::CommandNote;
use super::super::interface::output::{
    backup_stamp, driver_camera_choice, vehicle_backups_dir, writable, write_atomic, App, CfgFile,
};
use omsi_vehicle::edit::{file_keys, keys_in_file, physics_keys, rewrite, CameraList, FileKey};
use omsi_vehicle::Vehicle;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

/// Keep a copy of the vehicle file `path`, whose bytes are `bytes` (as they were read for
/// the rewrite, so the copy is of the very text the new one is made from), before it is
/// written over: in `store/<stamp>/` (a stamp of its own: a copy is never replaced), with
/// a list that names the file it is of. Nothing is put into the vehicle's folder, so a
/// vehicle zipped up to be shared carries no copies. The copy's path.
pub fn back_up(store: &Path, stamp: &str, path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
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
    std::fs::write(&copy, bytes)?;
    std::fs::write(
        dir.join(MANIFEST),
        format!("copy\t{}\n", path.to_string_lossy()),
    )?;
    Ok(copy)
}

/// Where the copies of the files of the vehicle in `dir` go:
/// `~/.depot/backups/vehicles/<vehicle folder>`.
fn store_of(dir: &Path) -> Option<PathBuf> {
    Some(vehicle_backups_dir()?.join(dir.file_name()?))
}

/// The file values of `set` of a vehicle of definition `def`; `base` is the file as it is
/// on the disk, once a value was changed; `given`, the keys the file gives a line of their
/// own, when known (`omsi_vehicle::edit::keys_in_file`). The count of changed values is
/// the whole file's, as a save writes them all.
pub fn file_view(
    def: &Vehicle,
    base: Option<&FileBase>,
    given: Option<&[FileKey]>,
    set: FileSet,
) -> FileView {
    let rows = file_rows(def, base, &set.keys(def), given);
    let changed = base.map_or(0, |b| changes(def, b, &file_keys(def)).len());
    FileView::Rows {
        file: short_name(&def.path),
        target: save_target(&def.path),
        rows,
        // (the cameras' pages have nothing of the physics to say)
        depot: match set {
            FileSet::Physics => DepotWords::of(def),
            _ => DepotWords::default(),
        },
        changed,
    }
}

/// The file at `path` as the panel names it before Save writes into it: from the last
/// `Vehicles` folder on (any case), else the whole path.
pub fn save_target(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts
        .iter()
        .rposition(|p| p.eq_ignore_ascii_case("vehicles"))
    {
        Some(i) => parts[i..].join("/"),
        None => path.to_string_lossy().into_owned(),
    }
}

/// Put `def` in the place of the definition of the type of the vehicle `v` (every holder
/// of the type reads it from now on), and make the vehicle's bodies of the type again from
/// it when `refit`; the type as it was when they cannot be made again.
fn put_in_use(v: &mut omsi_sim::VehicleInstance, def: Vehicle, refit: bool) -> Result<(), String> {
    let before = (*v.ty.def).clone();
    let ty = v.ty.clone();
    ty.def.replace(def);
    if refit && !v.refit_bodies_of(&ty) {
        ty.def.replace(before);
        v.refit_bodies_of(&ty);
        return Err("the body could not be made again".into());
    }
    Ok(())
}

/// Give the file value `key` of the vehicle `v` the numbers `values`, from now on: its type
/// takes a definition with them, read by every vehicle of the type, and, for a value of
/// its physics, the vehicle's bodies of the type are made again from it where they stand
/// (the other holders of the type: [`App::dev_set_file_value`]). `bases` keeps the file as
/// it was before its first change. Nothing changes when the key is none of the file's, the
/// numbers none it takes, or the body cannot be made again; the error says why. Whether
/// the value was one of the physics (and the bodies were made again).
pub fn set_file_value(
    v: &mut omsi_sim::VehicleInstance,
    key: &str,
    values: &[f32],
    bases: &mut FileBases,
) -> Result<bool, String> {
    let key = FileKey::parse(key).ok_or("no such file value")?;
    let before = (*v.ty.def).clone();
    let mut def = before.clone();
    key.set(&mut def, values)?;
    let physics = key.is_physics();
    put_in_use(v, def, physics)?;
    bases.keep(&before.path, &before);
    Ok(physics)
}

/// Put the file values of the vehicle `v` back as its file gives them (`bases`), its bodies
/// made again when a value of its physics was changed. Whether one was.
pub fn revert_file_values(
    v: &mut omsi_sim::VehicleInstance,
    bases: &FileBases,
) -> Result<bool, String> {
    let base = bases.of(&v.ty.def.path).ok_or("no value is changed")?;
    let now: &Vehicle = &v.ty.def;
    if changes(now, base, &file_keys(now)).is_empty() {
        return Err("no value is changed".into());
    }
    // (a body whose physics values were not changed is not made again)
    let physics = !changes(now, base, &physics_keys(now)).is_empty();
    put_in_use(v, base.def.clone(), physics)?;
    Ok(physics)
}

/// Every vehicle of `others` that holds the type `ty` gets its bodies of the type made
/// again from the definition in use: they read the type's definition as the player's
/// vehicle does. A body that cannot be made again is left as it was, and logged. How many
/// vehicles kept one: the status line says it ([`kept_text`]).
fn refit_holders<'a>(
    ty: &Arc<omsi_sim::VehicleType>,
    others: impl IntoIterator<Item = &'a mut omsi_sim::VehicleInstance>,
) -> usize {
    let mut kept = 0;
    for v in others {
        if !v.refit_bodies_of(ty) {
            log::warn!("developer mode: a vehicle of the changed type kept its body");
            kept += 1;
        }
    }
    kept
}

/// What the status line says when `kept` vehicles kept the body they had after a change
/// of their type's values (None when every body was made again).
pub fn kept_text(kept: usize) -> Option<String> {
    (kept > 0).then(|| {
        format!("done, but {kept} vehicle(s) of the type kept the body they had: it could not be made again")
    })
}

/// [`set_file_value`] of `v`, then, for a value of the physics, the bodies of the other
/// vehicles of its type among `others` made again (a camera's value builds none again).
/// How many of them kept the body they had.
pub fn set_file_value_of_all<'a>(
    v: &mut omsi_sim::VehicleInstance,
    others: impl IntoIterator<Item = &'a mut omsi_sim::VehicleInstance>,
    key: &str,
    values: &[f32],
    bases: &mut FileBases,
) -> Result<usize, String> {
    if set_file_value(v, key, values, bases)? {
        return Ok(refit_holders(&v.ty, others));
    }
    Ok(0)
}

/// [`revert_file_values`] of `v`, then, when a value of the physics was put back, the
/// bodies of the other vehicles of its type among `others` made again. How many of them
/// kept the body they had.
pub fn revert_file_values_of_all<'a>(
    v: &mut omsi_sim::VehicleInstance,
    others: impl IntoIterator<Item = &'a mut omsi_sim::VehicleInstance>,
    bases: &FileBases,
) -> Result<usize, String> {
    if revert_file_values(v, bases)? {
        return Ok(refit_holders(&v.ty, others));
    }
    Ok(0)
}

/// The type of part `part` of the vehicle `v` (0: its own, then each coupled part).
fn type_of_part(v: &omsi_sim::VehicleInstance, part: usize) -> Option<Arc<omsi_sim::VehicleType>> {
    match part.checked_sub(1) {
        None => Some(v.ty.clone()),
        Some(i) => v.trailers.get(i).map(|t| t.ty.clone()),
    }
}

/// The types of the vehicle `v` that have a file of their own to show: its own, then those
/// of its coupled parts (a type that more parts share, once).
fn file_types(v: &omsi_sim::VehicleInstance) -> Vec<Arc<omsi_sim::VehicleType>> {
    let mut all: Vec<Arc<omsi_sim::VehicleType>> = vec![v.ty.clone()];
    for t in &v.trailers {
        if !all.iter().any(|a| a.def.path == t.ty.def.path) {
            all.push(t.ty.clone());
        }
    }
    all
}

/// Whether the file of the type `ty` has values the running vehicle changed (`bases`).
fn changed_in(ty: &omsi_sim::VehicleType, bases: &FileBases) -> bool {
    let def: &Vehicle = &ty.def;
    bases
        .of(&def.path)
        .is_some_and(|b| !changes(def, b, &file_keys(def)).is_empty())
}

/// [`set_file_value`] for a coupled part's type: the type takes a definition with the
/// numbers, read by every holder of it. Whether the value was one of the physics (the
/// bodies of the type are then to be made again, [`App::dev_set_file_value`]), and the
/// definition as it was, to put back when they cannot be.
pub fn set_part_file_value(
    ty: &omsi_sim::VehicleType,
    key: &str,
    values: &[f32],
    bases: &mut FileBases,
) -> Result<(bool, Vehicle), String> {
    let key = FileKey::parse(key).ok_or("no such file value")?;
    let before = (*ty.def).clone();
    let mut def = before.clone();
    key.set(&mut def, values)?;
    ty.def.replace(def);
    bases.keep(&before.path, &before);
    Ok((key.is_physics(), before))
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
    let changed = changes(def, base, &file_keys(def));
    if changed.is_empty() {
        return Err("no value is changed".into());
    }
    let path = &def.path;
    if !writable(path) {
        return Err("the file cannot be written (read only, or in an archive)".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let written = rewrite(path, &bytes, &base.def, &changed).map_err(|e| e.to_string())?;
    let copy = back_up(store, stamp, path, &bytes).map_err(|e| e.to_string())?;
    // (the file must still be the one the new text was made from: one written meanwhile
    // by something else is not written over)
    if std::fs::read(path).map_err(|e| e.to_string())? != bytes {
        return Err("the file was changed on the disk while it was saved".into());
    }
    write_atomic(path, &written).map_err(|e| e.to_string())?;
    Ok((changed.len(), copy))
}

impl App {
    /// The file values of `target`: the player's vehicle's only. `given` keeps which of its
    /// file's keys have a line of their own in the file, read from the file once for each
    /// file.
    pub(in crate::devtools) fn dev_file_view(
        &self,
        target: Target,
        bases: &FileBases,
        given: &mut Option<(PathBuf, Vec<FileKey>)>,
        set: FileSet,
        part: usize,
    ) -> FileView {
        if target != Target::Player {
            return FileView::NotPlayers;
        }
        let Some(p) = self.player.as_ref() else {
            return FileView::NoVehicle;
        };
        let Some(ty) = type_of_part(&p.vehicle, part) else {
            return FileView::NoVehicle;
        };
        let def = &ty.def;
        if given.as_ref().is_none_or(|(path, _)| *path != def.path) {
            // (a file that cannot be read: every value counts as given; a save says why not)
            let keys = CfgFile::read(&def.path)
                .map(|f| keys_in_file(&f, &file_keys(def)))
                .unwrap_or_else(|_| file_keys(def));
            *given = Some((def.path.clone(), keys));
        }
        let mut view = file_view(
            def,
            bases.of(&def.path),
            given.as_ref().map(|(_, k)| k.as_slice()),
            set,
        );
        // (a save and a revert take every file of the vehicle: its parts' too)
        if let FileView::Rows { changed, .. } = &mut view {
            *changed = file_types(&p.vehicle)
                .iter()
                .map(|t| {
                    let d: &Vehicle = &t.def;
                    bases
                        .of(&d.path)
                        .map_or(0, |b| changes(d, b, &file_keys(d)).len())
                })
                .sum();
        }
        view
    }

    /// The player's vehicle and every other holder of a vehicle type: the placed and the AI
    /// vehicles (their coupled parts with them). None without a player's vehicle.
    fn dev_player_and_others(
        &mut self,
    ) -> Option<(
        &mut omsi_sim::VehicleInstance,
        Vec<&mut omsi_sim::VehicleInstance>,
    )> {
        let player = &mut self.player.as_mut()?.vehicle;
        let mut others: Vec<&mut omsi_sim::VehicleInstance> =
            self.placed.iter_mut().map(|p| &mut p.vehicle).collect();
        if let Some(t) = self.session.traffic.as_mut() {
            others.extend(t.cars.iter_mut().map(|c| &mut c.vehicle));
        }
        Some((player, others))
    }

    /// [`set_file_value`] of the player's vehicle, the only one whose file is changed here,
    /// then, for a value of the physics, of the other vehicles of its type (a camera's
    /// value builds no body again). How many of those kept the body they had.
    pub(in crate::devtools) fn dev_set_file_value(
        &mut self,
        target: Target,
        part: usize,
        key: &str,
        values: &[f32],
        bases: &mut FileBases,
    ) -> Result<usize, String> {
        if target != Target::Player {
            return Err("only the player's vehicle's file".into());
        }
        let (player, others) = self.dev_player_and_others().ok_or("no vehicle")?;
        if part > 0 {
            let ty = type_of_part(player, part).ok_or("the vehicle has no such part")?;
            let (physics, before) = set_part_file_value(&ty, key, values, bases)?;
            if physics {
                // (the bodies of the part's type, wherever the game holds one, are made
                // again from it; one that cannot be leaves the type as it was)
                if !player.refit_bodies_of(&ty) {
                    ty.def.replace(before);
                    player.refit_bodies_of(&ty);
                    return Err("the body could not be made again".into());
                }
                return Ok(refit_holders(&ty, others));
            }
            return Ok(0);
        }
        set_file_value_of_all(player, others, key, values, bases)
    }

    /// [`revert_file_values`] of the player's vehicle, then, when a value of the physics
    /// was put back, of the other vehicles of its type. How many vehicles (the player's
    /// with a coupled part among them) kept a body they had: the values are the file's
    /// again all the same, and the status line says that the bodies are not.
    pub(in crate::devtools) fn dev_revert_file_values(
        &mut self,
        target: Target,
        bases: &FileBases,
    ) -> Result<usize, String> {
        if target != Target::Player {
            return Err("only the player's vehicle's file".into());
        }
        let (player, others) = self.dev_player_and_others().ok_or("no vehicle")?;
        // (the parts' files first, their bodies made again when a physics value was changed)
        let mut any = false;
        let mut kept = 0;
        let mut others = others;
        for ty in file_types(player).iter().skip(1) {
            if changed_in(ty, bases) {
                let base = bases.of(&ty.def.path).ok_or("no value is changed")?;
                let now: &Vehicle = &ty.def;
                let physics = !changes(now, base, &physics_keys(now)).is_empty();
                ty.def.replace(base.def.clone());
                if physics {
                    if !player.refit_bodies_of(ty) {
                        log::warn!("developer mode: a coupled part kept its body");
                        kept += 1;
                    }
                    kept += refit_holders(ty, others.iter_mut().map(|v| &mut **v));
                }
                any = true;
            }
        }
        if any && !changed_in(&player.ty, bases) {
            return Ok(kept);
        }
        Ok(kept + revert_file_values_of_all(player, others, bases)?)
    }

    /// Look through the player's vehicle's camera `i` of `list` (the Cameras page's "Look
    /// through it"): the driver's view at that camera, or the passengers' view at it, as
    /// the camera keys would choose it. Only the view changes, not the simulation.
    pub(in crate::devtools) fn dev_go_to_camera(&mut self, list: CameraList, i: usize) {
        // (on foot the walk owns the camera and would take the view back the next frame)
        if self.on_foot.is_some() {
            if let Some(t) = self.devtools.as_mut() {
                t.command_note = Some(CommandNote::NotOnFoot);
            }
            return;
        }
        let part = self.devtools.as_ref().map_or(0, |t| t.part_in_use());
        let Some(p) = self.player.as_mut() else {
            return;
        };
        // (the camera keys go on from the last camera of one part into the first of the
        // next, the front part's first: a camera of a coupled part is counted past those)
        let before = |count: fn(&Vehicle) -> usize| -> usize {
            p.vehicle
                .trailers
                .iter()
                .take(part.saturating_sub(1))
                .map(|t| count(&t.ty.def))
                .sum::<usize>()
                + if part > 0 {
                    count(&p.vehicle.ty.def)
                } else {
                    0
                }
        };
        if part > 0 {
            let own = p.vehicle.trailers.get(part - 1).map(|t| t.ty.clone());
            let Some(own) = own else {
                return;
            };
            match list {
                CameraList::Driver if i < own.def.cameras_driver.len() => {
                    p.cam_choice.0 = before(|d| d.cameras_driver.len()) + i;
                    self.view = "driver".into();
                }
                CameraList::Pax if i < own.def.cameras_pax.len() => {
                    p.cam_choice.1 = before(|d| d.cameras_pax.len()) + i;
                    self.view = "pax".into();
                }
                _ => return,
            }
            self.sync_view_look();
            return;
        }
        let def = &p.vehicle.ty.def;
        match list {
            CameraList::Driver if i < def.cameras_driver.len() => {
                // (the choice counts from the standard camera)
                let n = def.cameras_driver.len();
                // (the way back of the schedule's or the ticket desk's view is kept, as the
                // camera keys keep it)
                p.cam_choice.0 = driver_camera_choice(def.camera_std, i, n);
                self.view = "driver".into();
            }
            CameraList::Pax if i < def.cameras_pax.len() => {
                p.cam_choice.1 = i;
                self.view = "pax".into();
            }
            _ => return,
        }
        self.sync_view_look();
    }

    /// The Save button: write the player's vehicle's changed file values into its file,
    /// after a copy of the file is kept in `~/.depot/backups/vehicles/<folder>/<stamp>/`.
    /// The status line and the log say what was written, and where the copy is, or why
    /// nothing was.
    pub(in crate::devtools) fn dev_save_file(&mut self) {
        // (each file is written, and its base moved on, before the next: one that cannot be
        // written leaves the files saved before it saved, and the rest changed)
        let types = match self.player.as_ref() {
            Some(p) => file_types(&p.vehicle),
            None => Vec::new(),
        };
        let mut names = Vec::new();
        let mut copies = Vec::new();
        let mut failed: Option<String> = None;
        for ty in types {
            let Some(tools) = self.devtools.as_mut() else {
                return;
            };
            if !changed_in(&ty, &tools.file_bases) {
                continue;
            }
            let def = &ty.def;
            let one = (|| {
                let base = tools
                    .file_bases
                    .of(&def.path)
                    .ok_or("no value is changed")?;
                let store = store_of(def.dir()).ok_or("no folder for the copy")?;
                write_file(def, base, &store, &backup_stamp())
            })();
            match one {
                Ok((n, copy)) => {
                    log::info!(
                        "developer mode: {n} value(s) written to {}; the file as it was is kept as {}",
                        def.path.display(),
                        copy.display()
                    );
                    names.push(short_name(&def.path));
                    copies.push(copy.to_string_lossy().into_owned());
                    // (the file holds the running vehicle's values now: nothing is changed)
                    tools.file_bases.saved(&def.path, (**def).clone());
                }
                Err(why) => {
                    failed = Some(why);
                    break;
                }
            }
        }
        let Some(tools) = self.devtools.as_mut() else {
            return;
        };
        if !copies.is_empty() {
            tools.save_note = Some(copies.join("  "));
        }
        match failed {
            None if names.is_empty() => {
                let why = "no value is changed".to_string();
                log::warn!("developer mode: the file was not written: {why}");
                tools.command_note = Some(CommandNote::FileNotSaved { why });
            }
            None => {
                tools.command_note = Some(CommandNote::FileSaved {
                    file: names.join(", "),
                });
            }
            Some(why) => {
                log::warn!("developer mode: the file was not written: {why}");
                // (what was written before it stays written, and is said)
                let why = if names.is_empty() {
                    why
                } else {
                    format!("{why} (saved before: {})", names.join(", "))
                };
                tools.command_note = Some(CommandNote::FileNotSaved { why });
            }
        }
    }
}
