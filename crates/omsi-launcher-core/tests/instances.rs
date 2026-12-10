//! The games the launcher started (`omsi_launcher_lib::instances`): the file with which a game
//! says that its window is on the screen, and how long the launcher waits for it.

use omsi_launcher_lib::instances::Instance;
use omsi_launcher_lib::testing::instances::{shown_file, WINDOW_WAIT};
use std::path::Path;

#[test]
fn the_shown_file_is_named_only_after_a_launcher_id() {
    let d = Path::new("inst");
    assert_eq!(
        shown_file(d, "1765286900-4242-0"),
        Some(d.join("1765286900-4242-0.shown"))
    );
    // (the id comes from the environment: nothing that could leave the folder)
    for bad in ["", "../x", "a/b", "1-2\\3", "1.2", "abc", &"1".repeat(65)] {
        assert_eq!(shown_file(d, bad), None, "{bad:?}");
    }
}

#[test]
fn the_launcher_leaves_when_the_window_is_there_or_after_the_wait() {
    let mut i = Instance {
        started: 1000,
        ..Default::default()
    };
    assert!(!i.launcher_may_leave(1000));
    assert!(!i.launcher_may_leave(1000 + WINDOW_WAIT - 1));
    // a game that never says so (an older one, a window that cannot open)
    assert!(i.launcher_may_leave(1000 + WINDOW_WAIT));
    // (a clock set back does not wait for ever, nor leave early)
    assert!(!i.launcher_may_leave(900));
    i.window_shown = true;
    assert!(i.launcher_may_leave(1000));
}

#[test]
fn the_shown_mark_is_not_written_into_the_registry_file() {
    let i = Instance {
        window_shown: true,
        ..Default::default()
    };
    let v = serde_json::to_value(&i).unwrap();
    assert!(v.get("window_shown").is_none());
}
