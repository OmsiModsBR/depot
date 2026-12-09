//! Developer mode: it is on only in a run started with `--dev`, and a run without the
//! parameter has nothing of it.

use clap::{CommandFactory, Parser};
use glam::Vec2;
use openomsi_game::testing::core::cli::Args;
use openomsi_game::testing::core::startup::{bare, launcher_process, DEV_FLAG};
use openomsi_game::testing::devtools::{Availability, DevTools, BADGE};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

#[test]
fn the_parameter_alone_switches_the_mode_on() {
    assert!(!Args::parse_from(["depot"]).dev);
    assert!(!Args::parse_from(["depot", "--no-menu", "--map", "x"]).dev);
    assert!(Args::parse_from(["depot", DEV_FLAG]).dev);
    assert!(Args::parse_from(["depot", "--no-menu", DEV_FLAG]).dev);
}

/// The parameter is not advertised: `--help` does not list it.
#[test]
fn the_help_does_not_list_the_parameter() {
    let help = Args::command().render_long_help().to_string();
    assert!(!help.contains(DEV_FLAG), "{help}");
    assert!(!help.to_lowercase().contains("developer"), "{help}");
}

/// No environment variable stands for the parameter: `env.txt` and a variable another
/// program sets can not switch the mode on.
#[test]
fn no_environment_variable_stands_for_the_parameter() {
    for flag in omsi_cfg::flags::ALL {
        let name = flag.name.to_uppercase();
        assert!(
            name != "OMSI_DEV" && !name.contains("DEVELOPER") && !name.contains("DEV_MODE"),
            "{name}"
        );
    }
}

/// `depot --dev` is the launcher in developer mode, as `depot` is the launcher; with
/// anything else asked for, the parameter does not make the run the launcher's.
#[test]
fn the_parameter_alone_opens_the_launcher() {
    assert!(bare(&args(&["depot"])));
    assert!(bare(&args(&["depot", DEV_FLAG])));
    assert!(launcher_process(&args(&["depot", DEV_FLAG])));
    assert!(launcher_process(&args(&["depot", "--launcher", DEV_FLAG])));
    assert!(!bare(&args(&["depot", DEV_FLAG, "--no-menu"])));
    assert!(!launcher_process(&args(&["depot", DEV_FLAG, "--no-menu"])));
    assert!(!bare(&args(&["depot", "--menu"])));
}

#[test]
fn a_run_without_the_parameter_has_no_tools() {
    assert_eq!(Availability::of(false, false), Availability::Off);
    assert_eq!(Availability::of(false, true), Availability::Off);
    assert!(DevTools::for_run(Availability::Off).is_none());
}

/// Vanilla's Direct3D 9 renderer draws none of the tools: a run in developer mode has none
/// there.
#[test]
fn vanilla_has_no_tools_even_in_developer_mode() {
    assert_eq!(Availability::of(true, true), Availability::NotInVanilla);
    assert!(DevTools::for_run(Availability::NotInVanilla).is_none());
}

/// A run in developer mode says so in its picture.
#[test]
fn a_run_in_developer_mode_shows_the_badge() {
    assert_eq!(Availability::of(true, false), Availability::On);
    let tools = DevTools::for_run(Availability::On).unwrap();
    let frame = tools.frame();
    assert_eq!(frame.badge, BADGE);
    let mut ui = omsi_ui::widgets::Ui::new();
    ui.begin(Vec2::new(1280.0, 720.0), 1.0, 0.0);
    frame.draw(&mut ui, Vec2::new(1280.0, 720.0));
    let (_, verts, _) = ui.finish();
    assert!(!verts.is_empty());
}
