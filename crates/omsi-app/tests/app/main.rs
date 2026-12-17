//! The crate's unit tests, one module per module of `src/`, in one binary. What is internal
//! comes through `openomsi_game::testing` (the `test-support` feature).

mod about;
mod core;
mod crate_root;
mod describe;
mod devtools;
mod devtools_cargo;
mod devtools_file;
mod diagnostics;
mod env_file;
mod frame;
mod gameplay;
mod hud;
mod input;
mod launcher;
mod lights;
mod mapview;
mod output;
#[cfg(unix)]
mod radio;
mod screenshot_name;
mod screenshot_save;
mod services;
mod settings;
mod showroom;
mod situation;
mod tr_fill;
mod tutorial;
mod ui;
mod weather;
mod world;
