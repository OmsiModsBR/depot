//! The launcher's data side: what the window asks for (maps, buses, lines, tours, the
//! roadbook, weather, profiles, settings) and how a duty is turned into a command line for
//! the game. Everything here is plain functions over the OMSI content crates; the window
//! (the game binary's `launcher` module, drawn with wgpu) calls them directly, and
//! `cli()` exposes the same functions to a terminal (`omsi-launcher --cli ...`).
//!
//! `install` runs mod installs as background jobs, `index` caches the content lists and
//! tells the page when they changed, `instances` keeps track of the games started.

pub mod compress;
pub mod controllers;
pub mod disk;
pub mod hof_sync;
pub mod index;
pub mod install;
pub mod instances;
pub mod original_engine;
pub mod realworld;
pub mod screenshots;
pub mod settings;
pub mod start;
#[cfg(feature = "test-support")]
pub mod testing;
pub mod timetable;
pub mod weather;

use anyhow::{anyhow, Context, Result};
use omsi_cfg::GraphicsMode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------------------
// configuration: where the game and the OMSI content are

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    /// The OMSI 2 folder (maps, Vehicles, ...).
    pub root: String,
    /// The `omsi` game binary.
    pub game: String,
    /// The current profile name.
    pub profile: String,
    /// The content folder chosen under Setup (empty: beside the game program).
    #[serde(default)]
    pub content: String,
    /// Opening the original OMSI 2 through OmsiLaunch (off until turned on under Setup).
    #[serde(default)]
    pub original_engine: original_engine::OriginalEngineConfig,
}

pub fn data_dir() -> PathBuf {
    let d = omsi_cfg::paths::data_dir().unwrap_or_else(|| PathBuf::from(".depot"));
    let _ = std::fs::create_dir_all(&d);
    d
}

fn config_path() -> PathBuf {
    data_dir().join("launcher.json")
}

/// A complete installation of the original OMSI 2 (the same test the game makes: it refuses
/// to start on anything else).
fn is_omsi_root(p: &Path) -> bool {
    omsi_cfg::missing_original_essentials(p).is_empty()
}

