//! What the real world keeps on this PC, in the Depot's own folder (`~/.depot`):
//!
//! - `openweather.key`: the player's OpenWeather key. A file of its own, never part of the
//!   settings, so a settings export, a preset or a diagnostics bundle never carries it. On
//!   Windows it is sealed for the Windows user (DPAPI); elsewhere the file is readable by its
//!   owner only.
//! - `real-world.json`: how often to ask, the default place, the places chosen for maps and
//!   each place's time zone (no weather is kept).

use super::super::domain::place::Place;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn dir() -> Option<PathBuf> {
    omsi_cfg::paths::data_dir()
}

fn key_path() -> Option<PathBuf> {
    dir().map(|d| d.join("openweather.key"))
}

/// How a key was found in what the player typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyFrom {
    /// The text was the key (spaces and quotes around it dropped).
    Typed,
    /// The text was a link (an OpenWeather address with `appid=`): the key was taken out of it.
    Link,
}

/// An OpenWeather key is 32 hexadecimal digits.
fn is_key(k: &str) -> bool {
    k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The key in what was typed or pasted: the key itself (spaces and quotes around it dropped),
/// or the value of `appid=` when a link was pasted. Anything else is no key: it is never
/// squeezed into one (a link with its symbols dropped is not a key, and would be refused as one).
fn read_key(typed: &str) -> Option<(String, KeyFrom)> {
    let t = typed.trim_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '\u{200b}'));
    if let Some(at) = t.to_ascii_lowercase().find("appid=") {
        let k: String = t[at + 6..]
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        return is_key(&k).then_some((k, KeyFrom::Link));
    }
    is_key(t).then(|| (t.to_string(), KeyFrom::Typed))
}

/// Keep the key on this PC, and say where in the text it was found. None when the text holds
/// no key or the key cannot be written.
pub fn save_key(typed: &str) -> Option<KeyFrom> {
    let ((k, from), Some(path)) = (read_key(typed)?, key_path()) else {
        return None;
    };
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let sealed = seal(k.as_bytes())?;
    let tmp = path.with_extension("key.tmp");
    let _ = std::fs::remove_file(&tmp);
    write_new_private(&tmp, &sealed).ok()?;
    owner_only(&tmp);
    std::fs::rename(&tmp, &path).ok()?;
    Some(from)
}

/// A new file only its owner can read from the start (no moment readable by others).
fn write_new_private(p: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(p)?.write_all(bytes)
}

/// The key, when one is kept and can be read.
pub fn load_key() -> Option<String> {
    let bytes = std::fs::read(key_path()?).ok()?;
    let plain = unseal(&bytes)?;
    read_key(&String::from_utf8(plain).ok()?).map(|(k, _)| k)
}

pub fn key_present() -> bool {
    key_path().is_some_and(|p| p.is_file())
}

pub fn forget_key() {
    if let Some(p) = key_path() {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(unix)]
fn owner_only(p: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn owner_only(_p: &std::path::Path) {}

#[cfg(windows)]
fn seal(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: the input blob points at `data`, alive for the call; the output is allocated by
    // the call, copied out and freed with LocalFree as its documentation asks
    unsafe {
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

#[cfg(windows)]
fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: as in `seal`
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
        Some(v)
    }
}

#[cfg(not(windows))]
fn seal(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

#[cfg(not(windows))]
fn unseal(data: &[u8]) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

/// `real-world.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RealWorldFile {
    /// Minutes between two questions while a session runs (5..30; 0 is the default, 10).
    pub interval_min: u32,
    /// Smooth transitions off: the forecast is not asked, a change goes only toward the
    /// newest reading (on is the default, so the field says off).
    pub smooth_off: bool,
    /// The place for maps that have none.
    pub default_place: Option<Place>,
    /// The place chosen for a map, by the map's folder name.
    pub map_places: BTreeMap<String, Place>,
    /// Each place's offset from UTC in seconds, by `Place::key` (the last one heard).
    pub offsets: BTreeMap<String, i32>,
}

impl RealWorldFile {
    fn path() -> Option<PathBuf> {
        dir().map(|d| d.join("real-world.json"))
    }

    pub fn load() -> RealWorldFile {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> bool {
        let Some(path) = Self::path() else {
            return false;
        };
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let Ok(text) = serde_json::to_string_pretty(self) else {
            return false;
        };
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, &path).is_ok()
    }

    /// Smooth transitions: the forecast is asked too, and a change goes toward it.
    pub fn smooth(&self) -> bool {
        !self.smooth_off
    }

    pub fn interval_s(&self) -> f64 {
        match self.interval_min {
            0 => 600.0,
            m => f64::from(m.clamp(5, 30)) * 60.0,
        }
    }

    /// The map's folder name (`maps/<folder>/global.cfg`), which a chosen place is kept under.
    pub fn map_key(map_file: &str) -> String {
        let p = map_file.replace('\\', "/");
        let parts: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
        let folder = match parts.iter().rposition(|s| s.eq_ignore_ascii_case("maps")) {
            Some(i) if i + 1 < parts.len() => parts[i + 1],
            _ => parts
                .len()
                .checked_sub(2)
                .map(|i| parts[i])
                .unwrap_or(p.as_str()),
        };
        folder.to_lowercase()
    }

    pub fn place_for_map(&self, map_file: &str) -> Option<&Place> {
        self.map_places.get(&Self::map_key(map_file))
    }

    pub fn offset_of(&self, p: &Place) -> Option<i32> {
        self.offsets.get(&p.key()).copied()
    }
}

/// The place a map's own files give (`timezone.txt`, `[location]`), if they give one: a map
/// without it is put at OMSI's default place for the sun, which is not where it is.
pub fn map_place(root: &str, map_file: &str) -> Option<Place> {
    let dir = std::path::Path::new(&map_file.replace('\\', "/"))
        .parent()
        .map(|d| d.to_string_lossy().to_string())?;
    let tz = omsi_cfg::resolve_path(std::path::Path::new(root), &format!("{dir}/timezone.txt"));
    let (lat, lon) = omsi_map::TimeZone::load(&tz).ok()?.lat_lon()?;
    let name = std::path::Path::new(&dir)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Place::new(&name, lat, lon)
}

/// The place a start on `map_file` follows: chosen for the start, saved for the map on this
/// PC, the map's own, the default place - the first there is - and where it came from.
pub fn start_place(
    root: &str,
    map_file: &str,
    session: Option<Place>,
) -> Option<(Place, super::super::domain::place::Origin)> {
    let file = RealWorldFile::load();
    super::super::domain::place::resolve(&super::super::domain::place::Candidates {
        session,
        saved_for_map: file.place_for_map(map_file).cloned(),
        map_files: map_place(root, map_file),
        default_place: file.default_place.clone(),
    })
}
