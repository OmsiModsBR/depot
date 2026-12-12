//! The day's count of One Call questions, kept on this PC (`~/.depot/real-world-usage.json`,
//! no key and no place in it) so a restart, another session or the launcher's test button
//! cannot start the day's count over.

use super::super::domain::budget::{day_of, Budget};
use std::path::PathBuf;

fn path() -> Option<PathBuf> {
    omsi_cfg::paths::data_dir().map(|d| d.join("real-world-usage.json"))
}

fn today() -> u64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    day_of(now)
}

fn load() -> Budget {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save(b: &Budget) {
    let Some(p) = path() else { return };
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(t) = serde_json::to_string(b) {
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, t).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

/// Count one One Call question; false (nothing counted) when today's budget is spent.
pub(crate) fn spend() -> bool {
    use std::sync::Mutex;
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = load();
    let ok = b.spend(today());
    if ok {
        save(&b);
    }
    ok
}

/// The questions asked today.
pub fn calls_today() -> u32 {
    load().on(today()).count
}