/// Where the game binary is: the configured path, next to the launcher, or the
/// development build in the source tree.
fn find_game(configured: &str) -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = Vec::new();
    // the game that came with this launcher first: a path remembered from an older
    // installation (`target/release/omsi` of the days before the rename) kept starting an
    // old build after every update - the new pause menu "was not there" on macOS
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join(if cfg!(windows) { "depot.exe" } else { "depot" }));
        }
    }
    if !configured.trim().is_empty() {
        let c = PathBuf::from(configured.trim());
        // (only a game of today's name: the old `omsi` binary is not taken any more)
        let stem = c
            .file_stem()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if stem == "depot" {
            cands.push(c);
        }
    }
    if let Some(p) = std::env::var_os("OPENOMSI_BIN") {
        cands.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        for a in exe.ancestors().skip(1).take(7) {
            cands.push(a.join("depot"));
            cands.push(a.join("depot.exe"));
            cands.push(a.join("target").join("release").join("depot"));
            cands.push(a.join("target").join("release").join("depot.exe"));
            cands.push(a.join("Resources").join("depot"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for a in cwd.ancestors().take(4) {
            cands.push(a.join("target").join("release").join("depot"));
        }
    }
    cands.push(data_dir().join("depot"));
    cands.into_iter().find(|p| p.is_file())
}

/// The last search for the OMSI folder: (the places given first, what was found).
static FOUND: std::sync::Mutex<Option<(Vec<PathBuf>, Option<PathBuf>)>> =
    std::sync::Mutex::new(None);

/// The OMSI folder: configured, remembered by the game, or found in any usual place
/// (beside the program, Steam libraries, Wine bottles, the user's folders).
fn find_root(configured: &str) -> Option<PathBuf> {
    let mut first: Vec<PathBuf> = Vec::new();
    if !configured.trim().is_empty() {
        first.push(PathBuf::from(configured.trim()));
    }
    if let Some(p) = omsi_cfg::flags::ROOT.path() {
        first.push(p);
    }
    if let Some(Ok(t)) = omsi_cfg::paths::root_memo().map(std::fs::read_to_string) {
        first.push(PathBuf::from(t.trim()));
    }
    // searching the disk costs a moment: once per process is enough (until the settings
    // are saved again, see `save_config`)
    let mut g = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((k, v)) = g.as_ref() {
        if *k == first && v.as_ref().map(|p| is_omsi_root(p)).unwrap_or(true) {
            return v.clone();
        }
    }
    let r = omsi_cfg::find_original_install(&first);
    if let Some(p) = &r {
        // the game finds it the same way next time
        if let Some(memo) = omsi_cfg::paths::root_memo() {
            let _ = std::fs::write(memo, p.to_string_lossy().as_bytes());
        }
    }
    *g = Some((first, r.clone()));
    r
}

pub fn load_config() -> Config {
    let mut c: Config = std::fs::read_to_string(config_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if let Some(r) = find_root(&c.root) {
        c.root = r.to_string_lossy().to_string();
    }
    if let Some(g) = find_game(&c.game) {
        c.game = g.to_string_lossy().to_string();
    }
    if c.profile.trim().is_empty() {
        // a first start takes the driver OMSI 2 had last ([last_driver] of its options.cfg)
        c.profile = Path::new(&c.root)
            .is_dir()
            .then(|| omsi_options(Path::new(&c.root)))
            .flatten()
            .and_then(|o| o.last_driver)
            .unwrap_or_else(|| "Driver".into());
    }
    c
}

/// What the player's own OMSI 2 remembers in its `options.cfg`: the settings in the
/// launcher's keys, the map and the driver played last.
pub struct OmsiOptions {
    pub settings: Value,
    /// `maps/<name>/global.cfg`, as the launcher names maps.
    pub last_map: Option<String>,
    /// The personnel file's name without `.odr`.
    pub last_driver: Option<String>,
}

/// Read the original's `options.cfg` (never written: the game keeps its own settings).
/// The defaults of OMSI's `[sound_stereo]` and `[sound_maxcount]`.
const STEREO_DEFAULT: i64 = 10;
const MAX_SOUNDS_DEFAULT: i64 = 200;

/// `[sound_stereo]`: a whole number from 0 to 20; anything unreadable is the default.
fn stereo_width(x: f64) -> i64 {
    if x.is_finite() {
        (x.round() as i64).clamp(0, 20)
    } else {
        STEREO_DEFAULT
    }
}

/// `[sound_maxcount]`: a whole number from 16 to 1000; anything unreadable is the default.
fn max_sounds(x: f64) -> i64 {
    if x.is_finite() {
        (x.round() as i64).clamp(16, 1000)
    } else {
        MAX_SOUNDS_DEFAULT
    }
}

pub fn omsi_options(root: &Path) -> Option<OmsiOptions> {
    let o = omsi_content::options::Options::load(&root.join("options.cfg")).ok()?;
    let mut v = json!({});
    let num = |k: &str| {
        o.str(k)
            .and_then(|x| x.trim().replace(',', ".").parse::<f64>().ok())
            .filter(|x| x.is_finite())
    };
    // (not on a phone: the PC's OMSI caps at 30, and a phone played at 30 frames)
    if let Some(x) = num("maxfps").filter(|_| !cfg!(target_os = "android")) {
        v["max_fps"] = json!(x.max(0.0) as i64);
    }
    if let Some(x) = num("performance_minobjsize") {
        v["min_obj_size"] = json!(x.clamp(0.0, 0.2));
    }
    if let Some(x) = num("performance_maxobjdist") {
        v["max_obj_dist"] = json!((x.round() as i64).max(0).to_string());
    }
    if let Some(af) = o
        .values
        .get("texfilter")
        .and_then(|x| x.get(1))
        .and_then(|x| x.trim().parse::<i64>().ok())
    {
        v["anisotropy"] = json!(af.clamp(1, 16));
    }
    if let Some(x) = num("texmemlimit").filter(|x| *x > 0.0) {
        v["texture_memory"] = json!(x as i64);
    }
    if let Some(x) = num("performance_refltexsize") {
        v["mirror_size"] = json!(1i64 << (x as i64).clamp(6, 11));
    }
    if let Some(x) = o.str("performance_realreflexions") {
        v["mirror_refresh"] = json!(mirror_refresh(x));
    }
    // (flags without a value: their presence switches the reflections off)
    v["rain_reflections"] = json!(!o.flag("no_rain_refl"));
    v["humans_in_rain_reflections"] = json!(!o.flag("no_humans_on_rain_refl"));
    if let Some(x) = num("sound_vol_master") {
        v["volume"] = json!(x.clamp(0.0, 1.0));
    }
    if let Some(d) = o.str("sound_doppler") {
        v["doppler"] = json!(!d.trim().eq_ignore_ascii_case("off"));
    }
    if let Some(x) = num("sound_stereo") {
        v["stereo"] = json!(stereo_width(x));
    }
    if let Some(x) = num("sound_maxcount") {
        v["max_sounds"] = json!(max_sounds(x));
    }
    // (a flag without a value: its presence switches the echo off)
    v["reverb"] = json!(!o.flag("sound_noreverb"));
    if let Some(l) = o.str("language").filter(|l| !l.trim().is_empty()) {
        v["language"] = json!(language_code(l));
    }
    if let Some(x) = num("wear_lifespan") {
        v["maintenance"] = json!((x as i64).clamp(0, 4));
    }
    if let Some(x) = num("aiunschedfactor") {
        v["ai_unsched_factor"] = json!((x as i64).clamp(1, 300));
    }
    if let Some(x) = num("aimaxcountscheduled") {
        v["ai_max_scheduled"] = json!((x as i64).clamp(0, 1000));
    }
    // (the first line of [AIMaxCountRandom]: the vehicles without a timetable; the second:
    // the people OMSI makes)
    if let Some(x) = o
        .values
        .get("aimaxcountrandom")
        .and_then(|x| x.first())
        .and_then(|x| x.trim().parse::<i64>().ok())
    {
        v["ai_max_random"] = json!(x.clamp(0, 1000));
    }
    if let Some(x) = o
        .values
        .get("aimaxcountrandom")
        .and_then(|x| x.get(1))
        .and_then(|x| x.trim().parse::<i64>().ok())
    {
        v["ai_max_humans"] = json!(x.clamp(0, 1000));
    }
    if let Some(x) = num("aipriorityscheduled") {
        v["ai_priority_scheduled"] = json!((x as i64).clamp(1, 4));
    }
    if let Some(x) = num("aimaxcountparked") {
        v["ai_max_parked"] = json!((x as i64).clamp(0, 100));
    }
    if let Some(x) = num("aipassfactor") {
        v["pax_density"] = json!((x / 100.0).clamp(0.0, 2.0));
    }
    // flags: present or not
    v["head_movement"] = json!(o.flag("driverview_moving"));
    v["driverview_smooth"] = json!(o.flag("driverview_smooth"));
    v["collision_vehicles"] = json!(!o.flag("no_collision_vehtoveh"));
    v["collision_objects"] = json!(!o.flag("no_collision"));
    v["driver"] = json!(o.flag("see_own_driver"));
    if let Some(x) = num("ticketselling") {
        // (OMSI 2: 0 no ticket sales, 1 and 2 the driver sells them, with or without hints: the
        // Depot has no hints, so both are "the driver sells the ticket")
        v["boarding"] = json!(if x > 0.5 { "pay" } else { "walk" });
    }
    let file_stem = |p: &str| {
        Path::new(&p.replace('\\', "/"))
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
    };
    Some(OmsiOptions {
        settings: v,
        last_map: o
            .str("last_map")
            .map(|m| m.trim().replace('\\', "/"))
            .filter(|m| !m.is_empty()),
        last_driver: o
            .str("last_driver")
            .and_then(file_stem)
            .filter(|d| !d.is_empty()),
    })
}

pub fn save_config(c: &Config) -> Result<()> {
    std::fs::write(config_path(), serde_json::to_vec_pretty(c)?)?;
    // the folder is looked for again: a folder that was not a complete OMSI 2 when it was
    // first chosen (still being copied, a part missing) and is now stayed "not found" until
    // the launcher was restarted, however often it was chosen and saved again
    *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(())
}

fn root() -> Result<PathBuf> {
    let c = load_config();
    let r = PathBuf::from(&c.root);
    if c.root.trim().is_empty() {
        return Err(anyhow!("no OMSI 2 folder configured (set it under Setup)"));
    }
    let missing = omsi_cfg::missing_original_essentials(&r);
    if !missing.is_empty() {
        return Err(anyhow!(
            "{} is not a complete OMSI 2 installation (missing: {}); choose the original game's folder under Setup",
            r.display(),
            missing.join(", ")
        ));
    }
    Ok(r)
}

/// The game's own content folder, laid out like OMSI 2 (Vehicles, maps, Sceneryobjects ...).
/// Installed mods live here; the game searches it before the original installation.
pub fn content_dir() -> Option<PathBuf> {
    // the same rules as the game: $OMSI_CONTENT, else the folder chosen under Setup (when it
    // can be one, `chosen_content`), else the folder of the game binary (beside the bundle
    // when the binary sits inside a macOS .app)
    let dir = match omsi_cfg::flags::CONTENT.path().or_else(chosen_content) {
        Some(d) => d,
        None => {
            let c = load_config_raw();
            let game = find_game(&c.game)?;
            let dir = game.parent()?.to_path_buf();
            let beside = if dir.ends_with("Contents/MacOS") {
                dir.parent()?.parent()?.parent()?.to_path_buf()
            } else {
                dir
            };
            let cand = omsi_cfg::content_folder_of(&beside);
            if !omsi_cfg::is_programs_folder(&cand)
                && (cand.exists() || std::fs::create_dir_all(&cand).is_ok())
                && omsi_cfg::is_writable(&cand)
            {
                cand
            } else {
                data_dir().join("content")
            }
        }
    };
    let _ = omsi_cfg::ensure_content_layout(&dir);
    register_roots(&dir);
    Some(dir)
}

/// The content folder chosen under Setup, when one is and it can be used: the game started by
/// the launcher and the one started by itself read it too (`$OMSI_CONTENT` wins over it). A
/// choice that cannot be one (`content_choice_problem`, a folder that cannot be made or
/// written to) is left aside with a line in the log, and the folder beside the game is used.
pub fn chosen_content() -> Option<PathBuf> {
    static SEEN: std::sync::Mutex<Option<(String, String, Option<PathBuf>)>> =
        std::sync::Mutex::new(None);
    let c = load_config_raw();
    let dir = c.content.trim().to_string();
    if dir.is_empty() {
        return None;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((d, r, out)) = seen.as_ref() {
        if *d == dir && *r == c.root {
            return out.clone();
        }
    }
    let out = usable_choice(&dir, &c.root);
    *seen = Some((dir, c.root.clone(), out.clone()));
    out
}

/// The content folder `dir` chosen under Setup, with the OMSI 2 folder `root`, when it can
/// be used (see `chosen_content`); said in the log when it cannot.
fn usable_choice(dir: &str, root: &str) -> Option<PathBuf> {
    let p = PathBuf::from(dir);
    match content_folder_problem(&p, Path::new(root.trim())) {
        Some(why) => {
            log_to_file(&format!("content folder chosen under Setup not used: {why}; the folder beside the game is used"));
            None
        }
        None => Some(p),
    }
}

/// `a` is `b` or inside it, the letters' case aside on Windows.
fn within(a: &Path, b: &Path) -> bool {
    let mut b = b.components();
    let mut a = a.components();
    loop {
        match (b.next(), a.next()) {
            (None, _) => return true,
            (Some(_), None) => return false,
            (Some(x), Some(y)) => {
                let (x, y) = (
                    x.as_os_str().to_string_lossy(),
                    y.as_os_str().to_string_lossy(),
                );
                let same = if cfg!(windows) {
                    x.eq_ignore_ascii_case(&y)
                } else {
                    x == y
                };
                if !same {
                    return false;
                }
            }
        }
    }
}

/// `p` with its links resolved as far as it exists (the rest as typed): a folder not made yet
/// is still compared where it will be.
fn resolved(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = p.to_path_buf();
    loop {
        if let Ok(c) = at.canonicalize() {
            let mut out = c;
            for r in rest.iter().rev() {
                out.push(r);
            }
            return out;
        }
        match (at.file_name().map(|f| f.to_os_string()), at.parent()) {
            (Some(f), Some(parent)) => {
                rest.push(f);
                at = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// Why `dir` cannot be the content folder, with the OMSI 2 folder `root` (empty when none is
/// set): the original is never written to, so the content folder is a full path that is
/// neither in the OMSI 2 folder (nor the folder itself) nor in any OMSI 2 installation, and
/// is none itself. `None` when it can be; nothing is written to find out.
pub fn content_choice_problem(dir: &Path, root: &Path) -> Option<String> {
    if !dir.is_absolute() {
        return Some(format!(
            "{} is not a full path (from the drive, or from /)",
            dir.display()
        ));
    }
    let here = resolved(dir);
    if !root.as_os_str().is_empty() && within(&here, &resolved(root)) {
        return Some("it is in the OMSI 2 folder, which the Depot never writes to: choose a folder outside it".into());
    }
    // (an installation the launcher was not told of: the folder itself or one it lies in)
    let install = |d: &Path| {
        d.is_dir()
            && (omsi_cfg::missing_original_essentials(d).is_empty()
                || std::fs::read_dir(d)
                    .map(|rd| {
                        rd.flatten().any(|e| {
                            e.file_name()
                                .to_string_lossy()
                                .eq_ignore_ascii_case("Omsi.exe")
                        })
                    })
                    .unwrap_or(false))
    };
    if let Some(i) = here.ancestors().find(|d| install(d)) {
        return Some(format!(
            "it is in an OMSI 2 installation ({}), which the Depot never writes to",
            i.display()
        ));
    }
    None
}

/// Why `dir` cannot be the content folder (`content_choice_problem`), or why it cannot be
/// made or written to - Save asks this; it makes the folder when it is missing.
pub fn content_folder_problem(dir: &Path, root: &Path) -> Option<String> {
    if let Some(why) = content_choice_problem(dir, root) {
        return Some(why);
    }
    if std::fs::create_dir_all(dir).is_err() || !omsi_cfg::is_writable(dir) {
        return Some(format!("{} cannot be made or written to", dir.display()));
    }
    None
}

/// Tell the OMSI readers about the content folder, the archives used in place in its
/// `Archives` folder and the OMSI folder (in that order, as the game has them), so that a
/// path inside one is also looked for in the others (a repaint's `.cti` in the content
/// folder's copy of a stock bus folder, a map inside an archive).
fn register_roots(content: &Path) {
    static NOW: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    if now.as_deref() != Some(content) {
        match now.take() {
            // (another folder chosen under Setup: the one before and its archives are no
            // longer searched, the new one is, first)
            Some(old) => {
                let archives = old.join(install::ARCHIVES);
                for r in omsi_cfg::content_roots() {
                    if r == old || r.starts_with(&archives) {
                        omsi_cfg::remove_content_root(&r);
                    }
                }
                omsi_cfg::add_content_root_first(content.to_path_buf());
            }
            None => omsi_cfg::add_content_root(content.to_path_buf()),
        }
        mount_archives(content);
        *now = Some(content.to_path_buf());
    }
    drop(now);
    // the OMSI folder - also one chosen under Setup while the launcher runs (it was only
    // looked for once, at the start, and a folder set later was never a root)
    if let Some(r) = find_root(&load_config_raw().root) {
        omsi_cfg::add_content_root(r);
    }
}

/// Mount the archives in `<content>/Archives` that are not mounted yet (an install may
/// have put one there, or the user did), each as a content root in front of the OMSI
/// folder. Archives that went away stay mounted until the launcher restarts.
fn mount_archives(content: &Path) {
    let dir = content.join(install::ARCHIVES);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut zips: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .map(|e| e.eq_ignore_ascii_case("zip"))
                    .unwrap_or(false)
        })
        .collect();
    zips.sort();
    // (one mounted before that is no root any more is made one again: a folder chosen back
    // under Setup)
    let roots = omsi_cfg::content_roots();
    for z in zips.into_iter().filter(|z| !roots.contains(z)) {
        mount_archive(&z);
    }
}

/// Mount one archive of the content folder for the lists.
pub(crate) fn mount_archive(zip: &Path) {
    match omsi_cfg::vfs::mount_zip(zip) {
        Ok(m) => match find_root(&load_config_raw().root) {
            Some(r) => omsi_cfg::add_content_root_before(m, &r),
            None => omsi_cfg::add_content_root(m),
        },
        Err(e) => {
            log_to_file(&format!("archive {}: {e}", zip.display()));
        }
    }
}

/// The archives of the content folder that are mounted, in name order.
fn archive_roots(content: &Path) -> Vec<PathBuf> {
    let dir = content.join(install::ARCHIVES);
    let mut v: Vec<PathBuf> = omsi_cfg::vfs::mounts()
        .iter()
        .map(|m| m.path().to_path_buf())
        .filter(|p| p.starts_with(&dir) && p.exists())
        .collect();
    v.sort();
    v
}

fn load_config_raw() -> Config {
    std::fs::read_to_string(config_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// `rel` (a path as the game takes it, `Vehicles/Foo/foo.bus`) in the content folder if it
/// is there, else in the OMSI folder.
fn resolve_content(rel: &str) -> Result<PathBuf> {
    let root = root()?;
    for b in bases() {
        if b == root {
            continue;
        }
        let p = omsi_cfg::resolve_path(&b, rel);
        if omsi_cfg::vfs::exists(&p) {
            return Ok(p);
        }
    }
    Ok(omsi_cfg::resolve_path(&root, rel))
}

/// The folders the lists are made of: the content folder first, then the archives used in
/// place (mounted as folders), then the OMSI folder.
fn bases() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(c) = content_dir() {
        mount_archives(&c);
        v.push(c.clone());
        v.extend(archive_roots(&c));
    }
    if let Ok(r) = root() {
        v.push(r);
    }
    v
}

/// Entries of `rel` (e.g. "Vehicles") across the content folder and the OMSI 2 folder;
/// a name in the content folder hides the same name in the installation.
fn merged_entries(rel: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let dirs: Vec<PathBuf> = bases().iter().map(|b| b.join(rel)).collect();
    for d in dirs {
        for (name, _) in omsi_cfg::vfs::list_dir(&d).unwrap_or_default() {
            if seen.insert(name.to_string_lossy().to_ascii_lowercase()) {
                out.push(d.join(name));
            }
        }
    }
    out.sort();
    out
}

/// Folders of `rel` by name across the content folder and the OMSI folder: each name with
/// all its copies, the content folder's first (a mod may add files to a stock folder).
fn merged_folders(rel: &str) -> Vec<(String, Vec<PathBuf>)> {
    let mut out: Vec<(String, Vec<PathBuf>)> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for base in bases() {
        let dir = base.join(rel);
        let Some(list) = omsi_cfg::vfs::list_dir(&dir) else {
            continue;
        };
        let mut names: Vec<PathBuf> = list
            .into_iter()
            .filter(|(_, is_dir)| *is_dir)
            .map(|(n, _)| dir.join(n))
            .collect();
        names.sort();
        for p in names {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if name.starts_with('.') {
                continue;
            }
            // (by an index: thousands of folders compared each with all before took long)
            match at.get(&name.to_ascii_lowercase()) {
                Some(&i) => out[i].1.push(p),
                None => {
                    at.insert(name.to_ascii_lowercase(), out.len());
                    out.push((name, vec![p]));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    out
}

/// Is `p` in the content folder (a mod) rather than the OMSI folder?
/// (An archive used in place lies in the content folder's `Archives` too.)
fn in_content(p: &Path) -> bool {
    content_dir().map(|c| p.starts_with(c)).unwrap_or(false)
}

// ---------------------------------------------------------------------------------------
// mods: sorting a mod's folders into the content folder, the way it would be copied into
// an OMSI 2 installation by hand

#[derive(Serialize, Clone, Debug)]
pub struct ModsStatus {
    pub content_dir: String,
    /// (folder, number of entries)
    pub folders: Vec<(String, usize)>,
    pub inbox: String,
    /// What lies in the inbox now.
    pub inbox_items: Vec<String>,
    /// Packs waiting in Mods/waiting for the bus they belong to.
    pub waiting: Vec<String>,
    /// Archives used in place (in `<content>/Archives`): (name, size in bytes).
    pub archives: Vec<(String, u64)>,
    /// Free space on the content folder's disk (bytes).
    pub free_bytes: u64,
    /// What an earlier, interrupted install left and was removed now.
    pub cleaned: Vec<String>,
    pub jobs: Vec<install::Progress>,
}

/// Start installing the mod `.zip` at `src` into the content folder in the background (a
/// folder is refused, see `only_a_zip`). A .zip is never unpacked, only put into `Archives` and
/// read in place (`mode` is kept for compatibility and ignored: .rar and .7z are not supported).
pub fn start_install(src: &Path, mode: &str) -> Result<install::Progress> {
    let content =
        content_dir().ok_or_else(|| anyhow!("no game binary configured, so no content folder"))?;
    if !src.exists() {
        return Err(anyhow!("{} does not exist", src.display()));
    }
    only_a_zip(src)?;
    let from_inbox = src.starts_with(content.join("Mods"));
    let job = install::start(
        content,
        root().ok(),
        src.to_path_buf(),
        install::InstallMode::parse(mode),
        from_inbox,
    );
    Ok(job.snapshot())
}

/// What the mod at `src` holds, what is free, and whether a .zip can be used in place.
pub fn inspect_mod(src: &Path) -> Result<install::SourceInfo> {
    let content =
        content_dir().ok_or_else(|| anyhow!("no game binary configured, so no content folder"))?;
    install::inspect(&content, root().ok().as_deref(), src)
}

/// Install the mod at `src` and wait for it (the terminal), printing the progress.
pub fn install_mod_blocking(
    src: &Path,
    mode: &str,
    cancel_after_ms: Option<u64>,
) -> Result<install::Progress> {
    let content =
        content_dir().ok_or_else(|| anyhow!("no game binary configured, so no content folder"))?;
    only_a_zip(src)?;
    Ok(install::run_blocking(
        content,
        root().ok(),
        src.to_path_buf(),
        install::InstallMode::parse(mode),
        cancel_after_ms.map(std::time::Duration::from_millis),
        true,
    ))
}

/// Whether `p` is a `.zip` file (a folder named like one is not).
pub fn is_zip(p: &Path) -> bool {
    p.is_file()
        && p.extension()
            .map(|x| x.eq_ignore_ascii_case("zip"))
            .unwrap_or(false)
}

/// A mod is installed from a `.zip` only, by the page and from the terminal alike: loose
/// files are copied by hand, into the OMSI 2 folder or the content folder.
fn only_a_zip(src: &Path) -> Result<()> {
    if is_zip(src) {
        Ok(())
    } else {
        Err(anyhow!(
            "{} is not a .zip: the launcher installs a .zip only, copy loose files by hand into the OMSI 2 folder or the content folder",
            src.display()
        ))
    }
}

fn inbox_entries(content: &Path) -> Vec<PathBuf> {
    let inbox = content.join("Mods");
    let Ok(rd) = std::fs::read_dir(&inbox) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            !(name.starts_with('.')
                || name.eq_ignore_ascii_case("installed")
                || name.eq_ignore_ascii_case(install::WAITING)
                || name.eq_ignore_ascii_case(install::PLUGINS_HELD)
                || name.eq_ignore_ascii_case(install::UNINSTALLED)
                || name.eq_ignore_ascii_case("README.txt"))
                // (a .zip only: loose files are copied by hand into the OMSI 2 or the content
                // folder, never installed)
                && is_zip(p)
        })
        .collect();
    v.sort();
    v
}

/// (size, newest time, files) of a file or a folder tree.
fn tree_signature(p: &Path) -> (u64, u64, u64) {
    let Ok(md) = std::fs::symlink_metadata(p) else {
        return (0, 0, 0);
    };
    let t = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    if !md.is_dir() {
        return (md.len(), t, 1);
    }
    let mut acc = (0, t, 0);
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let (s, m, n) = tree_signature(&e.path());
            acc = (acc.0 + s, acc.1.max(m), acc.2 + n);
        }
    }
    acc
}

/// The inbox watcher: something dropped into Mods/ is installed once it has stopped
/// growing (the same size and time on two looks at least two seconds apart); packs in
/// Mods/waiting are installed once their bus is. Returns the sources of the jobs started.
fn watch_inbox(content: &Path) -> Vec<String> {
    struct Seen {
        sig: (u64, u64, u64),
        at: std::time::Instant,
        started: bool,
        /// When the signature was last read (a big folder whose install failed is looked
        /// at again only now and then).
        checked: std::time::Instant,
    }
    static SEEN: std::sync::Mutex<Option<std::collections::HashMap<PathBuf, Seen>>> =
        std::sync::Mutex::new(None);
    // a mod deleted from Mods/installed is taken out of the lists (#819)
    let gone = install::uninstall_removed(content);
    for g in &gone {
        log_line(&format!("mods: {g} was deleted from Mods/installed - uninstalled, its folders are in Mods/{}/{g}", install::UNINSTALLED));
    }
    if !gone.is_empty() {
        omsi_cfg::content_changed();
    }
    let mut started = Vec::new();
    let mut guard = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = guard.get_or_insert_with(Default::default);
    let items = inbox_entries(content);
    seen.retain(|p, _| items.contains(p));
    for p in items {
        if install::is_busy(&p) {
            continue;
        }
        let now = std::time::Instant::now();
        if seen
            .get(&p)
            .map(|s| {
                s.started && now.duration_since(s.checked) < std::time::Duration::from_secs(30)
            })
            .unwrap_or(false)
        {
            continue;
        }
        let sig = tree_signature(&p);
        if let Some(s) = seen.get_mut(&p) {
            s.checked = now;
        }
        match seen.get_mut(&p) {
            Some(s) if s.sig == sig => {
                if !s.started && now.duration_since(s.at) >= std::time::Duration::from_secs(2) {
                    s.started = true;
                    install::start(
                        content.to_path_buf(),
                        root().ok(),
                        p.clone(),
                        install::InstallMode::Auto,
                        true,
                    );
                    started.push(p.to_string_lossy().to_string());
                }
            }
            // new, still growing (a copy in progress), or changed after a failed try
            _ => {
                seen.insert(
                    p.clone(),
                    Seen {
                        sig,
                        at: now,
                        started: false,
                        checked: now,
                    },
                );
            }
        }
    }
    started
}

/// Install every .zip in the inbox now, and wait (the terminal's `mods`). A pack an older
/// version kept aside in `Mods/waiting` is a folder: it is not installed (copy it by hand).
pub fn install_inbox_blocking() -> Vec<install::Progress> {
    let Some(content) = content_dir() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in inbox_entries(&content) {
        let job = install::start(
            content.clone(),
            root().ok(),
            p,
            install::InstallMode::Auto,
            true,
        );
        while job.snapshot().finished.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        out.push(job.snapshot());
    }
    out
}

pub fn mods_status() -> Result<ModsStatus> {
    let content =
        content_dir().ok_or_else(|| anyhow!("no game binary configured, so no content folder"))?;
    let cleaned = install::cleanup_stale(&data_dir(), Some(&content));
    let folders = omsi_cfg::CONTENT_FOLDERS
        .iter()
        .map(|f| {
            let n = std::fs::read_dir(content.join(f))
                .map(|rd| {
                    rd.flatten()
                        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
                        .count()
                })
                .unwrap_or(0);
            (f.to_string(), n)
        })
        .collect();
    let names = |v: Vec<PathBuf>| {
        v.iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .collect::<Vec<_>>()
    };
    let waiting: Vec<PathBuf> = std::fs::read_dir(content.join("Mods").join(install::WAITING))
        .map(|rd| rd.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    let mut archives: Vec<(String, u64)> = std::fs::read_dir(content.join(install::ARCHIVES))
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .map(|x| x.eq_ignore_ascii_case("zip"))
                        .unwrap_or(false)
                })
                .map(|e| {
                    (
                        e.file_name().to_string_lossy().to_string(),
                        e.metadata().map(|m| m.len()).unwrap_or(0),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    archives.sort();
    Ok(ModsStatus {
        content_dir: content.to_string_lossy().to_string(),
        folders,
        inbox: content.join("Mods").to_string_lossy().to_string(),
        inbox_items: names(inbox_entries(&content)),
        waiting: names(waiting),
        archives,
        free_bytes: install::free_space(&content).unwrap_or(0),
        cleaned,
        jobs: install::jobs(),
    })
}

/// What the page asks every few seconds: whether the content changed (then it asks for the
/// lists again), the install jobs and the running games. It also starts the inbox installs.
#[derive(Serialize, Clone, Debug)]
pub struct Poll {
    pub stamp: String,
    pub jobs: Vec<install::Progress>,
    pub instances: Vec<instances::Instance>,
    /// Inbox items whose install started with this poll.
    pub started: Vec<String>,
}

pub fn poll() -> Result<Poll> {
    let content = content_dir();
    let started = content.as_deref().map(watch_inbox).unwrap_or_default();
    let stamp = index::content_stamp(
        &bases(),
        content.as_ref().map(|c| c.join("Mods")).as_deref(),
    );
    Ok(Poll {
        stamp,
        jobs: install::jobs(),
        instances: instances::list(),
        started,
    })
}

// ---------------------------------------------------------------------------------------
// content lists

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MapInfo {
    pub name: String,
    pub friendly: String,
    pub file: String,
    pub description: String,
    pub entry_points: Vec<EntryInfo>,
    /// The depot file (`.hof` name) the map's own buses use, from ailists.cfg.
    pub hof: String,
    /// Installed as a mod (in the content folder).
    #[serde(default)]
    pub installed: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct EntryInfo {
    pub index: i32,
    pub name: String,
}

pub fn list_maps() -> Result<Vec<MapInfo>> {
    root()?;
    let lang = content_language();
    let mut out = Vec::new();
    let mut keys = Vec::new();
    for (folder, dirs) in merged_folders("maps") {
        // a map is one folder: the first copy that has a global.cfg
        let Some(d) = dirs
            .into_iter()
            .find(|d| omsi_cfg::vfs::is_file(&d.join("global.cfg")))
        else {
            continue;
        };
        let key = format!("map|{lang}|{}", d.display());
        let mut stamped = vec![d.clone(), d.join("global.cfg"), d.join("ailists.cfg")];
        stamped.extend(omsi_content::Dsc::candidates(&d.join("global.cfg"), lang));
        let stamp = index::files_stamp(&stamped);
        keys.push(key.clone());
        let info: Option<MapInfo> =
            index::cached(&key, stamp, || (read_map(&d, &folder, lang), Vec::new()));
        out.extend(info);
    }
    index::save("map|", Some(&keys));
    if out.is_empty() {
        log_empty("maps", "global.cfg");
    }
    Ok(out)
}

/// Say in launcher.log where a list that came out empty was looked for: each folder of
/// `rel` and how many entries it has (a player whose lists stay empty sends the log).
fn log_empty(rel: &str, what: &str) {
    let places: Vec<String> = bases()
        .iter()
        .map(|b| {
            let d = b.join(rel);
            match omsi_cfg::vfs::list_dir(&d) {
                Some(l) => format!("{} ({} entries)", d.display(), l.len()),
                None => format!(
                    "{} (cannot be read: {})",
                    d.display(),
                    std::fs::read_dir(&d)
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_else(|| "not a folder".into())
                ),
            }
        })
        .collect();
    log_line(&format!(
        "{rel}: nothing with a {what} found in {}",
        if places.is_empty() {
            "no folder (no OMSI 2 folder and no content folder)".to_string()
        } else {
            places.join(", ")
        }
    ));
}

fn read_map(d: &Path, folder: &str, lang: &str) -> Option<MapInfo> {
    let g = match omsi_map::GlobalCfg::load(&d.join("global.cfg")) {
        Ok(g) => g,
        Err(e) => {
            log_line(&format!(
                "maps: {} cannot be read ({e:#}) - not listed",
                d.join("global.cfg").display()
            ));
            return None;
        }
    };
    // `global_ENG.dsc` (the language of the settings) names and describes the map
    let dsc = omsi_content::Dsc::find(&d.join("global.cfg"), lang);
    let friendly = dsc
        .as_ref()
        .and_then(|x| x.name.first().cloned())
        .unwrap_or_else(|| g.friendly_name.trim().to_string());
    let description = dsc
        .map(|x| x.description)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| g.description.trim().to_string());
    let mut entries: Vec<EntryInfo> = g
        .entry_points
        .iter()
        .map(|e| EntryInfo {
            index: e.index,
            name: e.name.trim().to_string(),
        })
        .collect();
    // the game's --entry is the position in the list, not the index field; several
    // entries often share a name (one per stop position), so number them
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let total: std::collections::HashMap<String, usize> =
        entries
            .iter()
            .fold(std::collections::HashMap::new(), |mut m, e| {
                *m.entry(e.name.clone()).or_default() += 1;
                m
            });
    for (i, e) in entries.iter_mut().enumerate() {
        e.index = i as i32;
        let n = seen.entry(e.name.clone()).or_default();
        *n += 1;
        if total.get(&e.name).copied().unwrap_or(0) > 1 {
            e.name = format!("{} ({})", e.name, n);
        }
    }
    // (the depot groups' first: a plain car group's name line is no depot)
    let hof = omsi_map::ailists::AiLists::load(&d.join("ailists.cfg"))
        .ok()
        .and_then(|l| {
            l.groups
                .iter()
                .filter(|g| g.is_depot)
                .chain(l.groups.iter())
                .find_map(|g| g.hof.clone())
        })
        .unwrap_or_default();
    Some(MapInfo {
        name: if g.name.trim().is_empty() {
            folder.to_string()
        } else {
            g.name.trim().to_string()
        },
        friendly,
        file: format!("maps/{folder}/global.cfg"),
        description,
        entry_points: entries,
        hof,
        installed: in_content(d),
    })
}

/// The most characters of an author's description kept: only a guard against a runaway file,
/// well past any real description (the page scrolls it whole; it was cut at 600 before).
const VEHICLE_DESCRIPTION_MAX: usize = 20_000;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct VehicleInfo {
    pub name: String,
    pub manufacturer: String,
    pub type_name: String,
    pub file: String,
    pub folder: String,
    pub description: String,
    /// The original third [friendlyname] line, shown for the bus's standard paint.
    #[serde(default)]
    pub default_paint: String,
    pub paints: Vec<String>,
    pub hofs: Vec<String>,
    /// Installed as a mod (the bus file is in the content folder).
    #[serde(default)]
    pub installed: bool,
    /// Vehicle packs this bus borrows parts from that are not installed (the Ahlheim
    /// Citaro's dashboard, steering wheel and ticket machine come from `Urbino_II`): it
    /// drives, but with holes in the cockpit, as it would in OMSI.
    #[serde(default)]
    pub missing_packs: Vec<String>,
    /// The fleet numbers of the bus's `[number]` list with the plate each comes with
    /// (OMSI's number combo in the vehicle dialog; empty: the bus has no list).
    #[serde(default)]
    pub numbers: Vec<(String, String)>,
    /// The file has the `[depot_physics]` key: the bus runs Project Depot Physics when the
    /// player drives it, whatever the setting says (spec 002, FR-008a).
    #[serde(default)]
    pub depot_physics: bool,
}

/// Names in older vehicle packs use underscores as spaces.
pub fn display_bus_name(name: &str) -> String {
    name.replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The displayed vehicle type, using its file name when [friendlyname] leaves it empty.
pub fn vehicle_type_label(type_name: &str, path: &Path) -> String {
    if type_name.trim().is_empty() {
        display_bus_name(&path.file_stem().unwrap_or_default().to_string_lossy())
    } else {
        display_bus_name(type_name)
    }
}

/// The model file `model` read once: what it says and the vehicle packs it borrows parts from
/// that are installed nowhere. None when it cannot be read.
fn read_model(model: &Path) -> Option<(omsi_model::Model, Vec<String>)> {
    let bytes = omsi_cfg::vfs::read(model).ok()?;
    let parsed = omsi_model::Model::parse(&omsi_cfg::CfgFile::from_bytes(model, &bytes));
    let packs = missing_packs_of(model, &omsi_cfg::decode_text(&bytes));
    Some((parsed, packs))
}

/// The vehicle packs whose parts the model file `model` (its text `text`) names and that are
/// installed nowhere.
fn missing_packs_of(model: &Path, text: &str) -> Vec<String> {
    let dir = model.parent().unwrap_or(Path::new("."));
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if !l.starts_with("..") {
            continue;
        }
        let p = omsi_cfg::resolve_path(dir, l);
        // (the game also finds a part from the model's parent folders - `<vehicle>/model`
        // and the vehicle folder for a cfg in `model/Configuration Files`: mesh_path)
        let found = |d: &Path| omsi_cfg::vfs::is_file(&omsi_cfg::resolve_path(d, l));
        if omsi_cfg::vfs::is_file(&p) || dir.ancestors().skip(1).take(2).any(found) {
            continue;
        }
        if let Some(pack) = omsi_cfg::missing_vehicle_pack(&p) {
            if !out.contains(&pack) {
                out.push(pack);
            }
        }
    }
    out
}

/// `[item]` names of every `.cti` in the model's `[CTC]` folders (in every content root):
/// the paint schemes, and the folders they were read from.
fn paint_schemes(
    vehicle: &omsi_vehicle::Vehicle,
    model: &omsi_model::Model,
) -> (Vec<String>, Vec<PathBuf>) {
    let mut names: Vec<String> = Vec::new();
    let mut dirs_read: Vec<PathBuf> = Vec::new();
    for c in &model.ctc {
        let dir = omsi_cfg::resolve_path(vehicle.dir(), &c.path);
        let mut files: Vec<PathBuf> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut copies = omsi_cfg::mirrored_dirs(&dir);
        if !copies.contains(&dir) {
            copies.push(dir.clone());
        }
        for d in copies {
            dirs_read.push(d.clone());
            let Some(list) = omsi_cfg::vfs::list_dir(&d) else {
                continue;
            };
            let mut here: Vec<PathBuf> = list
                .into_iter()
                .map(|(n, _)| d.join(n))
                .filter(|p| {
                    p.extension()
                        .map(|e| e.eq_ignore_ascii_case("cti"))
                        .unwrap_or(false)
                })
                .collect();
            here.sort();
            for f in here {
                if seen.insert(
                    f.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase(),
                ) {
                    files.push(f);
                }
            }
        }
        for f in files {
            let Ok(cfg) = omsi_cfg::CfgFile::read(&f) else {
                continue;
            };
            let mut r = cfg.reader();
            while let Some(k) = r.next_keyword() {
                if k == "item" {
                    let name = r.str().trim().to_string();
                    if !name.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                        names.push(name);
                    }
                }
            }
        }
    }
    dirs_read.sort();
    dirs_read.dedup();
    (names, dirs_read)
}

/// The `[name]`s of the depot files in the top-level `HOFs/` folder of every content root
/// (shared by all vehicles; a higher-priority root's file hides the same file name lower down).
fn shared_depot_names() -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut names = Vec::new();
    for base in bases() {
        let dir = base.join("HOFs");
        let mut list = omsi_cfg::vfs::list_dir(&dir).unwrap_or_default();
        list.sort();
        for (n, is_dir) in list {
            let file = n.to_string_lossy().to_ascii_lowercase();
            if is_dir || !file.ends_with(".hof") || !seen.insert(file) {
                continue;
            }
            if let Some(name) = omsi_vehicle::Hof::read_name(&dir.join(&n)) {
                names.push(name.trim().to_string());
            }
        }
    }
    names
}

/// The launcher's log, `~/.depot/launcher.log`: written by the launcher and by the preview
/// helper it starts, each line saying which of the two wrote it.
pub fn launcher_log_path() -> PathBuf {
    data_dir().join("launcher.log")
}

/// A line of `launcher.log` for `line` said by `source` at `now` (seconds since the epoch).
pub fn launcher_log_line(now: u64, source: &str, line: &str) -> String {
    format!("{now} [{source}] {line}\n")
}

/// This program's one handle on `launcher.log`, opened at its first line: every line of the
/// launcher goes through it, so the file's cap is counted in one place.
static OWN_LOG: std::sync::Mutex<Option<omsi_cfg::logfile::CappedFile>> =
    std::sync::Mutex::new(None);

/// Write `bytes` (whole lines) to `launcher.log` through this program's handle. The file is
/// opened to append and a line goes out in one write, so lines of the launcher and of the
/// helper, written at the same time, do not break into each other; past the cap the file
/// gets the truncation marker and nothing more. The user's folder and name are written as
/// their placeholders.
fn write_own_log(bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut own = OWN_LOG.lock().unwrap_or_else(|e| e.into_inner());
    if own.is_none() {
        *own = Some(omsi_cfg::logfile::CappedFile::open(
            &launcher_log_path(),
            omsi_cfg::logfile::LOG_CAP_BYTES,
        )?);
    }
    // (the user's folder and name as placeholders, like every log)
    let redactor = omsi_cfg::logfile::Redactor::of_this_machine();
    // (bytes that are no text are made text first: nothing passes without the replacement)
    let text = String::from_utf8_lossy(bytes);
    match own.as_mut() {
        Some(f) => f.write_all(redactor.redact(&text).as_bytes()),
        None => Ok(()),
    }
}

/// `text` as it may leave the computer in a report (a copied crash report, an exported
/// integrity report): the user's folder, the account's name and the computer's name replaced
/// by their placeholders, as in the logs.
pub fn redact_for_report(text: &str) -> String {
    omsi_cfg::logfile::Redactor::of_this_machine()
        .redact(text)
        .into_owned()
}

/// Where the launcher's logger writes: `launcher.log`, through the handle `log_line` uses.
pub struct LauncherLog;

impl std::io::Write for LauncherLog {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        write_own_log(buf).map(|_| buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// One line into ~/.depot/launcher.log.
fn log_line(line: &str) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = write_own_log(launcher_log_line(now, "launcher", line).as_bytes());
}

/// Puts the depot files of the root folders `hof`/`hofs` (any letter case) beside every
/// playable vehicle in `vehicles` (the buses `list_vehicles` returned; never AI-only ones),
/// in the content folder's copy of the vehicle's folder: the OMSI 2 folder is never written
/// to. Once per run of the launcher; meant for a background thread. See [`hof_sync`].
pub fn auto_sync_hofs(vehicles: &[VehicleInfo]) -> Option<hof_sync::Summary> {
    // (set before looking: a folder changed under Setup meanwhile is taken up at the next start)
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    let (root, content) = (root().ok()?, content_dir()?);
    // (links resolved: the check is on the real folders, whatever their spelling or links)
    let (real_root, real_content) = (resolved(&root), resolved(&content));
    if within(&real_content, &real_root) {
        log_line("hof sync: skipped, the content folder is in the OMSI 2 folder (which is never written to)");
        return None;
    }
    let sources = hof_sync::source_files(&[content.clone(), root.clone()]);
    if sources.is_empty() {
        return None;
    }
    let bases: Vec<PathBuf> = bases();
    let mut refused = 0;
    let mut overlay_folder: Vec<(PathBuf, String)> = Vec::new();
    let dirs: Vec<hof_sync::VehicleDir> = vehicles
        .iter()
        .filter_map(|v| {
            let rel = v.file.rsplit_once('/')?.0;
            let Some(overlay) = sync_destination(&content, &real_content, &real_root, rel) else {
                refused += 1;
                return None;
            };
            let existing = bases
                .iter()
                .map(|b| hof_sync::local_dir(b, rel))
                .filter(|p| p != &overlay && p.is_dir())
                .collect();
            overlay_folder.push((overlay.clone(), v.folder.clone()));
            Some(hof_sync::VehicleDir { overlay, existing })
        })
        .collect();
    let mut sum = hof_sync::sync(&sources, &dirs);
    // (only the vehicles whose folder got a file are read again)
    sum.folders = hof_sync::affected_folders(&sum.changed, &overlay_folder);
    let note = if refused > 0 {
        format!(" ({refused} folder(s) refused: they lead into the OMSI 2 folder)")
    } else {
        String::new()
    };
    log_line(&(sum.line() + &note));
    Some(sum)
}

/// The folder of the vehicle folder `rel` in the content folder, where synced depot files go;
/// None when it (links resolved) is not inside the content folder or is inside the OMSI 2
/// folder, e.g. a folder of the content folder that is a link into the installation.
fn sync_destination(
    content: &Path,
    real_content: &Path,
    real_root: &Path,
    rel: &str,
) -> Option<PathBuf> {
    let overlay = hof_sync::local_dir(content, rel);
    let real = resolved(&overlay);
    (within(&real, real_content) && !within(&real, real_root)).then_some(overlay)
}

/// The buses of the vehicle folders `folders` (by name), read again: after the depot files
/// were synced into some of them, only these are read, not every vehicle folder.
pub fn reread_vehicles(folders: &[String]) -> Vec<VehicleInfo> {
    let lang = content_language();
    let shared_hofs = shared_depot_names();
    let mut out = Vec::new();
    for (folder, dirs) in merged_folders("Vehicles") {
        if !folders.iter().any(|f| f.eq_ignore_ascii_case(&folder)) {
            continue;
        }
        let (mut list, _) = read_vehicle_folder(&folder, &dirs, &lang);
        for v in list.iter_mut() {
            for name in &shared_hofs {
                if !v.hofs.iter().any(|h| h.eq_ignore_ascii_case(name)) {
                    v.hofs.push(name.clone());
                }
            }
        }
        out.extend(list);
    }
    out
}

/// What the content index's entries of vehicle folders begin with: the saves that drop the
/// entries of folders gone use it, so it must be the start of every key `vehicle_folder_key`
/// makes.
pub const VEHICLE_KEYS: &str = "bus5|";

/// The content index's key of a vehicle folder (all its copies `dirs`) read in language `lang`.
pub fn vehicle_folder_key(lang: &str, dirs: &[PathBuf]) -> String {
    format!(
        "{VEHICLE_KEYS}{lang}|{}",
        dirs.iter()
            .map(|d| d.to_string_lossy())
            .collect::<Vec<_>>()
            .join("|")
    )
}

pub fn list_vehicles() -> Result<Vec<VehicleInfo>> {
    list_vehicles_progress(|_, _, _| {})
}

/// The depot files (by `[name]`) beside bus `bus` (relative to `root`) whose IBIS trips carry
/// line `line`, the fullest first, read once per bus and line.
pub fn depot_names_with_line(root: &Path, bus: &str, line: &str) -> Vec<String> {
    type Cache = std::collections::HashMap<(PathBuf, String, String), Vec<String>>;
    static CACHE: std::sync::LazyLock<std::sync::Mutex<Cache>> =
        std::sync::LazyLock::new(Default::default);
    let key = (root.to_path_buf(), bus.to_string(), line.to_string());
    if let Some(v) = CACHE.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return v.clone();
    }
    let file = omsi_cfg::resolve_path(root, bus);
    let found: Vec<String> = file
        .parent()
        .map(|dir| {
            let mut hofs: Vec<omsi_vehicle::Hof> = omsi_vehicle::hof::depot_files(dir)
                .into_iter()
                .filter_map(|p| omsi_vehicle::Hof::load(&p).ok())
                .filter(|h| h.has_line(line))
                .collect();
            hofs.sort_by_key(|h| std::cmp::Reverse(h.info_trips.len()));
            hofs.into_iter()
                .map(|h| h.name.trim().to_string())
                .collect()
        })
        .unwrap_or_default();
    CACHE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, found.clone());
    found
}

/// The buses, as `list_vehicles`, with `progress` told after every few folders what they
/// held, how many folders are done and how many there are: a big installation's first
/// reading (thousands of vehicle folders, nothing in the cache yet) takes minutes, and the
/// page showed nothing at all until the last folder was read.
pub fn list_vehicles_progress(
    progress: impl Fn(&[VehicleInfo], usize, usize),
) -> Result<Vec<VehicleInfo>> {
    use rayon::prelude::*;
    root()?;
    let lang = content_language();
    let folders = merged_folders("Vehicles");
    let shared_hofs = shared_depot_names();
    let keys: Vec<String> = folders
        .iter()
        .map(|(_, dirs)| vehicle_folder_key(&lang, dirs))
        .collect();
    let read = |(folder, dirs): &(String, Vec<PathBuf>), key: &String| -> Vec<VehicleInfo> {
        // the stamp covers every copy of the folder and their direct entries (Model/,
        // Texture/ ...); the paint folders the entry read are its dependencies
        let mut stamped: Vec<PathBuf> = dirs.clone();
        for d in dirs {
            if let Some(list) = omsi_cfg::vfs::list_dir(d) {
                let mut subs: Vec<PathBuf> = list
                    .into_iter()
                    .filter(|(_, is_dir)| *is_dir)
                    .map(|(n, _)| d.join(n))
                    .collect();
                subs.sort();
                stamped.extend(subs);
            }
        }
        index::cached(key, index::folder_stamp(&stamped), || {
            read_vehicle_folder(folder, dirs, lang)
        })
    };
    // folders side by side (the files of one wait for the disk while another's are parsed),
    // a handful of threads so that a hard disk is not sent seeking all over
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(4)
                .clamp(2, 8),
        )
        .build()
        .ok();
    let mut out = Vec::new();
    let total = folders.len();
    let mut done = 0;
    let mut saved = std::time::Instant::now();
    for (chunk, chunk_keys) in folders.chunks(32).zip(keys.chunks(32)) {
        let lists: Vec<Vec<VehicleInfo>> = match &pool {
            Some(pool) => pool.install(|| {
                chunk
                    .par_iter()
                    .zip(chunk_keys.par_iter())
                    .map(|(f, k)| read(f, k))
                    .collect()
            }),
            None => chunk
                .iter()
                .zip(chunk_keys.iter())
                .map(|(f, k)| read(f, k))
                .collect(),
        };
        let mut batch: Vec<VehicleInfo> = lists.into_iter().flatten().collect();
        // the shared depot files after each bus's own (as the game offers them,
        // `omsi_vehicle::hof::depot_files`; a bus's own of the same name wins) - after the
        // cache, whose stamps cover only the vehicle folders
        for v in batch.iter_mut() {
            for name in &shared_hofs {
                if !v.hofs.iter().any(|h| h.eq_ignore_ascii_case(name)) {
                    v.hofs.push(name.clone());
                }
            }
        }
        done += chunk.len();
        // what was read is kept every few seconds: a first reading left half-way (the
        // launcher closed) starts from there the next time
        if saved.elapsed().as_secs() >= 10 {
            index::save(VEHICLE_KEYS, None);
            saved = std::time::Instant::now();
        }
        progress(&batch, done, total);
        out.extend(batch);
    }
    index::save(VEHICLE_KEYS, Some(&keys));
    if out.is_empty() {
        log_empty("Vehicles", ".bus file");
    }
    Ok(out)
}

/// The buses of one vehicle folder (all its copies; a bus file in the content folder hides
/// the one of the same name in the OMSI folder), and the folders read besides its own.
fn read_vehicle_folder(
    folder: &str,
    dirs: &[PathBuf],
    lang: &str,
) -> (Vec<VehicleInfo>, Vec<PathBuf>) {
    // Every file of the folder and of the folders in it, however deep: OMSI's bus list looks
    // for `*.bus` and `*.ovh` under Vehicles to any depth (the search
    // goes 255 levels deep) - `Vehicles\Pack\Variant\x.bus` was not listed here (#137). A file of
    // the content folder hides the one at the same place in the installation.
    fn walk(d: &Path, rel: &str, depth: u32, out: &mut Vec<(String, PathBuf)>) {
        let mut list = omsi_cfg::vfs::list_dir(d).unwrap_or_default();
        list.sort();
        for (n, is_dir) in list {
            let name = n.to_string_lossy().to_string();
            let r = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if is_dir {
                if depth > 0 && !name.starts_with('.') {
                    walk(&d.join(&n), &r, depth - 1, out);
                }
            } else {
                out.push((r, d.join(&n)));
            }
        }
    }
    let mut files: Vec<PathBuf> = Vec::new();
    let mut rel_of: std::collections::HashMap<PathBuf, String> = std::collections::HashMap::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for d in dirs {
        let mut here = Vec::new();
        walk(d, "", 8, &mut here);
        for (r, f) in here {
            if seen.insert(r.to_ascii_lowercase()) {
                rel_of.insert(f.clone(), r);
                files.push(f);
            }
        }
    }
    let mut out = Vec::new();
    let mut deps = Vec::new();
    if !files.iter().any(|f| {
        f.extension()
            .map(|e| e.eq_ignore_ascii_case("bus") || e.eq_ignore_ascii_case("ovh"))
            .unwrap_or(false)
    }) {
        // textures, or a repaint for a bus that is not installed: nothing to drive
        log_line(&format!("vehicles: Vehicles/{folder} has no .bus file (a repaint or textures for a bus that is not installed?) - not listed"));
        return (out, deps);
    }
    // the depot files beside each bus (a bus in a folder of the pack: those of its folder,
    // else those of the pack's own)
    let hof_dir = |f: &PathBuf| {
        rel_of
            .get(f)
            .map(|r| {
                r.rsplit_once('/')
                    .map(|(d, _)| d.to_ascii_lowercase())
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    };
    let mut hofs_in: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for f in files.iter().filter(|f| {
        f.extension()
            .map(|e| e.eq_ignore_ascii_case("hof"))
            .unwrap_or(false)
    }) {
        // (the name alone: UK depot files carry megabytes of trips)
        if let Some(name) = omsi_vehicle::Hof::read_name(f) {
            hofs_in
                .entry(hof_dir(f))
                .or_default()
                .push(name.trim().to_string());
        }
    }
    // OMSI offers what has a [friendlyname]: never the rear section of an articulated bus
    // (its front brings it along), an AI-only variant or a car
    for (f, v) in omsi_vehicle::vehicle::offered_vehicles(&files) {
        let f = &f;
        let stem = f
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        // a vehicle file whose model is not there would load as nothing
        let model = v.model.as_ref().map(|m| omsi_cfg::resolve_path(v.dir(), m));
        if !model
            .as_ref()
            .map(|m| omsi_cfg::vfs::is_file(m))
            .unwrap_or(false)
        {
            log_line(&format!(
                "vehicles: {} - its model {} is missing, not listed",
                f.display(),
                model
                    .map(|m| m.display().to_string())
                    .unwrap_or_else(|| "(none)".into())
            ));
            continue;
        }
        let rel = format!(
            "Vehicles/{}/{}",
            folder,
            rel_of.get(f).cloned().unwrap_or_else(|| f
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string())
        );
        let hofs = hofs_in
            .get(&hof_dir(f))
            .or_else(|| hofs_in.get(""))
            .cloned()
            .unwrap_or_default();
        let name = format!("{} {}", v.manufacturer.trim(), v.type_name.trim())
            .trim()
            .to_string();
        // (the model file read once for its paint folders and the packs it borrows from)
        let read = model.as_deref().and_then(read_model);
        let (paints, paint_dirs) = read
            .as_ref()
            .map(|(m, _)| paint_schemes(&v, m))
            .unwrap_or_default();
        deps.extend(paint_dirs);
        // `<bus>_ENG.dsc` beside the bus file (the language of the settings) describes it
        let description = omsi_content::Dsc::find(f, lang)
            .map(|x| x.description)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| v.description.trim().to_string());
        let missing_packs = read.map(|(_, packs)| packs).unwrap_or_default();
        if !missing_packs.is_empty() {
            log_line(&format!(
                "vehicles: {} borrows parts from packs that are not installed: {}",
                f.display(),
                missing_packs.join(", ")
            ));
        }
        out.push(VehicleInfo {
            name: if name.is_empty() { stem.clone() } else { name },
            manufacturer: v.manufacturer.trim().to_string(),
            type_name: v.type_name.trim().to_string(),
            file: rel,
            folder: folder.to_string(),
            description: description.chars().take(VEHICLE_DESCRIPTION_MAX).collect(),
            default_paint: v.default_paint.trim().to_string(),
            paints,
            hofs,
            installed: in_content(f),
            missing_packs,
            numbers: v.numbers_with_plates(),
            depot_physics: v.depot_physics,
        });
    }
    deps.sort();
    deps.dedup();
    // the folders themselves are stamped by the caller
    deps.retain(|d| !dirs.contains(d));
    (out, deps)
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WeatherInfo {
    pub name: String,
    pub file: String,
    pub description: String,
    pub fog_m: f32,
    pub temp: f32,
    pub clouds: String,
    pub precip: String,
    pub snow: bool,
    #[serde(default)]
    pub installed: bool,
}

pub fn list_weather() -> Result<Vec<WeatherInfo>> {
    root()?;
    let mut out = Vec::new();
    let mut keys = Vec::new();
    let lang = content_language();
    let mut files: Vec<PathBuf> = merged_entries("Weather")
        .into_iter()
        .filter(|p| {
            p.extension()
                .map(|e| e.eq_ignore_ascii_case("owt"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    for f in files {
        // the description in the settings' language lives in `<name>_ENG.dsc`
        let mut stamped = vec![f.clone()];
        stamped.extend(omsi_content::Dsc::candidates(&f, lang));
        let key = format!("wx|{lang}|{}", f.display());
        keys.push(key.clone());
        let info: Option<WeatherInfo> = index::cached(&key, index::files_stamp(&stamped), || {
            (read_weather(&f, lang), Vec::new())
        });
        out.extend(info);
    }
    index::save("wx|", Some(&keys));
    Ok(out)
}

fn read_weather(f: &Path, lang: &str) -> Option<WeatherInfo> {
    let w = omsi_content::weather::Weather::load(f).ok()?;
    let stem = f.file_stem().unwrap().to_string_lossy().to_string();
    // (the `[name]` of the file is not part of the description: "Ground Fog Heavy ground fog ...")
    let description = omsi_content::Dsc::find(f, lang)
        .map(|x| x.description.replace('\n', " "))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| w.description.replace('\n', " "));
    let precip = match w.precip.first().copied().unwrap_or(0.0) as i32 {
        1 => format!(
            "rain {:.0}%",
            w.precip.get(1).copied().unwrap_or(0.0) / 255.0 * 100.0
        ),
        2 => format!(
            "snow {:.0}%",
            w.precip.get(1).copied().unwrap_or(0.0) / 255.0 * 100.0
        ),
        _ => "dry".into(),
    };
    Some(WeatherInfo {
        name: stem.trim_start_matches('#').to_string(),
        file: format!("Weather/{}", f.file_name().unwrap().to_string_lossy()),
        description,
        fog_m: w.fog.0,
        temp: w.temp.0,
        clouds: if w.clouds.0.trim().starts_with("-1") {
            "clear".into()
        } else {
            w.clouds.0.trim().to_string()
        },
        precip,
        snow: w.snow,
        installed: in_content(f),
    })
}

/// The content language of the settings (`language=`, English by default): which
/// `<file>_<LANG>.dsc` names and describes maps, buses and weathers.
fn content_language() -> &'static str {
    let text = std::fs::read_to_string(data_dir().join("settings.cfg")).ok();
    language_code(
        settings_from_text(text.as_deref())["language"]
            .as_str()
            .unwrap_or("ENG"),
    )
}

// ---------------------------------------------------------------------------------------
// timetable: lines, tours, trips and the roadbook

#[derive(Serialize, Clone, Debug)]
pub struct StopInfo {
    /// The stop's object on the map (where it stands: the Timetable page's map).
    pub id: i64,
    pub name: String,
    pub arr: f64,
    pub dep: f64,
    /// The bus stops here; false for a station the profile has it pass
    /// (`[profile_otherstopping] 2`: every station of a depot run).
    pub stops: bool,
}

/// One trip of a tour, as OMSI's timetable dialog lists it: when it leaves, from where to
/// where, on which line, and the trip's (route's) own name.
#[derive(Serialize, Clone, Debug)]
pub struct TripInfo {
    /// The trip file's name ("4 Liman-ZS"): the name the map gives the route.
    pub name: String,
    /// Its place in the tour, 1 = the first (what `--trip` takes, as does its departure).
    pub index: usize,
    /// The line its displays show (a depot run has none).
    pub line: String,
    /// First and last stop.
    pub from: String,
    pub terminus: String,
    pub departure: f64,
    pub arrival: f64,
    pub stops: Vec<StopInfo>,
    pub km: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct TourInfo {
    pub number: String,
    pub ai_group: String,
    pub first: f64,
    pub last: f64,
    /// The days it runs, in words ("Mon-Fri", "Sat", "daily", ...), from its validity mask.
    pub days: String,
    /// It runs on the date asked for (the game's timetable has only these tours that day).
    pub runs: bool,
    /// The first date from the one asked for on which it runs (`YYYY-MM-DD`): the game's
    /// timetable dialog lists only the tours of the chosen day, so a
    /// tour of another day is picked by moving the date to it.
    pub next_run: Option<String>,
    pub trips: Vec<TripInfo>,
}

#[derive(Serialize, Clone, Debug)]
pub struct LineInfo {
    pub name: String,
    pub user_allowed: bool,
    pub termini: Vec<String>,
    pub tours: Vec<TourInfo>,
}

/// The date the game starts on without `--date` (its clock's default, day 150 of 1989), and
/// the launcher's own default date.
pub const DEFAULT_DATE: &str = "1989-05-30";

/// A trip as a map picture needs it: the map's own road pieces the trip drives, in order,
/// and its stops.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TripPath {
    /// The road pieces it drives, in order (the shared piece of two links appears once).
    pub route: Vec<RoadPiece>,
    /// The stop objects the trip calls at, in order.
    pub stops: Vec<i64>,
    /// How many stretches from one stop to the next the timetable has no road for (no
    /// station link between them, or one without a step): nothing can be drawn there.
    pub missing: usize,
}

/// One spline of the map a trip drives over: its id in its tile, which `[path]` of it the
/// trip uses, and the tile's place in `global.cfg`'s `[map]` list. It is the game's own
/// `LaneKey` (`schedule::steps_of` builds the same three fields), so the launcher's map
/// picture can find the very lane the game would drive the trip on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RoadPiece {
    pub tile_x: i32,
    pub tile_y: i32,
    pub spline: i64,
    /// The `[path]` of that spline's `.sli` the trip drives (the game's own lane).
    pub path: u16,
}

/// The route of trip `trip` of the map `map` on `date`: its road pieces and its stops.
/// The trip's own track (`.ttr`) when it names one - trains, ferries, and the type-1 trips
/// of mod maps - else the station links between its stops, as the game walks them.
pub fn trip_path(map: &str, date: &str, trip: &str) -> Result<TripPath> {
    Ok(trip_paths(map, date, &[trip])?.pop().unwrap_or_default())
}

/// The routes of several trips of the map `map` on `date`, in the order asked (a trip the
/// timetable does not have: an empty one): the timetable is read once for all of them.
pub fn trip_paths(map: &str, date: &str, trips: &[&str]) -> Result<Vec<TripPath>> {
    let map_dir = resolve_content(map)?
        .parent()
        .map(|p| p.to_path_buf())
        .context("map folder")?;
    let date = if date.trim().is_empty() {
        DEFAULT_DATE
    } else {
        date.trim()
    };
    let code = omsi_map::date_code(date)
        .with_context(|| format!("'{date}' is not a date (YYYY-MM-DD)"))?;
    let chrono = omsi_map::active_chrono_dirs(&map_dir, code);
    let off = omsi_map::chrono_deactivated_lines(&chrono);
    let data = omsi_timetable::TimetableData::load_with_chrono(&map_dir, &chrono, &off);
    // the tile of a path step is the index of its entry in `[map]`, as the game reads it
    let tiles = omsi_map::GlobalCfg::load(&map_dir.join("global.cfg"))
        .map(|g| g.raw_tiles)
        .unwrap_or_default();
    Ok(trips
        .iter()
        .map(|trip| path_of(&data, &tiles, trip))
        .collect())
}

/// The route of trip `trip` of a map's timetable `data`, whose `[map]` list is `tiles`.
fn path_of(data: &omsi_timetable::TimetableData, tiles: &[(i32, i32)], trip: &str) -> TripPath {
    let mut out = TripPath::default();
    let Some(t) = data
        .trips
        .iter()
        .find(|x| x.name.eq_ignore_ascii_case(trip.trim()))
    else {
        return out;
    };
    // a type-1 trip's stations are its own `[station]` records (all of Novi Sad)
    out.stops = if t.stations.is_empty() {
        t.stations_legacy
            .iter()
            .filter_map(|r| r.first()?.trim().parse::<i64>().ok())
            .collect()
    } else {
        t.stations.clone()
    };
    let at = |tile_index: f64| tiles.get(tile_index as usize).copied();
    let track_name = if t.display_name.trim().is_empty() {
        t.name.trim()
    } else {
        t.display_name.trim()
    };
    if let Some(track) = data.tracks.iter().find(|x| {
        x.path
            .file_stem()
            .map(|s| s.to_string_lossy().eq_ignore_ascii_case(track_name))
            .unwrap_or(false)
    }) {
        for e in &track.entries {
            if e.values.len() < 5 {
                continue;
            }
            if let Some(tile) = at(e.values[2]) {
                out.route.push(RoadPiece {
                    tile_x: tile.0,
                    tile_y: tile.1,
                    spline: e.values[0] as i64,
                    path: e.values[1] as u16,
                });
            }
        }
        return out;
    }
    for w in out.stops.windows(2) {
        let Some(link) = data
            .stn_links
            .iter()
            .find(|l| l.from_id == w[0] && l.to_id == w[1])
            .filter(|l| !l.entries.is_empty())
        else {
            out.missing += 1;
            continue;
        };
        for e in &link.entries {
            if e.values.len() < 4 {
                continue;
            }
            let Some(tile) = at(e.values[2]) else {
                continue;
            };
            let p = RoadPiece {
                tile_x: tile.0,
                tile_y: tile.1,
                spline: e.values[0] as i64,
                path: e.values[1] as u16,
            };
            // consecutive links repeat the piece they share
            if out.route.last() != Some(&p) {
                out.route.push(p);
            }
        }
    }
    out
}

/// The lines of a map's timetable on `date` (`YYYY-MM-DD`, the game's default when empty):
/// the chrono folders active that day add their lines and take theirs off, as the game does
/// - Spandau's 1991 timetable change replaces line "5 & 5N" and sixteen others.
pub fn list_lines(map: &str, date: &str) -> Result<Vec<LineInfo>> {
    let map_dir = resolve_content(map)?
        .parent()
        .map(|p| p.to_path_buf())
        .context("map folder")?;
    lines_on(&map_dir, date)
}

fn lines_on(map_dir: &Path, date: &str) -> Result<Vec<LineInfo>> {
    let date = if date.trim().is_empty() {
        DEFAULT_DATE
    } else {
        date.trim()
    };
    let code = omsi_map::date_code(date)
        .with_context(|| format!("'{date}' is not a date (YYYY-MM-DD)"))?;
    let chrono = omsi_map::active_chrono_dirs(map_dir, code);
    let off = omsi_map::chrono_deactivated_lines(&chrono);
    let data = omsi_timetable::TimetableData::load_with_chrono(map_dir, &chrono, &off);
    // which tours run that day: the tour's mask as the game reads it (bits 0-6 Monday to
    // Sunday, 7 a public holiday, 8 school holidays, 9 school days: the original)
    let calendar = omsi_map::Calendar::load(&map_dir.join("Holidays.txt")).unwrap_or_default();
    let day_bit = if calendar.is_holiday(code) {
        1 << 7
    } else {
        1 << weekday(code)
    };
    let school_bit = if calendar.in_holiday_range(code) {
        1 << 8
    } else {
        1 << 9
    };
    let mut out = Vec::new();
    for l in &data.lines {
        let mut termini: Vec<String> = Vec::new();
        let mut tours = Vec::new();
        for t in &l.tours {
            let mask = t.extra.trim().parse::<i32>().unwrap_or(1023);
            let runs_on = |c: i32| {
                let day = if calendar.is_holiday(c) {
                    1 << 7
                } else {
                    1 << weekday(c)
                };
                let school = if calendar.in_holiday_range(c) {
                    1 << 8
                } else {
                    1 << 9
                };
                mask & day != 0 && mask & school != 0
            };
            // (and yesterday's night tour: its trips past 24:00 run today, #1576)
            let night = t.trips.iter().any(|tt| tt.departure >= 24.0 * 60.0);
            let runs = (mask & day_bit != 0 && mask & school_bit != 0)
                || (night && runs_on(day_before(code)));
            let next_run = (0..400)
                .map(|k| add_days(code, k))
                .find(|c| runs_on(*c))
                .map(|c| format!("{:04}-{:02}-{:02}", c / 10000, c / 100 % 100, c % 100));
            let mut trips = Vec::new();
            for tt in &t.trips {
                let Some(trip) = data
                    .trips
                    .iter()
                    .find(|x| x.name.eq_ignore_ascii_case(&tt.trip))
                else {
                    continue;
                };
                let departure = tt.departure as f64 * 60.0;
                let profile = trip
                    .profiles
                    .get(tt.profile.max(0) as usize)
                    .or(trip.profiles.first());
                // its stations: [station_typ2] objects, or the [station] records of a type-1
                // trip (all of Novi Sad), which carry their stop's name themselves
                let legacy: Vec<(i64, String)> = trip
                    .stations_legacy
                    .iter()
                    .filter_map(|r| {
                        Some((
                            r.first()?.trim().parse::<i64>().ok()?,
                            r.get(2).map(|n| n.trim().to_string()).unwrap_or_default(),
                        ))
                    })
                    .collect();
                let stations = trip.station_ids();
                // the times the game runs the trip by: the profile's own minutes, the rest
                // shared out by the lengths of the station links (else the trip's own
                // distances)
                let link = |a: i64, b: i64| {
                    data.stn_links
                        .iter()
                        .find(|k| k.from_id == a && k.to_id == b)
                        .map(|k| k.length)
                };
                let authored = trip.station_distances();
                let times = omsi_timetable::TripTimes::with_distances(
                    &stations,
                    profile,
                    authored.as_deref(),
                    &link,
                );
                let duration = times.duration;
                // (how far it runs: measured as for the times)
                let total = omsi_timetable::station_along(&stations, authored.as_deref(), &link)
                    .last()
                    .copied()
                    .unwrap_or(0.0)
                    .max(1.0);
                let mut stops = Vec::new();
                for (i, id) in stations.iter().enumerate() {
                    let (arr, dep) = times.stations.get(i).copied().unwrap_or_default();
                    let name = data
                        .bus_stops
                        .iter()
                        .find(|b| b.object_id == *id)
                        .map(|b| b.name.trim().to_string())
                        .or_else(|| {
                            legacy
                                .iter()
                                .find(|x| x.0 == *id)
                                .map(|x| x.1.clone())
                                .filter(|n| !n.is_empty())
                        })
                        .unwrap_or_else(|| format!("stop {id}"));
                    stops.push(StopInfo {
                        id: *id,
                        name,
                        arr: departure + arr,
                        dep: departure + dep,
                        stops: times.stops.get(i).copied().unwrap_or(true),
                    });
                }
                if !trip.terminus.trim().is_empty()
                    && !termini.iter().any(|x| x == trip.terminus.trim())
                {
                    termini.push(trip.terminus.trim().to_string());
                }
                let from = stops.first().map(|s| s.name.clone()).unwrap_or_default();
                let index = trips.len() + 1;
                trips.push(TripInfo {
                    name: trip.name.clone(),
                    index,
                    line: trip.line.trim().to_string(),
                    from,
                    terminus: trip.terminus.trim().to_string(),
                    departure,
                    arrival: departure + duration,
                    stops,
                    km: total / 1000.0,
                });
            }
            // (a tour with no trip the timetable knows cannot be driven: not offered)
            if trips.is_empty() {
                continue;
            }
            let first = trips.first().map(|t| t.departure).unwrap_or(0.0);
            let last = trips.last().map(|t| t.arrival).unwrap_or(0.0);
            tours.push(TourInfo {
                number: t.number.clone(),
                ai_group: t.ai_group.clone(),
                first,
                last,
                days: days_of(mask),
                runs,
                next_run,
                trips,
            });
        }
        tours.sort_by(|a, b| a.first.total_cmp(&b.first));
        out.push(LineInfo {
            name: l.name.clone(),
            user_allowed: l.user_allowed,
            termini,
            tours,
        });
    }
    out.sort_by(|a, b| natural_key(&a.name).cmp(&natural_key(&b.name)));
    Ok(out)
}

/// A date code (YYYYMMDD) `k` days later.
fn add_days(code: i32, k: i32) -> i32 {
    let (mut y, mut m, mut d) = (code / 10000, code / 100 % 100, code % 100 + k);
    let len = |y: i32, m: i32| match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    while d > len(y, m) {
        d -= len(y, m);
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    y * 10000 + m * 100 + d
}

/// The date code (YYYYMMDD) of the day before.
fn day_before(code: i32) -> i32 {
    let (y, m, d) = (code / 10000, code / 100 % 100, code % 100);
    if d > 1 {
        return code - 1;
    }
    let (y, m) = if m > 1 { (y, m - 1) } else { (y - 1, 12) };
    let last = match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    y * 10000 + m * 100 + last
}

/// Day of the week of a date code (YYYYMMDD): 0 = Monday … 6 = Sunday, as the game's clock.
fn weekday(code: i32) -> i32 {
    let (mut y, m, d) = (code / 10000, code / 100 % 100, code % 100);
    // Sakamoto's method (0 = Sunday)
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    if m < 3 {
        y -= 1;
    }
    let sunday0 =
        (y + y / 4 - y / 100 + y / 400 + t[((m - 1).clamp(0, 11)) as usize] + d).rem_euclid(7);
    (sunday0 + 6) % 7
}

/// A tour's validity mask in words: "Mon-Fri", "Sat", "Sun", "daily", ...
fn days_of(mask: i32) -> String {
    let week = mask & 0x7f;
    let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
    let mut out = match week {
        0x7f => "daily".to_string(),
        0x1f => "Mon-Fri".to_string(),
        0x3f => "Mon-Sat".to_string(),
        0x60 => "Sat-Sun".to_string(),
        0 => String::new(),
        w => (0..7)
            .filter(|i| w & (1 << i) != 0)
            .map(|i| names[i])
            .collect::<Vec<_>>()
            .join(", "),
    };
    if mask & (1 << 7) != 0 && week != 0x7f {
        out.push_str(if out.is_empty() {
            "holidays"
        } else {
            " & holidays"
        });
    }
    match (mask & (1 << 8) != 0, mask & (1 << 9) != 0) {
        (true, false) => out.push_str(", school holidays"),
        (false, true) => out.push_str(", school days"),
        _ => {}
    }
    out
}

fn natural_key(s: &str) -> (u64, String) {
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    (digits.parse().unwrap_or(u64::MAX), s.to_ascii_lowercase())
}

/// What the driver types into the IBIS for a line, from the bus's depot file: the line
/// code, and for each destination the route code and the terminus code.
#[derive(Serialize, Clone, Debug)]
pub struct IbisInfo {
    pub hof: String,
    pub line_code: String,
    pub routes: Vec<IbisRoute>,
}

#[derive(Serialize, Clone, Debug)]
pub struct IbisRoute {
    pub code: String,
    pub route: String,
    pub name: String,
    pub terminus_code: i32,
    pub terminus: String,
}

pub fn ibis_info(bus: &str, hof_name: &str, line: &str) -> Result<IbisInfo> {
    let bus_path = resolve_content(bus)?;
    let dir = bus_path.parent().context("bus folder")?;
    // the bus's own depot file of that name (every content root's copy of its folder), else
    // the one another bus brings (the game borrows it the same way), else the bus's first
    let hof = omsi_vehicle::hof::depot_in(dir, hof_name)
        .or_else(|| omsi_vehicle::hof::depot_anywhere(hof_name))
        .or_else(|| {
            omsi_vehicle::hof::depot_files(dir)
                .iter()
                .find_map(|f| omsi_vehicle::Hof::load(f).ok())
        })
        .context("no depot file next to the bus")?;
    let hof = &hof;
    let line_digits: String = line.chars().take_while(|c| c.is_ascii_digit()).collect();
    let mut routes = Vec::new();
    for t in &hof.info_trips {
        let matches = t.line.trim().eq_ignore_ascii_case(line.trim())
            || (!line_digits.is_empty()
                && t.code
                    .trim_start_matches('0')
                    .starts_with(line_digits.trim_start_matches('0'))
                && t.code.len() >= line_digits.len());
        if !matches {
            continue;
        }
        let code = omsi_cfg::parse_i32(&t.route);
        let terminus = hof
            .termini
            .iter()
            .find(|x| x.code == code)
            .and_then(|x| x.strings.first().cloned())
            .unwrap_or_default();
        routes.push(IbisRoute {
            code: t.code.clone(),
            route: t.route.clone(),
            name: t.name.clone(),
            terminus_code: code,
            terminus,
        });
    }
    Ok(IbisInfo {
        hof: hof.name.clone(),
        line_code: line_digits,
        routes,
    })
}

// ---------------------------------------------------------------------------------------
// profiles: the driver's personnel file plus the sessions the game writes

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Session {
    pub time: u64,
    pub driver: String,
    pub map: String,
    pub bus: String,
    pub line: Option<String>,
    pub tour: Option<String>,
    pub seconds: f64,
    pub metres: f64,
    pub stops: i32,
    pub early: i32,
    pub late: i32,
    pub tickets: i32,
    pub cash: f64,
    pub crashes: i32,
    pub hurt: i32,
    pub jolts: i32,
    pub driving: f64,
    pub comfort: f64,
    pub ticketing: f64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Profile {
    pub name: String,
    pub file: String,
    pub hours: f64,
    pub km: f64,
    pub xp: i64,
    pub level: i64,
    pub next_level_xp: i64,
    pub stops: i32,
    pub early: i32,
    pub late: i32,
    pub tickets: f64,
    pub cash: f64,
    pub crashes: i32,
    pub hurt: i32,
    pub rating_driving: f64,
    pub rating_comfort: f64,
    pub rating_tickets: f64,
    /// The newest drives (at most 40, the list Profile / Sessions shows).
    pub sessions: Vec<Session>,
    /// How many drives the driver has made, all of them (the Trips tile).
    pub drives: usize,
    pub exists: bool,
}

fn sessions() -> Vec<Session> {
    let dir = data_dir().join("sessions");
    let mut out: Vec<Session> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| std::fs::read_to_string(e.path()).ok())
                .filter_map(|t| serde_json::from_str::<Session>(&t).ok())
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.time.cmp(&a.time));
    out
}

/// Experience: a point per hundred metres, five per stop served on time, two per ticket,
/// minus twenty per crash and fifty per pedestrian; the level grows with the square root.
fn xp_of(s: &Session) -> i64 {
    let on_time = (s.stops - s.early - s.late).max(0) as i64;
    let xp =
        (s.metres / 100.0) as i64 + on_time * 5 + s.tickets as i64 * 2 + (s.seconds / 60.0) as i64
            - s.crashes as i64 * 20
            - s.hurt as i64 * 50
            - s.jolts as i64;
    xp.max(0)
}

fn level_of(xp: i64) -> (i64, i64) {
    let level = ((xp as f64 / 250.0).sqrt().floor() as i64) + 1;
    let next = (level * level) as i64 * 250;
    (level, next)
}

/// Where a driver's personnel file is written: the content folder's `Drivers` (the
/// original installation is only ever read).
fn driver_write_path(root: &Path, name: &str) -> PathBuf {
    content_dir()
        .unwrap_or_else(|| root.to_path_buf())
        .join("Drivers")
        .join(format!("{name}.odr"))
}

/// Where a driver's personnel file is read: the content folder's copy once the game has
/// written one, else the original installation's (the stock `OMSI-Fan.odr`).
fn driver_read_path(root: &Path, name: &str) -> PathBuf {
    let own = driver_write_path(root, name);
    if own.exists() {
        own
    } else {
        root.join("Drivers").join(format!("{name}.odr"))
    }
}

pub fn list_profiles() -> Result<Vec<String>> {
    let root = root()?;
    let odr_names = |dir: PathBuf| -> Vec<String> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .map(|e| e.eq_ignore_ascii_case("odr"))
                            .unwrap_or(false)
                    })
                    .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut names = odr_names(root.join("Drivers"));
    if let Some(c) = content_dir() {
        names.extend(odr_names(c.join("Drivers")));
    }
    for s in sessions() {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(&s.driver)) {
            names.push(s.driver.clone());
        }
    }
    names.sort();
    names.dedup();
    Ok(names)
}

pub fn get_profile(name: &str) -> Result<Profile> {
    let root = root()?;
    let name = name.trim();
    if name.is_empty() {
        return Err(anyhow!("a profile needs a name"));
    }
    let file = driver_read_path(&root, name);
    let driver = omsi_content::driver::Driver::load(&file).ok();
    let mine: Vec<Session> = sessions()
        .into_iter()
        .filter(|s| s.driver.eq_ignore_ascii_case(name))
        .collect();
    let xp: i64 = mine.iter().map(xp_of).sum();
    let (level, next) = level_of(xp);
    let hours = mine.iter().map(|s| s.seconds).sum::<f64>() / 3600.0;
    let (km, stops, early, late, tickets, cash, crashes, hurt, rating) = match &driver {
        Some(d) => (
            d.hektom / 10.0,
            d.bus_stops[0],
            d.bus_stops[1],
            d.bus_stops[2],
            d.tickets[0],
            d.tickets[1],
            d.crashes[0],
            d.crashes[1],
            [
                d.driving_percent(),
                d.comfort_percent().unwrap_or(100.0),
                d.ticket_percent().unwrap_or(100.0),
            ],
        ),
        None => {
            let km = mine.iter().map(|s| s.metres).sum::<f64>() / 1000.0;
            let n = mine.len().max(1) as f64;
            (
                km,
                mine.iter().map(|s| s.stops).sum(),
                mine.iter().map(|s| s.early).sum(),
                mine.iter().map(|s| s.late).sum(),
                mine.iter().map(|s| s.tickets as f64).sum(),
                mine.iter().map(|s| s.cash).sum(),
                mine.iter().map(|s| s.crashes).sum(),
                mine.iter().map(|s| s.hurt).sum(),
                [
                    mine.iter().map(|s| s.driving).sum::<f64>() / n,
                    mine.iter().map(|s| s.comfort).sum::<f64>() / n,
                    mine.iter().map(|s| s.ticketing).sum::<f64>() / n,
                ],
            )
        }
    };
    Ok(Profile {
        name: name.to_string(),
        file: format!("Drivers/{name}.odr"),
        hours,
        km,
        xp,
        level,
        next_level_xp: next,
        stops,
        early,
        late,
        tickets,
        cash,
        crashes,
        hurt,
        rating_driving: rating[0],
        rating_comfort: rating[1],
        rating_tickets: rating[2],
        drives: mine.len(),
        sessions: mine.into_iter().take(40).collect(),
        exists: driver.is_some(),
    })
}

/// Create the personnel file for a new driver (OMSI's own `.odr` format), so that the game
/// can add every run to it.
pub fn create_profile(name: &str, sex: &str) -> Result<Profile> {
    let root = root()?;
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) {
        return Err(anyhow!("the name must be a plain file name"));
    }
    let file = driver_write_path(&root, name);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if !file.exists() && !driver_read_path(&root, name).exists() {
        let d = omsi_content::driver::Driver {
            path: file.clone(),
            name: name.to_string(),
            sex: if sex.trim().is_empty() {
                "M".into()
            } else {
                sex.trim().to_string()
            },
            ..Default::default()
        };
        d.save(&file)?;
    }
    let mut c = load_config();
    c.profile = name.to_string();
    save_config(&c)?;
    get_profile(name)
}

/// Remove only the history belonging to this driver. Unreadable or malformed records
/// have no trustworthy owner and are kept, as are records belonging to other drivers.
fn delete_profile_sessions(dir: &Path, name: &str) -> Result<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let Some(session) = std::fs::read_to_string(entry.path())
            .ok()
            .and_then(|text| serde_json::from_str::<Session>(&text).ok())
        else {
            continue;
        };
        if session.driver.eq_ignore_ascii_case(name) {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Delete the personnel file and its run history. A driver who exists only in the
/// original installation is left there: the original is never written.
pub fn delete_profile(name: &str) -> Result<()> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\', ':']) {
        return Err(anyhow!("the name must be a plain file name"));
    }
    let root = root()?;
    let file = driver_write_path(&root, name);
    if file.exists() {
        std::fs::remove_file(&file)?;
    } else if root
        .join("Drivers")
        .join(format!("{}.odr", name.trim()))
        .exists()
    {
        return Err(anyhow!(
            "'{}' belongs to the original OMSI 2 installation, which is not changed",
            name.trim()
        ));
    }
    delete_profile_sessions(&data_dir().join("sessions"), name)
}

#[cfg(test)]
mod profile_cleanup_tests {
    use super::*;

    #[test]
    fn the_day_before_crosses_months_and_years() {
        assert_eq!(day_before(20261007), 20261006);
        assert_eq!(day_before(20261001), 20260930);
        assert_eq!(day_before(20240301), 20240229);
        assert_eq!(day_before(20260101), 20251231);
    }

    #[test]
    fn deleting_one_driver_keeps_other_and_unowned_runs() {
        let dir = std::env::temp_dir().join(format!("omsi_profile_cleanup_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |file: &str, driver: &str| {
            let session = Session {
                driver: driver.into(),
                ..Default::default()
            };
            std::fs::write(dir.join(file), serde_json::to_vec(&session).unwrap()).unwrap();
        };
        write("mine.json", "Isaac");
        write("mine-case.json", "ISAAC");
        write("other.json", "Isaac S.");
        std::fs::write(dir.join("unknown.json"), "{broken").unwrap();
        std::fs::create_dir_all(dir.join("folder.json")).unwrap();
        delete_profile_sessions(&dir, "isaac").unwrap();
        assert!(!dir.join("mine.json").exists());
        assert!(!dir.join("mine-case.json").exists());
        assert!(dir.join("other.json").exists());
        assert!(dir.join("unknown.json").exists());
        assert!(dir.join("folder.json").is_dir());
        // Repeating deletion, and a profile with no history directory, are harmless.
        delete_profile_sessions(&dir, "Isaac").unwrap();
        delete_profile_sessions(&dir.join("absent"), "Isaac").unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_delete_request_needs_a_plain_profile_name() {
        for name in ["", " ", "../other", "a\\b", "C:other"] {
            assert!(delete_profile(name).is_err());
        }
    }
}

// ---------------------------------------------------------------------------------------
// key bindings: the content folder's Inputs/keyboard.cfg once the page has saved one (the
// game reads that first), else the original installation's, which is never written

/// The key assignment kept beside the settings when no content folder takes it.
fn own_inputs() -> PathBuf {
    omsi_cfg::paths::inputs().unwrap_or_else(|| data_dir().join("Inputs"))
}

fn keyboard_cfg_write_path() -> Result<PathBuf> {
    let cand = content_dir()
        .unwrap_or(root()?)
        .join("Inputs")
        .join("keyboard.cfg");
    if let Some(p) = cand.parent() {
        if (p.exists() || std::fs::create_dir_all(p).is_ok()) && omsi_cfg::is_writable(p) {
            return Ok(cand);
        }
    }
    let fallback = own_inputs().join("keyboard.cfg");
    if let Some(p) = fallback.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    Ok(fallback)
}

fn keyboard_cfg_read_path() -> Result<PathBuf> {
    let own = keyboard_cfg_write_path()?;
    if own.exists() {
        return Ok(own);
    }
    let fallback = own_inputs().join("keyboard.cfg");
    if fallback.exists() {
        return Ok(fallback);
    }
    Ok(omsi_cfg::original_keyboard_cfg(&root()?))
}

fn binding_to_json(b: &omsi_content::input::KeyBinding) -> Value {
    json!({ "action": b.action, "scan_code": b.scan_code, "modifier": b.modifier })
}

fn binding_from_json(v: &Value) -> Option<omsi_content::input::KeyBinding> {
    Some(omsi_content::input::KeyBinding {
        action: v.get("action")?.as_str()?.to_string(),
        scan_code: v.get("scan_code")?.as_i64()? as i32,
        modifier: v.get("modifier").and_then(|x| x.as_i64()).unwrap_or(0) as i32,
    })
}

pub fn get_keybindings() -> Result<Value> {
    let path = keyboard_cfg_read_path()?;
    let k = omsi_content::input::KeyboardCfg::load(&path)?
        .with_game_defaults()
        .with_vr_defaults();
    Ok(
        json!({ "game": k.game.iter().map(binding_to_json).collect::<Vec<_>>(), "vehicles": k.vehicles.iter().map(binding_to_json).collect::<Vec<_>>() }),
    )
}

/// A controls file of the original OMSI 2 as it is (only read: none of the Depot's own
/// actions added), in the shape `get_keybindings` gives.
fn keys_as_they_are(path: &Path) -> Result<Value> {
    let k = omsi_content::input::KeyboardCfg::load(path)?;
    Ok(
        json!({ "game": k.game.iter().map(binding_to_json).collect::<Vec<_>>(), "vehicles": k.vehicles.iter().map(binding_to_json).collect::<Vec<_>>() }),
    )
}

/// The keys of the original OMSI 2 (its own `Inputs/keyboard.cfg`, only read), in the shape
/// `get_keybindings` gives; `None` when its folder has no such file. Only what the file has:
/// an action only the Depot knows is not the original's.
pub fn original_keybindings() -> Result<Option<Value>> {
    let path = omsi_cfg::original_keyboard_cfg(&root()?);
    if !path.is_file() {
        return Ok(None);
    }
    keys_as_they_are(&path).map(Some)
}

/// OMSI 2's keys as it comes (its `Inputs/keyboard_reset.cfg`, only read), as
/// `original_keybindings`; `None` when its folder has no such file.
pub fn factory_keybindings() -> Result<Option<Value>> {
    match omsi_cfg::original_inputs_file(&root()?, "keyboard_reset.cfg") {
        Some(path) => keys_as_they_are(&path).map(Some),
        None => Ok(None),
    }
}

/// The keys' names in the language `lang` (OMSI 2's `Inputs/<lang>.kyb`, English's where it
/// has none): scan code and name.
pub fn key_names(lang: &str) -> Vec<(i32, String)> {
    let Ok(r) = root() else { return Vec::new() };
    [lang, "ENG"]
        .iter()
        .filter_map(|l| omsi_cfg::original_inputs_file(&r, &format!("{l}.kyb")))
        // (a table with no names in it is no table: English's then)
        .find_map(|p| {
            omsi_content::input::load_key_names(&p)
                .ok()
                .filter(|n| !n.is_empty())
        })
        .unwrap_or_default()
}

/// A copy of `file` beside itself, named with the local date and time
/// (`keyboard.cfg.backup-2026-10-21-0705`, then `-2`, `-3` ... within the same minute: a
/// backup there is never written over); `None` when there is no such file.
pub fn backup_beside(file: &Path) -> Result<Option<PathBuf>> {
    if !file.is_file() {
        return Ok(None);
    }
    let stamp = match local_now() {
        Some((y, mo, d, h, mi)) => format!("{y:04}-{mo:02}-{d:02}-{h:02}{mi:02}"),
        None => std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
            .to_string(),
    };
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = std::fs::read(file)?;
    for k in 1..1000 {
        let to = if k == 1 {
            file.with_file_name(format!("{name}.backup-{stamp}"))
        } else {
            file.with_file_name(format!("{name}.backup-{stamp}-{k}"))
        };
        // (made new or not at all: an earlier backup of the same minute stays as it is)
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to)
        {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, &bytes)?;
                return Ok(Some(to));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(anyhow!("no free name for a backup of {}", file.display()))
}

/// When the original OMSI 2's controls file was saved (Unix seconds).
pub fn original_keys_saved() -> Option<u64> {
    let path = omsi_cfg::original_keyboard_cfg(&root().ok()?);
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs())
}

fn keys_reloaded_path() -> PathBuf {
    data_dir().join("keys-reloaded.txt")
}

/// When the keys were last reloaded from the original OMSI 2 (Unix seconds), if ever.
pub fn keys_reloaded_at() -> Option<u64> {
    std::fs::read_to_string(keys_reloaded_path())
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Save `v`, the keys reloaded from the original OMSI 2, as `save_keybindings` does; with
/// `backup`, the file in use is copied beside itself first (`keyboard.cfg.backup-<time>`),
/// whose path is returned. The original's own file is only read.
pub fn reload_keybindings(v: &Value, backup: bool) -> Result<Option<PathBuf>> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let kept = if backup {
        backup_beside(&keyboard_cfg_write_path()?)?
    } else {
        None
    };
    save_keybindings(v)?;
    let _ = std::fs::write(keys_reloaded_path(), now.to_string());
    Ok(kept)
}

/// Replace the bindings with the page's list. Written to a temp file and read back through
/// the same loader the game uses before it replaces the real file, so a page bug never
/// leaves the player with a `keyboard.cfg` the game itself cannot parse.
pub fn save_keybindings(v: &Value) -> Result<()> {
    let list = |k: &str| -> Vec<omsi_content::input::KeyBinding> {
        v.get(k)
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(binding_from_json).collect())
            .unwrap_or_default()
    };
    let k = omsi_content::input::KeyboardCfg {
        game: list("game"),
        vehicles: list("vehicles"),
    };
    let path = keyboard_cfg_write_path()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("cfg.tmp");
    k.save(&tmp)?;
    omsi_content::input::KeyboardCfg::load(&tmp)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

// ---------------------------------------------------------------------------------------
// settings (the game's ~/.depot/settings.cfg)

pub fn get_settings() -> Result<Value> {
    let text = std::fs::read_to_string(data_dir().join("settings.cfg")).ok();
    let mut v = settings_from_text(text.as_deref());
    // no settings of our own yet: start from what the player set in OMSI 2
    if text.is_none() {
        if let Some(o) = root().ok().and_then(|r| omsi_options(&r)) {
            if let (Some(dst), Some(src)) = (v.as_object_mut(), o.settings.as_object()) {
                for (k, x) in src {
                    dst.insert(k.clone(), x.clone());
                }
            }
            v["imported_from_omsi"] = json!(true);
        }
    }
    // what "automatic" texture memory is on this machine (the game takes an eighth of it)
    v["texture_memory_auto"] = json!(physical_memory().map(|m| m / 8 / 1_000_000).unwrap_or(2000));
    Ok(v)
}

/// Other spellings the game reads for a key the launcher writes: they are read here too and
/// dropped when the file is written again (the game takes the last line of them, so a kept
/// `texmemlimit=` would undo the page's `texture_memory=`).
// (`navigator_opacity`: the opacity was the navigator's before it was the whole interface's)
const SETTING_ALIASES: &[(&str, &str)] = &[
    ("af", "anisotropy"),
    ("ambient_occlusion", "ssao"),
    ("fractal", "detail_textures"),
    ("lang", "language"),
    ("texmemlimit", "texture_memory"),
    ("navigator_opacity", "ui_opacity"),
    ("gear_buttons_hold", "momentary_gears"),
    // (the switch "Detailed log" of before the four levels: on was `debug`)
    ("detailed_log", "log_level"),
];

/// A window size as the settings keep it: "WxH" in pixels (each 320..16384), else "auto".
pub fn resolution_text(v: &str) -> String {
    let v = v
        .trim()
        .to_ascii_lowercase()
        .replace(' ', "")
        .replace(['*', '×'], "x");
    match v
        .split_once('x')
        .map(|(w, h)| (w.trim().parse::<u32>(), h.trim().parse::<u32>()))
    {
        Some((Ok(w), Ok(h))) if (320..=16384).contains(&w) && (240..=16384).contains(&h) => {
            format!("{w}x{h}")
        }
        _ => "auto".into(),
    }
}

fn setting_key(k: &str) -> String {
    let k = k.trim().to_ascii_lowercase();
    SETTING_ALIASES
        .iter()
        .find(|(alias, _)| *alias == k)
        .map(|(_, key)| key.to_string())
        .unwrap_or(k)
}

/// The interface's languages: the settings' code (OMSI's three-letter style), the name in
/// the language itself, the interface tables' code, and other spellings a file may use.
/// OMSI's own texts (key names, `.dsc` descriptions, tutorials) exist in English, German
/// and French: every other language shows those in English.
pub const LANGUAGES: &[(&str, &str, &str, &[&str])] = &[
    ("ENG", "English", "en", &["en", "english"]),
    ("DEU", "Deutsch", "de", &["de", "ger", "german", "deutsch"]),
    (
        "FRA",
        "Français",
        "fr",
        &["fr", "fre", "french", "francais", "français"],
    ),
    ("RUS", "Русский", "ru", &["ru", "russian", "русский"]),
    (
        "UKR",
        "Українська",
        "uk",
        &["uk", "ua", "ukrainian", "українська"],
    ),
    (
        "BEL",
        "Беларуская",
        "be",
        &["be", "by", "belarusian", "беларуская"],
    ),
    ("KAZ", "Қазақша", "kk", &["kk", "kz", "kazakh", "қазақша"]),
    ("POL", "Polski", "pl", &["pl", "polish", "polski"]),
    (
        "CZE",
        "Čeština",
        "cs",
        &["cs", "cz", "czech", "čeština", "ces"],
    ),
    ("HUN", "Magyar", "hu", &["hu", "hungarian", "magyar"]),
    ("ESP", "Español", "es", &["es", "spa", "spanish", "español"]),
    (
        "CAT",
        "Català",
        "ca",
        &["ca", "cat", "ca-es", "ca-ad", "catalan", "català", "catala"],
    ),
    (
        "PTB",
        "Português (Brasil)",
        "pt",
        &["pt", "br", "pt-br", "por", "portuguese", "português"],
    ),
    (
        "PTP",
        "Português (Portugal)",
        "pt-pt",
        &[
            "pt-pt",
            "pt_pt",
            "pt-portugal",
            "portuguese-portugal",
            "português (portugal)",
            "português de portugal",
        ],
    ),
    ("ITA", "Italiano", "it", &["it", "italian", "italiano"]),
    ("NLD", "Nederlands", "nl", &["nl", "dutch", "nederlands"]),
    ("TUR", "Türkçe", "tr", &["tr", "turkish", "türkçe"]),
    ("JPN", "日本語", "ja", &["ja", "jp", "japanese", "日本語"]),
    (
        "ZHT",
        "繁體中文",
        "zh-tw",
        &[
            "zh-tw",
            "zh-hant",
            "zh-hk",
            "zh-mo",
            "cht",
            "traditional chinese",
            "繁體中文",
            "繁体中文",
        ],
    ),
    ("KOR", "한국어", "ko", &["ko", "kr", "korean", "한국어"]),
    ("THA", "ไทย", "th", &["th", "thai", "ไทย"]),
    (
        "VIE",
        "Tiếng Việt",
        "vi",
        &["vi", "vietnamese", "tiếng việt"],
    ),
    (
        "IND",
        "Bahasa Indonesia",
        "id",
        &["id", "indonesian", "bahasa indonesia"],
    ),
    (
        "MSA",
        "Bahasa Melayu",
        "ms",
        &["ms", "malay", "bahasa melayu"],
    ),
    (
        "TGL",
        "Filipino",
        "tl",
        &["tl", "fil", "filipino", "tagalog"],
    ),
    (
        "CHS",
        "中文 (简体)",
        "zh",
        &[
            "zh",
            "zh-cn",
            "zh-sg",
            "zh-hans",
            "zhs",
            "chs",
            "cn",
            "chinese",
            "simplified chinese",
            "简体中文",
            "簡體中文",
            "中文",
        ],
    ),
    ("HIN", "हिन्दी", "hi", &["hi", "hindi", "हिन्दी"]),
];

/// The settings' language code from any spelling the game accepts (English when unknown).
pub fn language_code(s: &str) -> &'static str {
    let s = s.trim().to_lowercase();
    LANGUAGES
        .iter()
        .find(|(code, _, _, aliases)| {
            code.eq_ignore_ascii_case(&s) || aliases.iter().any(|a| *a == s)
        })
        .map(|l| l.0)
        .unwrap_or("ENG")
}

/// The interface tables' code of a language (`ru`, `ja` ...; empty for English).
pub fn language_iso(code: &str) -> &'static str {
    let c = language_code(code);
    LANGUAGES
        .iter()
        .find(|l| l.0 == c)
        .map(|l| if l.2 == "en" { "" } else { l.2 })
        .unwrap_or("")
}

/// How often the mirrors are drawn: `off`, `eco` or `full`, also from OMSI's
/// `performance_realreflexions` (none, economy, full).
fn mirror_refresh(x: &str) -> &'static str {
    match x.trim().to_ascii_lowercase().as_str() {
        "off" | "none" => "off",
        "eco" | "economy" => "eco",
        _ => "full",
    }
}

/// The interface's accent colours (`ui_accent=`), the default first: the palette of
/// `omsi_ui::theme::Accent`, by name.
pub const ACCENTS: [&str; 8] = [
    "Amber", "Orange", "Red", "Pink", "Purple", "Blue", "Teal", "Green",
];

/// The accent called `name` (any case) as the file writes it; the default for anything else.
pub fn accent_name(name: &str) -> &'static str {
    ACCENTS
        .into_iter()
        .find(|a| a.eq_ignore_ascii_case(name.trim()))
        .unwrap_or(ACCENTS[0])
}

