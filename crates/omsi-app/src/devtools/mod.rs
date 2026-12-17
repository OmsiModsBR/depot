//! Developer mode: the game's own tools for people who make or test vehicles and maps, drawn
//! over the game's picture (docs/DEVELOPER_MODE.md).
//!
//! They exist only in a game started with `--dev`: `App::devtools` is `None` in every other
//! run, and every entry of this package starts by asking for it, so a game started without
//! the parameter does none of this package's work. Nothing else switches them on (no
//! setting, no `env.txt`, no variable), and nothing here is kept for the next run. They are
//! the same in every graphics mode: Vanilla's Direct3D 9 renderer draws them as it draws
//! the rest of the interface.
//!
//! In three parts: `domain/` holds the tools' state and what they show in a frame,
//! `interface/` what the game calls (`input`) and what the tools take from the rest of the
//! game (`output`), and `implementation/` the procedures.

pub(crate) mod domain;
pub(crate) mod implementation;
mod interface;

pub use interface::input::*;
