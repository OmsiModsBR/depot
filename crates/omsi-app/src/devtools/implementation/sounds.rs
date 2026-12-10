//! Developer mode's sound reload: the chosen object's sound configurations and their sound
//! files are read again, and every loaded holder of those configurations makes its sounds
//! anew from them. Whole or not at all; the game makes it at the start of a frame only.

use super::super::domain::inspect::{scenery_key, Target};
use super::super::interface::output::App;
use super::targets::same_file;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a sound reload puts in place, read and checked before anything is changed: the
/// configurations by file, and the clips they name, read anew (`None`: missing or
/// unreadable, as it already was).
pub struct SoundReload {
    pub configs: Vec<(PathBuf, Arc<omsi_vehicle::SoundCfg>)>,
    pub clips: Vec<(PathBuf, Option<Arc<omsi_audio::Clip>>)>,
}

/// Read the sound configurations `files` and the clips they name again. Refused, and
/// nothing read is kept, when a configuration cannot be read, or when a clip cannot be read
/// that could be before (`had_clip`, the engine's cache) or that the running sounds did not
/// name (`known`): a sound file that was missing before and still is does not stand in the
/// way, as the game plays on without it.
pub fn read_sounds_again(
    files: &[PathBuf],
    known: &[PathBuf],
    had_clip: impl Fn(&Path) -> bool,
) -> Result<SoundReload, String> {
    let mut configs = Vec::with_capacity(files.len());
    for path in files {
        let cfg =
            omsi_vehicle::SoundCfg::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
        configs.push((path.clone(), Arc::new(cfg)));
    }
    let mut clips: Vec<(PathBuf, Option<Arc<omsi_audio::Clip>>)> = Vec::new();
    let mut lost = Vec::new();
    for (path, cfg) in &configs {
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        for file in omsi_audio::SoundSet::clip_paths(cfg, &dir) {
            if clips.iter().any(|(p, _)| *p == file) {
                continue;
            }
            let clip = omsi_audio::mixer::read_clip(&file);
            if clip.is_none() && (had_clip(&file) || !known.contains(&file)) {
                lost.push(file.display().to_string());
            }
            clips.push((file, clip));
        }
    }
    match lost.len() {
        0 => Ok(SoundReload { configs, clips }),
        1 => Err(format!("{}: not readable", lost[0])),
        n => Err(format!("{}: not readable (and {} more)", lost[0], n - 1)),
    }
}

/// The sound configurations of a vehicle and its coupled parts: `[sound]` and
/// `[sound_ai]` of each (the player hears the first, the traffic the second), each once.
pub fn vehicle_sound_files(v: &omsi_sim::VehicleInstance) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = Vec::new();
    let types = std::iter::once(&v.ty).chain(v.trailers.iter().map(|t| &t.ty));
    for ty in types {
        let def = &ty.def;
        for rel in [&def.sound, &def.sound_ai].into_iter().flatten() {
            let path = omsi_cfg::resolve_path(def.dir(), rel);
            if !files.contains(&path) {
                files.push(path);
            }
        }
    }
    files
}

/// The sound configuration an AI vehicle of that definition plays (`[sound_ai]`, else
/// `[sound]`), as the traffic picks it.
fn ai_sound_file(def: &omsi_vehicle::Vehicle) -> Option<PathBuf> {
    let rel = def.sound_ai.clone().or_else(|| def.sound.clone())?;
    Some(omsi_cfg::resolve_path(def.dir(), &rel))
}

/// A scenery object type's `[sound]` configuration, as the world finds it.
fn scenery_sound_file(ty: &crate::world::scene::ObjectType) -> Option<PathBuf> {
    ty.sound_path
        .get_or_init(|| {
            let rel = ty.sco.sound.as_ref()?;
            let dir = ty
                .sco
                .path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_default();
            Some(omsi_cfg::resolve_path(&dir, rel))
        })
        .clone()
}

/// Whether `path` is one of `files`.
fn among(files: &[PathBuf], path: &Path) -> bool {
    files.iter().any(|f| same_file(f, path))
}

impl App {
    /// The sound configurations of the object `target`, when it is there and has any.
    fn dev_sound_files(&self, target: Target) -> Result<Vec<PathBuf>, String> {
        let files = match target {
            Target::Scenery(key) => {
                let w = self.world.as_ref().ok_or("the object is gone")?;
                let scripted = w.scripted.lock();
                let o = scripted
                    .iter()
                    .find(|o| scenery_key(o.pos) == key)
                    .ok_or("the object is gone")?;
                scenery_sound_file(&o.ty).into_iter().collect()
            }
            Target::Player => match self.player.as_ref() {
                Some(p) => vehicle_sound_files(&p.vehicle),
                None => return Err("the object is gone".to_string()),
            },
            Target::Placed(uid) => match self.placed.iter().find(|p| p.uid == uid) {
                Some(p) => vehicle_sound_files(&p.vehicle),
                None => return Err("the object is gone".to_string()),
            },
            Target::Traffic(id) => {
                let car = self
                    .session
                    .traffic
                    .as_ref()
                    .and_then(|t| t.cars.iter().find(|c| c.id == id))
                    .ok_or("the object is gone")?;
                vehicle_sound_files(&car.vehicle)
            }
        };
        if files.is_empty() {
            return Err("the object has no sounds".to_string());
        }
        Ok(files)
    }