/// The launcher's corners (`ui_corners=`): "square", or "rounded" for anything else.
pub fn corners_name(name: &str) -> &'static str {
    if name.trim().eq_ignore_ascii_case("square") {
        "square"
    } else {
        "rounded"
    }
}

/// Where the launcher lists its pages (`ui_nav=`): "sidebar", or "top" (a bar along the
/// top) for anything else.
pub fn nav_name(name: &str) -> &'static str {
    if name.trim().eq_ignore_ascii_case("sidebar") {
        "sidebar"
    } else {
        "top"
    }
}

/// What lies behind the launcher's pages (`ui_background=`): "plain" (dark), or "scene" (a
/// blurred picture) for anything else.
pub fn background_name(name: &str) -> &'static str {
    if name.trim().eq_ignore_ascii_case("plain") {
        "plain"
    } else {
        "scene"
    }
}

/// How much the scene behind the pages is darkened (`ui_dimming=`, percent): 30 to 90, 62
/// unless set.
pub fn dimming_of(v: &Value) -> i64 {
    v.as_i64()
        .or_else(|| v.as_f64().map(|f| f.round() as i64))
        .or_else(|| {
            v.as_str()
                .and_then(|s| s.trim().parse::<f64>().ok())
                .map(|f| f.round() as i64)
        })
        .unwrap_or(62)
        .clamp(30, 90)
}

