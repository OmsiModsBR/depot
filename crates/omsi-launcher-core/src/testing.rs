//! What the tests in `tests/` reach of the crate's insides, built only with the
//! `test-support` feature (the crate's own dev-dependency turns it on; the launcher and the
//! game build without it).

pub mod instances {
    use std::path::{Path, PathBuf};

    /// `crate::instances::WINDOW_WAIT`.
    pub const WINDOW_WAIT: u64 = crate::instances::WINDOW_WAIT;

    /// `crate::instances::shown_file`.
    pub fn shown_file(dir: &Path, id: &str) -> Option<PathBuf> {
        crate::instances::shown_file(dir, id)
    }
}

pub mod realworld {
    /// `crate::realworld`'s reading of a place search's answer.
    pub fn parse_search(body: &str) -> Vec<crate::realworld::Hit> {
        crate::realworld::parse_search(body)
    }
}

pub mod duty {
    use std::path::Path;

    /// `crate::duty_args_for_root`: a duty's arguments for the game, with `root` as the OMSI
    /// folder.
    pub fn args_for_root(d: &crate::Duty, root: &Path) -> anyhow::Result<Vec<String>> {
        crate::duty_args_for_root(d, root)
    }
}
