//! The day's count of One Call questions, kept on this PC (`~/.depot/real-world-usage.json`,
//! no key and no place in it) so a restart or the launcher's test button does not start the
//! day's count over.

use super::super::domain::budget::{day_of, Budget};
use std::path::PathBuf;
use std::sync::Mutex;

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
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        if std::fs::write(&tmp, t).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

/// What this program run counted itself: the floor of the count when the file cannot be read
/// or written (no data folder, a corrupt file), so the budget never fails open.
static OWN: Mutex<Budget> = Mutex::new(Budget { day: 0, count: 0 });
static LOCK: Mutex<()> = Mutex::new(());
/// The count shown to the player, read from the file at most every few seconds.
static SHOWN: Mutex<Option<(std::time::Instant, u32)>> = Mutex::new(None);

/// Count one One Call question; false (nothing counted) when today's budget is spent. The
/// launcher and the game each read and write the file, so a question asked by both at the very
/// same moment can be counted once; the budget's margin under the free 1,000 covers that.
pub(crate) fn spend() -> bool {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let day = today();
    let mut own = OWN.lock().unwrap_or_else(|e| e.into_inner());
    let mut b = load().on(day);
    b.count = b.count.max(own.on(day).count);
    let ok = b.spend(day);
    if ok {
        *own = b;
        drop(own);
        save(&b);
        *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    ok
}

/// The questions asked today.
pub fn calls_today() -> u32 {
    // (one lock at a time, so this cannot wait for `spend`, which takes them in its own order)
    let cached = *SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, n)) = cached {
        if at.elapsed() < std::time::Duration::from_secs(3) {
            return n;
        }
    }
    let day = today();
    let own = OWN.lock().unwrap_or_else(|e| e.into_inner()).on(day).count;
    let n = load().on(day).count.max(own);
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), n));
    n
}