/// The information bar's items the custom layout switches one by one.
const INFO_ITEM_KEYS: [&str; 12] = [
    "info_item_time",
    "info_item_speed",
    "info_item_trip",
    "info_item_odometer",
    "info_item_temps",
    "info_item_tank",
    "info_item_pax",
    "info_item_line",
    "info_item_next",
    "info_item_pedals",
    "info_item_grade",
    "info_item_skid",
];

/// The page's view of a `settings.cfg` text (None: no file yet, the game's defaults).
pub fn settings_from_text(text: Option<&str>) -> Value {
    let mut v = json!({ "msaa": 4, "anisotropy": 8, "ssao": true, "shadows": true, "shadow_size": 2048, "navigator": true, "ui_opacity": 0.85, "navigator_corner": "bottom-left", "boarding": "auto", "detail_textures": true, "exact_fare": true, "enhanced": false, "graphics": "vanilla_plus", "fullscreen": false, "vsync": true, "volume": 0.6, "drive_keys": "simple", "render_scale": "auto", "view_distance": "auto", "language": "ENG", "texture_memory": 0, "texture_compression": true, "chat": true, "tooltips": true, "name_tags": true, "show_fps": false, "clouds": true, "pax_density": 1.0, "vol_ai": 1.0, "vol_scenery": 1.0, "mirror_size": 256, "doppler": true, "physics": "classic", "driver": true, "max_fps": 0, "min_obj_size": 0.013, "max_obj_dist": "auto" });
    v["triple_screen"] = json!(false);
    v["triple_span"] = json!(true);
    v["triple_hud_center"] = json!(true);
    v["triple_fov_deg"] = json!(0.0);
    v["triple_width_mm"] = json!(600);
    v["triple_distance_mm"] = json!(650);
    v["triple_bezel_mm"] = json!(0);
    v["triple_left_angle_deg"] = json!(45);
    v["triple_right_angle_deg"] = json!(45);
    v["triple_eye_height_mm"] = json!(0);
    v["vr"] = json!(false);
    v["vr_scale"] = json!(0.65);
    v["vr_head_smoothing_ms"] = json!(0);
    v["vr_mirror_rate"] = json!(16);
    v["mirror_refresh"] = json!("full");
    v["vr_desktop_mirror"] = json!(true);
    // positional voice through GreenTeaSpeak's openOMSI plugin in multiplayer
    v["voice_chat"] = json!(true);
    // the launcher gives the graphics card up while a game runs (off: it stays drawn)
    v["launcher_rest"] = json!(true);
    // how much the game's log holds: error, warn, info (the usual log) or debug (also
    // everything it loads and every failure)
    v["log_level"] = json!(omsi_cfg::logfile::LogLevel::default().name());
    // the developer tools of the launcher (off: nothing of them exists in a run, #500)
    v["developer_mode"] = json!(false);
    // the window's size in pixels, "auto" to fit the screen (#904)
    v["resolution"] = json!("auto");
    // the game's information bar along the top, as the last session left it (#1164)
    v["info_bar"] = json!(false);
    // minutes between the automatic saves of the last situation (0: off)
    v["autosave_minutes"] = json!(5);
    // the interface's accent colour, one of `ACCENTS` (the launcher and the game's menus)
    v["ui_accent"] = json!(ACCENTS[0]);
    // the launcher's corners: "rounded" (the default) or "square"
    v["ui_corners"] = json!("rounded");
    // the launcher's pages in a bar along the top ("top", the default) or a sidebar ("sidebar")
    v["ui_nav"] = json!("top");
    // behind the launcher's pages: a blurred "scene" (the default, plain dark when there is no
    // picture) or "plain" dark, darkened by `ui_dimming` percent
    v["ui_background"] = json!("scene");
    v["ui_dimming"] = json!(62);
    // the trees' foliage bends and sways in the weather's wind
    v["windy_trees"] = json!(true);
    // the glow around the sun (DirectX9 (D3D9Ex) only)
    v["sun_glow"] = json!(true);
    // Enhanced only: a storm's cells drawn in the sky (off: the overcast sky, the rain stays)
    v["storm_clouds"] = json!(true);
    // Enhanced only: the sky's shade under roofs, trees and vehicles (the sky occlusion map)
    v["sky_map"] = json!(true);
    // DirectX9 (D3D9Ex) only: the puddles mirror the street, the people in it too
    v["rain_reflections"] = json!(true);
    v["humans_in_rain_reflections"] = json!(true);
    // DirectX9 (D3D9Ex) only: fewer map lamps a spot, off unless chosen
    v["fewer_night_lights"] = json!(false);
    // DirectX9 (D3D9Ex) only: how a render scale below 100 % is brought up
    v["dx9_upscale"] = json!("bilinear");
    // DirectX9 (D3D9Ex) only, our ways to ease its work: everything drawn, no texture ceiling
    v["dx9_glass_rain"] = json!(true);
    v["dx9_coronas"] = json!(true);
    v["dx9_stars"] = json!(true);
    v["dx9_cloud_picture"] = json!(true);
    v["dx9_texture_limit"] = json!(0);
    // outside sounds heard from a cab go through a low-pass
    v["muffle_outside"] = json!(false);
    // OMSI's sound options: how far a sound is panned, how many are heard, the echo
    v["stereo"] = json!(STEREO_DEFAULT);
    v["max_sounds"] = json!(MAX_SOUNDS_DEFAULT);
    v["reverb"] = json!(true);
    // test switches: the master limiter, the cubic resampler
    v["audio_limiter"] = json!(true);
    v["audio_cubic"] = json!(false);
    // OMSI's own options
    for (k, d) in [
        ("maintenance", json!(0)),
        ("ai_unsched_factor", json!(100)),
        ("ai_max_scheduled", json!(1000)),
        ("ai_max_random", json!(1000)),
        ("ai_priority_scheduled", json!(4)),
        ("ai_max_parked", json!(100)),
        ("ai_max_humans", json!(200)),
        ("use_real_time", json!(false)),
        ("use_real_date", json!(false)),
        ("use_real_year", json!(false)),
        ("collision_vehicles", json!(true)),
        ("collision_objects", json!(true)),
        ("collision_pedestrians", json!(true)),
        ("head_movement", json!(true)),
        ("driverview_smooth", json!(true)),
        ("alt_view", json!(true)),
        ("precision_zoom", json!(false)),
    ] {
        v[k] = d;
    }
    // openOMSI's own: what passengers say, OMSI's route arrows, getting up from the seat
    for (k, d) in [
        ("pax_voices", json!("all")),
        ("nav_arrows", json!(false)),
        ("nav_ai", json!(true)),
        ("nav_follow_view", json!(false)),
        ("nav_surface", json!(true)),
        ("nav_light", json!(false)),
        ("nav_contours", json!(false)),
        ("nav_orientation", json!("map")),
        ("nav_view", json!("perspective")),
        ("info_bar_mode", json!("full")),
        ("info_bar_pos", json!("top")),
        ("info_bar_fps", json!(false)),
        ("info_bar_collapsed", json!(false)),
        ("info_bar_labels", json!(true)),
        ("info_bar_lowfuel", json!(false)),
        ("info_item_time", json!(true)),
        ("info_item_speed", json!(true)),
        ("info_item_trip", json!(true)),
        ("info_item_odometer", json!(true)),
        ("info_item_temps", json!(true)),
        ("info_item_tank", json!(true)),
        ("info_item_pax", json!(true)),
        ("info_item_line", json!(true)),
        ("info_item_next", json!(true)),
        ("info_item_pedals", json!(true)),
        ("info_item_grade", json!(true)),
        ("info_item_skid", json!(true)),
        ("get_up", json!(false)),
        ("time_sync", json!(false)),
        ("metar_sync", json!(false)),
        ("metar_station", json!("")),
        ("shadow_casters", json!("all")),
        ("shadow_blobs", json!(true)),
        ("reflections", json!(true)),
        ("smoke", json!(true)),
        ("smoke_user_only", json!(false)),
        ("smoke_max", json!(100)),
        ("smoke_in_mirrors", json!(true)),
        ("mouse_sens", json!(1.0)),
        ("graphics_api", json!("auto")),
        ("ctrl_off", json!("")),
        ("steering_linear", json!(true)),
        ("old_steering", json!(false)),
        ("red_steer_spd", json!(false)),
        ("ff_invert", json!(false)),
        ("ff_enabled", json!(true)),
        ("brake_hold", json!(true)),
        ("auto_clutch", json!(true)),
        ("momentary_gears", json!(false)),
        ("auto_shift", json!(false)),
        ("wheel_range", json!(900.0)),
        ("wheel_lock", json!(0.0)),
        ("fov", json!(0.0)),
        ("camera_collision", json!(true)),
        ("right_stick_look", json!(true)),
        ("steer_look", json!(false)),
        ("pedal_throttle", json!(1.0)),
        ("pedal_brake", json!(1.0)),
        ("seat_x", json!(0.0)),
        ("seat_y", json!(0.0)),
        ("seat_z", json!(0.0)),
        ("seat_pitch_deg", json!(0.0)),
        ("head_tracking", json!(false)),
        ("head_tracking_yaw_sens", json!(100.0)),
        ("head_tracking_pitch_sens", json!(100.0)),
        ("head_tracking_roll_sens", json!(100.0)),
        ("head_tracking_x_sens", json!(100.0)),
        ("head_tracking_y_sens", json!(100.0)),
        ("head_tracking_z_sens", json!(100.0)),
        ("head_tracking_invert_yaw", json!(false)),
        ("head_tracking_invert_pitch", json!(false)),
        ("head_tracking_invert_roll", json!(false)),
        ("head_tracking_invert_x", json!(false)),
        ("head_tracking_invert_y", json!(false)),
        ("head_tracking_invert_z", json!(false)),
        ("led_glow", json!(6)),
        ("led_mips", json!(1.3)),
        ("night_brightness", json!(0.0)),
        ("ui_scale", json!(1.0)),
        ("ui_scale_window", json!(true)),
        ("chat_size", json!(1.0)),
        ("notes", json!(true)),
        ("mouse_steering", json!(false)),
        ("mouse_right_off", json!(false)),
        ("mouse_smooth", json!(true)),
        ("blinker_cancel", json!(true)),
        ("ff_road_vib", json!(1.0)),
        ("ff_engine_vib", json!(1.0)),
        ("ff_fade", json!(0.28)),
    ] {
        v[k] = d;
    }
    v["steer_look_angle"] = json!(30.0);
    v["look_sens"] = json!(1.0);
    v["outside_fov"] = json!(0.0);
    v["look_smoothing_ms"] = json!(0.0);
    v["pad_steer_smooth"] = json!(120.0);
    v["pad_steer_linear"] = json!(false);
    v["arrows_switch_cams"] = json!(false);
    v["steer_look_response"] = json!(0.25);
    v["head_idle"] = json!(0.0);
    v["head_idle_pace"] = json!(1.0);
    let Some(t) = text else { return v };
    let mut version = 0;
    let mut graphics: Option<GraphicsMode> = None;
    // (a file that chose the old "DirectX9 (D3D9Ex)" API, which drew Vanilla)
    let mut dx9_api = false;
    for line in t.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((k, val)) = line.split_once('=') else {
            continue;
        };
        let (k, val) = (setting_key(k), val.trim());
        let b = |x: &str| matches!(x.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes");
        match k.as_str() {
            "anisotropy" => v[&k] = json!(val.parse::<i64>().unwrap_or(8).clamp(0, 16)),
            // (a size the game can read, else its default 2048)
            "shadow_size" => v[&k] = json!(val.parse::<u32>().map(i64::from).unwrap_or(2048)),
            // (a count the game can read, else its default 4)
            "msaa" => v[&k] = json!(val.parse::<u32>().map(i64::from).unwrap_or(4)),
            "ui_opacity" | "volume" | "vol_ai" | "vol_scenery" | "min_obj_size"
                if k != "vol_ai"
                    && k != "min_obj_size"
                    && k != "vol_scenery"
                    && k != "ui_opacity"
                    && k != "volume" =>
            {
                v[&k] = json!(val.parse::<f64>().unwrap_or(0.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "volume" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .unwrap_or(0.6))
            }
            // (0.2 to 1, and 0.85 for what is no finite number, as the game reads it)
            "ui_opacity" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.2, 1.0))
                    .unwrap_or(0.85))
            }
            // (0 to 0.2, as the game reads it)
            "min_obj_size" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 0.2))
                    .unwrap_or(0.013))
            }
            // (0 to 1, as the game reads it)
            "vol_scenery" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 1.0))
                    .unwrap_or(1.0))
            }
            // (0 to 1, as the game reads it)
            "vol_ai" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 1.0))
                    .unwrap_or(1.0))
            }
            "pax_density" => {
                v[&k] = json!(val
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x > 5.0 { x / 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 2.0))
                    .unwrap_or(1.0))
            }
            "triple_fov_deg" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x < 20.0 { 0.0 } else { x.min(120.0) })
                    .unwrap_or(0.0))
            }
            "triple_width_mm" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(200.0, 2000.0))
                    .unwrap_or(600.0))
            }
            "triple_distance_mm" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(200.0, 3000.0))
                    .unwrap_or(650.0))
            }
            "triple_bezel_mm" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(0.0))
            }
            "triple_left_angle_deg" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 90.0))
                    .unwrap_or(45.0))
            }
            "triple_right_angle_deg" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 90.0))
                    .unwrap_or(45.0))
            }
            "triple_eye_height_mm" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(-500.0, 500.0))
                    .unwrap_or(0.0))
            }
            "vr_scale" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.5, 1.0))
                    .unwrap_or(0.65))
            }
            "vr_head_smoothing_ms" => {
                v[&k] = val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 30.0))
                    .map(|x| {
                        if x.fract() == 0.0 {
                            json!(x as i64)
                        } else {
                            json!(x)
                        }
                    })
                    .unwrap_or(json!(0))
            }
            "vr_mirror_rate" => {
                v[&k] = val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(-1.0, 360.0))
                    .map(|x| {
                        if x.fract() == 0.0 {
                            json!(x as i64)
                        } else {
                            json!(x)
                        }
                    })
                    .unwrap_or(json!(16))
            }
            "mirror_size" => {
                v[&k] = json!(val
                    .parse::<i64>()
                    .map(|x| if x == 0 { 0 } else { x.clamp(64, 2048) })
                    .unwrap_or(256))
            }
            "mirror_refresh" => v[&k] = json!(mirror_refresh(val)),
            "stereo" => v[&k] = json!(stereo_width(val.parse().unwrap_or(f64::NAN))),
            "max_sounds" => v[&k] = json!(max_sounds(val.parse().unwrap_or(f64::NAN))),
            "reverb" => v[&k] = json!(b(val)),
            "max_fps" => v[&k] = json!(val.parse::<f64>().map(|x| x.max(0.0) as i64).unwrap_or(0)),
            "max_obj_dist" => {
                v[&k] = if val.eq_ignore_ascii_case("auto") {
                    json!("auto")
                } else {
                    json!(val
                        .parse::<f64>()
                        .map(|m| m.max(0.0).to_string())
                        .unwrap_or_else(|_| "auto".into()))
                }
            }
            "ssao"
            | "shadows"
            | "shadow_blobs"
            | "navigator"
            | "enhanced"
            | "triple_screen"
            | "triple_span"
            | "triple_hud_center"
            | "vr"
            | "vr_desktop_mirror"
            | "fullscreen"
            | "vsync"
            | "exact_fare"
            | "detail_textures"
            | "texture_compression"
            | "chat"
            | "tooltips"
            | "name_tags"
            | "show_fps"
            | "clouds"
            | "doppler"
            | "driver"
            | "use_real_time"
            | "use_real_date"
            | "use_real_year"
            | "collision_vehicles"
            | "collision_objects"
            | "collision_pedestrians"
            | "head_movement"
            | "driverview_smooth"
            | "alt_view"
            | "precision_zoom" => v[&k] = json!(b(val)),
            "ai_max_scheduled" => {
                v[&k] = json!(val
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 1000.0) as i64)
                    .unwrap_or(1000))
            }
            "ai_max_random" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 1000.0) as i64)
                    .unwrap_or(1000))
            }
            "ai_priority_scheduled" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(1.0, 4.0) as i64)
                    .unwrap_or(4))
            }
            // (0 to 4, as the game reads it)
            "maintenance" => {
                v[&k] = json!(val
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .map(|x| x.clamp(0.0, 4.0) as i64)
                    .unwrap_or(0))
            }
            // (a percentage, 0 to 300, as the game reads it)
            // (a percentage with its fraction, as the game keeps it)
            "ai_unsched_factor" => {
                v[&k] = val
                    .trim_end_matches('%')
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(1.0, 300.0))
                    .map(|x| {
                        if x.fract() == 0.0 {
                            json!(x as i64)
                        } else {
                            json!(x)
                        }
                    })
                    .unwrap_or(json!(100))
            }
            // (the share of the parking spaces with a car, as the file of version 2 and
            // before had it: -1 none, anything else a count - taken apart below)
            "ai_max_parked" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .map(|x| x.max(-1.0) as i64)
                    .unwrap_or(100))
            }
            "ai_max_humans" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .map(|x| x.clamp(0.0, 1000.0) as i64)
                    .unwrap_or(200))
            }
            "smoke_max" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(1.0, 100.0) as i64)
                    .unwrap_or(100))
            }
            "drive_keys" | "navigator_corner" | "boarding" | "render_scale" | "pax_voices"
                if k != "navigator_corner"
                    && k != "boarding"
                    && k != "drive_keys"
                    && k != "pax_voices"
                    && k != "render_scale" =>
            {
                v[&k] = json!(val)
            }
            // (the game lowercases it)
            "navigator_corner" => v[&k] = json!(val.to_ascii_lowercase()),
            // (the game lowercases it)
            "boarding" => v[&k] = json!(val.to_ascii_lowercase()),
            // (tickets, off or all, as the game reads it)
            "pax_voices" => {
                v[&k] = json!(match val.to_ascii_lowercase().as_str() {
                    "tickets" => "tickets",
                    "off" | "0" | "none" => "off",
                    _ => "all",
                })
            }
            // (wasd, arrows, omsi or simple, else simple, as the game reads it)
            "drive_keys" => {
                v[&k] = json!(match val.to_ascii_lowercase().as_str() {
                    "wasd" | "arrows" | "omsi" | "simple" => val.to_ascii_lowercase(),
                    _ => "simple".into(),
                })
            }
            // (auto, or 0.5 to 1 (a value above 1.5 is a percentage), else auto, as the game reads it)
            "render_scale" => {
                v[&k] = json!(if val.eq_ignore_ascii_case("auto") {
                    "auto".to_string()
                } else {
                    match val.trim_end_matches('%').parse::<f32>() {
                        Ok(x) if x > 1.5 => (x / 100.0).clamp(0.5, 1.0).to_string(),
                        Ok(x) if x > 0.0 => x.clamp(0.5, 1.0).to_string(),
                        _ => "auto".to_string(),
                    }
                })
            }
            "ctrl_off" => v[&k] = json!(val),
            "metar_station" => {
                v[&k] = json!(val
                    .chars()
                    .filter(|c| c.is_ascii_alphabetic())
                    .take(4)
                    .collect::<String>()
                    .to_ascii_uppercase())
            }
            "resolution" | "window_size" => v["resolution"] = json!(resolution_text(val)),
            "graphics_api" => {
                v[&k] = json!(match val.to_ascii_lowercase().as_str() {
                    "vulkan" => "vulkan",
                    "dx12" => "dx12",
                    "gl" => "gl",
                    // (the old "DirectX9 (D3D9Ex)" API: Vanilla now, see below)
                    "d3d9" | "d3d9ex" | "dx9" => {
                        dx9_api = cfg!(windows);
                        "auto"
                    }
                    _ => "auto",
                })
            }
            "shadow_casters" => {
                v[&k] = json!(if val.eq_ignore_ascii_case("omsi") {
                    "omsi"
                } else {
                    "all"
                })
            }
            "ctrl_deadzone" => v[&k] = json!(val.parse::<f64>().unwrap_or(0.0).clamp(0.0, 0.3)),
            // (what is no finite number is the default, as the game reads it)
            "mouse_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .unwrap_or(1.0)
                    .clamp(0.1, 3.0))
            }
            "ui_scale" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .unwrap_or(1.0)
                    .clamp(0.5, 2.0))
            }
            "chat_size" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .unwrap_or(1.0)
                    .clamp(0.5, 3.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "wheel_range" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .unwrap_or(900.0)
                    .clamp(90.0, 2880.0))
            }
            "wheel_lock" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .map(|x| if x < 45.0 { 0.0 } else { x.min(2880.0) })
                    .unwrap_or(0.0))
            }
            "outside_fov" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x < 20.0 { 0.0 } else { x.min(120.0) })
                    .unwrap_or(0.0))
            }
            "fov" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .map(|x| if x < 20.0 { 0.0 } else { x.min(120.0) })
                    .unwrap_or(0.0))
            }
            "camera_collision"
            | "right_stick_look"
            | "pad_steer_linear"
            | "arrows_switch_cams"
            | "steer_look"
            | "head_tracking"
            | "head_tracking_invert_yaw"
            | "head_tracking_invert_pitch"
            | "head_tracking_invert_roll"
            | "head_tracking_invert_x"
            | "head_tracking_invert_y"
            | "head_tracking_invert_z"
            | "voice_chat"
            | "launcher_rest"
            | "developer_mode" => v[&k] = json!(b(val)),
            "log_level" => v[&k] = json!(log_level_of(val).name()),
            // (how much of the mip chain an LED panel is held at, 0..4; a file from before
            // it was a number says 1 or 0)
            "led_mips" => {
                v[&k] = json!(val
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 4.0))
                    .unwrap_or(1.3))
            }
            "led_glow" => v[&k] = json!(val.parse::<i64>().map(|x| x.clamp(0, 15)).unwrap_or(6)),
            "night_brightness" => {
                v[&k] = json!(val
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 3.0))
                    .unwrap_or(0.0))
            }
            "look_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.1, 2.0))
                    .unwrap_or(1.0))
            }
            "look_smoothing_ms" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 200.0))
                    .unwrap_or(0.0))
            }
            "pad_steer_smooth" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 300.0))
                    .unwrap_or(120.0))
            }
            "steer_look_angle" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 60.0))
                    .unwrap_or(30.0))
            }
            "steer_look_response" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.05, 1.0))
                    .unwrap_or(0.25))
            }
            "head_idle" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 1.0))
                    .unwrap_or(0.0))
            }
            "head_idle_pace" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.5, 2.0))
                    .unwrap_or(1.0))
            }
            "pedal_throttle" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.25, 4.0))
                    .unwrap_or(1.0))
            }
            "pedal_brake" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.25, 4.0))
                    .unwrap_or(1.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "ff_road_vib" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 4.0))
                    .unwrap_or(1.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "ff_engine_vib" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 4.0))
                    .unwrap_or(1.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "ff_fade" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(0.0, 1.5))
                    .unwrap_or(0.28))
            }
            "seat_x" | "seat_y" | "seat_z" if k != "seat_x" && k != "seat_y" && k != "seat_z" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .map(|x| x.clamp(-1.5, 1.5))
                    .unwrap_or(0.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "seat_x" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(-1.5, 1.5))
                    .unwrap_or(0.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "seat_z" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(-1.5, 1.5))
                    .unwrap_or(0.0))
            }
            // (what is no finite number is the default, as the game reads it)
            "seat_y" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| x.clamp(-1.5, 1.5))
                    .unwrap_or(0.0))
            }
            "seat_pitch_deg" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .unwrap_or(0.0)
                    .clamp(-45.0, 45.0))
            }
            // (a value of 2 or less is a fraction of full, x100, as the game reads it)
            "head_tracking_z_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x <= 2.0 { x * 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(100.0))
            }
            // (a value of 2 or less is a fraction of full, x100, as the game reads it)
            "head_tracking_y_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x <= 2.0 { x * 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(100.0))
            }
            // (a value of 2 or less is a fraction of full, x100, as the game reads it)
            "head_tracking_roll_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x <= 2.0 { x * 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(100.0))
            }
            // (a value of 2 or less is a fraction of full, x100, as the game reads it)
            "head_tracking_pitch_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x <= 2.0 { x * 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(100.0))
            }
            // (a value of 2 or less is a fraction of full, x100, as the game reads it)
            "head_tracking_yaw_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x <= 2.0 { x * 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(100.0))
            }
            // (a value of 2 or less is a fraction of full, x100, as the game reads it)
            "head_tracking_x_sens" => {
                v[&k] = json!(val
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .map(|x| if x <= 2.0 { x * 100.0 } else { x })
                    .map(|x| x.clamp(0.0, 100.0))
                    .unwrap_or(100.0))
            }
            "nav_arrows" | "nav_ai" | "nav_follow_view" | "nav_surface" | "nav_light"
            | "nav_contours" | "get_up" | "time_sync" | "metar_sync" | "ui_scale_window"
            | "notes" | "reflections" | "smoke" | "smoke_user_only" | "smoke_in_mirrors"
            | "steering_linear" | "old_steering" | "red_steer_spd" | "ff_invert" | "ff_enabled"
            | "brake_hold" | "auto_clutch" | "momentary_gears" | "auto_shift"
            | "mouse_steering" | "mouse_right_off" | "mouse_smooth" | "blinker_cancel" => {
                v[&k] = json!(b(val))
            }
            "nav_view" => v[&k] = json!(if val == "top" { "top" } else { "perspective" }),
            "nav_orientation" => {
                v[&k] = json!(if matches!(val, "north" | "heading") {
                    val
                } else {
                    "map"
                })
            }
            "info_bar" | "info_bar_fps" | "info_bar_collapsed" | "info_bar_labels"
            | "info_bar_lowfuel" => v[&k] = json!(b(val)),
            k if INFO_ITEM_KEYS.iter().any(|x| *x == k) => v[&k] = json!(b(val)),
            "info_bar_mode" => {
                v[&k] = json!(if matches!(
                    val,
                    "compact" | "essential" | "custom" | "twotier" | "split"
                ) {
                    val
                } else {
                    "full"
                })
            }
            "info_bar_pos" => v[&k] = json!(if val == "bottom" { "bottom" } else { "top" }),
            "autosave_minutes" => {
                v[&k] = json!(val.parse::<i64>().map(|x| x.clamp(0, 60)).unwrap_or(5))
            }
            "ui_accent" => v[&k] = json!(accent_name(val)),
            "ui_corners" => v[&k] = json!(corners_name(val)),
            "ui_nav" => v[&k] = json!(nav_name(val)),
            "ui_background" => v[&k] = json!(background_name(val)),
            "ui_dimming" => v[&k] = json!(dimming_of(&json!(val))),
            "windy_trees" => v[&k] = json!(b(val)),
            "sun_glow" => v[&k] = json!(b(val)),
            "storm_clouds" => v[&k] = json!(b(val)),
            "sky_map" => v[&k] = json!(b(val)),
            "rain_reflections" => v[&k] = json!(b(val)),
            "humans_in_rain_reflections" => v[&k] = json!(b(val)),
            "fewer_night_lights" => v[&k] = json!(b(val)),
            // (bilinear or fsr1, as the game reads it)
            "dx9_upscale" => {
                v[&k] = json!(match val.to_ascii_lowercase().as_str() {
                    "fsr1" | "fsr" | "sharp" => "fsr1",
                    _ => "bilinear",
                })
            }
            "dx9_glass_rain" => v[&k] = json!(b(val)),
            "dx9_coronas" => v[&k] = json!(b(val)),
            "dx9_stars" => v[&k] = json!(b(val)),
            "dx9_cloud_picture" => v[&k] = json!(b(val)),
            // the sizes the page offers; anything else is no ceiling
            "dx9_texture_limit" => {
                v[&k] = json!(match val.parse::<i64>() {
                    Ok(n @ (512 | 1024 | 2048)) => n,
                    _ => 0,
                })
            }
            "muffle_outside" | "audio_limiter" | "audio_cubic" => v[&k] = json!(b(val)),
            "language" => v[&k] = json!(language_code(val)),
            "physics" => v[&k] = json!(omsi_cfg::PhysicsMode::parse(val).as_str()),
            "graphics" | "renderer" => graphics = Some(GraphicsMode::parse(val)),
            // whole metres, as the page's select has them ("1500"); anything else (auto) is
            // the game's default
            "view_distance" => {
                v[&k] = match val.parse::<f64>() {
                    Ok(m) if m > 0.0 => json!((m.round() as i64).to_string()),
                    _ => json!("auto"),
                }
            }
            // MB, 0 = automatic (a fraction written by hand is cut, as the game does)
            "texture_memory" => {
                if let Ok(mb) = val.parse::<f64>() {
                    v[&k] = json!(mb.max(0.0) as i64);
                }
            }
            "version" => version = val.parse::<i64>().unwrap_or(0),
            _ => {}
        }
    }
    // a file without `graphics` (older builds) says only `enhanced`; its vanilla renderer is
    // what is now Vanilla+
    let mut g = graphics.unwrap_or(if v["enhanced"] == json!(true) {
        GraphicsMode::Enhanced
    } else {
        GraphicsMode::VanillaPlus
    });
    // the old "DirectX9 (D3D9Ex)" API showed Vanilla whatever `graphics` said, and Vanilla is
    // that renderer now (written so when the player saves)
    if dx9_api {
        static NOTED: std::sync::Once = std::sync::Once::new();
        NOTED.call_once(|| {
            log::info!(
                "settings: graphics_api=d3d9 read as graphics=vanilla (was {}) and graphics_api=auto",
                g.as_str()
            )
        });
        g = GraphicsMode::Vanilla;
    }
    v["graphics"] = json!(g.as_str());
    v["enhanced"] = json!(g == GraphicsMode::Enhanced);
    // before version 2 the launcher wrote its old default `boarding=pay` for everybody
    // (passengers then waited at the cash desk for the driver): the game reads that as auto
    if version < 2 && v["boarding"] == "pay" {
        v["boarding"] = json!("auto");
    }
    // before version 3 the count options meant something else (no limit was 0, every
    // parking space 0, -1 none): they follow the original's sliders now
    if version < 3 {
        if v["ai_max_scheduled"] == json!(0) {
            v["ai_max_scheduled"] = json!(1000);
        }
        v["ai_max_parked"] = json!(if v["ai_max_parked"] == json!(-1) {
            0
        } else {
            100
        });
    }
    v["ai_max_parked"] = json!(v["ai_max_parked"].as_i64().unwrap_or(100).clamp(0, 100));
    v
}