    /// Read the sound configurations of the object `target` and their sound files again
    /// ([`read_sounds_again`], whole or not at all), then let every loaded holder of one of
    /// them make its sounds anew: the player's vehicle at once, the traffic's vehicles and
    /// the scenery objects as they come into earshot (at once when they are in it). The
    /// scripts and the simulation are not touched. Called at the start of a frame only.
    /// What was reloaded, for the log.
    pub(in crate::devtools) fn dev_reload_sounds(
        &mut self,
        target: Target,
    ) -> Result<String, String> {
        if self.audio.is_none() {
            return Err("the game has no sound".to_string());
        }
        let files = self.dev_sound_files(target)?;
        // what the running sounds were made from: a file missing then may still be
        let mut known: Vec<PathBuf> = Vec::new();
        if let Some(ss) = self.player.as_ref().and_then(|p| p.sounds.as_ref()) {
            known.extend(ss.clip_files());
        }
        let mut cached: Vec<(PathBuf, Arc<omsi_vehicle::SoundCfg>)> = Vec::new();
        if let Some(t) = self.session.traffic.as_ref() {
            for car in &t.cars {
                if let Some(ss) = car.sounds.as_ref() {
                    known.extend(ss.clip_files());
                }
            }
            cached.extend(
                t.sound_cfgs
                    .iter()
                    .filter_map(|(p, c)| c.clone().map(|c| (p.clone(), c))),
            );
        }
        if let Some(w) = self.world.as_ref() {
            cached.extend(
                w.sound_cfgs
                    .lock()
                    .iter()
                    .filter_map(|(p, c)| c.clone().map(|c| (p.clone(), c))),
            );
        }
        for (path, cfg) in cached.iter().filter(|(p, _)| among(&files, p)) {
            let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
            known.extend(omsi_audio::SoundSet::clip_paths(cfg, &dir));
        }
        let audio = self.audio.as_ref().expect("checked above");
        let reload = read_sounds_again(&files, &known, |p| audio.has_clip(p))?;
        let clips = reload.clips.len();
        audio.put_clips(reload.clips);
        // the configurations the traffic and the world keep, by file
        if let Some(t) = self.session.traffic.as_mut() {
            for (path, cfg) in &reload.configs {
                let keys: Vec<PathBuf> = t
                    .sound_cfgs
                    .keys()
                    .filter(|k| same_file(k, path))
                    .cloned()
                    .collect();
                for k in keys {
                    t.sound_cfgs.insert(k, Some(cfg.clone()));
                }
                t.sound_cfgs.insert(path.clone(), Some(cfg.clone()));
            }
        }
        if let Some(w) = self.world.as_ref() {
            let mut cfgs = w.sound_cfgs.lock();
            for (path, cfg) in &reload.configs {
                let keys: Vec<PathBuf> = cfgs
                    .keys()
                    .filter(|k| same_file(k, path))
                    .cloned()
                    .collect();
                for k in keys {
                    cfgs.insert(k, Some(cfg.clone()));
                }
                cfgs.insert(path.clone(), Some(cfg.clone()));
            }
        }
        // the holders: their sounds stop and are made anew
        let mut made = Vec::new();
        if let Some(p) = self.player.as_mut() {
            if vehicle_sound_files(&p.vehicle)
                .iter()
                .any(|f| among(&files, f))
            {
                if let Some(mut ss) = p.sounds.take() {
                    ss.stop_all(audio);
                }
                p.load_sounds(audio);
                made.push("the player's vehicle".to_string());
            }
        }
        let mut cars = 0usize;
        if let Some(t) = self.session.traffic.as_mut() {
            for car in &mut t.cars {
                let uses = std::iter::once(&car.vehicle.ty)
                    .chain(car.vehicle.trailers.iter().map(|p| &p.ty))
                    .filter_map(|ty| ai_sound_file(&ty.def))
                    .any(|f| among(&files, &f));
                if uses {
                    if let Some(mut ss) = car.sounds.take() {
                        ss.stop_all(audio);
                        cars += 1;
                    }
                }
            }
        }
        if cars > 0 {
            made.push(format!("{cars} AI vehicle(s)"));
        }
        let mut objects = 0usize;
        if let Some(w) = self.world.as_ref() {
            for o in w.scripted.lock().iter_mut() {
                if scenery_sound_file(&o.ty).is_some_and(|f| among(&files, &f)) {
                    if let Some(mut ss) = o.sounds.take() {
                        ss.stop_all(audio);
                        objects += 1;
                    }
                }
            }
            let lamps: Vec<_> = w
                .light_objects
                .lock()
                .iter()
                .filter(|l| l.sound.as_ref().is_some_and(|f| among(&files, f)))
                .map(|l| l.sounds.clone())
                .collect();
            for sounds in lamps {
                if let Some(mut ss) = sounds.lock().take() {
                    ss.stop_all(audio);
                    objects += 1;
                }
            }
        }
        if objects > 0 {
            made.push(format!("{objects} scenery object(s)"));
        }
        let names: Vec<String> = files
            .iter()
            .map(|f| {
                f.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            })
            .collect();
        Ok(format!(
            "{} ({clips} sound file(s)){}",
            names.join(", "),
            if made.is_empty() {
                String::new()
            } else {
                format!(", made anew for {}", made.join(", "))
            }
        ))
    }
}