/// OMSI's tutorials (`Tutorials/menu_<n>_<LANG>.html`): per lesson its title and what
/// it teaches, in the settings' language.
pub fn tutorials() -> Vec<(usize, String, String)> {
    let Ok(r) = root() else { return Vec::new() };
    let lang = content_language();
    let mut out = Vec::new();
    for n in 1..=4usize {
        let p = [lang, "ENG", "DEU"]
            .iter()
            .map(|l| r.join("Tutorials").join(format!("menu_{n}_{l}.html")))
            .find(|p| p.is_file());
        let Some(p) = p else { continue };
        let Ok(bytes) = std::fs::read(&p) else {
            continue;
        };
        let html = omsi_cfg::decode_text(&bytes);
        let body = html.split_once("</style>").map(|x| x.1).unwrap_or(&html);
        let mut text = String::new();
        let mut tag = false;
        for c in body
            .replace("</p>", "\n")
            .replace("<br>", "\n")
            .replace("</h2>", "\n")
            .replace("<li>", "\n• ")
            .chars()
        {
            match c {
                '<' => tag = true,
                '>' => tag = false,
                _ if !tag => text.push(c),
                _ => {}
            }
        }
        let text = text
            .replace("&quot;", "\"")
            .replace("&amp;", "&")
            .replace("&nbsp;", " ");
        let mut lines = text
            .lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| !l.is_empty());
        let title = lines.next().unwrap_or_default();
        let rest: Vec<String> = lines.collect();
        out.push((n, title, rest.join("\n")));
    }
    out
}

/// OMSI's option presets (`option_presets/*.oop`): their names and what they say, in the
/// settings' own keys (maxFPS, performance_minObjSize/maxObjDist, texFilter, texmemlimit,
/// performance_reflTexSize).
pub fn option_presets() -> Vec<(String, Value)> {
    let Ok(r) = root() else { return Vec::new() };
    let mut out = Vec::new();
    let Ok(dir) = std::fs::read_dir(r.join("option_presets")) else {
        return out;
    };
    let mut files: Vec<PathBuf> = dir
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .map(|e| e.eq_ignore_ascii_case("oop"))
                .unwrap_or(false)
        })
        .collect();
    files.sort();
    for f in files {
        let Ok(o) = omsi_content::options::Options::load(&f) else {
            continue;
        };
        let name = f
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let mut v = json!({});
        if !cfg!(target_os = "android") {
            v["max_fps"] = json!(o.i32("maxfps", 0).max(0));
        }
        v["min_obj_size"] = json!(o.f32("performance_minobjsize", 0.013) as f64);
        v["max_obj_dist"] =
            json!((o.f32("performance_maxobjdist", 900.0).round() as i64).to_string());
        if let Some(af) = o
            .values
            .get("texfilter")
            .and_then(|x| x.get(1))
            .and_then(|x| x.parse::<i64>().ok())
        {
            v["anisotropy"] = json!(af.clamp(1, 16));
        }
        let mem = o.f32("texmemlimit", 0.0);
        if mem > 0.0 {
            v["texture_memory"] = json!(mem as i64);
        }
        let refl = o.i32("performance_refltexsize", 8);
        v["mirror_size"] = json!(1i64 << refl.clamp(6, 11));
        if let Some(x) = o.str("performance_realreflexions") {
            v["mirror_refresh"] = json!(mirror_refresh(x));
        }
        out.push((name, v));
    }
    out
}

/// The machine's memory in bytes.
#[cfg(unix)]
fn physical_memory() -> Option<u64> {
    // SAFETY: sysconf only reads system values
    let (pages, size) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    (pages > 0 && size > 0).then(|| pages as u64 * size as u64)
}

#[cfg(not(unix))]
fn physical_memory() -> Option<u64> {
    None
}

pub fn save_settings(v: &Value) -> Result<()> {
    let p = data_dir().join("settings.cfg");
    let old = std::fs::read_to_string(&p).ok();
    omsi_cfg::write_atomic(p, settings_to_text(v, old.as_deref()))?;
    Ok(())
}

/// The settings a graphics profile holds: what the Graphics tab shows, except the machine's
/// own (fullscreen, graphics API).
pub const GRAPHICS_PROFILE_KEYS: [&str; 31] = [
    "graphics",
    "msaa",
    "render_scale",
    "dx9_upscale",
    "anisotropy",
    "shadow_size",
    "ssao",
    "shadows",
    "shadow_casters",
    "detail_textures",
    "led_glow",
    "led_mips",
    "reflections",
    "clouds",
    "windy_trees",
    "sun_glow",
    "storm_clouds",
    "sky_map",
    "dx9_glass_rain",
    "dx9_coronas",
    "dx9_stars",
    "dx9_cloud_picture",
    "dx9_texture_limit",
    "vsync",
    "max_fps",
    "view_distance",
    "max_obj_dist",
    "min_obj_size",
    "mirror_size",
    "texture_memory",
    "texture_compression",
];

fn graphics_profiles_path() -> PathBuf {
    data_dir().join("graphics_profiles.json")
}

/// The saved graphics profiles by name (`~/.depot/graphics_profiles.json`).
pub fn graphics_profiles() -> std::collections::BTreeMap<String, Value> {
    std::fs::read_to_string(graphics_profiles_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Keep the graphics of `settings` as profile `name` (an existing one of that name is
/// replaced). Returns the name as kept.
pub fn save_graphics_profile(name: &str, settings: &Value) -> Result<String> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(40)
        .collect();
    if name.is_empty() {
        return Err(anyhow!("Give the profile a name."));
    }
    let mut profile = serde_json::Map::new();
    for k in GRAPHICS_PROFILE_KEYS {
        if let Some(x) = settings.get(k) {
            profile.insert(k.to_string(), x.clone());
        }
    }
    let mut all = graphics_profiles();
    all.insert(name.clone(), Value::Object(profile));
    std::fs::write(
        graphics_profiles_path(),
        serde_json::to_string_pretty(&all)?,
    )?;
    Ok(name)
}

/// Remove profile `name`.
pub fn delete_graphics_profile(name: &str) -> Result<()> {
    let mut all = graphics_profiles();
    all.remove(name);
    std::fs::write(
        graphics_profiles_path(),
        serde_json::to_string_pretty(&all)?,
    )?;
    Ok(())
}

/// Put a profile's values into the page's `settings` (only the keys a profile may hold).
pub fn apply_graphics_profile(profile: &Value, settings: &mut Value) {
    for k in GRAPHICS_PROFILE_KEYS {
        if let Some(x) = profile.get(k) {
            settings[k] = x.clone();
        }
    }
}

/// The `settings.cfg` text for the page's values `v`; the lines of the `old` file that the
/// page does not manage (keys of newer games, hand-written switches) are kept.
pub fn settings_to_text(v: &Value, old: Option<&str>) -> String {
    let b = |k: &str, d: bool| v.get(k).and_then(|x| x.as_bool()).unwrap_or(d) as u8;
    // a number, also as the string a select gives
    let n = |k: &str, d: i64| {
        v.get(k)
            .and_then(|x| {
                x.as_i64().or_else(|| {
                    x.as_f64()
                        .or_else(|| x.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
                        .map(|f| f as i64)
                })
            })
            .unwrap_or(d)
    };
    let f = |k: &str, d: f64| v.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
    let text = format!(
        "# Project Depot settings (written by the launcher)\nversion=3\nmsaa={}\nanisotropy={}\nssao={}\nshadows={}\nshadow_size={}\nnavigator={}\nui_opacity={}\nnavigator_corner={}\nboarding={}\ndetail_textures={}\nexact_fare={}\ngraphics={}\nfullscreen={}\nvsync={}\nvolume={}\ndrive_keys={}\nrender_scale={}\nview_distance={}\nlanguage={}\ntexture_memory={}\ntexture_compression={}\nchat={}\ntooltips={}\nname_tags={}\nshow_fps={}\nclouds={}\npax_density={}\nvol_ai={}\nvol_scenery={}\nmirror_size={}\ndoppler={}\ndriver={}\nmax_fps={}\nmin_obj_size={}\nmax_obj_dist={}\n",
        n("msaa", 4),
        n("anisotropy", 8),
        b("ssao", true),
        b("shadows", true),
        n("shadow_size", 2048),
        b("navigator", true),
        f("ui_opacity", 0.85),
        v.get("navigator_corner").and_then(|x| x.as_str()).unwrap_or("bottom-left"),
        v.get("boarding").and_then(|x| x.as_str()).unwrap_or("auto"),
        b("detail_textures", true),
        b("exact_fare", true),
        GraphicsMode::parse(v.get("graphics").and_then(|x| x.as_str()).unwrap_or("")).as_str(),
        b("fullscreen", false),
        b("vsync", true),
        f("volume", 0.6),
        v.get("drive_keys").and_then(|x| x.as_str()).unwrap_or("simple"),
        // "auto" or a fraction, as a string (the page's select) or a number
        match v.get("render_scale") {
            Some(Value::String(s)) if !s.trim().is_empty() => s.trim().to_string(),
            Some(Value::Number(x)) => x.to_string(),
            _ => "auto".to_string(),
        },
        // metres, or "auto" (the game's 1200 m)
        match v.get("view_distance") {
            Some(Value::String(s)) if s.trim().parse::<f64>().map(|m| m > 0.0).unwrap_or(false) => s.trim().to_string(),
            Some(Value::Number(x)) if x.as_f64().map(|m| m > 0.0).unwrap_or(false) => x.to_string(),
            _ => "auto".to_string(),
        },
        language_code(v.get("language").and_then(|x| x.as_str()).unwrap_or("ENG")),
        n("texture_memory", 0).max(0),
        b("texture_compression", true),
        b("chat", true),
        b("tooltips", true),
        b("name_tags", true),
        b("show_fps", false),
        b("clouds", true),
        f("pax_density", 1.0),
        f("vol_ai", 1.0),
        f("vol_scenery", 1.0),
        match n("mirror_size", 256) { 0 => 0, x => x.clamp(64, 2048) },
        b("doppler", true),
        b("driver", true),
        n("max_fps", 0).max(0),
        f("min_obj_size", 0.013),
        match v.get("max_obj_dist") {
            Some(Value::String(s)) if s.trim().parse::<f64>().is_ok() => s.trim().to_string(),
            Some(Value::Number(x)) => x.to_string(),
            _ => "auto".to_string(),
        },
    );
    // OMSI's own options (options.cfg): maintenance ([wear_lifespan]), the AI counts and
    // the share of random traffic, the real clock and calendar, collisions, head movement
    let text = format!(
        "{text}maintenance={}\nai_unsched_factor={}\nai_max_scheduled={}\nai_max_random={}\nai_priority_scheduled={}\nai_max_parked={}\nai_max_humans={}\nuse_real_time={}\nuse_real_date={}\nuse_real_year={}\ncollision_vehicles={}\ncollision_objects={}\ncollision_pedestrians={}\nhead_movement={}\ndriverview_smooth={}\nalt_view={}\nprecision_zoom={}\n",
        n("maintenance", 0).clamp(0, 4),
        f("ai_unsched_factor", 100.0).clamp(1.0, 300.0),
        n("ai_max_scheduled", 1000).clamp(0, 1000),
        n("ai_max_random", 1000).clamp(0, 1000),
        n("ai_priority_scheduled", 4).clamp(1, 4),
        n("ai_max_parked", 100).clamp(0, 100),
        n("ai_max_humans", 200).clamp(0, 1000),
        b("use_real_time", false),
        b("use_real_date", false),
        b("use_real_year", false),
        b("collision_vehicles", true),
        b("collision_objects", true),
        b("collision_pedestrians", true),
        b("head_movement", true),
        b("driverview_smooth", true),
        b("alt_view", true),
        b("precision_zoom", false),
    );
    // OMSI's "Smoke Systems": active, the player's vehicle only, particles a system, mirrors
    // the vehicle physics engine: saved only as one of its two spellings
    let text = format!(
        "{text}physics={}\n",
        omsi_cfg::PhysicsMode::parse(v.get("physics").and_then(|x| x.as_str()).unwrap_or(""))
            .as_str(),
    );
    let text = format!(
        "{text}smoke={}\nsmoke_user_only={}\nsmoke_max={}\nsmoke_in_mirrors={}\n",
        b("smoke", true),
        b("smoke_user_only", false),
        n("smoke_max", 100).clamp(1, 100),
        b("smoke_in_mirrors", true),
    );
    let text = format!(
        "{text}pax_voices={}\nnav_arrows={}\nnav_ai={}\nget_up={}\nshadow_casters={}\nshadow_blobs={}\nctrl_deadzone={}\nreflections={}\nmouse_sens={}\ngraphics_api={}\nctrl_off={}\nsteering_linear={}\nold_steering={}\nred_steer_spd={}\nff_invert={}\nwheel_range={}\nwheel_lock={}\nfov={}\ncamera_collision={}\npedal_throttle={}\npedal_brake={}\nseat_x={}\nseat_y={}\nseat_z={}\nseat_pitch_deg={}\nsteer_look={}\nhead_tracking={}\nhead_tracking_yaw_sens={}\nhead_tracking_pitch_sens={}\nhead_tracking_roll_sens={}\nhead_tracking_x_sens={}\nhead_tracking_y_sens={}\nhead_tracking_z_sens={}\nhead_tracking_invert_yaw={}\nhead_tracking_invert_pitch={}\nhead_tracking_invert_roll={}\nhead_tracking_invert_x={}\nhead_tracking_invert_y={}\nhead_tracking_invert_z={}\nff_enabled={}\nbrake_hold={}\nauto_clutch={}\nmomentary_gears={}\nauto_shift={}\nled_glow={}\nled_mips={}\nnight_brightness={}\nui_scale={}\nui_scale_window={}\nchat_size={}\nnotes={}\nmouse_steering={}\nmouse_right_off={}\nmouse_smooth={}\nblinker_cancel={}\nff_road_vib={}\nff_engine_vib={}\nff_fade={}\n",
        match v.get("pax_voices").and_then(|x| x.as_str()).unwrap_or("all") {
            "tickets" => "tickets",
            "off" => "off",
            _ => "all",
        },
        b("nav_arrows", false),
        b("nav_ai", true),
        b("get_up", false),
        if v.get("shadow_casters").and_then(|x| x.as_str()) == Some("omsi") { "omsi" } else { "all" },
        b("shadow_blobs", true),
        f("ctrl_deadzone", 0.0).clamp(0.0, 0.3),
        b("reflections", true),
        f("mouse_sens", 1.0).clamp(0.1, 3.0),
        match v.get("graphics_api").and_then(|x| x.as_str()).unwrap_or("auto") {
            "vulkan" => "vulkan",
            "dx12" => "dx12",
            "gl" => "gl",
            _ => "auto",
        },
        v.get("ctrl_off").and_then(|x| x.as_str()).unwrap_or("").replace(['\n', '\r'], " "),
        b("steering_linear", true),
        b("old_steering", false),
        b("red_steer_spd", false),
        b("ff_invert", false),
        f("wheel_range", 900.0).clamp(90.0, 2880.0),
        f("wheel_lock", 0.0).clamp(0.0, 2880.0),
        f("fov", 0.0).clamp(0.0, 120.0),
        b("camera_collision", true),
        f("pedal_throttle", 1.0).clamp(0.25, 4.0),
        f("pedal_brake", 1.0).clamp(0.25, 4.0),
        f("seat_x", 0.0).clamp(-1.5, 1.5),
        f("seat_y", 0.0).clamp(-1.5, 1.5),
        f("seat_z", 0.0).clamp(-1.5, 1.5),
        f("seat_pitch_deg", 0.0).clamp(-45.0, 45.0),
        b("steer_look", false),
        b("head_tracking", false),
        { let p = f("head_tracking_yaw_sens", 100.0).clamp(0.0, 100.0); if p <= 2.0 { p / 100.0 } else { p } },
        { let p = f("head_tracking_pitch_sens", 100.0).clamp(0.0, 100.0); if p <= 2.0 { p / 100.0 } else { p } },
        { let p = f("head_tracking_roll_sens", 100.0).clamp(0.0, 100.0); if p <= 2.0 { p / 100.0 } else { p } },
        { let p = f("head_tracking_x_sens", 100.0).clamp(0.0, 100.0); if p <= 2.0 { p / 100.0 } else { p } },
        { let p = f("head_tracking_y_sens", 100.0).clamp(0.0, 100.0); if p <= 2.0 { p / 100.0 } else { p } },
        { let p = f("head_tracking_z_sens", 100.0).clamp(0.0, 100.0); if p <= 2.0 { p / 100.0 } else { p } },
        b("head_tracking_invert_yaw", false),
        b("head_tracking_invert_pitch", false),
        b("head_tracking_invert_roll", false),
        b("head_tracking_invert_x", false),
        b("head_tracking_invert_y", false),
        b("head_tracking_invert_z", false),
        b("ff_enabled", true),
        b("brake_hold", true),
        b("auto_clutch", true),
        b("momentary_gears", false),
        b("auto_shift", false),
        n("led_glow", 6).clamp(0, 15),
        f("led_mips", 1.3).clamp(0.0, 4.0),
        f("night_brightness", 0.0).clamp(0.0, 3.0),
        f("ui_scale", 1.0).clamp(0.5, 2.0),
        b("ui_scale_window", true),
        f("chat_size", 1.0).clamp(0.5, 3.0),
        b("notes", true),
        b("mouse_steering", false),
        b("mouse_right_off", false),
        b("mouse_smooth", true),
        b("blinker_cancel", true),
        f("ff_road_vib", 1.0).clamp(0.0, 4.0),
        f("ff_engine_vib", 1.0).clamp(0.0, 4.0),
        f("ff_fade", 0.28).clamp(0.0, 1.5),
    );
    let vr_scale = v
        .get("vr_scale")
        .and_then(|x| {
            x.as_f64()
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
        })
        .filter(|x| x.is_finite())
        .unwrap_or(0.65)
        .clamp(0.5, 1.0);
    let vr_head_smoothing_ms = v
        .get("vr_head_smoothing_ms")
        .and_then(|x| {
            x.as_f64()
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
        })
        .filter(|x| x.is_finite())
        .unwrap_or(0.0)
        .clamp(0.0, 30.0);
    let vr_mirror_rate = v
        .get("vr_mirror_rate")
        .and_then(|x| {
            x.as_f64()
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
        })
        .filter(|x| x.is_finite())
        .unwrap_or(16.0)
        .clamp(-1.0, 360.0);
    let text = format!("{text}vr={}\nvr_scale={vr_scale}\nvr_head_smoothing_ms={vr_head_smoothing_ms}\nvr_mirror_rate={vr_mirror_rate}\nvr_desktop_mirror={}\nvoice_chat={}\nlauncher_rest={}\nlog_level={}\ndeveloper_mode={}\n", b("vr", false), b("vr_desktop_mirror", true), b("voice_chat", true), b("launcher_rest", true), log_level_of(v.get("log_level").and_then(|x| x.as_str()).unwrap_or("")).name(), b("developer_mode", false));
    // what the page does not manage (keys of newer games, hand-written ones) stays as it
    // was in the file; other spellings of the keys just written go
    let mut text = text;
    text.push_str(&format!(
        "right_stick_look={}\n",
        b("right_stick_look", true)
    ));
    text.push_str(&format!(
        "pad_steer_linear={}\n",
        b("pad_steer_linear", false)
    ));
    text.push_str(&format!(
        "arrows_switch_cams={}\n",
        b("arrows_switch_cams", false)
    ));
    text.push_str(&format!(
        "resolution={}\n",
        resolution_text(
            v.get("resolution")
                .and_then(|x| x.as_str())
                .unwrap_or("auto")
        )
    ));
    text.push_str(&format!(
        "mirror_refresh={}\n",
        mirror_refresh(
            v.get("mirror_refresh")
                .and_then(|x| x.as_str())
                .unwrap_or("full")
        )
    ));
    text.push_str(&format!("look_sens={}\nlook_smoothing_ms={}\nsteer_look_angle={}\nsteer_look_response={}\nhead_idle={}\nhead_idle_pace={}\ntime_sync={}\nmetar_sync={}\nmetar_station={}\n", f("look_sens", 1.0).clamp(0.1, 2.0), f("look_smoothing_ms", 0.0).clamp(0.0, 200.0), f("steer_look_angle", 30.0).clamp(0.0, 60.0), f("steer_look_response", 0.25).clamp(0.05, 1.0), f("head_idle", 0.0).clamp(0.0, 1.0), f("head_idle_pace", 1.0).clamp(0.5, 2.0), b("time_sync", false), b("metar_sync", false), v.get("metar_station").and_then(|x| x.as_str()).unwrap_or("").chars().filter(|c| c.is_ascii_alphabetic()).take(4).collect::<String>().to_ascii_uppercase()));
    text.push_str(&format!(
        "pad_steer_smooth={}\n",
        f("pad_steer_smooth", 120.0).clamp(0.0, 300.0)
    ));
    let triple_fov = f("triple_fov_deg", 0.0);
    text.push_str(&format!(
        "triple_hud_center={}\ntriple_fov_deg={}\n",
        b("triple_hud_center", true),
        if triple_fov < 20.0 {
            0.0
        } else {
            triple_fov.min(120.0)
        }
    ));
    text.push_str(&format!(
        "triple_screen={}\ntriple_span={}\n",
        b("triple_screen", false),
        b("triple_span", true)
    ));
    text.push_str(&format!(
        "triple_width_mm={}\ntriple_distance_mm={}\ntriple_bezel_mm={}\n",
        f("triple_width_mm", 600.0).clamp(200.0, 2000.0),
        f("triple_distance_mm", 650.0).clamp(200.0, 3000.0),
        f("triple_bezel_mm", 0.0).clamp(0.0, 100.0)
    ));
    let outside_fov = f("outside_fov", 0.0);
    text.push_str(&format!(
        "outside_fov={}\n",
        if outside_fov < 20.0 {
            0.0
        } else {
            outside_fov.min(120.0)
        }
    ));
    text.push_str(&format!(
        "nav_surface={}\nnav_light={}\nnav_contours={}\nnav_follow_view={}\n",
        b("nav_surface", true),
        b("nav_light", false),
        b("nav_contours", false),
        b("nav_follow_view", false)
    ));
    let orientation = v
        .get("nav_orientation")
        .and_then(|x| x.as_str())
        .unwrap_or("map");
    text.push_str(&format!(
        "nav_orientation={}\n",
        if matches!(orientation, "north" | "heading") {
            orientation
        } else {
            "map"
        }
    ));
    let view = v
        .get("nav_view")
        .and_then(|x| x.as_str())
        .unwrap_or("perspective");
    text.push_str(&format!(
        "nav_view={}\n",
        if view == "top" { "top" } else { "perspective" }
    ));
    text.push_str(&format!("info_bar={}\n", b("info_bar", false)));
    let mode = v
        .get("info_bar_mode")
        .and_then(|x| x.as_str())
        .unwrap_or("full");
    let pos = v
        .get("info_bar_pos")
        .and_then(|x| x.as_str())
        .unwrap_or("top");
    text.push_str(&format!(
        "info_bar_mode={}\ninfo_bar_pos={}\ninfo_bar_fps={}\ninfo_bar_collapsed={}\ninfo_bar_labels={}\ninfo_bar_lowfuel={}\n",
        if matches!(mode, "compact" | "essential" | "custom" | "twotier" | "split") {
            mode
        } else {
            "full"
        },
        if pos == "bottom" { "bottom" } else { "top" },
        b("info_bar_fps", false),
        b("info_bar_collapsed", false),
        b("info_bar_labels", true),
        b("info_bar_lowfuel", false)
    ));
    for key in INFO_ITEM_KEYS {
        text.push_str(&format!("{key}={}\n", b(key, true)));
    }
    text.push_str(&format!(
        "autosave_minutes={}\n",
        n("autosave_minutes", 5).clamp(0, 60)
    ));
    text.push_str(&format!(
        "ui_accent={}\n",
        accent_name(v.get("ui_accent").and_then(|x| x.as_str()).unwrap_or(""))
    ));
    text.push_str(&format!(
        "ui_corners={}\n",
        corners_name(v.get("ui_corners").and_then(|x| x.as_str()).unwrap_or(""))
    ));
    text.push_str(&format!(
        "ui_nav={}\nui_background={}\nui_dimming={}\n",
        nav_name(v.get("ui_nav").and_then(|x| x.as_str()).unwrap_or("")),
        background_name(
            v.get("ui_background")
                .and_then(|x| x.as_str())
                .unwrap_or("")
        ),
        dimming_of(v.get("ui_dimming").unwrap_or(&Value::Null))
    ));
    text.push_str(&format!("windy_trees={}\n", b("windy_trees", true)));
    text.push_str(&format!("sun_glow={}\n", b("sun_glow", true)));
    text.push_str(&format!("storm_clouds={}\n", b("storm_clouds", true)));
    text.push_str(&format!("sky_map={}\n", b("sky_map", true)));
    text.push_str(&format!(
        "rain_reflections={}\nhumans_in_rain_reflections={}\n",
        b("rain_reflections", true),
        b("humans_in_rain_reflections", true)
    ));
    text.push_str(&format!(
        "fewer_night_lights={}\n",
        b("fewer_night_lights", false)
    ));
    text.push_str(&format!(
        "dx9_upscale={}\n",
        if v.get("dx9_upscale").and_then(|x| x.as_str()) == Some("fsr1") {
            "fsr1"
        } else {
            "bilinear"
        }
    ));
    text.push_str(&format!("dx9_glass_rain={}\n", b("dx9_glass_rain", true)));
    text.push_str(&format!("dx9_coronas={}\n", b("dx9_coronas", true)));
    text.push_str(&format!("dx9_stars={}\n", b("dx9_stars", true)));
    text.push_str(&format!(
        "dx9_cloud_picture={}\n",
        b("dx9_cloud_picture", true)
    ));
    text.push_str(&format!(
        "dx9_texture_limit={}\n",
        match n("dx9_texture_limit", 0) {
            x @ (512 | 1024 | 2048) => x,
            _ => 0,
        }
    ));
    text.push_str(&format!("muffle_outside={}\n", b("muffle_outside", false)));
    text.push_str(&format!(
        "stereo={}\nmax_sounds={}\nreverb={}\n",
        stereo_width(n("stereo", STEREO_DEFAULT) as f64),
        max_sounds(n("max_sounds", MAX_SOUNDS_DEFAULT) as f64),
        b("reverb", true)
    ));
    text.push_str(&format!(
        "audio_limiter={}\naudio_cubic={}\n",
        b("audio_limiter", true),
        b("audio_cubic", false)
    ));
    text.push_str(&format!(
        "triple_left_angle_deg={}\ntriple_right_angle_deg={}\ntriple_eye_height_mm={}\n",
        f("triple_left_angle_deg", 45.0).clamp(0.0, 90.0),
        f("triple_right_angle_deg", 45.0).clamp(0.0, 90.0),
        f("triple_eye_height_mm", 0.0).clamp(-500.0, 500.0)
    ));
    let written: Vec<String> = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, _)| k.trim().to_ascii_lowercase())
        .collect();
    for line in old.unwrap_or("").lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        match t.split_once('=') {
            Some((k, _)) if !written.contains(&setting_key(k)) => {
                text.push_str(t);
                text.push('\n');
            }
            _ => {}
        }
    }
    text
}

// ---------------------------------------------------------------------------------------
// the 3D preview and launching the game

/// Ask the game to write the bus as glTF (cached by bus and paint) and return the path.
pub fn bus_preview(bus: &str, paint: &str) -> Result<String> {
    let c = load_config();
    let game = find_game(&c.game).context("the game binary was not found (set it under Setup)")?;
    let root = root()?;
    let key: String = format!("{bus}|{paint}")
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
        .collect();
    let out = data_dir().join("cache").join(format!("{key}.glb"));
    let bus_path = resolve_content(bus)?;
    // a bus inside an archive used in place changes with the archive
    let bus_path = omsi_cfg::vfs::archive_of(&bus_path).unwrap_or(bus_path);
    let newest_input = [&bus_path, &game]
        .iter()
        .filter_map(|p| p.metadata().and_then(|m| m.modified()).ok())
        .max();
    let fresh = out
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .zip(newest_input)
        .map(|(o, b)| o >= b)
        .unwrap_or(false);
    if !fresh {
        let mut cmd = std::process::Command::new(&game);
        cmd.arg("--root")
            .arg(&root)
            .arg("--bus")
            .arg(bus)
            .arg("--export-glb")
            .arg(&out);
        if !paint.trim().is_empty() {
            cmd.arg("--paint").arg(paint.trim());
        }
        let status = cmd
            .env("RUST_LOG", "warn")
            .status()
            .context("running the game for the preview")?;
        if !status.success() || !out.exists() {
            return Err(anyhow!("the game could not export {bus}"));
        }
    }
    Ok(out.to_string_lossy().to_string())
}

#[derive(Deserialize, Default, Debug, Clone)]
pub struct Duty {
    pub map: String,
    pub bus: String,
    pub paint: Option<String>,
    /// The number plate (registration) the player typed: it wins over the plate the bus's
    /// `[number]` list or the map's `registrations.txt` gives it (empty: as the content says).
    #[serde(default)]
    pub plate: Option<String>,
    /// The fleet number picked from the bus's `[number]` list (none: its first).
    #[serde(default)]
    pub number: Option<String>,
    pub hof: Option<String>,
    pub entry: Option<i32>,
    pub line: Option<String>,
    pub tour: Option<String>,
    /// The trip of the tour to start with: its departure (HH:MM) or its place in the tour.
    #[serde(default)]
    pub trip: Option<String>,
    #[serde(default)]
    pub whole_tour: bool,
    /// HH:MM
    pub time: String,
    /// YYYY-MM-DD
    pub date: Option<String>,
    pub weather: Option<String>,
    pub traffic: Option<u32>,
    pub passengers: Option<bool>,
    pub schedule: Option<bool>,
    pub autostart: Option<bool>,
    /// Start as a pedestrian beside the bus (which is then left out): a bus is placed or
    /// taken over from the game menu later.
    #[serde(default)]
    pub on_foot: Option<bool>,
    pub profile: Option<String>,
    /// LAN play: "host", or "join:<session code | ip[:port] | port | empty = search>".
    pub lan: Option<String>,
    /// The name the other LAN players see (default: the profile).
    pub lan_name: Option<String>,
    /// One of OMSI's tutorials (1..4): its own situation, nothing else of the duty.
    #[serde(default)]
    pub tutorial: Option<usize>,
    /// A situation file to continue (the map's `laststn.osn`): nothing else of the duty.
    #[serde(default)]
    pub situation: Option<String>,
    /// A point (pixels, desktop coordinates) inside the launcher's window: the game opens on
    /// the monitor that holds it (`--monitor-at`).
    #[serde(default)]
    pub monitor_at: Option<(i32, i32)>,
    /// The real world (OpenWeather): the weather and/or the local date and time of
    /// `real_place` (nothing without a place).
    #[serde(default)]
    pub real_weather: bool,
    #[serde(default)]
    pub real_time: bool,
    #[serde(default)]
    pub real_place: Option<realworld::Place>,
    /// The place's offset from UTC in seconds, when it is known already.
    #[serde(default)]
    pub real_place_offset: Option<i32>,
}

/// The real world's arguments of a duty: the place (coordinates rounded to 0.01°, its name,
/// its offset when known) and what follows it. Never the key: the game reads it from its file.
pub fn real_world_args(d: &Duty) -> Vec<String> {
    let mut a = Vec::new();
    let Some(p) = d.real_place.as_ref().filter(|_| d.real_weather || d.real_time) else {
        return a;
    };
    if d.real_weather {
        a.push("--real-weather".into());
    }
    if d.real_time {
        a.push("--real-time".into());
    }
    let (lat, lon) = p.rounded();
    a.extend(["--real-place".into(), format!("{lat:.2},{lon:.2}")]);
    if !p.name.trim().is_empty() {
        a.extend(["--real-place-name".into(), p.name.trim().to_string()]);
    }
    if let Some(o) = d.real_place_offset {
        a.extend(["--real-place-offset".into(), o.to_string()]);
    }
    a
}

/// The situation the game left on `map` last (`laststn.osn` in the map's folder: the
/// content folder's copy first, then OMSI 2's own), if there is one.
pub fn last_situation(map: &str) -> Option<PathBuf> {
    let dir = Path::new(&map.replace('\\', "/")).parent()?.to_path_buf();
    content_dir()
        .map(|c| c.join(&dir).join("laststn.osn"))
        .into_iter()
        .chain(root().ok().map(|r| r.join(&dir).join("laststn.osn")))
        .find(|p| p.is_file())
}

/// A situation saved on a map to continue from: the file, its `[name]`, when it was written
/// (seconds since 1970).
#[derive(Debug, Clone, PartialEq)]
pub struct SavedSituation {
    pub file: PathBuf,
    pub name: String,
    pub saved: u64,
}

/// What can be continued on `map` (#341): the last situation, then the save slots the game
/// writes into `Saves` of the map's folder in the content folder, the newest first.
pub fn saved_situations(map: &str) -> Vec<SavedSituation> {
    let mut out: Vec<SavedSituation> = last_situation(map)
        .map(|f| SavedSituation {
            saved: modified_secs(&f),
            file: f,
            name: "Last situation".into(),
        })
        .into_iter()
        .collect();
    if let Some(dir) = Path::new(&map.replace('\\', "/")).parent() {
        let c = content_dir();
        if let Some(c) = &c {
            out.extend(save_slots(&c.join(dir).join("Saves")));
        }
        // (and where the game saves when the content folder takes no file, #1673)
        let fallback = data_dir().join("content");
        if c.as_deref() != Some(fallback.as_path()) {
            out.extend(save_slots(&fallback.join(dir).join("Saves")));
            let last = usize::from(out.first().is_some_and(|f| f.name == "Last situation"));
            out[last..].sort_by(|a, b| b.saved.cmp(&a.saved));
        }
    }
    out
}

fn modified_secs(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The situations in a map's `Saves` folder, the newest first, by their `[name]`.
fn save_slots(dir: &Path) -> Vec<SavedSituation> {
    let mut slots: Vec<SavedSituation> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("osn")))
        .map(|f| {
            // (the `[name]` line alone: the lists ask again every few seconds, and a whole
            // situation holds every variable of every vehicle; the game writes them in
            // UTF-16, as OMSI does)
            let name = std::fs::read(&f)
                .ok()
                .and_then(|b| omsi_content::Situation::read_name(&b[..b.len().min(8192) & !1]))
                .unwrap_or_else(|| {
                    f.file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default()
                });
            SavedSituation {
                saved: modified_secs(&f),
                file: f,
                name,
            }
        })
        .collect();
    slots.sort_by(|a, b| b.saved.cmp(&a.saved).then_with(|| b.name.cmp(&a.name)));
    slots
}

#[cfg(test)]
mod save_slot_tests {
    use super::*;

    #[test]
    fn the_slots_of_a_map_are_listed_by_their_names() {
        let dir = std::env::temp_dir().join(format!("omsi_slots_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // as the game writes them: UTF-16 with its mark
        let utf16 = omsi_cfg::encode_utf16_bom;
        std::fs::write(
            dir.join("Slot 1.osn"),
            utf16("\r\n[name]\r\nSlot 1: SD202, 09:00\r\n[description]\r\nx\r\n"),
        )
        .unwrap();
        std::fs::write(
            dir.join("Slot 2.osn"),
            utf16("[name]\r\nSlot 2: NG272, 10:30\r\n"),
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), "not a situation").unwrap();
        let mut names: Vec<String> = save_slots(&dir).into_iter().map(|s| s.name).collect();
        names.sort();
        assert_eq!(names, ["Slot 1: SD202, 09:00", "Slot 2: NG272, 10:30"]);
        assert!(save_slots(&dir.join("none")).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The command line a duty becomes.
pub fn duty_args(d: &Duty) -> Result<Vec<String>> {
    let root = root()?;
    duty_args_for_root(d, &root)
}

/// A start of the game on a saved situation (`.osn`): what `situation_args` needs.
pub struct SituationStart<'a> {
    pub root: &'a Path,
    /// The situation file (the launcher's are whole paths).
    pub situation: &'a str,
    /// The driver's personnel file, as the game's `--driver` takes it (`Drivers/<name>.odr`).
    pub driver: Option<&'a str>,
    /// AI vehicles kept around the camera.
    pub traffic: usize,
    /// People at the stops and in the buses.
    pub passengers: bool,
}

/// The command line that starts the game on a saved situation. The one place it is built:
/// the launcher's "continue" and the game's own restarts (the pause menu's "Load the
/// quicksave", the restart after a lost graphics device) both use it, so a situation comes
/// back the same whichever way it is loaded.
pub fn situation_args(s: &SituationStart) -> Vec<String> {
    let mut a = vec![
        "--root".into(),
        s.root.to_string_lossy().to_string(),
        "--no-menu".into(),
        "--situation".into(),
        s.situation.to_string(),
    ];
    if let Some(d) = s.driver.map(str::trim).filter(|d| !d.is_empty()) {
        a.extend(["--driver".into(), d.to_string()]);
    }
    // the traffic and the people as for any other start: a situation file keeps the
    // vehicles the player placed, not how busy the streets are (OMSI takes that from its
    // options), and without these a continued session had the timetable buses alone -
    // no cars, nobody at the stops (#136) - and the passengers the bus carried were not
    // seated again
    a.extend(["--traffic".into(), s.traffic.to_string()]);
    if s.passengers {
        a.push("--passengers".into());
    }
    a
}

// The installation is validated by duty_args; argument tests supply their own path.
fn duty_args_for_root(d: &Duty, root: &Path) -> Result<Vec<String>> {
    let mut a = duty_args_without_monitor(d, root)?;
    if let Some((x, y)) = d.monitor_at {
        a.push(format!("--monitor-at={x},{y}"));
    }
    Ok(a)
}

fn duty_args_without_monitor(d: &Duty, root: &Path) -> Result<Vec<String>> {
    if let Some(t) = d.tutorial {
        return Ok(vec![
            "--root".into(),
            root.to_string_lossy().to_string(),
            "--no-menu".into(),
            "--tutorial".into(),
            t.to_string(),
        ]);
    }
    if let Some(sit) = d.situation.as_deref().filter(|s| !s.trim().is_empty()) {
        let driver = d
            .profile
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .map(|p| format!("Drivers/{}.odr", p.trim()));
        return Ok(situation_args(&SituationStart {
            root,
            situation: sit,
            driver: driver.as_deref(),
            traffic: d.traffic.unwrap_or(30) as usize,
            passengers: d.passengers.unwrap_or(true),
        }));
    }
    let mut a: Vec<String> = vec![
        "--root".into(),
        root.to_string_lossy().to_string(),
        "--no-menu".into(),
        "--map".into(),
        d.map.clone(),
        "--time".into(),
        if d.time.trim().is_empty() {
            "09:00".into()
        } else {
            d.time.trim().to_string()
        },
    ];
    // (no bus: the session starts on foot at the start point, a bus is placed in the game;
    // its paint, plate and number go with it)
    let bus = !d.bus.trim().is_empty();
    if bus {
        a.extend(["--bus".into(), d.bus.clone()]);
    }
    if let Some(p) = d.paint.as_deref().filter(|p| bus && !p.trim().is_empty()) {
        a.extend(["--paint".into(), p.trim().to_string()]);
    }
    if let Some(pl) = d
        .plate
        .as_deref()
        .map(str::trim)
        .filter(|p| bus && !p.is_empty())
    {
        a.extend(["--plate".into(), pl.to_string()]);
    }
    if let Some(n) = d
        .number
        .as_deref()
        .map(str::trim)
        .filter(|n| bus && !n.is_empty())
    {
        a.extend(["--number".into(), n.to_string()]);
    }
    // (a vehicle file taken for a depot from a broken ailists.cfg by older launchers is none)
    if let Some(h) = d.hof.as_deref().filter(|h| {
        !h.trim().is_empty()
            && !h.to_ascii_lowercase().contains(".bus")
            && !h.to_ascii_lowercase().contains(".ovh")
    }) {
        a.extend(["--hof".into(), h.trim().to_string()]);
    }
    // the entry point's place in the map's list; -1: the one nearest to the duty's first
    // stop (a free drive takes the list's first then)
    match d.entry {
        Some(e) if e < 0 => {
            if d.line
                .as_deref()
                .map(|l| !l.trim().is_empty())
                .unwrap_or(false)
            {
                a.push("--auto-entry".into());
            }
        }
        Some(e) => a.extend(["--entry".into(), e.to_string()]),
        None => {}
    }
    // OMSI's [useActTime] / [useActDate] / [useActYear]: the machine's clock and calendar
    // instead of the duty's (the year only on its own switch - a map's timetable is for
    // its years)
    let st = get_settings().unwrap_or_default();
    let on = |k: &str| st.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let now = local_now();
    if let (true, Some((_, _, _, h, m))) = (on("use_real_time"), now) {
        if let Some(i) = a.iter().position(|x| x == "--time") {
            a[i + 1] = format!("{h:02}:{m:02}");
        }
        // (a duty picked for later starts now, not ten minutes before its first trip)
        a.push("--keep-time".into());
    }
    let mut date = d
        .date
        .as_deref()
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty());
    if let (true, Some((y, mo, dd, _, _))) = (on("use_real_date"), now) {
        let year = if on("use_real_year") {
            y
        } else {
            date.as_deref()
                .and_then(|x| x.split('-').next()?.parse::<i32>().ok())
                .unwrap_or(y)
        };
        date = Some(format!("{year:04}-{mo:02}-{dd:02}"));
    }
    if let Some(dt) = date {
        a.extend(["--date".into(), dt]);
    }
    if let Some(w) = d.weather.as_deref().filter(|x| !x.trim().is_empty()) {
        a.extend(["--weather".into(), w.trim().to_string()]);
    }
    let real = real_world_args(d);
    // (the real time: a duty picked for later starts now, as with the real time of Settings)
    if real.iter().any(|x| x == "--real-time") && !a.iter().any(|x| x == "--keep-time") {
        a.push("--keep-time".into());
    }
    a.extend(real);
    a.extend(["--traffic".into(), d.traffic.unwrap_or(30).to_string()]);
    if d.passengers.unwrap_or(true) {
        a.push("--passengers".into());
    }
    // (a duty needs the timetable even with the timetable buses switched off: the game
    // then runs it for the player alone, #1762)
    let schedule = d.schedule.unwrap_or(true) || d.line.is_some();
    if schedule {
        a.push("--schedule".into());
        if d.schedule == Some(false) {
            a.push("--no-timetable-buses".into());
        }
    }
    if let (Some(l), true) = (d.line.as_deref().filter(|x| !x.trim().is_empty()), schedule) {
        a.extend(["--line".into(), l.trim().to_string()]);
        if let Some(t) = d.tour.as_deref().filter(|x| !x.trim().is_empty()) {
            a.extend(["--tour".into(), t.trim().to_string()]);
            if let Some(tr) = d.trip.as_deref().filter(|x| !x.trim().is_empty()) {
                a.extend(["--trip".into(), tr.trim().to_string()]);
                if d.whole_tour {
                    a.push("--whole-tour".into());
                }
            }
        }
    }
    if d.autostart.unwrap_or(false) {
        a.push("--autostart".into());
    }
    if d.on_foot.unwrap_or(false) {
        a.push("--on-foot".into());
    }
    let profile = d
        .profile
        .clone()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| load_config().profile);
    if let Some(lan) = d
        .lan
        .as_deref()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("off"))
    {
        if lan.eq_ignore_ascii_case("host") {
            // 0: the default port, or the next free one when a session runs here already
            a.extend(["--lan-host".into(), "0".into()]);
        } else if let Some(target) = lan.strip_prefix("join:") {
            let target = target.trim();
            a.extend([
                "--lan-join".into(),
                if target.is_empty() {
                    "auto".into()
                } else {
                    target.to_string()
                },
            ]);
        } else {
            return Err(anyhow!(
                "LAN play: '{lan}' is neither host nor join:<code or address>"
            ));
        }
        let name = d
            .lan_name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| profile.clone());
        if !name.trim().is_empty() {
            a.extend(["--lan-name".into(), name.trim().to_string()]);
        }
    }
    if !profile.trim().is_empty() {
        a.extend(["--driver".into(), format!("Drivers/{}.odr", profile.trim())]);
    }
    Ok(a)
}

#[derive(Serialize, Clone, Debug)]
pub struct Launched {
    pub pid: u32,
    pub log: String,
    pub command: String,
    /// Games that were running already (and keep running).
    pub others: usize,
}

/// The log level a settings value names: one of the four levels, or the switch "Detailed
/// log" of older files (on was `debug`); anything else is the default, `info`.
pub fn log_level_of(val: &str) -> omsi_cfg::logfile::LogLevel {
    use omsi_cfg::logfile::LogLevel;
    LogLevel::parse(val).unwrap_or_else(|| match val.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => LogLevel::Debug,
        _ => LogLevel::default(),
    })
}

/// The "Log level" setting: how much the games started from here write to their log.
pub fn log_level() -> omsi_cfg::logfile::LogLevel {
    get_settings()
        .ok()
        .and_then(|v| v.get("log_level").and_then(|x| x.as_str()).map(log_level_of))
        .unwrap_or_default()
}

/// Whether this launcher runs in developer mode (it was started with `--dev`). It is the
/// run's own: kept in memory, in no file, and off in every launcher started without it.
static DEV_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Say whether this launcher was started in developer mode (once, at its start).
pub fn set_dev_run(on: bool) {
    DEV_RUN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether this launcher was started in developer mode: the games it starts are then
/// started in it too (`instances::start`), as they are with the "Enable developer mode"
/// setting on.
pub fn dev_run() -> bool {
    DEV_RUN.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether the "developer mode" setting is on. Only the launcher reads it: the game never
/// does, it is started with `--dev` instead (`instances::start`). It is off unless the
/// player switched it on in Settings.
pub fn developer_mode_on() -> bool {
    get_settings()
        .ok()
        .and_then(|v| v.get("developer_mode").and_then(|x| x.as_bool()))
        .unwrap_or(false)
}

/// Start a game for the duty. The core does not limit how many run (the CLI and tests use
/// that); the launcher allows one at a time and enforces it itself.
pub fn launch(d: &Duty) -> Result<Launched> {
    if IN_PROCESS_GAMES {
        let args = duty_args(d)?;
        let command = args.join(" ");
        log_to_file(&format!("game in this process: {command}"));
        *IN_PROCESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(args);
        return Ok(Launched {
            pid: std::process::id(),
            log: data_dir().join("game.log").to_string_lossy().to_string(),
            command,
            others: 0,
        });
    }
    let c = load_config();
    let game = find_game(&c.game).context("the game binary was not found (set it under Setup)")?;
    let args = duty_args(d)?;
    let profile = d
        .profile
        .clone()
        .filter(|p| !p.trim().is_empty())
        .unwrap_or(c.profile);
    let s = instances::start(&game, &args, d, &profile)?;
    Ok(Launched {
        pid: s.pid,
        log: s.log.to_string_lossy().to_string(),
        command: s.command,
        others: s.others,
    })
}

/// What a LAN join field means (or what is wrong with it), and the sessions hosted here.
pub fn check_join(text: &str) -> Value {
    // (built without LAN play: nothing to join, and the game ignores `--lan-join`)
    let described: Result<String, String> = {
        let _ = text;
        Err("LAN play is not in this build".to_string())
    };
    match described {
        Ok(d) => json!({ "ok": true, "text": d, "local": instances::local_hosts() }),
        Err(e) => json!({ "ok": false, "text": e, "local": instances::local_hosts() }),
    }
}

// ---------------------------------------------------------------------------------------
// small services for the window

/// A line into ~/.depot/launcher.log.
pub fn log_to_file(line: &str) {
    log_line(line);
}

/// What interrupted installs left behind (and the old unzip folder): cleaned up once when
/// the launcher opens.
pub fn cleanup() {
    for line in install::cleanup_stale(&data_dir(), content_dir().as_deref()) {
        log_to_file(&format!("cleanup: {line}"));
    }
}

/// Native file picker (Finder, Explorer, the GTK dialog) for a mod's `.zip`. Must run on
/// the main thread. (None on a phone, which has no such dialog.)
pub fn pick_mod() -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .set_title("Choose a mod archive")
            .add_filter("Mod archive", &["zip"])
            .pick_file()
    }
    #[cfg(target_os = "android")]
    {
        None
    }
}

/// Show `folder` in the system's file manager (Mods: where loose files are copied by hand);
/// false when it is no folder or no file manager could be started.
pub fn open_folder(folder: &Path) -> bool {
    if !folder.is_dir() {
        log_line(&format!("open folder: {} is no folder", folder.display()));
        return false;
    }
    open_with_system(folder)
}

/// Open `file` with the program the system has for it (the tray's Open log: the game's
/// log); false when it is no file or nothing could be started.
pub fn open_file(file: &Path) -> bool {
    if !file.is_file() {
        log_line(&format!("open file: {} is no file", file.display()));
        return false;
    }
    open_with_system(file)
}

fn open_with_system(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    let child = std::process::Command::new("explorer").arg(path).spawn();
    #[cfg(target_os = "macos")]
    let child = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    let child = std::process::Command::new("xdg-open").arg(path).spawn();
    #[cfg(target_os = "android")]
    let child: std::io::Result<std::process::Child> =
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported));
    match child {
        Ok(mut c) => {
            // (waited for on a thread: an opener that ends is not left behind as a zombie)
            std::thread::spawn(move || c.wait());
            true
        }
        Err(e) => {
            log_line(&format!("open {}: {e}", path.display()));
            false
        }
    }
}

/// Folder picker (Setup: the OMSI 2 folder).
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new().set_title(title).pick_folder()
    }
    #[cfg(target_os = "android")]
    {
        let _ = title;
        None
    }
}

/// File picker (Setup: the game program).
pub fn pick_file(title: &str) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new().set_title(title).pick_file()
    }
    #[cfg(target_os = "android")]
    {
        let _ = title;
        None
    }
}

/// Where to save a file (Diagnostics: the integrity report), `name` offered.
pub fn save_file(title: &str, name: &str) -> Option<PathBuf> {
    #[cfg(not(target_os = "android"))]
    {
        rfd::FileDialog::new()
            .set_title(title)
            .set_file_name(name)
            .add_filter("Text", &["txt"])
            .save_file()
    }
    #[cfg(target_os = "android")]
    {
        let _ = (title, name);
        None
    }
}

/// A phone runs one program: the launcher hands the game's command line over here and the
/// same process plays it in the same window (see the app's `android.rs`) instead of starting
/// another process.
static IN_PROCESS: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

/// The command line of a game the launcher asked for (taken once).
pub fn take_in_process_launch() -> Option<Vec<String>> {
    IN_PROCESS.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Whether games run inside the launcher's own process (a phone).
pub const IN_PROCESS_GAMES: bool = cfg!(target_os = "android");

pub use instances::{
    list as list_instances, log_tail, mark_window_shown as mark_game_window_shown,
    stop as stop_instance, Instance,
};

/// Terminal access to the same functions: `--cli lines '{"map":"maps/Grundorf/global.cfg"}'`.
pub fn cli(cmd: &str, arg: &str) -> Result<Value> {
    let a: Value = serde_json::from_str(arg).unwrap_or(json!({}));
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    Ok(match cmd {
        "config" => serde_json::to_value(load_config())?,
        "maps" => serde_json::to_value(list_maps()?)?,
        "vehicles" => serde_json::to_value(list_vehicles()?)?,
        "weather" => serde_json::to_value(list_weather()?)?,
        "lines" => serde_json::to_value(list_lines(&s("map"), &s("date"))?)?,
        "ibis" => serde_json::to_value(ibis_info(&s("bus"), &s("hof"), &s("line"))?)?,
        "profiles" => serde_json::to_value(list_profiles()?)?,
        "profile" => serde_json::to_value(get_profile(&s("name"))?)?,
        "mods" => {
            // the inbox is installed right away here (there is no page to follow it)
            let done = install_inbox_blocking();
            let mut v = serde_json::to_value(mods_status()?)?;
            v["installed_now"] = serde_json::to_value(done)?;
            v
        }
        "install" => {
            let cancel = a.get("cancel_after_ms").and_then(|v| v.as_u64());
            let mode = s("mode");
            let p = install_mod_blocking(
                Path::new(&s("path")),
                if mode.is_empty() {
                    "auto"
                } else {
                    mode.as_str()
                },
                cancel,
            )?;
            if p.state == "failed" {
                return Err(anyhow!("{}", p.message));
            }
            serde_json::to_value(p)?
        }
        "modinfo" => serde_json::to_value(inspect_mod(Path::new(&s("path")))?)?,
        "stamp" => json!(poll()?.stamp),
        "poll" => {
            // {"watch": seconds}: keep polling like the page does (the inbox watcher needs
            // two looks), then wait for the installs it started
            let watch = a.get("watch").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let t0 = std::time::Instant::now();
            let mut stamps = vec![poll()?.stamp];
            let mut started = Vec::new();
            while t0.elapsed().as_secs_f64() < watch
                || install::jobs().iter().any(|j| j.finished.is_none())
            {
                std::thread::sleep(std::time::Duration::from_millis(1000));
                let p = poll()?;
                started.extend(p.started);
                if stamps.last() != Some(&p.stamp) {
                    stamps.push(p.stamp);
                }
            }
            let mut v = serde_json::to_value(poll()?)?;
            v["started"] = json!(started);
            v["stamps"] = json!(stamps);
            v
        }
        "instances" => serde_json::to_value(instances::list())?,
        // bloated depot (.hof) files of the installation, with every place each one is
        // installed; `{"name": "Map.hof"}` limits the search to that file name. Read only.
        "hof_check" => hof_check(&s("name"))?,
        // repairs one group found by `hof_check` (`{"key": <key>, "confirm": true}`): a
        // backup of every copy is made beside it first. Nothing is written without confirm.
        "hof_fix" => hof_fix(&a)?,
        "stop" => {
            let by_itself =
                instances::stop(a.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32)?;
            json!({ "stopped": true, "ended_by_itself": by_itself })
        }
        "log" => json!(instances::log_tail(
            a.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
            a.get("lines").and_then(|v| v.as_u64()).unwrap_or(40) as usize
        )?),
        "join" => check_join(&s("text")),
        "settings" => get_settings()?,
        // what the page's Save does: `--cli save_settings '{"view_distance":"1500"}'` (the
        // other values from the file as it is)
        "save_settings" => {
            let mut v = get_settings()?;
            if let (Some(v), Some(changes)) = (v.as_object_mut(), a.as_object()) {
                v.extend(changes.clone());
            }
            save_settings(&v)?;
            get_settings()?
        }
        "keybindings" => get_keybindings()?,
        // `--cli save_keybindings '{"game":[...],"vehicles":[...]}'`: the whole list, as
        // `keybindings` returns it - a partial update reads the current file first
        "save_keybindings" => {
            save_keybindings(&a)?;
            get_keybindings()?
        }
        "preview" => json!(bus_preview(&s("bus"), &s("paint"))?),
        "args" => json!(duty_args(&serde_json::from_value(a.clone())?)?),
        "launch" => serde_json::to_value(launch(&serde_json::from_value(a.clone())?)?)?,
        _ => return Err(anyhow!("unknown command {cmd}")),
    })
}

#[cfg(test)]
mod tests {
    /// The inbox takes a .zip file; a folder named like one is no .zip, and a loose folder
    /// stays where it is.
    #[test]
    fn the_inbox_takes_zip_files_not_folders_named_so() {
        let content = std::env::temp_dir().join(format!("depot-inbox-{}", std::process::id()));
        let inbox = content.join("Mods");
        std::fs::create_dir_all(inbox.join("Bus.zip")).unwrap();
        std::fs::create_dir_all(inbox.join("Loose")).unwrap();
        std::fs::write(inbox.join("Map.zip"), b"PK").unwrap();
        let names: Vec<String> = super::inbox_entries(&content)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        let _ = std::fs::remove_dir_all(&content);
        assert_eq!(names, ["Map.zip"]);
    }

    /// `only_a_zip`, which guards every install entry point, refuses a folder.
    #[test]
    fn only_a_zip_refuses_folders() {
        let dir = std::env::temp_dir().join(format!("depot-only-zip-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Bus")).unwrap();
        std::fs::create_dir_all(dir.join("Named.zip")).unwrap();
        std::fs::write(dir.join("Bus.zip"), b"PK").unwrap();
        let seen = (
            super::only_a_zip(&dir.join("Bus")).is_err(),
            super::only_a_zip(&dir.join("Named.zip")).is_err(),
            super::only_a_zip(&dir.join("Bus.zip")).is_ok(),
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(seen, (true, true, true));
    }

    #[test]
    fn vehicle_type_label_falls_back_to_the_file_name() {
        let path = std::path::Path::new("Vehicles/Pack/NL_202.bus");
        for empty in ["", "   "] {
            assert_eq!(super::vehicle_type_label(empty, path), "NL 202");
        }
        assert_eq!(
            super::vehicle_type_label("  MAN_NL202  ", path),
            "MAN NL202"
        );
    }

    #[test]
    fn a_part_found_from_the_vehicle_folder_is_no_missing_pack() {
        let root = std::env::temp_dir().join(format!("depot-packs-{}", std::process::id()));
        let obj = root.join("Sceneryobjects/X");
        let cfgs = root.join("Vehicles/B/model/Configuration Files");
        std::fs::create_dir_all(&obj).unwrap();
        std::fs::create_dir_all(&cfgs).unwrap();
        std::fs::write(obj.join("a.o3d"), b"x").unwrap();
        omsi_cfg::add_content_root(root.clone());
        let model = cfgs.join("m.cfg");
        std::fs::write(
            &model,
            "[mesh]\r\n..\\..\\..\\Sceneryobjects\\X\\a.o3d\r\n..\\..\\..\\Other\\b.o3d\r\n",
        )
        .unwrap();
        let packs = super::read_model(&model).unwrap().1;
        omsi_cfg::remove_content_root(&root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(packs, vec!["Other".to_string()]);
    }

    #[test]
    fn the_games_options_survive_a_save() {
        // what the pause menu's Options change, read back as they were set
        let mut v = settings_from_text(None);
        for (k, x) in [
            ("steer_look", json!(true)),
            ("voice_chat", json!(false)),
            ("launcher_rest", json!(false)),
            ("log_level", json!("debug")),
            ("developer_mode", json!(true)),
            ("camera_collision", json!(false)),
            ("brake_hold", json!(false)),
            ("auto_clutch", json!(false)),
            ("momentary_gears", json!(true)),
            ("ff_enabled", json!(false)),
            ("head_tracking", json!(true)),
            ("collision_objects", json!(false)),
            ("led_mips", json!(2.5)),
            ("led_glow", json!(11)),
            ("look_sens", json!(0.5)),
            ("look_smoothing_ms", json!(120.0)),
            ("blinker_cancel", json!(false)),
            ("pedal_brake", json!(1.5)),
            ("head_idle", json!(0.35)),
            ("head_idle_pace", json!(1.5)),
            ("seat_y", json!(-0.1)),
            ("seat_pitch_deg", json!(8.0)),
        ] {
            v[k] = x;
        }
        let back = settings_from_text(Some(&settings_to_text(&v, None)));
        assert_eq!(
            settings_from_text(Some("seat_pitch_deg=NaN\n"))["seat_pitch_deg"],
            json!(0.0)
        );
        assert_eq!(
            settings_from_text(Some("seat_pitch_deg=90\n"))["seat_pitch_deg"],
            json!(45.0)
        );
        let mut r = settings_from_text(None);
        assert_eq!(r["resolution"], json!("auto"));
        r["resolution"] = json!("1280x800");
        assert_eq!(
            settings_from_text(Some(&settings_to_text(&r, None)))["resolution"],
            json!("1280x800")
        );
        assert_eq!(resolution_text("1920 x 1080"), "1920x1080");
        assert_eq!(resolution_text("huge"), "auto");
        for k in [
            "steer_look",
            "voice_chat",
            "launcher_rest",
            "log_level",
            "developer_mode",
            "camera_collision",
            "brake_hold",
            "auto_clutch",
            "momentary_gears",
            "ff_enabled",
            "head_tracking",
            "collision_objects",
            "led_mips",
            "led_glow",
            "look_sens",
            "look_smoothing_ms",
            "blinker_cancel",
            "pedal_brake",
            "head_idle",
            "head_idle_pace",
            "seat_y",
            "seat_pitch_deg",
        ] {
            assert_eq!(back[k], v[k], "{k}");
        }
        assert!(settings_from_text(None)["launcher_rest"].as_bool().unwrap());
        assert!(settings_from_text(None)["voice_chat"].as_bool().unwrap());
    }

    #[test]
    fn discord_settings_are_gone_and_old_ones_do_nothing() {
        // Discord support is disabled (docs/removed/DISCORD_DISABLED.md): no key is offered,
        // read or written, and an old line is not turned into a setting
        let d = settings_from_text(None);
        assert!(d.get("discord_status").is_none() && d.get("discord_app_id").is_none());
        let v = settings_from_text(Some("discord_status=1\ndiscord_app_id=123456\n"));
        assert!(v.get("discord_status").is_none() && v.get("discord_app_id").is_none());
        let text = settings_to_text(&v, None);
        assert!(
            !text.contains("discord_status") && !text.contains("discord_app_id"),
            "{text}"
        );
    }

    use super::*;

    /// A start with no bus (the Maps page's "Without bus", or no bus chosen in Vehicles)
    /// gives the game no bus and none of the bus's paint, plate or number; with one, all go.
    #[test]
    fn a_start_without_a_bus_names_none() {
        let d = Duty {
            map: "maps/M/global.cfg".into(),
            bus: "Vehicles/B/B.bus".into(),
            paint: Some("Red".into()),
            plate: Some("B-V 1".into()),
            time: "09:00".into(),
            on_foot: Some(true),
            ..Default::default()
        };
        let with = duty_args_for_root(&d, Path::new("test-omsi")).unwrap();
        for k in ["--bus", "--paint", "--plate", "--on-foot"] {
            assert!(with.iter().any(|x| x == k), "{k} in {with:?}");
        }
        let none = duty_args_for_root(
            &Duty {
                bus: String::new(),
                ..d
            },
            Path::new("test-omsi"),
        )
        .unwrap();
        for k in ["--bus", "--paint", "--plate"] {
            assert!(!none.iter().any(|x| x == k), "{k} in {none:?}");
        }
        assert!(none.iter().any(|x| x == "--on-foot"));
    }

    /// A duty file written before the number plate field (or one that leaves it out) loads
    /// with no plate, and a plate the player typed is kept as it stands.
    #[test]
    fn the_game_is_told_the_monitor_of_the_launcher() {
        let d = Duty {
            map: "maps/M/global.cfg".into(),
            bus: "Vehicles/B/B.bus".into(),
            time: "09:00".into(),
            ..Default::default()
        };
        let plain = duty_args_for_root(&d, Path::new("test-omsi")).unwrap();
        assert!(!plain.iter().any(|x| x == "--monitor-at"), "{plain:?}");
        let with = duty_args_for_root(
            &Duty {
                monitor_at: Some((-1500, 300)),
                ..d.clone()
            },
            Path::new("test-omsi"),
        )
        .unwrap();
        // (one token: a value starting with a minus sign is no option for the argument parser)
        assert!(
            with.iter().any(|x| x == "--monitor-at=-1500,300"),
            "{with:?}"
        );
        let sit = Duty {
            situation: Some("a.osn".into()),
            monitor_at: Some((5, 6)),
            ..d
        };
        let a = duty_args_for_root(&sit, Path::new("test-omsi")).unwrap();
        assert!(a.iter().any(|x| x == "--monitor-at=5,6"), "{a:?}");
    }

    #[test]
    fn a_picked_trip_starts_the_rest_of_the_tour() {
        let d = Duty {
            map: "maps/x/global.cfg".into(),
            bus: "Vehicles/x.bus".into(),
            time: "09:43".into(),
            line: Some("14".into()),
            tour: Some("1".into()),
            trip: Some("5".into()),
            whole_tour: true,
            ..Default::default()
        };
        let a = duty_args_for_root(&d, Path::new("test-omsi")).unwrap();
        let k = a.iter().position(|x| x == "--trip").unwrap();
        assert_eq!(
            (a[k + 1].as_str(), a[k + 2].as_str()),
            ("5", "--whole-tour")
        );
        let alone = duty_args_for_root(
            &Duty {
                whole_tour: false,
                ..d
            },
            Path::new("test-omsi"),
        )
        .unwrap();
        assert!(!alone.iter().any(|x| x == "--whole-tour"));
    }

    #[test]
    fn a_duty_keeps_its_plate_and_older_files_load_without_one() {
        let old: Duty = serde_json::from_str(
            r#"{"map":"maps/x/global.cfg","bus":"Vehicles/x.bus","time":"09:00"}"#,
        )
        .unwrap();
        assert_eq!(old.plate, None);
        let typed: Duty = serde_json::from_str(r#"{"map":"maps/x/global.cfg","bus":"Vehicles/x.bus","time":"09:00","plate":"B-AB 1234"}"#).unwrap();
        assert_eq!(typed.plate.as_deref(), Some("B-AB 1234"));
    }

    /// The fleet number picked in the launcher reaches the game.
    #[test]
    fn a_duty_passes_its_fleet_number() {
        let d: Duty = serde_json::from_str(
            r#"{"map":"maps/x/global.cfg","bus":"Vehicles/x.bus","time":"09:00","number":"4711"}"#,
        )
        .unwrap();
        let a = duty_args_for_root(&d, Path::new("test-omsi")).unwrap();
        assert!(
            a.windows(2).any(|w| w[0] == "--number" && w[1] == "4711"),
            "{a:?}"
        );
    }

    #[test]
    fn portuguese_variants_are_distinct() {
        assert_eq!(language_code("pt-BR"), "PTB");
        assert_eq!(language_iso("PTB"), "pt");
        assert_eq!(language_code("pt-PT"), "PTP");
        assert_eq!(language_iso("PTP"), "pt-pt");
    }

    #[test]
    fn catalan_survives_settings_round_trip() {
        for alias in ["CAT", "ca", "ca-ES", "ca-AD", "Català", "catala", "Catalan"] {
            assert_eq!(language_code(alias), "CAT");
            assert_eq!(language_iso(alias), "ca");
            let settings = settings_from_text(Some(&format!("language={alias}\n")));
            assert_eq!(settings["language"], "CAT");
            let saved = settings_to_text(&settings, None);
            assert_eq!(settings_from_text(Some(&saved))["language"], "CAT");
        }
    }

    #[test]
    fn mirror_rendering_can_be_disabled() {
        let v = settings_from_text(Some("mirror_size=0\n"));
        assert_eq!(v["mirror_size"], 0);
        let text = settings_to_text(&v, None);
        assert!(text.lines().any(|l| l == "mirror_size=0"), "{text}");
    }

    #[test]
    fn mirror_refresh_survives_the_launcher() {
        assert_eq!(settings_from_text(None)["mirror_refresh"], "full");
        for mode in ["off", "eco", "full"] {
            let v = settings_from_text(Some(&format!("mirror_refresh={mode}\n")));
            assert_eq!(v["mirror_refresh"], mode);
            let text = settings_to_text(&v, None);
            assert!(
                text.lines().any(|l| l == format!("mirror_refresh={mode}")),
                "{text}"
            );
        }
    }

    #[test]
    fn sixteen_x_anisotropy_survives_the_launcher() {
        let v = settings_from_text(Some("anisotropy=16\n"));
        assert_eq!(v["anisotropy"], 16);
        let text = settings_to_text(&v, None);
        assert!(text.lines().any(|l| l == "anisotropy=16"), "{text}");
        assert_eq!(
            settings_from_text(Some("anisotropy=32\n"))["anisotropy"],
            16
        );
    }

    #[test]
    fn update_settings_are_gone_and_old_ones_do_nothing() {
        // in-app updating is disabled: no update_* key is offered, read or written
        let d = settings_from_text(None);
        assert!(
            d.get("update_check").is_none()
                && d.get("update_auto").is_none()
                && d.get("update_notify").is_none()
        );
        let v = settings_from_text(Some("update_check=1\nupdate_auto=1\nupdate_notify=1\n"));
        assert!(
            v.get("update_auto").is_none(),
            "an old update_auto must not turn into a setting"
        );
        let text = settings_to_text(&v, None);
        assert!(!text.contains("update_"), "{text}");
    }

    #[test]
    fn vr_settings_round_trip() {
        let mut settings = settings_from_text(None);
        settings["vr"] = json!(true);
        settings["vr_scale"] = json!(0.8);
        settings["vr_head_smoothing_ms"] = json!(10);
        settings["vr_mirror_rate"] = json!(0);
        settings["vr_desktop_mirror"] = json!(false);
        let saved = settings_to_text(&settings, None);
        let loaded = settings_from_text(Some(&saved));
        for key in [
            "vr",
            "vr_scale",
            "vr_head_smoothing_ms",
            "vr_mirror_rate",
            "vr_desktop_mirror",
        ] {
            assert_eq!(loaded[key], settings[key], "{key} was not saved");
        }
    }

    #[test]
    fn triple_screen_settings_survive_launcher_save() {
        let input = "triple_screen=1\ntriple_span=0\ntriple_width_mm=620\ntriple_distance_mm=700\ntriple_bezel_mm=18\ntriple_left_angle_deg=50\ntriple_right_angle_deg=40\ntriple_eye_height_mm=60\n";
        let values = settings_from_text(Some(input));
        let loaded = settings_from_text(Some(&settings_to_text(&values, Some(input))));
        for key in [
            "triple_screen",
            "triple_span",
            "triple_width_mm",
            "triple_distance_mm",
            "triple_bezel_mm",
            "triple_left_angle_deg",
            "triple_right_angle_deg",
            "triple_eye_height_mm",
        ] {
            assert_eq!(loaded[key], values[key], "{key}");
        }
        let invalid = settings_from_text(Some(
            "triple_width_mm=NaN\ntriple_distance_mm=inf\ntriple_bezel_mm=-20\n",
        ));
        assert_eq!(invalid["triple_width_mm"], 600.0);
        assert_eq!(invalid["triple_distance_mm"], 650.0);
        assert_eq!(invalid["triple_bezel_mm"], 0.0);
        assert_eq!(values["triple_hud_center"], true);
        let values = settings_from_text(Some(
            "triple_screen=1\ntriple_hud_center=0\ntriple_fov_deg=75\nfov=50\n",
        ));
        let loaded = settings_from_text(Some(&settings_to_text(&values, None)));
        assert_eq!(loaded["triple_hud_center"], false);
        assert_eq!(loaded["triple_fov_deg"], 75.0);
        assert_eq!(loaded["fov"], 50.0);
    }

    #[test]
    fn steering_view_settings_survive_the_launcher() {
        let values = settings_from_text(Some(
            "steer_look=1\nsteer_look_angle=45\nsteer_look_response=0.5\n",
        ));
        let saved = settings_to_text(
            &values,
            Some("steer_look_angle=10\nsteer_look_response=0.1\n"),
        );
        let loaded = settings_from_text(Some(&saved));
        assert_eq!(loaded["steer_look"], json!(true));
        assert_eq!(loaded["steer_look_angle"], json!(45.0));
        assert_eq!(loaded["steer_look_response"], json!(0.5));
        assert_eq!(
            saved
                .lines()
                .filter(|l| l.starts_with("steer_look_angle="))
                .count(),
            1
        );
        let invalid = settings_from_text(Some("steer_look_angle=NaN\nsteer_look_response=NaN\n"));
        assert_eq!(invalid["steer_look_angle"], json!(30.0));
        assert_eq!(invalid["steer_look_response"], json!(0.25));
    }

    #[test]
    fn high_vr_mirror_rates_survive_launcher_settings() {
        for rate in [-1, 0, 16, 60, 120, 240, 360] {
            let mut settings = settings_from_text(None);
            // Select controls store their values as strings.
            settings["vr_mirror_rate"] = json!(rate.to_string());
            let saved = settings_to_text(&settings, None);
            let loaded = settings_from_text(Some(&saved));
            assert_eq!(loaded["vr_mirror_rate"], json!(rate));
        }
        assert_eq!(
            settings_from_text(Some("vr_mirror_rate=NaN\n"))["vr_mirror_rate"],
            json!(16)
        );
        assert_eq!(
            settings_from_text(Some("vr_mirror_rate=999\n"))["vr_mirror_rate"],
            json!(360)
        );
    }

    /// The interface size: 100% without a file, kept as set, and a hand-written value out
    /// of range brought back into it.
    #[test]
    fn interface_size_round_trip() {
        assert_eq!(settings_from_text(None)["ui_scale"], json!(1.0));
        let mut v = settings_from_text(None);
        v["ui_scale"] = json!(1.5);
        let text = settings_to_text(&v, None);
        assert!(text.lines().any(|l| l == "ui_scale=1.5"), "{text}");
        assert_eq!(settings_from_text(Some(&text))["ui_scale"], json!(1.5));
        v["chat_size"] = json!(2.2);
        let text = settings_to_text(&v, None);
        assert_eq!(
            text.lines()
                .filter(|l| l.starts_with("chat_size="))
                .collect::<Vec<_>>(),
            ["chat_size=2.2"],
            "{text}"
        );
        assert_eq!(settings_from_text(Some(&text))["chat_size"], json!(2.2));
        assert_eq!(
            settings_from_text(Some("ui_scale=9\n"))["ui_scale"],
            json!(2.0)
        );
        assert_eq!(
            settings_from_text(Some("ui_scale=0.1\n"))["ui_scale"],
            json!(0.5)
        );
        assert_eq!(
            settings_from_text(Some("ui_scale=big\n"))["ui_scale"],
            json!(1.0)
        );
        // (growing with the window: on unless switched off, and kept)
        assert_eq!(settings_from_text(None)["ui_scale_window"], json!(true));
        let off = settings_from_text(Some("ui_scale_window=0\n"));
        assert_eq!(off["ui_scale_window"], json!(false));
        assert!(settings_to_text(&off, None)
            .lines()
            .any(|l| l == "ui_scale_window=0"));
        // (the notes in the corner: on unless switched off, and kept)
        assert_eq!(settings_from_text(None)["notes"], json!(true));
        assert!(
            settings_to_text(&settings_from_text(Some("notes=0\n")), None)
                .lines()
                .any(|l| l == "notes=0")
        );
        // (the game's information bar: off unless the game left it on, and kept, #1164)
        assert_eq!(settings_from_text(None)["info_bar"], json!(false));
        let on = settings_from_text(Some("info_bar=1\n"));
        assert_eq!(on["info_bar"], json!(true));
        assert!(settings_to_text(&on, None)
            .lines()
            .any(|l| l == "info_bar=1"));
        // (the accent colour: amber unless chosen, any case read, anything else amber)
        assert_eq!(settings_from_text(None)["ui_accent"], json!("Amber"));
        let blue = settings_from_text(Some("ui_accent=blue\n"));
        assert_eq!(blue["ui_accent"], json!("Blue"));
        assert!(settings_to_text(&blue, None)
            .lines()
            .any(|l| l == "ui_accent=Blue"));
        let odd = settings_from_text(Some("ui_accent=magenta\n"));
        assert_eq!(odd["ui_accent"], json!("Amber"));
        // (the corners: rounded unless square is chosen)
        assert_eq!(settings_from_text(None)["ui_corners"], json!("rounded"));
        let sq = settings_from_text(Some("ui_corners=Square\n"));
        assert_eq!(sq["ui_corners"], json!("square"));
        assert!(settings_to_text(&sq, None)
            .lines()
            .any(|l| l == "ui_corners=square"));
        // (the layout: a top bar on the scene unless chosen, the dimming kept within bounds)
        let d = settings_from_text(None);
        assert_eq!(
            (&d["ui_nav"], &d["ui_background"], &d["ui_dimming"]),
            (&json!("top"), &json!("scene"), &json!(62))
        );
        // (a choice already saved is kept)
        let kept = settings_from_text(Some("ui_nav=sidebar\nui_background=plain\n"));
        assert_eq!(
            (&kept["ui_nav"], &kept["ui_background"]),
            (&json!("sidebar"), &json!("plain"))
        );
        let top = settings_from_text(Some("ui_nav=Sidebar\nui_background=PLAIN\nui_dimming=75\n"));
        let text = settings_to_text(&top, None);
        for l in ["ui_nav=sidebar", "ui_background=plain", "ui_dimming=75"] {
            assert!(text.lines().any(|x| x == l), "{l}");
        }
        let odd = settings_from_text(Some("ui_nav=left\nui_background=red\nui_dimming=5\n"));
        assert_eq!(
            (&odd["ui_nav"], &odd["ui_background"], &odd["ui_dimming"]),
            (&json!("top"), &json!("scene"), &json!(30))
        );
        // (a hand-written dimming with decimals is still read)
        assert_eq!(
            settings_from_text(Some("ui_dimming=75.0\n"))["ui_dimming"],
            json!(75)
        );
        // (the minutes between automatic saves: five unless set, 0 for off, and kept)
        assert_eq!(settings_from_text(None)["autosave_minutes"], json!(5));
        let off = settings_from_text(Some("autosave_minutes=0\n"));
        assert_eq!(off["autosave_minutes"], json!(0));
        assert!(settings_to_text(&off, None)
            .lines()
            .any(|l| l == "autosave_minutes=0"));
    }

    /// The opacity is the whole interface's now: a file of an older build, where it was the
    /// navigator's, keeps its value under the new name, written once.
    #[test]
    fn the_navigators_opacity_becomes_the_interfaces() {
        let old = "navigator_opacity=0.5\n";
        let v = settings_from_text(Some(old));
        assert_eq!(v["ui_opacity"], json!(0.5));
        let text = settings_to_text(&v, Some(old));
        assert!(text.lines().any(|l| l == "ui_opacity=0.5"), "{text}");
        assert!(!text.contains("navigator_opacity"), "{text}");
    }

    #[test]
    fn the_wheels_tremble_settings_round_trip() {
        let mut settings = settings_from_text(None);
        assert_eq!(
            (
                settings["ff_road_vib"].clone(),
                settings["ff_engine_vib"].clone(),
                settings["ff_fade"].clone()
            ),
            (json!(1.0), json!(1.0), json!(0.28))
        );
        settings["ff_road_vib"] = json!(1.5);
        settings["ff_engine_vib"] = json!(0.0);
        settings["ff_fade"] = json!(0.5);
        let saved = settings_to_text(&settings, None);
        let loaded = settings_from_text(Some(&saved));
        for key in ["ff_road_vib", "ff_engine_vib", "ff_fade"] {
            assert_eq!(loaded[key], settings[key], "{key} was not saved");
        }
        // the launcher's own line, and a value past what a wheel can be set to
        assert_eq!(
            settings_from_text(Some("ff_road_vib=1.5\n"))["ff_road_vib"],
            1.5
        );
        assert_eq!(
            settings_from_text(Some("ff_road_vib=9\n"))["ff_road_vib"],
            4.0
        );
        assert_eq!(settings_from_text(Some("ff_fade=12\n"))["ff_fade"], 1.5);
    }

    #[test]
    fn settings_keep_what_the_page_does_not_manage() {
        // the user's file: a key of a newer game, a hand-written one, and the game's other
        // spellings of keys the page writes
        let old = "# mine\nversion=2\nmsaa=1\nview_distance=1500\nlang=de\ntexmemlimit=401.0\nfuture_switch=7\nOMSI_Thing = on\nfractal=0\n";
        let v = settings_from_text(Some(old));
        assert_eq!(v["msaa"], 1);
        assert_eq!(v["view_distance"], "1500");
        assert_eq!(v["language"], "DEU");
        assert_eq!(v["texture_memory"], 401);
        assert_eq!(v["texture_compression"], true);
        assert_eq!(v["detail_textures"], false);
        // the page changes a few things (its selects give strings) and saves
        let mut page = v.clone();
        page["view_distance"] = json!("2000");
        page["language"] = json!("FRA");
        page["texture_memory"] = json!("3000");
        page["texture_compression"] = json!(false);
        page["texture_memory_auto"] = json!(2000);
        let text = settings_to_text(&page, Some(old));
        for line in [
            "view_distance=2000",
            "language=FRA",
            "texture_memory=3000",
            "texture_compression=0",
            "detail_textures=0",
            "future_switch=7",
            "OMSI_Thing = on",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} missing in\n{text}");
        }
        // the old spellings would override what was just written: gone, and nothing twice
        for gone in [
            "lang=",
            "texmemlimit=",
            "fractal=",
            "texture_memory_auto",
            "view_distance=1500",
        ] {
            assert!(!text.contains(gone), "{gone} kept in\n{text}");
        }
        let keys: Vec<&str> = text
            .lines()
            .filter_map(|l| l.split_once('='))
            .map(|(k, _)| k.trim())
            .collect();
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(keys.len(), unique.len(), "a key written twice:\n{text}");
        // and it reads back as saved
        let back = settings_from_text(Some(&text));
        assert_eq!(back["view_distance"], "2000");
        assert_eq!(back["language"], "FRA");
        assert_eq!(back["texture_memory"], 3000);
        assert_eq!(back["texture_compression"], false);
    }

    /// The lines follow the date as the game's do: Spandau's 1991 timetable change takes
    /// "5 & 5N" off and brings "130 & N30"; without a date it is the game's default day.
    #[test]
    fn lines_follow_the_chrono_date() {
        let root = std::env::var_os("OMSI_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("../../../OMSI 2 Original"));
        let map = root.join("maps/Berlin-Spandau");
        if !map.join("TTData").is_dir() {
            eprintln!("skipped: no {}", map.display());
            return;
        }
        let names = |date: &str| {
            lines_on(&map, date)
                .unwrap()
                .into_iter()
                .map(|l| l.name)
                .collect::<Vec<_>>()
        };
        let (then, now) = (names(""), names("2026-09-17"));
        assert_eq!(then, names(DEFAULT_DATE));
        assert!(
            then.iter().any(|l| l == "5 & 5N") && !then.iter().any(|l| l == "130 & N30"),
            "{then:?}"
        );
        assert!(
            !now.iter().any(|l| l == "5 & 5N") && now.iter().any(|l| l == "130 & N30"),
            "{now:?}"
        );
        assert!(
            names("1991-06-01").iter().any(|l| l == "5 & 5N")
                && !names("1991-06-02").iter().any(|l| l == "5 & 5N")
        );
        assert!(lines_on(&map, "someday").is_err());
    }

    #[test]
    fn navigator_surface_switches_survive_launcher_save() {
        let v = settings_from_text(None);
        assert_eq!(
            (v["nav_surface"].clone(), v["nav_light"].clone()),
            (json!(true), json!(false))
        );
        let mut changed = settings_from_text(Some("nav_surface=0\nnav_light=1\n"));
        assert_eq!(
            (changed["nav_surface"].clone(), changed["nav_light"].clone()),
            (json!(false), json!(true))
        );
        changed["nav_surface"] = json!(true);
        let text = settings_to_text(&changed, None);
        assert_eq!(text.matches("nav_surface=").count(), 1);
        let back = settings_from_text(Some(&text));
        assert_eq!(
            (back["nav_surface"].clone(), back["nav_light"].clone()),
            (json!(true), json!(true))
        );
    }

    #[test]
    fn outside_fov_survives_launcher_save_and_rejects_nonfinite_values() {
        assert_eq!(settings_from_text(None)["outside_fov"], json!(0.0));
        let v = settings_from_text(Some("outside_fov=48\nfov=72\n"));
        let saved = settings_from_text(Some(&settings_to_text(&v, None)));
        assert_eq!(saved["outside_fov"], json!(48.0));
        assert_eq!(saved["fov"], json!(72.0));
        let mut changed = v.clone();
        changed["outside_fov"] = json!(80.0);
        let updated = settings_to_text(
            &changed,
            Some("outside_fov=48\nfov=72\nunknown_camera_key=keep\n"),
        );
        assert_eq!(
            settings_from_text(Some(&updated))["outside_fov"],
            json!(80.0)
        );
        assert_eq!(updated.matches("outside_fov=").count(), 1);
        assert!(updated.contains("unknown_camera_key=keep"));
        for invalid in ["NaN", "inf", "-1", "15", "garbage"] {
            assert_eq!(
                settings_from_text(Some(&format!("outside_fov={invalid}\n")))["outside_fov"],
                json!(0.0)
            );
        }
        assert_eq!(
            settings_from_text(Some("outside_fov=200\n"))["outside_fov"],
            json!(120.0)
        );
    }

    #[test]
    fn settings_defaults_and_automatic_values() {
        let v = settings_from_text(None);
        assert_eq!(v["view_distance"], "auto");
        assert_eq!(v["language"], "ENG");
        assert_eq!(v["texture_memory"], 0);
        let text = settings_to_text(&v, None);
        for line in [
            "view_distance=auto",
            "language=ENG",
            "texture_memory=0",
            "texture_compression=1",
            "render_scale=auto",
        ] {
            assert!(text.lines().any(|l| l == line), "{line} missing in\n{text}");
        }
        // nonsense from a hand-edited file falls back to the defaults
        let v = settings_from_text(Some(
            "view_distance=far\nview_distance=-5\nlanguage=Klingon\ntexture_memory=lots\n",
        ));
        assert_eq!(
            (
                v["view_distance"].as_str(),
                v["language"].as_str(),
                v["texture_memory"].as_i64()
            ),
            (Some("auto"), Some("ENG"), Some(0))
        );
        // a number from a script instead of the select's string
        let text = settings_to_text(
            &json!({ "view_distance": 900, "texture_memory": 1500.0 }),
            None,
        );
        assert!(
            text.contains("\nview_distance=900\n") && text.contains("\ntexture_memory=1500\n"),
            "{text}"
        );
        #[cfg(unix)]
        assert!(
            physical_memory().unwrap_or(0) > 256_000_000,
            "the machine's memory is read"
        );
    }
}

/// The machine's local date and time: (year, month, day, hour, minute).
#[cfg(unix)]
pub fn local_now() -> Option<(i32, i32, i32, i32, i32)> {
    // SAFETY: time and localtime_r only write the struct handed to them
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return None;
        }
        Some((
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
        ))
    }
}

#[cfg(windows)]
pub fn local_now() -> Option<(i32, i32, i32, i32, i32)> {
    // SAFETY: GetLocalTime only fills the struct handed to it
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Some((
        t.wYear as i32,
        t.wMonth as i32,
        t.wDay as i32,
        t.wHour as i32,
        t.wMinute as i32,
    ))
}

#[cfg(not(any(unix, windows)))]
pub fn local_now() -> Option<(i32, i32, i32, i32, i32)> {
    None
}

#[cfg(test)]
mod omsi_options_tests {
    #[test]
    fn the_originals_options_are_read() {
        let root = std::path::Path::new("../../../OMSI 2 Original");
        let Some(o) = super::omsi_options(root) else {
            return;
        };
        assert_eq!(
            o.last_map.as_deref(),
            Some("maps/Berlin-Spandau/global.cfg")
        );
        assert_eq!(o.last_driver.as_deref(), Some("OMSI-Fan"));
        assert_eq!(o.settings["max_fps"], 30);
        assert_eq!(o.settings["mirror_size"], 512);
        assert_eq!(o.settings["language"], "ENG");
        assert_eq!(o.settings["head_movement"], true);
        assert_eq!(o.settings["collision_vehicles"], false);
    }

    #[test]
    fn the_real_time_reflections_are_read_as_omsi_writes_them() {
        let root = std::env::temp_dir().join(format!("omsi-realrefl-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        for (word, mode) in [("none", "off"), ("economy", "eco"), ("full", "full")] {
            std::fs::write(root.join("options.cfg"), format!("[performance_realreflexions]\r\n{word}\r\n\r\n[performance_reflTexSize]\r\n9\r\n")).unwrap();
            let o = super::omsi_options(&root).unwrap();
            assert_eq!(o.settings["mirror_refresh"], mode, "{word}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ticket_selling_is_read_as_boarding() {
        let root = std::env::temp_dir().join(format!("omsi-ticketsell-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        // (0 no ticket sales, 1 and 2 the driver sells them, with or without hints)
        for (n, boarding) in [(0, "walk"), (1, "pay"), (2, "pay")] {
            std::fs::write(
                root.join("options.cfg"),
                format!("[ticketselling]\r\n{n}\r\n"),
            )
            .unwrap();
            let o = super::omsi_options(&root).unwrap();
            assert_eq!(o.settings["boarding"], boarding, "{n}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod right_stick_look_tests {
    #[test]
    fn launcher_saves_the_switch_as_a_boolean_without_duplicate_keys() {
        assert_eq!(
            super::settings_from_text(None)["right_stick_look"],
            serde_json::json!(true)
        );
        for enabled in [false, true] {
            let mut settings = super::settings_from_text(None);
            settings["right_stick_look"] = serde_json::json!(enabled);
            let saved = super::settings_to_text(&settings, Some("right_stick_look=1\n"));
            assert_eq!(
                saved
                    .lines()
                    .filter(|line| line.starts_with("right_stick_look="))
                    .count(),
                1
            );
            assert_eq!(
                super::settings_from_text(Some(&saved))["right_stick_look"],
                serde_json::json!(enabled)
            );
        }
    }
}

#[cfg(test)]
mod info_bar_tests {
    use super::*;

    #[test]
    fn the_information_bar_keys_round_trip_and_fall_back() {
        let v = settings_from_text(None);
        assert_eq!(v["info_bar_mode"], json!("full"));
        assert_eq!(v["info_bar_pos"], json!("top"));
        assert_eq!(v["info_bar_fps"], json!(false));
        assert_eq!(v["info_item_pax"], json!(true));
        let v = settings_from_text(Some(
            "info_bar_mode=compact\ninfo_bar_pos=bottom\ninfo_bar_fps=1\n",
        ));
        assert_eq!(v["info_bar_mode"], json!("compact"));
        assert_eq!(v["info_bar_pos"], json!("bottom"));
        assert_eq!(v["info_bar_fps"], json!(true));
        let text = settings_to_text(&v, None);
        assert!(text.lines().any(|l| l == "info_bar_mode=compact"));
        assert!(text.lines().any(|l| l == "info_bar_pos=bottom"));
        assert!(text.lines().any(|l| l == "info_bar_fps=1"));
        let v = settings_from_text(Some(
            "info_bar_mode=twotier\ninfo_bar_collapsed=1\ninfo_bar_labels=0\ninfo_bar_lowfuel=1\n",
        ));
        assert_eq!(v["info_bar_mode"], json!("twotier"));
        assert_eq!(v["info_bar_collapsed"], json!(true));
        assert_eq!(v["info_bar_labels"], json!(false));
        assert_eq!(v["info_bar_lowfuel"], json!(true));
        let text = settings_to_text(&v, None);
        assert!(text.lines().any(|l| l == "info_bar_labels=0"));
        assert!(text.lines().any(|l| l == "info_bar_lowfuel=1"));
        let v = settings_from_text(Some("info_bar_mode=split\n"));
        assert_eq!(v["info_bar_mode"], json!("split"));
        assert_eq!(v["info_bar_labels"], json!(true));
        let v = settings_from_text(Some("info_bar_mode=sideways\ninfo_bar_pos=left\n"));
        assert_eq!(v["info_bar_mode"], json!("full"));
        assert_eq!(v["info_bar_pos"], json!("top"));
    }
}

#[cfg(test)]
mod nav_orientation_tests {
    use super::*;

    /// The city map's orientation is kept by the launcher's save: read, changed and written back.
    #[test]
    fn the_city_map_orientation_survives_a_save() {
        let v = settings_from_text(None);
        assert_eq!(v["nav_orientation"], json!("map"));
        let mut v = settings_from_text(Some("nav_orientation=heading\n"));
        assert_eq!(v["nav_orientation"], json!("heading"));
        v["nav_orientation"] = json!("north");
        let text = settings_to_text(&v, Some("nav_orientation=heading\n"));
        assert_eq!(text.matches("nav_orientation=").count(), 1);
        assert_eq!(
            settings_from_text(Some(&text))["nav_orientation"],
            json!("north")
        );
        assert_eq!(
            settings_from_text(Some("nav_orientation=sideways\n"))["nav_orientation"],
            json!("map")
        );
        // (and the terrain contours switch with it)
        let mut v = settings_from_text(Some("nav_contours=1\n"));
        assert_eq!(v["nav_contours"], json!(true));
        v["nav_contours"] = json!(false);
        assert_eq!(
            settings_from_text(Some(&settings_to_text(&v, Some("nav_contours=1\n"))))
                ["nav_contours"],
            json!(false)
        );
    }
}

fn hof_group_json(g: &omsi_vehicle::hof_check::Group) -> Value {
    json!({
        "file": g.file_name,
        "key": g.key,
        "bytes": g.bytes,
        "largest_list": g.inflation.largest,
        "entries": g.inflation.total_entries,
        "repaired_bytes": g.repaired.map(|r| r.0),
        "repaired_entries": g.repaired.map(|r| r.1),
        "repairable": g.repaired.is_some(),
        "paths": g.paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
    })
}

fn hof_check(name: &str) -> Result<Value> {
    let root = PathBuf::from(load_config().root);
    if !is_omsi_root(&root) {
        return Err(anyhow!("no OMSI folder is configured"));
    }
    let only = (!name.trim().is_empty()).then(|| name.trim());
    let groups = omsi_vehicle::hof_check::scan_install(&root, only);
    Ok(
        json!({ "root": root.display().to_string(), "groups": groups.iter().map(hof_group_json).collect::<Vec<_>>() }),
    )
}

fn hof_fix(a: &Value) -> Result<Value> {
    if a.get("confirm").and_then(|v| v.as_bool()) != Some(true) {
        return Err(anyhow!(
            "hof_fix writes files: pass \"confirm\": true after the user agreed"
        ));
    }
    let key = a
        .get("key")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| anyhow!("missing \"key\" (from hof_check)"))?;
    let root = PathBuf::from(load_config().root);
    if !is_omsi_root(&root) {
        return Err(anyhow!("no OMSI folder is configured"));
    }
    let name = a
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|n| !n.trim().is_empty());
    let group = omsi_vehicle::hof_check::scan_install(&root, name)
        .into_iter()
        .find(|g| g.key == key)
        .ok_or_else(|| anyhow!("that file is no longer found as it was checked"))?;
    let results: Vec<Value> = group
        .paths
        .iter()
        .map(|p| {
            use omsi_vehicle::hof_check::FileResult as R;
            let (status, detail) = match omsi_vehicle::hof_check::fix_file(p, Some(key)) {
                R::Fixed {
                    backup,
                    bytes_before,
                    bytes_after,
                } => (
                    "fixed",
                    format!(
                        "{bytes_before} -> {bytes_after} bytes, backup {}",
                        backup.display()
                    ),
                ),
                R::Skipped(why) => ("skipped", why),
                R::Failed(why) => ("failed", why),
            };
            json!({ "path": p.display().to_string(), "status": status, "detail": detail })
        })
        .collect();
    Ok(json!({ "file": group.file_name, "results": results }))
}

#[cfg(test)]
mod content_choice_tests {
    use super::*;

    fn base(name: &str) -> PathBuf {
        let b = std::env::temp_dir().join(format!("depot-choice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&b);
        std::fs::create_dir_all(&b).unwrap();
        b
    }

    /// An OMSI 2 installation as far as the check goes: its program.
    fn install(at: &Path) {
        std::fs::create_dir_all(at.join("Vehicles")).unwrap();
        std::fs::write(at.join("Omsi.exe"), b"x").unwrap();
    }

    #[test]
    fn the_content_folder_is_never_in_an_omsi_installation() {
        let b = base("rules");
        let omsi = b.join("OMSI 2");
        install(&omsi);
        let root = omsi.as_path();
        // the folder itself, a folder in it (made or not), one in its Vehicles
        assert!(content_choice_problem(&omsi, root).is_some());
        assert!(content_choice_problem(&omsi.join("depot"), root).is_some());
        assert!(content_choice_problem(&omsi.join("Vehicles").join("mods"), root).is_some());
        // with no OMSI 2 folder set: the installation is still seen
        assert!(content_choice_problem(&omsi, Path::new("")).is_some());
        assert!(content_choice_problem(&omsi.join("Vehicles"), Path::new("")).is_some());
        // a relative path
        assert!(content_choice_problem(Path::new("content"), root).is_some());
        // a folder of its own beside it
        assert!(content_choice_problem(&b.join("Depot content"), root).is_none());
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn a_choice_gone_bad_is_left_aside_when_read() {
        let b = base("read");
        let omsi = b.join("OMSI 2");
        install(&omsi);
        let root = omsi.to_string_lossy().to_string();
        assert_eq!(
            usable_choice(&omsi.join("Vehicles").to_string_lossy(), &root),
            None
        );
        assert_eq!(usable_choice("relative/content", &root), None);
        let own = b.join("content");
        assert_eq!(
            usable_choice(&own.to_string_lossy(), &root),
            Some(own.clone())
        );
        assert!(own.is_dir());
        let _ = std::fs::remove_dir_all(&b);
    }
}

#[cfg(test)]
mod original_keys_tests {
    use super::*;
    use omsi_content::input::{KeyBinding, KeyboardCfg};

    /// The original OMSI 2's controls file is read as it is: an action only the Depot knows
    /// (its gear keys, the chat, VR) is not taken for one of the original's.
    #[test]
    fn the_originals_keys_are_only_its_files() {
        let dir = std::env::temp_dir().join(format!("depot-orig-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("keyboard.cfg");
        let b = |a: &str, s: i32| KeyBinding {
            action: a.into(),
            scan_code: s,
            modifier: 0,
        };
        KeyboardCfg {
            vehicles: vec![b("horn", 35)],
            game: vec![b("sim_pause", 25)],
        }
        .save(&path)
        .unwrap();
        let v = keys_as_they_are(&path).unwrap();
        let actions: Vec<&str> = ["vehicles", "game"]
            .iter()
            .flat_map(|k| {
                v[*k]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|b| b["action"].as_str().unwrap())
            })
            .collect();
        assert_eq!(actions, ["horn", "sim_pause"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A backup is named after the local date and time and holds what the file held.
    #[test]
    fn a_backup_sits_beside_the_file() {
        let dir = std::env::temp_dir().join(format!("depot-backup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("gamectrler.cfg");
        assert!(backup_beside(&file).unwrap().is_none());
        std::fs::write(&file, "[ctrl]\r\nWheel\r\n").unwrap();
        let to = backup_beside(&file).unwrap().unwrap();
        let name = to.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("gamectrler.cfg.backup-"), "{name}");
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "[ctrl]\r\nWheel\r\n");
        // a second one in the same minute: a name of its own, the first kept as it was
        std::fs::write(&file, "[ctrl]\r\nPedals\r\n").unwrap();
        let again = backup_beside(&file).unwrap().unwrap();
        assert_ne!(again, to);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "[ctrl]\r\nWheel\r\n");
        assert_eq!(
            std::fs::read_to_string(&again).unwrap(),
            "[ctrl]\r\nPedals\r\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod hof_sync_guard_tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("depot-guard-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_folder_under_the_content_folder_is_a_destination() {
        let (omsi, depot) = (tmp("plain-omsi"), tmp("plain-depot"));
        let (ro, dc) = (resolved(&omsi), resolved(&depot));
        let d = sync_destination(&depot, &dc, &ro, "Vehicles/Bus").unwrap();
        assert_eq!(d, depot.join("Vehicles/Bus"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_into_the_omsi_folder_is_refused() {
        let (omsi, depot) = (tmp("link-omsi"), tmp("link-depot"));
        std::fs::create_dir_all(omsi.join("Vehicles/Bus")).unwrap();
        std::fs::create_dir_all(depot.join("Vehicles")).unwrap();
        std::os::unix::fs::symlink(omsi.join("Vehicles/Bus"), depot.join("Vehicles/Bus")).unwrap();
        let (ro, dc) = (resolved(&omsi), resolved(&depot));
        assert!(sync_destination(&depot, &dc, &ro, "Vehicles/Bus").is_none());
    }

    #[test]
    fn the_depot_inside_the_omsi_folder_is_refused_whatever_the_case() {
        let omsi = tmp("inside-omsi");
        let depot = omsi.join("depot");
        std::fs::create_dir_all(&depot).unwrap();
        let (ro, dc) = (resolved(&omsi), resolved(&depot));
        assert!(within(&dc, &ro));
        assert!(sync_destination(&depot, &dc, &ro, "Vehicles/Bus").is_none());
        // (Windows spells the same folder in any case)
        let upper = PathBuf::from(ro.to_string_lossy().to_ascii_uppercase());
        if cfg!(windows) {
            assert!(within(&dc, &upper));
        }
    }
}
