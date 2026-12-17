//! Developer mode: it is on only in a run started with `--dev`, and a run without the
//! parameter has nothing of it.

use clap::{CommandFactory, Parser};
use glam::Vec2;
use omsi_render::PassTotal;
use openomsi_game::testing::core::applog::profile_window;
use openomsi_game::testing::core::cli::Args;
use openomsi_game::testing::core::startup::{bare, launcher_process, DEV_FLAG};
use openomsi_game::testing::devtools::{
    ahead_m, world_lines, DutyReading, EventKind, EventLine, EventRow, LaneReading, LightReading,
    LightShowing, WorldReading, EVENTS_KEPT,
};
use openomsi_game::testing::devtools::{
    apply_to, command_text, parse_number, reload_scripts, types_of_files, Edit, EditTarget,
    Outcome, Pending, NUMBER_MAX,
};
use openomsi_game::testing::devtools::{
    badge_text, order_targets, passes, physics_lines, physics_snapshot, read_physics, read_vehicle,
    record_note_text, scenery_key, snapshot, status_text, title_text, value_text, Badge, BodyModel,
    CommandNote, DevEvent, DevFrame, DevTools, KeyAnswer, Kind, Layout, PhysicsReading, Reading,
    RecordAt, RecordNote, Recording, Sample, Status, Tab, Target, TargetInfo, Title, TyreReading,
    WheelReading, BADGE_W_MIN, FILTER_MAX, PHYSICS_EVERY_MS, RECENT_S,
};
use openomsi_game::testing::devtools::{
    const_rows, const_rows_shown, constfiles_of, ConstFileShown, ConstPage, ConstRow,
};
use openomsi_game::testing::devtools::{give_new_program, recompile_scenery};
use openomsi_game::testing::devtools::{
    gpu_times, mb, perf_lines, GpuTimes, MemoryReading, PerfMeter, PerfReading, PERF_STAGES_MOST,
};
use openomsi_game::testing::devtools::{read_setvars, setvar_reading, SetvarReading, SetvarRow};
use openomsi_game::testing::devtools::{read_sounds_again, vehicle_sound_files, SoundsReloaded};
use openomsi_game::testing::devtools::{system_rows, variable_rows, PINS_MOST};
use openomsi_game::testing::devtools::{History, GRAPHED_MOST, GRAPH_COLUMNS, HISTORY_S};
use openomsi_game::testing::devtools::{
    Marker, MarkerInput, MarkerKind, MarkerSettings, MarkerWatch, HARD_BRAKE_DEFAULT,
    HARD_BRAKE_MAX, HARD_BRAKE_MIN,
};
use openomsi_game::testing::script_test_vehicle;
use std::sync::Arc;
use winit::keyboard::KeyCode;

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
    assert!(DevTools::for_run(false).is_none());
}

/// The parameter alone decides: the tools are there in every graphics mode (the graphics
/// mode is no part of the question).
#[test]
fn the_parameter_gives_the_tools_in_every_graphics_mode() {
    assert!(DevTools::for_run(true).is_some());
}

/// A run in developer mode says so in its picture.
#[test]
fn a_run_in_developer_mode_shows_the_badge() {
    let tools = DevTools::for_run(true).unwrap();
    let frame = tools.frame(0.0);
    assert_eq!(frame.badge, BADGE);
    assert!(frame.panel.is_none());
    let mut ui = omsi_ui::widgets::Ui::new();
    ui.begin(SIZE, 1.0, 0.0);
    assert!(frame.draw(&mut ui, SIZE).is_empty());
    let (_, verts, _) = ui.finish();
    assert!(!verts.is_empty());
}

const SIZE: Vec2 = Vec2::new(1280.0, 720.0);
/// Where a page's body begins below the panel's inside top: its title and its pages' buttons.
const BODY_TOP: f32 = 92.0;

/// The badges of a run: plain, recorded, changed, and changed while recorded.
const BADGE: Badge = Badge {
    changed: false,
    recording: false,
};
const BADGE_RECORDING: Badge = Badge {
    changed: false,
    recording: true,
};
const BADGE_CHANGED: Badge = Badge {
    changed: true,
    recording: false,
};
const BADGE_CHANGED_RECORDING: Badge = Badge {
    changed: true,
    recording: true,
};

/// `[x0, y0, x1, y1]` as a rectangle.
fn rect(c: [f32; 4]) -> omsi_ui::Rect {
    omsi_ui::Rect::new(c[0], c[1], c[2] - c[0], c[3] - c[1])
}

/// Where the badge and the panel stand in a picture of `size` (clear of `clear`), the badge
/// at its narrowest, as the plain badge is drawn.
fn badge_rect(size: Vec2) -> omsi_ui::Rect {
    Layout::new(size).badge()
}
fn panel_rect(size: Vec2) -> omsi_ui::Rect {
    Layout::new(size).panel()
}
fn badge_rect_clear(size: Vec2, clear: Option<[f32; 4]>) -> omsi_ui::Rect {
    Layout::new(size).clear_of(clear.map(rect)).badge()
}
fn panel_rect_clear(size: Vec2, clear: Option<[f32; 4]>) -> omsi_ui::Rect {
    Layout::new(size).clear_of(clear.map(rect)).panel()
}

/// Whether the game takes `p` for the tools of `frame` in a picture of `size`, as its hit
/// test does: from the panel's state and the badge's width as drawn.
fn over(frame: &DevFrame, size: Vec2, p: Vec2) -> bool {
    let ui = omsi_ui::widgets::Ui::new();
    frame.layout(&ui, size).over(frame.panel.is_some(), p)
}

/// The triggers asked of `v` since its trace was last taken.
fn taken(v: &mut omsi_sim::VehicleInstance) -> Vec<omsi_sim::TriggerAsked> {
    let mut all = Vec::new();
    v.take_trigger_trace(&mut all);
    all
}

/// Triggers as a vehicle's trace gives them: name, and whether a block ran.
fn asked(list: &[(&str, bool)]) -> Vec<omsi_sim::TriggerAsked> {
    list.iter()
        .map(|(name, ran)| omsi_sim::TriggerAsked {
            name: name.to_string(),
            ran: *ran,
            ..Default::default()
        })
        .collect()
}

/// `list` with the trigger at `at` having run `macros` (name, depth), and `more` not kept.
fn with_macros(
    mut list: Vec<omsi_sim::TriggerAsked>,
    at: usize,
    macros: &[(&str, u8)],
    more: u32,
) -> Vec<omsi_sim::TriggerAsked> {
    list[at].macros = macros
        .iter()
        .map(|(name, depth)| omsi_sim::MacroCalled {
            name: Arc::from(*name),
            depth: *depth,
        })
        .collect();
    list[at].macros_more = more;
    list
}

/// No trigger, for a record (the type its macros would have).
fn no_triggers() -> Vec<(&'static str, Vec<&'static str>)> {
    Vec::new()
}

fn tools() -> DevTools {
    DevTools::for_run(true).unwrap()
}

/// Draw `frame` twice with the mouse at `at`: pressed, then released. What the click asked.
fn click(frame: &DevFrame, at: Vec2) -> Vec<DevEvent> {
    let mut ui = omsi_ui::widgets::Ui::new();
    ui.input.pressed = true;
    ui.input.down = true;
    ui.begin(SIZE, 1.0, 0.016);
    ui.input.mouse = at;
    let mut events = frame.draw(&mut ui, SIZE);
    ui.finish();
    ui.input.pressed = false;
    ui.input.released = true;
    ui.input.down = false;
    ui.begin(SIZE, 1.0, 0.016);
    ui.input.mouse = at;
    events.extend(frame.draw(&mut ui, SIZE));
    ui.finish();
    events
}

fn reading<'a>(
    program: usize,
    names: &'a [String],
    values: &'a [f32],
    str_names: &'a [String],
    str_values: &'a [String],
) -> Reading<'a> {
    Reading {
        program,
        names,
        values,
        str_names,
        str_values,
    }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn spot(block: u32, op: u32) -> omsi_script::Spot {
    omsi_script::Spot { block, op }
}

fn shared(list: &[&str]) -> Vec<Arc<str>> {
    list.iter().map(|s| Arc::from(*s)).collect()
}

#[test]
fn a_click_on_the_badge_opens_and_closes_the_panel() {
    let mut t = tools();
    let badge = badge_rect(SIZE).center();
    assert_eq!(click(&t.frame(0.0), badge), [DevEvent::TogglePanel]);
    t.apply(DevEvent::TogglePanel);
    assert!(t.panel);
    let frame = t.frame(0.0);
    assert!(frame.panel.is_some());
    // (the panel and the badge take the mouse; the rest of the picture is the game's)
    assert!(over(&frame, SIZE, panel_rect(SIZE).center()));
    assert!(over(&frame, SIZE, badge));
    assert!(!over(&frame, SIZE, Vec2::new(900.0, 400.0)));
    assert_eq!(click(&frame, badge), [DevEvent::TogglePanel]);
    t.apply(DevEvent::TogglePanel);
    assert!(!t.panel);
    assert!(!over(&t.frame(0.0), SIZE, panel_rect(SIZE).center()));
}

/// The badge and the panel never lie over the navigator: above it in the bottom left corner,
/// below it in the top left one, where they were when it stands elsewhere; and a click on
/// the moved badge still opens the panel.
#[test]
fn the_tools_stand_clear_of_the_navigator() {
    let apart = |a: omsi_ui::Rect, c: [f32; 4]| {
        a.right() <= c[0] || a.x >= c[2] || a.bottom() <= c[1] || a.y >= c[3]
    };
    let bottom_left = [10.0, SIZE.y - 300.0, 370.0, SIZE.y - 10.0];
    let top_left = [10.0, 70.0, 370.0, 330.0];
    let right = [SIZE.x - 370.0, SIZE.y - 300.0, SIZE.x - 10.0, SIZE.y - 10.0];
    for c in [bottom_left, top_left] {
        let badge = badge_rect_clear(SIZE, Some(c));
        let panel = panel_rect_clear(SIZE, Some(c));
        assert!(apart(badge, c), "{badge:?} over {c:?}");
        assert!(apart(panel, c), "{panel:?} over {c:?}");
        assert!(apart(
            panel,
            [badge.x, badge.y, badge.right(), badge.bottom()]
        ));
        assert!(panel.h > 160.0, "{panel:?} too short to show");
    }
    assert_eq!(badge_rect_clear(SIZE, Some(right)), badge_rect(SIZE));
    assert_eq!(panel_rect_clear(SIZE, Some(right)), panel_rect(SIZE));

    let mut t = tools();
    let mut frame = t.frame(0.0);
    frame.clear = Some(rect(bottom_left));
    let badge = badge_rect_clear(SIZE, Some(bottom_left)).center();
    assert_eq!(click(&frame, badge), [DevEvent::TogglePanel]);
    t.apply(DevEvent::TogglePanel);
    let mut frame = t.frame(0.0);
    frame.clear = Some(rect(bottom_left));
    assert!(over(
        &frame,
        SIZE,
        panel_rect_clear(SIZE, Some(bottom_left)).center()
    ));
    // (the navigator under the old place of the badge is the game's)
    assert!(!over(&frame, SIZE, badge_rect(SIZE).center()));
}

/// A tall navigator in a small picture (1280 x 720 at 1.5) leaves too little room above it:
/// the panel stands beside it instead, still clear of it and tall enough to be drawn. A
/// panel too small to be drawn anywhere takes no click.
#[test]
fn a_tall_navigator_puts_the_panel_beside_it() {
    let small = Vec2::new(853.0, 480.0);
    let nav = [10.0, 140.0, 370.0, 470.0];
    let panel = panel_rect_clear(small, Some(nav));
    assert!(panel.x >= nav[2], "{panel:?} over {nav:?}");
    assert!(
        panel.h >= 160.0 && panel.w >= 120.0,
        "{panel:?} too small to show"
    );
    assert!(panel.right() <= small.x && panel.bottom() <= small.y);
    // (a narrower navigator than the badge: the panel stands clear of the badge too)
    let narrow = [10.0, 223.0, 210.0, 470.0];
    let badge = badge_rect_clear(small, Some(narrow));
    let panel = panel_rect_clear(small, Some(narrow));
    assert!(panel.x >= badge.right(), "{panel:?} over {badge:?}");
    assert!(panel.h >= 160.0, "{panel:?} too short to show");

    let tiny = Vec2::new(400.0, 220.0);
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let frame = t.frame(0.0);
    assert!(!over(&frame, tiny, panel_rect(tiny).center()));
}

/// The tools' messages are values: the draw code writes each in the interface's language
/// (here, with no language set, the English one), a name or a file name as it is, and
/// `Display` gives the same English for the log and the record. No text is read back.
#[test]
fn the_tools_texts_keep_names_and_files_as_they_are() {
    assert_eq!(badge_text(&BADGE), "Developer mode");
    assert_eq!(
        badge_text(&BADGE_CHANGED_RECORDING),
        "Developer mode \u{b7} changed \u{b7} REC"
    );
    assert_eq!(badge_text(&BADGE_RECORDING), BADGE_RECORDING.to_string());
    let golf = Title {
        kind: Kind::Traffic,
        name: "MAN SD200".into(),
    };
    assert_eq!(title_text(&golf), "AI vehicle: MAN SD200");
    assert_eq!(golf.to_string(), "AI vehicle: MAN SD200");
    assert_eq!(title_text(&Title::player()), "Player's vehicle");
    let note = RecordNote::Recording {
        file: "run 1.jsonl".into(),
    };
    assert_eq!(record_note_text(&note), "Recording to run 1.jsonl");
    assert_eq!(record_note_text(&note), note.to_string());
    // (a file name that looks like the interface's own text stays as it is)
    let odd = RecordNote::Saved {
        file: "Developer mode".into(),
    };
    assert_eq!(record_note_text(&odd), "Saved Developer mode");
    let status = Status {
        applied: 2,
        note: Some(CommandNote::Waiting(
            omsi_devtools_proto::Command::ReloadScripts,
        )),
    };
    assert_eq!(
        status_text(&status),
        "Commands applied: 2 \u{b7} not a 1:1 run \u{b7} reload scripts: at the next frame's start"
    );
    assert_eq!(status_text(&status), status.to_string());
    let typed = CommandNote::NotANumber("abc".into());
    assert_eq!(
        status_text(&Status {
            applied: 0,
            note: Some(typed.clone()),
        }),
        "\"abc\" is not a number"
    );
    assert_eq!(typed.to_string(), "\"abc\" is not a number");
}

/// The badge is as wide as its text: the plain one at its narrowest, a longer one wider,
/// and the game's hit test takes the width the badge was drawn with.
#[test]
fn the_badge_is_as_wide_as_its_text() {
    let ui = omsi_ui::widgets::Ui::new();
    let mut t = tools();
    let plain = t.frame(0.0).badge_width(&ui);
    assert_eq!(plain, BADGE_W_MIN, "the plain badge fits the narrowest one");
    t.applied = 1;
    let changed = t.frame(0.0);
    let wide = changed.badge_width(&ui);
    assert!(wide > plain, "{wide} not wider than {plain}");
    let layout = Layout::new(SIZE).badge_wide(wide);
    // (the end of the wider badge is the tools', past the end of the narrowest one)
    let end = Vec2::new(layout.badge().right() - 2.0, layout.badge().center().y);
    assert!(over(&changed, SIZE, end));
    assert!(!Layout::new(SIZE).over(false, end));
    assert_eq!(click(&changed, end), [DevEvent::TogglePanel]);
}

/// A reading marks what changed since the one before, for a moment, and marks nothing in
/// the first reading of an object.
#[test]
fn a_reading_marks_the_values_that_changed() {
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    s.take(&reading(1, &names, &[1.0, 2.0], &[], &[]), 10.0, |_| {
        String::new()
    });
    assert!(s
        .names
        .iter()
        .map(|n| &**n)
        .eq(names.iter().map(String::as_str)));
    assert_eq!(s.values, [1.0, 2.0]);
    assert!(!s.recent(0, 10.0) && !s.recent(1, 10.0));
    s.take(&reading(1, &names, &[1.0, 3.0], &[], &[]), 11.0, |_| {
        String::new()
    });
    assert_eq!(s.values, [1.0, 3.0]);
    assert!(!s.recent(0, 11.0));
    assert!(s.recent(1, 11.0));
    assert!(s.recent(1, 11.0 + RECENT_S));
    assert!(!s.recent(1, 11.1 + RECENT_S));
    // (a NaN that stays a NaN did not change)
    s.take(
        &reading(1, &names, &[f32::NAN, 3.0], &[], &[]),
        20.0,
        |_| String::new(),
    );
    s.take(
        &reading(1, &names, &[f32::NAN, 3.0], &[], &[]),
        30.0,
        |_| String::new(),
    );
    assert!(!s.recent(0, 30.0));
}

/// Another object type starts afresh; values past the declared names get the name the
/// object knows them by.
#[test]
fn another_object_starts_the_reading_afresh() {
    let names = strings(&["a"]);
    let mut s = Sample::default();
    s.take(&reading(1, &names, &[1.0], &[], &[]), 1.0, |_| {
        String::new()
    });
    s.take(&reading(1, &names, &[2.0], &[], &[]), 2.0, |_| {
        String::new()
    });
    assert!(s.recent(0, 2.0));
    let other = strings(&["x"]);
    let text_names = strings(&["ident"]);
    let texts = strings(&["B-AB 1234"]);
    s.take(
        &reading(2, &other, &[5.0, 6.0], &text_names, &texts),
        3.0,
        |i| format!("extra{i}"),
    );
    assert!(s.names.iter().map(|n| &**n).eq(["x", "extra1"]));
    assert_eq!(s.values, [5.0, 6.0]);
    assert!(!s.recent(0, 3.0) && !s.recent(1, 3.0));
    assert_eq!(s.strings, [("ident".into(), "B-AB 1234".to_string())]);
    let texts = strings(&["B-CD 5678"]);
    s.take(
        &reading(2, &other, &[5.0, 6.0], &text_names, &texts),
        4.0,
        |i| format!("extra{i}"),
    );
    assert_eq!(s.strings[0].1, "B-CD 5678");
    s.clear();
    assert_eq!(s, Sample::default());
}

/// Reading a vehicle copies its variables and leaves the vehicle as it was.
#[test]
fn reading_a_vehicle_changes_nothing_in_it() {
    let mut v = script_test_vehicle(
        "{frame}\n(L.L.speed) 1 + (S.L.speed)\n{end}\n",
        "speed\nother\n",
        "label\n",
    );
    v.set_var("other", 7.0);
    let before = (v.state.vars.clone(), v.state.str_vars.clone());
    let mut s = Sample::default();
    read_vehicle(&v, &mut s, 1.0);
    assert_eq!(v.state.vars, before.0);
    assert_eq!(v.state.str_vars, before.1);
    let at = |s: &Sample, name: &str| {
        let i = s
            .names
            .iter()
            .position(|n| n.eq_ignore_ascii_case(name))
            .unwrap();
        (i, s.values[i])
    };
    assert_eq!(at(&s, "other").1, 7.0);
    assert!(s
        .strings
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("label")));
    assert_eq!(s.names.len(), s.values.len());
    v.set_var("other", 8.0);
    read_vehicle(&v, &mut s, 2.0);
    let (i, value) = at(&s, "other");
    assert_eq!(value, 8.0);
    assert!(s.recent(i, 2.0));
}

/// The system variables the scripts read (`(L.S.name)`) are in the reading with the game's
/// values, the vehicle's `wearlifespan` among them, though no varlist declares them.
#[test]
fn a_reading_has_the_system_variables_the_scripts_read() {
    let mut v = script_test_vehicle("{frame}\n{end}\n", "speed\n", "");
    v.host.wear_lifespan = 0.1;
    v.host.temperature = 21.5;
    let mut s = Sample::default();
    read_vehicle(&v, &mut s, 1.0);
    let value = |s: &Sample, name: &str| {
        s.system
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| *v)
    };
    assert_eq!(value(&s, "wearlifespan"), Some(0.1));
    assert_eq!(value(&s, "Weather_Temperature"), Some(21.5));
    // (none of them is a script variable, and none takes a script variable's place)
    assert!(!s
        .names
        .iter()
        .any(|n| n.eq_ignore_ascii_case("Weather_Temperature")));
    assert_eq!(s.names.len(), s.values.len());
    // (they follow the game: the next reading has the new value)
    v.host.wear_lifespan = 10.0;
    read_vehicle(&v, &mut s, 2.0);
    assert_eq!(value(&s, "wearlifespan"), Some(10.0));
    // (the filter narrows them as it narrows the script's own)
    let rows = system_rows(&s.system, "WEAR");
    assert_eq!(rows.len(), 1);
    assert_eq!(s.system[rows[0]].0, "wearlifespan");
    assert_eq!(system_rows(&s.system, "").len(), s.system.len());
    // (forgetting the object forgets them too)
    s.clear();
    assert!(s.system.is_empty());
}

/// The Variables page lists the system variables below the script's own, read only: a
/// click on one starts no typing.
#[test]
fn the_system_variables_are_listed_read_only() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["Door_Front"]);
    t.sample
        .take(&reading(1, &names, &[1.0], &[], &[]), 0.0, |_| {
            String::new()
        });
    t.sample
        .take_system([("Timegap", 0.02), ("wearlifespan", 1.0)]);
    let frame = t.frame(0.0);
    assert_eq!(frame.panel.as_ref().unwrap().system.len(), 2);
    let list_top = |panel: omsi_ui::Rect| panel.y + 12.0 + BODY_TOP + 28.0 + 8.0;
    let panel = panel_rect(SIZE);
    // (line 1 the script's variable, line 2 the heading, line 3 the first system variable)
    let line = |n: f32| Vec2::new(panel.center().x, list_top(panel) + n * 22.0 + 11.0);
    assert_eq!(click(&frame, line(0.0)), [DevEvent::EditVar(0)]);
    assert!(click(&frame, line(2.0)).is_empty());
    assert!(click(&frame, line(3.0)).is_empty());
}

#[test]
fn the_filter_matches_anywhere_in_a_name_in_any_case() {
    assert!(passes("Door_Front_Open", ""));
    assert!(passes("Door_Front_Open", "  "));
    assert!(passes("Door_Front_Open", "front"));
    assert!(passes("Door_Front_Open", " DOOR "));
    assert!(!passes("Door_Front_Open", "rear"));
}

#[test]
fn values_are_written_short() {
    assert_eq!(value_text(0.0), "0");
    assert_eq!(value_text(-3.0), "-3");
    assert_eq!(value_text(0.5), "0.5");
    assert_eq!(value_text(1.23456), "1.2346");
    assert_eq!(value_text(2.5e7), "25000000");
    assert_eq!(value_text(1.5e-5), "1.500e-5");
    assert_eq!(value_text(f32::NAN), "NaN");
    assert_eq!(value_text(f32::INFINITY), "inf");
}

fn info(target: Target, distance_m: f32) -> TargetInfo {
    TargetInfo {
        target,
        kind: Kind::Object,
        name: String::new(),
        distance_m,
    }
}

/// The player's vehicle first, the placed ones next, then the nearest of the traffic and of
/// the objects, a limited number of each.
#[test]
fn the_list_of_objects_is_ordered_and_limited() {
    let all = vec![
        info(Target::Scenery(1), 5.0),
        info(Target::Traffic(1), 90.0),
        info(Target::Traffic(2), 10.0),
        info(Target::Traffic(3), 50.0),
        info(Target::Placed(9), 300.0),
        info(Target::Player, 400.0),
    ];
    let order: Vec<Target> = order_targets(all, 2)
        .into_iter()
        .map(|t| t.target)
        .collect();
    assert_eq!(
        order,
        [
            Target::Player,
            Target::Placed(9),
            Target::Traffic(2),
            Target::Traffic(3),
            Target::Scenery(1)
        ]
    );
    assert_ne!(
        scenery_key(glam::DVec3::new(1.0, 2.0, 3.0)),
        scenery_key(glam::DVec3::new(1.0, 2.0, 3.5))
    );
    assert_eq!(info(Target::Player, 0.0).title().to_string(), "Object");
}

#[test]
fn choosing_an_object_shows_its_variables_and_a_lost_one_gives_way_to_the_player_s() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Objects.index()));
    assert_eq!(t.tab, Tab::Objects);
    t.targets = vec![
        info(Target::Player, 0.0),
        TargetInfo {
            target: Target::Traffic(7),
            kind: Kind::Traffic,
            name: "Golf/golf.ovh".into(),
            distance_m: 20.0,
        },
    ];
    let frame = t.frame(0.0);
    let rows = &frame.panel.as_ref().unwrap().targets;
    assert_eq!(rows.len(), 2);
    assert!(rows[0].chosen && !rows[1].chosen);
    assert_eq!(title_text(&rows[1].title), "AI vehicle: Golf/golf.ovh");
    assert_eq!(rows[1].distance, "20 m");
    t.apply(DevEvent::Select(Target::Traffic(7)));
    assert_eq!(t.target, Target::Traffic(7));
    assert_eq!(t.tab, Tab::Variables);
    assert_eq!(
        t.frame(0.0).panel.unwrap().title.to_string(),
        "AI vehicle: Golf/golf.ovh"
    );
    // (an object the list does not have chooses nothing)
    t.apply(DevEvent::Select(Target::Traffic(40)));
    assert_eq!(t.target, Target::Traffic(7));
    // the list made again in another order between the click and its turn: the object
    // clicked is chosen, not the one that took its line
    t.targets.reverse();
    t.apply(DevEvent::Select(Target::Player));
    assert_eq!(t.target, Target::Player);
    t.apply(DevEvent::Select(Target::Traffic(7)));
    assert_eq!(t.target, Target::Traffic(7));
    t.target_lost();
    assert_eq!(t.target, Target::Player);
    assert_eq!(t.frame(0.0).panel.unwrap().title, Title::player());
}

/// The filter's field takes the keys only while it has the keyboard, and gives back the
/// release of every key it took; otherwise every key is the game's.
#[test]
fn the_filter_field_takes_the_keys_only_while_it_has_the_keyboard() {
    let mut t = tools();
    assert_eq!(t.key(KeyCode::KeyW, true), KeyAnswer::Game);
    assert!(!t.type_text("w"));
    t.apply(DevEvent::FocusFilter(true));
    // (the panel is closed: the field is not there)
    assert!(!t.filter_focus);
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::FocusFilter(true));
    assert!(t.type_text("Door"));
    t.took_key(KeyCode::KeyD);
    assert_eq!(t.filter, "Door");
    assert_eq!(t.key(KeyCode::KeyD, false), KeyAnswer::Taken);
    assert_eq!(t.key(KeyCode::KeyD, false), KeyAnswer::Game);
    assert_eq!(t.key(KeyCode::ArrowUp, true), KeyAnswer::Taken);
    assert_eq!(t.key(KeyCode::ShiftLeft, true), KeyAnswer::Game);
    assert_eq!(t.key(KeyCode::Backspace, true), KeyAnswer::Taken);
    assert_eq!(t.filter, "Doo");
    assert!(t.type_text(&"x".repeat(200)));
    assert_eq!(t.filter.chars().count(), FILTER_MAX);
    t.apply(DevEvent::ClearFilter);
    assert!(t.filter.is_empty());
    assert_eq!(t.key(KeyCode::Escape, true), KeyAnswer::Taken);
    assert!(!t.filter_focus);
    assert_eq!(t.key(KeyCode::KeyW, true), KeyAnswer::Game);
    assert!(!t.type_text("w"));
}

/// The panel draws its pages, and a click on a line of the objects' list chooses it.
#[test]
fn the_panel_draws_its_pages_and_takes_the_clicks_on_them() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["Door_Front", "Engine_RPM"]);
    t.sample
        .take(&reading(1, &names, &[1.0, 850.5], &[], &[]), 0.0, |_| {
            String::new()
        });
    for tab in Tab::ALL {
        t.apply(DevEvent::Tab(tab.index()));
        let mut ui = omsi_ui::widgets::Ui::new();
        ui.begin(SIZE, 1.0, 0.016);
        t.frame(0.0).draw(&mut ui, SIZE);
        let (_, verts, _) = ui.finish();
        assert!(verts.len() > 100, "{tab:?}");
    }
    t.apply(DevEvent::Tab(Tab::Objects.index()));
    t.targets = vec![info(Target::Player, 0.0), info(Target::Traffic(3), 12.0)];
    let frame = t.frame(0.0);
    let panel = panel_rect(SIZE);
    // (the second line of the list: below the title, the pages' buttons and the line that
    // says what the list holds)
    let second = Vec2::new(
        panel.center().x,
        panel.y + 12.0 + BODY_TOP + 22.0 + 28.0 + 13.0,
    );
    assert_eq!(
        click(&frame, second),
        [DevEvent::Select(Target::Traffic(3))]
    );
}

/// A reading of a two-axle vehicle on its rigid body, with one coupled part.
fn physics_reading() -> PhysicsReading {
    let wheel = |driven: bool, load_n: f32, slipping: bool| WheelReading {
        driven,
        rpm: 212.4,
        suspension_m: 0.0314,
        tyre: Some(TyreReading {
            load_n,
            on_ground: true,
            slipping,
            locked: false,
            mu: 0.8,
            surface: 1,
        }),
    };
    PhysicsReading {
        model: BodyModel::Rigid,
        mode: omsi_sim::physics::Engine::Classic,
        mass_kg: 11200.0,
        position: [1204.25, -310.5, 41.02],
        heading_deg: 91.5,
        pitch_deg: -0.4,
        bank_deg: 0.75,
        speed_ms: 10.0,
        steer_deg: 3.25,
        accel: [0.1, 0.85, 0.0],
        controls: [0.5, 0.0, 0.0, 0.125],
        road_grade: Some(1.5),
        skidding: Some(false),
        wheels: vec![
            [wheel(false, 21000.0, false), wheel(false, 20500.0, false)],
            [wheel(true, 34000.0, true), wheel(true, 33500.0, false)],
        ],
        joints_deg: vec![-12.5],
        parts: Vec::new(),
    }
}

/// The Physics page writes each value of a reading with its unit, in groups: the body, the
/// controls, each wheel and the joints of the coupled parts.
#[test]
fn the_physics_page_writes_a_reading_with_its_units() {
    let lines = physics_lines(&physics_reading());
    let value = |label: &str| {
        lines
            .iter()
            .find(|l| l.label == label)
            .unwrap_or_else(|| panic!("no line {label}"))
            .value
            .clone()
    };
    assert_eq!(value("Model"), "Rigid body");
    assert_eq!(value("Heading"), "91.50°");
    // (a heading past a whole turn, or below north, is written as a compass reads)
    for (held, written) in [(451.5, "91.50°"), (-20.0, "340.00°")] {
        let mut turned = physics_reading();
        turned.heading_deg = held;
        let lines = physics_lines(&turned);
        let heading = lines.iter().find(|l| l.label == "Heading").unwrap();
        assert_eq!(heading.value, written);
    }
    assert_eq!(value("Physics mode"), "OMSI Classic");
    assert_eq!(value("Mass"), "11200 kg");
    assert_eq!(value("Position"), "1204.25  -310.50  41.02 m");
    assert_eq!(value("Speed"), "10.00 m/s  (36.0 km/h)");
    assert_eq!(value("Heading"), "91.50°");
    assert_eq!(value("Road grade"), "1.5 %");
    assert_eq!(value("Skidding"), "no");
    assert_eq!(value("Throttle"), "0.500");
    assert_eq!(value("Joint 1 angle"), "-12.50°");
    let heads: Vec<&str> = lines
        .iter()
        .filter(|l| l.is_head())
        .map(|l| l.label.as_str())
        .collect();
    assert_eq!(
        heads,
        [
            "Body",
            "Controls",
            "Axle 1 left",
            "Axle 1 right",
            "Axle 2 left, driven",
            "Axle 2 right, driven",
            "Coupled parts"
        ]
    );
    // (the driven left wheel spins; the others grip)
    let tyres: Vec<&str> = lines
        .iter()
        .filter(|l| l.label == "Tyre")
        .map(|l| l.value.as_str())
        .collect();
    assert_eq!(tyres, ["gripping", "gripping", "slipping", "gripping"]);
    assert_eq!(
        lines
            .iter()
            .filter(|l| l.label == "Suspension travel")
            .count(),
        4
    );
    // a vehicle on the kinematic model knows no tyre, road grade or skid
    let mut plain = physics_reading();
    plain.model = BodyModel::Kinematic;
    plain.road_grade = None;
    plain.skidding = None;
    for axle in &mut plain.wheels {
        for w in axle {
            w.tyre = None;
        }
    }
    let lines = physics_lines(&plain);
    for absent in ["Load", "Tyre", "Road grade", "Skidding"] {
        assert!(lines.iter().all(|l| l.label != absent), "{absent}");
    }
}

/// Reading a vehicle's physics copies it and leaves the vehicle as it was.
#[test]
fn reading_a_vehicle_s_physics_changes_nothing_in_it() {
    let mut v = script_test_vehicle("{frame}\n{end}\n", "speed\n", "label\n");
    v.position = glam::DVec3::new(10.0, 20.0, 3.0);
    v.heading = 45.0;
    let before = (
        v.state.vars.clone(),
        v.state.str_vars.clone(),
        v.position,
        v.heading,
        v.pitch,
        v.bank,
        v.motion().speed,
    );
    let r = read_physics(&v);
    assert_eq!(r, read_physics(&v));
    assert_eq!(
        before,
        (
            v.state.vars.clone(),
            v.state.str_vars.clone(),
            v.position,
            v.heading,
            v.pitch,
            v.bank,
            v.motion().speed,
        )
    );
    assert_eq!(r.position, [10.0, 20.0, 3.0]);
    assert_eq!(r.heading_deg, 45.0);
    assert_eq!(r.speed_ms, v.motion().speed);
    assert_eq!(r.wheels.len(), v.motion().wheels.len());
    assert!(r.joints_deg.is_empty());
}

/// The Physics page shows a vehicle's reading, and says so when the object is none.
#[test]
fn the_physics_page_shows_a_vehicle_s_reading_only() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Physics.index()));
    assert_eq!(t.tab, Tab::Physics);
    assert_eq!(t.frame(0.0).panel.unwrap().physics, None);
    t.physics = Some(physics_reading());
    let lines = t.frame(0.0).panel.unwrap().physics.unwrap();
    assert_eq!(lines, physics_lines(&physics_reading()));
}

/// A vehicle keeps a trace of the triggers asked of it only while it is told to: each with
/// its name and whether a block ran, in order, until the trace is taken.
#[test]
fn a_vehicle_traces_its_triggers_only_while_told_to() {
    let osc = "{trigger:knock}\n(L.L.speed) 1 + (S.L.speed)\n{end}\n";
    let mut v = script_test_vehicle(osc, "speed\n", "label\n");
    assert!(!v.traces_triggers());
    assert!(v.trigger("knock"));
    assert!(taken(&mut v).is_empty());
    v.trace_triggers(true);
    assert!(v.trigger("knock"));
    assert!(!v.trigger("no_such_trigger"));
    let trace = taken(&mut v);
    let got: Vec<(&str, bool)> = trace.iter().map(|t| (t.name.as_str(), t.ran)).collect();
    assert_eq!(got, [("knock", true), ("no_such_trigger", false)]);
    // (taken: the trace starts empty again, and goes on)
    assert!(taken(&mut v).is_empty());
    v.trigger("knock");
    assert_eq!(taken(&mut v).len(), 1);
    // a trace nobody takes stays small
    for _ in 0..omsi_sim::TRIGGER_TRACE_MOST + 50 {
        v.trigger("knock");
    }
    assert_eq!(taken(&mut v).len(), omsi_sim::TRIGGER_TRACE_MOST);
    v.trigger("knock");
    v.trace_triggers(false);
    assert!(!v.traces_triggers());
    assert!(taken(&mut v).is_empty());
}

/// A trial of triggers, which leaves the vehicle as it was, leaves its trace as it was too.
#[test]
fn a_trial_of_triggers_is_not_in_the_trace() {
    let osc = "{trigger:knock}\n(L.L.speed) 1 + (S.L.speed)\n{end}\n";
    let mut v = script_test_vehicle(osc, "speed\n", "label\n");
    v.trace_triggers(true);
    v.trigger("knock");
    let speed = v.var("speed").unwrap();
    v.trial_triggers(&["knock", "knock", "absent"]);
    assert_eq!(v.var("speed").unwrap(), speed);
    v.trigger("absent");
    let trace = taken(&mut v);
    let got: Vec<(&str, bool)> = trace.iter().map(|t| (t.name.as_str(), t.ran)).collect();
    assert_eq!(got, [("knock", true), ("absent", false)]);
    // (without a trace a trial keeps none either)
    v.trace_triggers(false);
    v.trial_triggers(&["knock"]);
    assert!(!v.traces_triggers());
}

/// When the player's vehicle is traced and the player sits in another one, the one left
/// (a placed vehicle now) is the one whose trace ends.
#[test]
fn the_vehicle_the_player_left_ends_its_trace() {
    use openomsi_game::testing::devtools::left_behind;
    let player = Some(Target::Player);
    assert_eq!(left_behind(player, Some(4), Some(4)), None);
    assert_eq!(
        left_behind(player, Some(4), Some(9)),
        Some(Target::Placed(4))
    );
    // (on foot with no vehicle: the one traced was left too)
    assert_eq!(left_behind(player, Some(4), None), Some(Target::Placed(4)));
    assert_eq!(left_behind(player, None, Some(9)), None);
    assert_eq!(
        left_behind(Some(Target::Traffic(4)), Some(4), Some(9)),
        None
    );
    assert_eq!(left_behind(None, None, Some(9)), None);
}

/// A vehicle whose triggers are traced runs as one whose are not.
#[test]
fn a_traced_vehicle_runs_as_one_that_is_not() {
    let osc = "{trigger:knock}\n(L.L.speed) 1 + (S.L.speed)\n{end}\n";
    let mut plain = script_test_vehicle(osc, "speed\nother\n", "label\n");
    let mut traced = script_test_vehicle(osc, "speed\nother\n", "label\n");
    traced.trace_triggers(true);
    for i in 0..40 {
        for v in [&mut plain, &mut traced] {
            let name = if i % 3 == 0 { "absent" } else { "knock" };
            v.trigger(name);
        }
        if i % 7 == 0 {
            taken(&mut traced);
        }
    }
    assert_eq!(plain.state.vars, traced.state.vars);
    assert_eq!(plain.state.str_vars, traced.state.str_vars);
    assert!(plain.var("speed").unwrap() > 20.0);
}

/// A frame's start has nothing to do for the tools, and the game goes on at once, in a
/// game without developer mode (it has no tools) and in one with the panel closed and no
/// record; a command that waits, the pages that trace (Variables, Text, Events) and a
/// record give it work.
#[test]
fn a_frame_s_start_is_idle_without_a_command_a_trace_or_a_record() {
    assert!(DevTools::for_run(false).is_none());
    let mut t = tools();
    assert!(t.idle_at_frame_start());
    // (the panel open on the Variables page: the writers are traced)
    t.apply(DevEvent::TogglePanel);
    assert!(!t.idle_at_frame_start());
    // (on a page that needs no trace: nothing to do)
    t.apply(DevEvent::Tab(Tab::Objects.index()));
    assert!(t.idle_at_frame_start());
    t.apply(DevEvent::Tab(Tab::Events.index()));
    assert!(!t.idle_at_frame_start());
    t.apply(DevEvent::TogglePanel);
    assert!(t.idle_at_frame_start());
    // a command that waits for the frame's start
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Variables.index()));
    t.apply(DevEvent::ReloadScripts);
    assert!(!t.pending.is_empty());
    assert!(!t.idle_at_frame_start());
    t.pending.clear();
    t.apply(DevEvent::TogglePanel);
    assert!(t.idle_at_frame_start());
    // a record being written wants the triggers, panel closed or not
    let dir = std::env::temp_dir().join(format!("depot_dev_idle_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    assert!(!t.idle_at_frame_start());
    if let Some(rec) = t.recording.take() {
        rec.end().unwrap();
    }
    assert!(t.idle_at_frame_start());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Events page asks for the chosen vehicle's events only while the panel is open on
/// it, keeps the latest events and shows them newest first.
#[test]
fn the_events_page_keeps_the_latest_triggers_newest_first() {
    let mut t = tools();
    assert_eq!(t.wants_trace(), None);
    t.apply(DevEvent::TogglePanel);
    assert!(!t.wants_events());
    t.apply(DevEvent::Tab(Tab::Events.index()));
    assert!(t.wants_events());
    assert_eq!(t.wants_trace(), Some(Target::Player));
    t.target = Target::Scenery(7);
    assert_eq!(t.wants_trace(), None);
    assert!(!t.frame(0.0).panel.unwrap().events_of_vehicle);
    t.target = Target::Traffic(3);
    assert_eq!(t.wants_trace(), Some(Target::Traffic(3)));
    t.triggers_taken(10, 1.5, &mut asked(&[("door_open", true), ("horn", false)]));
    t.triggers_taken(11, 1.52, &mut asked(&[]));
    t.triggers_taken(12, 1.54, &mut asked(&[("door_close", true)]));
    let rows = t.frame(0.0).panel.unwrap().events;
    assert_eq!(
        *rows,
        [
            EventRow {
                when: "1.54 s · f12".into(),
                name: "door_close".into(),
                ran: true,
                line: EventLine::Trigger,
            },
            EventRow {
                when: "1.50 s · f10".into(),
                name: "horn".into(),
                ran: false,
                line: EventLine::Trigger,
            },
            EventRow {
                when: "1.50 s · f10".into(),
                name: "door_open".into(),
                ran: true,
                line: EventLine::Trigger,
            },
        ]
    );
    for i in 0..EVENTS_KEPT as u64 + 20 {
        t.triggers_taken(100 + i, 2.0, &mut asked(&[(&format!("t{i}"), true)]));
    }
    assert_eq!(t.events.len(), EVENTS_KEPT);
    assert_eq!(t.events.seen, EVENTS_KEPT as u64 + 23);
    let newest = t.events.newest_first().next().unwrap();
    assert_eq!(newest.name, format!("t{}", EVENTS_KEPT + 19));
    // the panel closed: no trace is wanted
    t.apply(DevEvent::TogglePanel);
    assert_eq!(t.wants_trace(), None);
}

/// A traced vehicle notes the macros each trigger's block ran, with how deep, and the
/// macros its `{frame}` blocks ran; a trial of triggers keeps none of them.
#[test]
fn a_traced_vehicle_notes_the_macros_its_scripts_ran() {
    let osc = "{frame}\n(L.L.speed) 0 > {if} (M.L.moving) {endif} (M.L.always)\n{end}\n\
               {macro:always}\n(L.L.other) 1 + (S.L.other)\n{end}\n\
               {macro:moving}\n(M.L.always)\n{end}\n\
               {trigger:knock}\n(L.L.speed) 1 + (S.L.speed) (M.L.moving)\n{end}\n";
    let mut v = script_test_vehicle(osc, "speed\nother\n", "label\n");
    // (no trace: nothing is noted)
    v.update_scripts_only(0.0);
    assert_eq!(v.take_frame_macros(), None);
    v.trace_triggers(true);
    v.update_scripts_only(0.0);
    v.trigger("knock");
    let trace = taken(&mut v);
    assert_eq!(trace.len(), 1);
    let macros: Vec<(&str, u8)> = trace[0]
        .macros
        .iter()
        .map(|m| (&*m.name, m.depth))
        .collect();
    assert_eq!(macros, [("moving", 1), ("always", 2)]);
    assert_eq!(trace[0].macros_more, 0);
    // (the trigger's macros went with it: the frame's are its own)
    let frame = v.take_frame_macros().unwrap();
    assert_eq!(frame.names, shared(&["always"]));
    assert_eq!(frame.frames, 1);
    // (with speed above 0 now, the frame runs `moving` too, each macro named once)
    v.update_scripts_only(0.0);
    v.update_scripts_only(0.0);
    let frame = v.take_frame_macros().unwrap();
    assert_eq!(frame.names, shared(&["moving", "always"]));
    assert_eq!(frame.frames, 2);
    // (nothing ran: an empty list of no frame)
    let frame = v.take_frame_macros().unwrap();
    assert!(frame.names.is_empty());
    assert_eq!(frame.frames, 0);
    // a trial keeps none of the macros it ran
    v.trial_triggers(&["knock"]);
    assert!(taken(&mut v).is_empty());
    assert!(v.take_frame_macros().unwrap().names.is_empty());
    // switched off, no trace and nothing kept
    v.trigger("knock");
    v.trace_triggers(false);
    assert!(v.vm.traced().is_none());
    assert_eq!(v.take_frame_macros(), None);
}

/// When the machine's trace is full, a trigger's macros that could not be kept are counted
/// as the trigger's, not as the frame's.
#[test]
fn a_full_trace_counts_a_trigger_s_lost_macros_as_its_own() {
    let osc = "{frame}\n(M.L.tick)\n{end}\n{macro:tick}\n1 (S.L.other)\n{end}\n\
               {trigger:knock}\n(M.L.tick) (M.L.tick) (M.L.tick)\n{end}\n";
    let mut v = script_test_vehicle(osc, "speed\nother\n", "label\n");
    v.trace_triggers(true);
    // (nobody takes the frame's macros: the trace fills up)
    for _ in 0..omsi_script::MACRO_TRACE_MOST + 2 {
        v.update_scripts_only(0.0);
    }
    v.trigger("knock");
    let trace = taken(&mut v);
    assert!(trace[0].macros.is_empty());
    assert_eq!(trace[0].macros_more, 3);
    let frame = v.take_frame_macros().unwrap();
    assert_eq!(frame.lost, 2);
    assert_eq!(frame.names, shared(&["tick"]));
}

/// A vehicle whose macros are traced computes as one whose are not, frame after frame.
#[test]
fn a_vehicle_with_traced_macros_runs_as_one_that_is_not() {
    let osc = "{frame}\n(M.L.step) 10 random (S.L.other)\n{end}\n\
               {macro:step}\n(L.L.speed) 0.5 + (S.L.speed)\n{end}\n\
               {trigger:knock}\n(M.L.step) (M.L.step)\n{end}\n";
    let mut plain = script_test_vehicle(osc, "speed\nother\n", "label\n");
    let mut traced = script_test_vehicle(osc, "speed\nother\n", "label\n");
    plain.vm.seed(11);
    traced.vm.seed(11);
    traced.trace_triggers(true);
    for i in 0..60 {
        for v in [&mut plain, &mut traced] {
            v.update_scripts_only(0.016);
            if i % 5 == 0 {
                v.trigger("knock");
            }
        }
        if i % 9 == 0 {
            taken(&mut traced);
            traced.take_frame_macros();
        }
    }
    assert_eq!(plain.state.vars, traced.state.vars);
    assert!(plain.var("speed").unwrap() > 40.0);
}

/// The Events page says which macros the `{frame}` blocks start and stop running, and
/// shows a trigger's macros under it, further in the deeper they were called.
#[test]
fn the_events_page_shows_the_macros() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Events.index()));
    // (the first take: every macro that runs is new)
    t.frame_macros_taken(5, 0.1, shared(&["engine", "doors"]), 1);
    // (no frame ran: nothing is said, the game stands still)
    t.frame_macros_taken(6, 0.1, Vec::new(), 0);
    t.frame_macros_taken(7, 0.2, shared(&["engine", "starter"]), 2);
    t.triggers_taken(
        8,
        0.3,
        &mut with_macros(
            asked(&[("kw_m_enginestart", true)]),
            0,
            &[("starter_on", 1), ("sound", 2)],
            3,
        ),
    );
    let rows = t.frame(0.0).panel.unwrap().events;
    let got: Vec<(&str, EventLine, &str)> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.line, r.when.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("kw_m_enginestart", EventLine::Trigger, "0.30 s · f8"),
            ("starter_on", EventLine::Macro { depth: 1 }, ""),
            ("sound", EventLine::Macro { depth: 2 }, ""),
            ("+3", EventLine::More, ""),
            ("starter", EventLine::FrameStarted, "0.20 s · f7"),
            ("doors", EventLine::FrameStopped, "0.20 s · f7"),
            ("doors", EventLine::FrameStarted, "0.10 s · f5"),
            ("engine", EventLine::FrameStarted, "0.10 s · f5"),
        ]
    );
    // (emptied for another vehicle: the next take lists every macro again)
    t.forget_events();
    t.frame_macros_taken(9, 0.4, shared(&["engine"]), 1);
    assert_eq!(t.events.len(), 1);
    assert_eq!(
        t.events.newest_first().next().unwrap().kind,
        EventKind::FrameMacro { started: true }
    );
}

/// The panel's Variables and Text pages ask for a trace of the chosen object, scenery too,
/// for where each value was written; the other pages but Events do not, and nothing does
/// with the panel closed.
#[test]
fn the_variables_pages_ask_for_a_trace_of_any_object() {
    let mut t = tools();
    assert_eq!(t.wants_trace(), None);
    t.apply(DevEvent::TogglePanel);
    // (the panel opens on the Variables page)
    assert_eq!(t.wants_trace(), Some(Target::Player));
    assert!(!t.wants_events());
    t.target = Target::Scenery(7);
    assert_eq!(t.wants_trace(), Some(Target::Scenery(7)));
    t.apply(DevEvent::Tab(Tab::Text.index()));
    assert_eq!(t.wants_trace(), Some(Target::Scenery(7)));
    for tab in [Tab::Physics, Tab::World, Tab::Perf, Tab::Objects] {
        t.apply(DevEvent::Tab(tab.index()));
        assert_eq!(t.wants_trace(), None, "{tab:?}");
    }
    // (a scenery object has no events: the Events page wants no trace of it)
    t.apply(DevEvent::Tab(Tab::Events.index()));
    assert_eq!(t.wants_trace(), None);
    t.target = Target::Traffic(2);
    assert_eq!(t.wants_trace(), Some(Target::Traffic(2)));
    t.apply(DevEvent::TogglePanel);
    assert_eq!(t.wants_trace(), None);
}

/// The inspector says where a script last wrote each variable of a traced vehicle, as the
/// file's name and the line, and nothing for a variable no script wrote since, or for a
/// vehicle that is not traced. The texts follow the places, and go with a new program.
#[test]
fn the_inspector_says_where_a_value_was_written() {
    let osc = "{frame}\n(M.L.count)\n\"92\" (S.$.label)\n{end}\n\
               {macro:count}\n(L.L.speed) 1 +\n(S.L.speed)\n{end}\n\
               {trigger:knock}\n5 (S.L.speed)\n{end}\n";
    let mut v = script_test_vehicle(osc, "speed\nother\n", "label\n");
    let speed = v.ty.program.var("speed").unwrap() as usize;
    let other = v.ty.program.var("other").unwrap() as usize;
    let mut s = Sample::default();
    v.update_scripts_only(0.0);
    read_vehicle(&v, &mut s, 1.0);
    assert!(s.written_at.iter().all(Option::is_none));
    v.trace_triggers(true);
    v.update_scripts_only(0.0);
    read_vehicle(&v, &mut s, 2.0);
    assert_eq!(s.written_at[speed].as_deref(), Some("ibis.osc:7"));
    assert_eq!(s.written_at[other], None);
    let label = s.strings.iter().position(|(n, _)| &**n == "label").unwrap();
    assert_eq!(s.str_written_at[label].as_deref(), Some("ibis.osc:3"));
    v.trigger("knock");
    read_vehicle(&v, &mut s, 3.0);
    assert_eq!(s.written_at[speed].as_deref(), Some("ibis.osc:10"));
    // (forgotten, as after a reload: nothing is said until a script writes again)
    v.vm.traced_mut().unwrap().forget_writers();
    s.forget_writers();
    read_vehicle(&v, &mut s, 4.0);
    assert_eq!(s.written_at[speed], None);
    v.update_scripts_only(0.0);
    read_vehicle(&v, &mut s, 5.0);
    assert_eq!(s.written_at[speed].as_deref(), Some("ibis.osc:7"));
    // (the trace ends: nothing is known)
    v.trace_triggers(false);
    read_vehicle(&v, &mut s, 6.0);
    assert!(s.written_at.iter().all(Option::is_none));
    // the panel has the texts, value by value
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.sample = s;
    t.sample.take_writers(
        |i| (i == speed).then_some(spot(0, 1)),
        |_| None,
        |at| format!("x.osc:{}{}", at.block, at.op),
    );
    let panel = t.frame(0.0).panel.unwrap();
    assert_eq!(panel.written_at[speed].as_deref(), Some("x.osc:01"));
    assert_eq!(panel.written_at[other], None);
}

/// A reading of another program (the player sits in a vehicle of another kind) drops the
/// places of the one before, even with as many variables and the same places.
#[test]
fn another_program_drops_the_places_of_the_one_before() {
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    s.take(&reading(1, &names, &[1.0, 2.0], &[], &[]), 1.0, |_| {
        String::new()
    });
    s.take_writers(|_| Some(spot(0, 3)), |_| None, |_| "old.osc:4".to_string());
    assert_eq!(s.written_at[0].as_deref(), Some("old.osc:4"));
    s.take(&reading(2, &names, &[1.0, 2.0], &[], &[]), 2.0, |_| {
        String::new()
    });
    s.take_writers(|_| Some(spot(0, 3)), |_| None, |_| "new.osc:9".to_string());
    assert_eq!(s.written_at[0].as_deref(), Some("new.osc:9"));
}

/// A vehicle whose variables' writers are traced computes as one whose are not.
#[test]
fn a_vehicle_traced_for_its_writers_runs_as_one_that_is_not() {
    let osc = "{frame}\n(M.L.step) 10 random (S.L.other) \"a\" (L.L.speed) $IntToStr $+ (S.$.label)\n{end}\n\
               {macro:step}\n(L.L.speed) 0.5 + (S.L.speed)\n{end}\n";
    let mut plain = script_test_vehicle(osc, "speed\nother\n", "label\n");
    let mut traced = script_test_vehicle(osc, "speed\nother\n", "label\n");
    plain.vm.seed(5);
    traced.vm.seed(5);
    traced.trace_triggers(true);
    let mut s = Sample::default();
    for i in 0..50 {
        plain.update_scripts_only(0.016);
        traced.update_scripts_only(0.016);
        read_vehicle(&traced, &mut s, i as f64);
    }
    assert_eq!(plain.state.vars, traced.state.vars);
    assert_eq!(plain.state.str_vars, traced.state.str_vars);
    assert!(s.written_at.iter().flatten().count() >= 2);
}

/// A vehicle traced only for its writers (the Variables page) notes no trigger and no
/// macro; the Events page wanted again, it notes them.
#[test]
fn a_vehicle_traced_for_its_writers_notes_no_trigger_or_macro() {
    let osc = "{frame}\n(M.L.step)\n{end}\n{macro:step}\n(L.L.speed) 0.5 + (S.L.speed)\n{end}\n\
               {trigger:knock}\n(M.L.step)\n{end}\n";
    let mut v = script_test_vehicle(osc, "speed\n", "");
    v.trace_scripts(true, false);
    v.update_scripts_only(0.016);
    v.trigger("knock");
    assert!(taken(&mut v).is_empty());
    let frame = v.take_frame_macros().unwrap();
    assert!(frame.names.is_empty());
    assert_eq!(frame.lost, 0);
    let mut s = Sample::default();
    read_vehicle(&v, &mut s, 1.0);
    assert!(s.written_at.iter().flatten().count() >= 1);
    // (the Events page wanted: triggers and macros are noted again)
    v.trace_scripts(true, true);
    v.update_scripts_only(0.016);
    v.trigger("knock");
    assert_eq!(taken(&mut v).len(), 1);
    assert_eq!(v.take_frame_macros().unwrap().names, shared(&["step"]));
}

/// A reading of the world around the player's bus on a duty, on a lane with a light.
fn world_reading() -> WorldReading {
    WorldReading {
        position: [1204.25, -310.5, 41.02],
        tile: (4, -2),
        lane: Some(LaneReading {
            lane: 318,
            along_m: 42.5,
            length_m: 120.0,
            away_m: 0.35,
            width_m: 3.5,
            limit_kmh: 50.0,
            limit_from_map: true,
            next: 2,
            light: Some(LightReading {
                controller: 3,
                light: 1,
                showing: Some(LightShowing {
                    state: 2,
                    left_s: 7.5,
                }),
            }),
        }),
        ai_vehicles: 14,
        ahead: Some(("VW_Golf_2/Golf.ovh".into(), 23.4)),
        passengers: Some(12),
        duty: Some(DutyReading {
            line: "92".into(),
            tour: "01".into(),
            trip: 2,
            trips: 6,
            next_stop: Some("Stadtmitte".into()),
            next_stop_m: Some(310.0),
            at_stop: false,
        }),
    }
}

/// The World page writes a reading in groups, each value with its unit, and leaves out
/// what the object does not have.
#[test]
fn the_world_page_writes_a_reading_with_its_units() {
    let lines = world_lines(&world_reading());
    let value = |lines: &[openomsi_game::testing::devtools::InfoLine], label: &str| {
        lines
            .iter()
            .find(|l| l.label == label)
            .unwrap_or_else(|| panic!("no line {label}"))
            .value
            .clone()
    };
    assert_eq!(value(&lines, "Tile"), "4  -2");
    assert_eq!(value(&lines, "Lane"), "#318");
    assert_eq!(value(&lines, "Along it"), "42.5 of 120.0 m");
    assert_eq!(value(&lines, "Speed limit"), "50 km/h (map)");
    assert_eq!(value(&lines, "Traffic light"), "controller 3, light 1");
    assert_eq!(value(&lines, "Light state"), "2, 7.5 s left");
    assert_eq!(value(&lines, "AI vehicles"), "14");
    assert_eq!(value(&lines, "Vehicle ahead"), "VW_Golf_2/Golf.ovh, 23.4 m");
    assert_eq!(value(&lines, "Aboard"), "12");
    assert_eq!(value(&lines, "Trip"), "2 of 6");
    assert_eq!(value(&lines, "Next stop"), "Stadtmitte, 310 m");
    let heads: Vec<&str> = lines
        .iter()
        .filter(|l| l.is_head())
        .map(|l| l.label.as_str())
        .collect();
    assert_eq!(
        heads,
        ["Place", "Street lane", "Traffic", "Passengers", "Duty"]
    );
    // an object away from every street, with nobody aboard and no duty
    let bare = WorldReading {
        position: [0.0, 0.0, 0.0],
        tile: (0, 0),
        ..Default::default()
    };
    let lines = world_lines(&bare);
    assert_eq!(value(&lines, "Nearest"), "none near");
    assert_eq!(value(&lines, "Vehicle ahead"), "none");
    for absent in ["Lane", "Aboard", "Next stop", "Passengers", "Duty"] {
        assert!(lines.iter().all(|l| l.label != absent), "{absent}");
    }
    // a lane with the street's default limit and no light
    let mut plain = world_reading();
    let lane = plain.lane.as_mut().unwrap();
    lane.limit_from_map = false;
    lane.light = None;
    let lines = world_lines(&plain);
    assert_eq!(value(&lines, "Speed limit"), "50 km/h (street default)");
    assert_eq!(value(&lines, "Traffic light"), "none");
    assert!(lines.iter().all(|l| l.label != "Light state"));
}

/// The vehicle ahead is one in front, within reach and within the line of travel's width.
#[test]
fn a_vehicle_is_ahead_only_in_front_and_in_line() {
    // heading 0 is north (+y), 90 east (+x)
    assert_eq!(
        ahead_m([0.0, 0.0], 0.0, [0.0, 30.0], 150.0, 2.0),
        Some(30.0)
    );
    assert_eq!(
        ahead_m([0.0, 0.0], 0.0, [1.5, 30.0], 150.0, 2.0),
        Some(30.0)
    );
    assert_eq!(ahead_m([0.0, 0.0], 0.0, [2.5, 30.0], 150.0, 2.0), None);
    assert_eq!(ahead_m([0.0, 0.0], 0.0, [0.0, -30.0], 150.0, 2.0), None);
    assert_eq!(ahead_m([0.0, 0.0], 0.0, [0.0, 151.0], 150.0, 2.0), None);
    let east = ahead_m([10.0, 5.0], 90.0, [50.0, 5.5], 150.0, 2.0).unwrap();
    assert!((east - 40.0).abs() < 1e-4);
    assert_eq!(ahead_m([10.0, 5.0], 90.0, [10.0, 45.0], 150.0, 2.0), None);
}

/// The World page shows the reading it has, and says so when the object is not there.
#[test]
fn the_world_page_shows_the_reading_it_has() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::World.index()));
    assert_eq!(t.tab, Tab::World);
    assert_eq!(t.frame(0.0).panel.unwrap().world, None);
    t.world = Some(world_reading());
    assert_eq!(
        t.frame(0.0).panel.unwrap().world.unwrap(),
        world_lines(&world_reading())
    );
}

/// Numbers of a game at 60 frames a second.
fn perf_reading() -> PerfReading {
    PerfReading {
        frames: 30,
        frame_ms: 16.67,
        fps: 60.0,
        fps_low: Some(48.0),
        stages: vec![
            ("render".into(), 6.2),
            ("traffic".into(), 2.4),
            ("traffic.tick".into(), 1.9),
            ("player".into(), 1.1),
            ("humans".into(), 0.6),
        ],
        gpu: Some(GpuTimes::Passes {
            frames: 14,
            passes: vec![
                ("(all passes)".into(), 7.9),
                ("main".into(), 4.1),
                ("shadow".into(), 1.6),
                ("post".into(), 0.9),
                ("mirrors: main".into(), 0.7),
            ],
        }),
        memory: Some(MemoryReading {
            textures: 812_400_000,
            meshes: 143_000_000,
            draw_data: 6_300_000,
            budget: Some(1_600_000_000),
            card_mib: Some(8192),
        }),
    }
}

/// The meter gives, every half second, what each stage took per frame over that time,
/// costliest first, from the sums the game keeps; it starts anew when the page is left.
#[test]
fn the_perf_meter_gives_each_stage_s_time_per_frame() {
    let mut m = PerfMeter::default();
    let mut totals = std::collections::BTreeMap::new();
    totals.insert("render", 100.0);
    totals.insert("traffic", 40.0);
    // (the first frame only starts the measuring)
    m.frame(&totals, 10.0, 60.0, None, profile_window);
    assert_eq!(m.shown(), None);
    // 10 frames in half a second: render 6 ms a frame, traffic 2 ms, and a stage that
    // first ran within the time
    for i in 1..=10 {
        *totals.get_mut("render").unwrap() += 0.006;
        *totals.get_mut("traffic").unwrap() += 0.002;
        *totals.entry("hud").or_insert(0.0) += 0.001;
        m.frame(
            &totals,
            10.0 + 0.05 * f64::from(i),
            20.0,
            Some(15.0),
            profile_window,
        );
        if i < 10 {
            assert_eq!(m.shown(), None, "frame {i}");
        }
    }
    let r = m.shown().cloned().unwrap();
    assert_eq!(r.frames, 10);
    assert!((r.frame_ms - 50.0).abs() < 0.01, "{}", r.frame_ms);
    assert_eq!((r.fps, r.fps_low), (20.0, Some(15.0)));
    let names: Vec<&str> = r.stages.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(names, ["render", "traffic", "hud"]);
    for (got, want) in r.stages.iter().zip([6.0, 2.0, 1.0]) {
        assert!((got.1 - want).abs() < 0.01, "{got:?}");
    }
    // the next half second is measured from where this one ended
    for i in 11..=20 {
        *totals.get_mut("render").unwrap() += 0.003;
        m.frame(
            &totals,
            10.0 + 0.05 * f64::from(i),
            20.0,
            None,
            profile_window,
        );
    }
    let r = m.shown().cloned().unwrap();
    assert!((r.stages[0].1 - 3.0).abs() < 0.01);
    // (a stage that took next to nothing is left out, as in the profile report)
    assert_eq!(r.stages.len(), 1);
    // no more than the costliest stages are listed
    let names: Vec<&'static str> = (0..PERF_STAGES_MOST + 6)
        .map(|i| &*Box::leak(format!("stage{i:02}").into_boxed_str()))
        .collect();
    let mut many = std::collections::BTreeMap::new();
    let mut m = PerfMeter::default();
    m.frame(&many, 0.0, 60.0, None, profile_window);
    for (i, name) in names.iter().enumerate() {
        many.insert(*name, 0.001 * (i + 1) as f64);
    }
    m.frame(&many, 1.0, 60.0, None, profile_window);
    let r = m.shown().cloned().unwrap();
    assert_eq!(r.stages.len(), PERF_STAGES_MOST);
    assert_eq!(r.stages[0].0, format!("stage{:02}", PERF_STAGES_MOST + 5));
    m.stop();
    assert_eq!(m.shown(), None);
}

/// The GPU's time per pass is the difference of the renderer's sums over the half second,
/// per timed frame, the longest first; the meter asks for the sums as each half second
/// starts and says why there are none.
#[test]
fn the_perf_meter_gives_the_gpu_s_time_per_pass() {
    let total = |name: &str, secs: f64, frames: u32| PassTotal {
        name: name.to_string(),
        secs,
        frames,
    };
    let sums = |all: f64, main: f64, n: u32| {
        vec![
            total("(all passes)", all, n),
            total("main", main, n),
            total("shadow", 0.5, 3),
        ]
    };
    let by_name = |v: Vec<PassTotal>| -> std::collections::BTreeMap<String, PassTotal> {
        v.into_iter().map(|p| (p.name.clone(), p)).collect()
    };
    // 10 frames timed: 80 ms in all, 50 of them the main pass; the shadow pass not again
    let GpuTimes::Passes { frames, passes } =
        gpu_times(&by_name(sums(1.0, 0.6, 20)), &sums(1.08, 0.65, 30))
    else {
        panic!("no passes");
    };
    assert_eq!(frames, 10);
    let names: Vec<&str> = passes.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(names, ["(all passes)", "main"]);
    assert!((passes[0].1 - 8.0).abs() < 1e-3 && (passes[1].1 - 5.0).abs() < 1e-3);
    // the meter: the first frame asks for the sums, the next ones not until the half second
    // is over
    let mut m = PerfMeter::default();
    let totals = std::collections::BTreeMap::from([("render", 1.0)]);
    assert!(m.frame(&totals, 0.0, 60.0, None, profile_window));
    m.gpu(Some(sums(1.0, 0.6, 20)), false);
    assert_eq!(m.shown(), None);
    assert!(!m.frame(&totals, 0.2, 60.0, None, profile_window));
    assert!(m.frame(&totals, 0.6, 60.0, None, profile_window));
    m.gpu(Some(sums(1.08, 0.65, 30)), false);
    let Some(GpuTimes::Passes { frames, .. }) = m.shown().unwrap().gpu else {
        panic!("no passes");
    };
    assert_eq!(frames, 10);
    assert!(m.frame(&totals, 1.2, 60.0, None, profile_window));
    m.gpu(None, false);
    assert_eq!(m.shown().unwrap().gpu, Some(GpuTimes::NotOnThisCard));
    assert!(m.frame(&totals, 1.8, 60.0, None, profile_window));
    m.gpu(Some(sums(2.0, 1.0, 40)), true);
    assert_eq!(m.shown().unwrap().gpu, Some(GpuTimes::NotInDx9));
    // (the page's lines are made again with the GPU's answer)
    let lines = m.lines().unwrap();
    assert!(
        lines.iter().any(|l| l.value == "not in DirectX 9"),
        "{lines:?}"
    );
    // what the scene keeps on the card goes with the numbers too, and in the lines
    let memory = MemoryReading {
        textures: 1,
        ..Default::default()
    };
    m.memory(memory.clone());
    assert_eq!(m.shown().unwrap().memory, Some(memory));
    let lines = m.lines().unwrap();
    assert!(lines.iter().any(|l| l.label == "Textures"), "{lines:?}");
    let mut fresh = PerfMeter::default();
    fresh.memory(MemoryReading::default());
    assert_eq!(fresh.shown(), None);
}

/// The Perf page writes the frame's numbers and the stages, and waits for the first ones.
#[test]
fn the_perf_page_writes_the_frame_s_numbers_and_the_stages() {
    let lines = perf_lines(&perf_reading());
    let value = |label: &str| {
        lines
            .iter()
            .find(|l| l.label == label)
            .unwrap_or_else(|| panic!("no line {label}"))
            .value
            .clone()
    };
    assert_eq!(value("Frame time"), "16.67 ms");
    assert_eq!(value("Frame rate"), "60 fps");
    assert_eq!(value("1 % low"), "48 fps");
    assert_eq!(value("Measured over"), "30 frames");
    assert_eq!(value("render"), "6.20 ms");
    assert_eq!(value("traffic.tick"), "1.90 ms");
    assert_eq!(value("Timed frames"), "14");
    assert_eq!(value("(all passes)"), "7.90 ms");
    assert_eq!(value("mirrors: main"), "0.70 ms");
    // (the GPU's lines come before the stages', which can be many)
    let at = |label: &str| lines.iter().position(|l| l.label == label).unwrap();
    assert!(at("GPU, per timed frame") < at("Stages, per frame"));
    // where the passes are not timed the page says why
    for (gpu, why) in [
        (GpuTimes::NotInDx9, "not in DirectX 9"),
        (GpuTimes::NotOnThisCard, "not on this graphics card"),
        (
            GpuTimes::Passes {
                frames: 0,
                passes: Vec::new(),
            },
            "measuring",
        ),
    ] {
        let r = PerfReading {
            gpu: Some(gpu),
            ..perf_reading()
        };
        let lines = perf_lines(&r);
        let pass = lines.iter().find(|l| l.label == "Pass times").unwrap();
        assert_eq!(pass.value, why);
    }
    let r = PerfReading {
        gpu: None,
        ..perf_reading()
    };
    assert!(perf_lines(&r).iter().all(|l| !l.label.starts_with("GPU")));
    // what the scene keeps on the card, with the textures' budget, before the stages
    assert_eq!(value("Textures"), "812 MB of 1600 MB");
    assert_eq!(value("Meshes"), "143 MB");
    assert_eq!(value("Draw data"), "6.3 MB");
    // (the card's memory as the system tells it, in MiB; the rest in MB of 10^6 bytes)
    assert_eq!(value("Card's own memory"), "8192 MiB");
    assert!(at("Memory, as the game counts it") < at("Stages, per frame"));
    let r = PerfReading {
        memory: Some(MemoryReading {
            textures: 50_000_000,
            budget: None,
            card_mib: None,
            ..Default::default()
        }),
        ..perf_reading()
    };
    let small = perf_lines(&r);
    let textures = small.iter().find(|l| l.label == "Textures").unwrap();
    assert_eq!(textures.value, "50 MB");
    let card = small
        .iter()
        .find(|l| l.label == "Card's own memory")
        .unwrap();
    assert_eq!(card.value, "not known for this card");
    let r = PerfReading {
        memory: None,
        ..perf_reading()
    };
    assert!(perf_lines(&r).iter().all(|l| l.label != "Textures"));
    assert_eq!(
        (mb(0), mb(9_960_000), mb(10_400_000)),
        ("0.0 MB".into(), "10.0 MB".into(), "10 MB".into())
    );
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Perf.index()));
    assert_eq!(t.frame(0.0).panel.unwrap().perf, None);
    t.perf.show(perf_reading());
    assert_eq!(*t.frame(0.0).panel.unwrap().perf.unwrap(), lines);
    // (the panel closed and opened again: the numbers of before are not shown)
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::TogglePanel);
    assert_eq!(t.frame(0.0).panel.unwrap().perf, None);
}

/// A click on a variable's pin pins it to the top of the list, whatever the filter says,
/// and another lets it go; the pins are names, and stay when another object is chosen.
#[test]
fn a_pinned_variable_stays_at_the_top_of_the_list() {
    let mut t = tools();
    let names = strings(&["Door_Front", "Engine_RPM", "Velocity", "Wiper"]);
    let take = |t: &mut DevTools, program: usize| {
        t.sample.take(
            &reading(program, &names, &[1.0, 850.5, 12.0, 0.0], &[], &[]),
            0.0,
            |_| String::new(),
        )
    };
    take(&mut t, 1);
    // (the panel is closed: a click that comes late pins nothing)
    t.apply(DevEvent::PinVar(2));
    assert!(t.pinned().is_empty());
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::PinVar(2));
    t.apply(DevEvent::PinVar(9));
    assert_eq!(t.pinned(), ["velocity"]);
    let panel = t.frame(0.0).panel.unwrap();
    assert_eq!(*panel.pinned, [false, false, true, false]);
    assert_eq!(
        variable_rows(&panel.names, &panel.pinned, "", 4),
        [2, 0, 1, 3]
    );
    assert_eq!(
        variable_rows(&panel.names, &panel.pinned, "door", 4),
        [2, 0]
    );
    assert_eq!(variable_rows(&panel.names, &panel.pinned, "zzz", 4), [2]);
    // another object with a variable of that name has it pinned too
    t.sample.clear();
    take(&mut t, 2);
    assert_eq!(
        *t.frame(0.0).panel.unwrap().pinned,
        [false, false, true, false]
    );
    t.apply(DevEvent::PinVar(0));
    assert_eq!(t.pinned(), ["velocity", "door_front"]);
    let panel = t.frame(0.0).panel.unwrap();
    assert_eq!(
        variable_rows(&panel.names, &panel.pinned, "", 4),
        [0, 2, 1, 3]
    );
    t.apply(DevEvent::PinVar(2));
    assert_eq!(t.pinned(), ["door_front"]);
    // no more than the most are pinned
    let many: Vec<String> = (0..PINS_MOST + 5).map(|i| format!("v{i}")).collect();
    let values = vec![0.0; many.len()];
    t.sample.clear();
    t.sample
        .take(&reading(3, &many, &values, &[], &[]), 0.0, |_| {
            String::new()
        });
    for i in 0..many.len() {
        t.apply(DevEvent::PinVar(i));
    }
    assert_eq!(t.pinned().len(), PINS_MOST);
}

/// The graph keeps the pinned variables' values of the readings, in the order they were
/// pinned and no more than the most, over the last seconds of the simulation's time.
#[test]
fn the_graph_keeps_the_pinned_variables_values() {
    let names = strings(&[
        "Door_Front",
        "Engine_RPM",
        "Velocity",
        "Wiper",
        "Gear",
        "Brake",
    ]);
    let mut sample = Sample::default();
    let mut h = History::default();
    let take = |sample: &mut Sample, h: &mut History, pins: &[&str], t: f64, values: &[f32]| {
        sample.take(&reading(1, &names, values, &[], &[]), t, |_| String::new());
        let pins: Vec<String> = pins.iter().map(|p| p.to_string()).collect();
        h.take(None, &pins, sample, t);
    };
    // nothing pinned: no graph
    take(&mut sample, &mut h, &[], 0.0, &[0.0; 6]);
    assert_eq!(h.graph(), None);
    // pinned in this order, one of a name the object has not
    let pins = ["velocity", "nothing", "door_front"];
    for i in 0..=10 {
        let t = 1.0 + f64::from(i) * 0.1;
        take(
            &mut sample,
            &mut h,
            &pins,
            t,
            &[1.0, 800.0, i as f32, 0.0, 0.0, 0.0],
        );
    }
    let g = h.graph().unwrap();
    let names_of: Vec<&str> = g.lines.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names_of, ["Velocity", "Door_Front"]);
    let v = &g.lines[0];
    assert_eq!((v.min, v.max), (Some(0.0), Some(10.0)));
    assert_eq!(v.points.len(), 11);
    // (the newest at the right, up its range; a value that stays the same across the middle)
    assert_eq!(v.points.last().unwrap(), &Vec2::new(1.0, 1.0));
    assert_eq!(v.points[0].y, 0.0);
    assert!((v.points[0].x - (1.0 - 1.0 / HISTORY_S as f32)).abs() < 1e-4);
    assert!(g.lines[1].points.iter().all(|p| p.y == 0.5));
    // (each line says which value it is, for the pin's colour)
    assert_eq!((v.value, g.lines[1].value), (2, 0));
    assert!(g.marks.is_empty());
    // no more than the most are drawn
    let all: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    take(&mut sample, &mut h, &all, 3.0, &[0.0; 6]);
    assert_eq!(h.graph().unwrap().lines.len(), GRAPHED_MOST);
    // a variable that stays pinned keeps its points; one let go goes
    take(&mut sample, &mut h, &["velocity"], 3.5, &[0.0; 6]);
    let g = h.graph().unwrap();
    assert_eq!(g.lines.len(), 1);
    assert_eq!(g.lines[0].points.len(), 13);
}

/// The graph forgets what is older than its time, keeps a point at most every sixtieth of a
/// second, marks the commands, and starts afresh for another object or a time that went
/// back.
#[test]
fn the_graph_keeps_its_time_and_marks_the_commands() {
    let names = strings(&["Velocity"]);
    let mut sample = Sample::default();
    let mut h = History::default();
    let pins = vec!["velocity".to_string()];
    let take = |sample: &mut Sample, h: &mut History, program: usize, t: f64, v: f32| {
        sample.take(&reading(program, &names, &[v], &[], &[]), t, |_| {
            String::new()
        });
        h.take(None, &pins, sample, t);
    };
    // 240 frames a second for a second: 60 points
    for i in 0..240 {
        take(&mut sample, &mut h, 1, f64::from(i) / 240.0, i as f32);
    }
    let n = h.kept()[0];
    assert!((59..=61).contains(&n), "{n}");
    h.mark(0.5);
    // further than the graph's time: the old points and the mark are gone
    take(&mut sample, &mut h, 1, 0.5 + HISTORY_S + 0.1, 1.0);
    let g = h.graph().unwrap();
    assert!(g.marks.is_empty());
    assert!(g.lines[0].points.iter().all(|p| p.x >= 0.0));
    assert!(h.kept()[0] < n);
    h.mark(HISTORY_S + 0.6);
    assert_eq!(h.graph().unwrap().marks.len(), 1);
    // a value that is no number leaves a gap, and counts for no range
    take(&mut sample, &mut h, 1, HISTORY_S + 1.0, f32::NAN);
    let g = h.graph().unwrap();
    assert!(g.lines[0].points.last().unwrap().y.is_nan());
    assert!(g.lines[0].min.unwrap().is_finite());
    // another object: afresh
    sample.clear();
    take(&mut sample, &mut h, 2, HISTORY_S + 2.0, 5.0);
    let g = h.graph().unwrap();
    assert_eq!(g.lines[0].points.len(), 1);
    assert!(g.marks.is_empty());
    // the time went back (the session was loaded again): afresh
    take(&mut sample, &mut h, 2, 1.0, 6.0);
    assert_eq!(h.graph().unwrap().lines[0].points.len(), 1);
    // the player sits in another vehicle of the same type (the same names): afresh
    h.take(Some(7), &pins, &sample, 1.5);
    h.take(Some(7), &pins, &sample, 1.6);
    assert_eq!(h.graph().unwrap().lines[0].points.len(), 2);
    h.take(Some(8), &pins, &sample, 1.7);
    assert_eq!(h.graph().unwrap().lines[0].points.len(), 1);
    h.clear();
    assert_eq!(h.graph(), None);
}

/// The panel has the graph on the Variables page only, and only with a pinned variable.
#[test]
fn the_variables_page_shows_the_graph_of_the_pinned_variables() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["Door_Front", "Velocity"]);
    t.sample
        .take(&reading(1, &names, &[1.0, 12.0], &[], &[]), 0.0, |_| {
            String::new()
        });
    t.take_history(None, 0.0);
    assert_eq!(t.frame(0.0).panel.unwrap().graph, None);
    t.apply(DevEvent::PinVar(1));
    t.take_history(None, 0.1);
    let graph = t.frame(0.0).panel.unwrap().graph.unwrap();
    assert_eq!(graph.lines[0].name, "Velocity");
    t.apply(DevEvent::Tab(Tab::Text.index()));
    assert_eq!(t.frame(0.0).panel.unwrap().graph, None);
}

/// A graph's line is thinned to its first, lowest, highest and last point of each of its
/// columns, in their order, as it is made, and breaks where a value was no number.
#[test]
fn a_graph_line_is_thinned_and_keeps_its_peaks() {
    let names = strings(&["Velocity"]);
    let pins = vec!["velocity".to_string()];
    let mut sample = Sample::default();
    let mut h = History::default();
    // 20 s at 60 points a second, a single high point in the middle
    for i in 0..1200 {
        let t = f64::from(i) / 60.0 + 0.001;
        let v = if i == 600 { 1.0 } else { 0.25 };
        sample.take(&reading(1, &names, &[v], &[], &[]), t, |_| String::new());
        h.take(None, &pins, &sample, t);
    }
    assert_eq!(h.kept(), [1200]);
    let line = &h.graph().unwrap().lines[0];
    assert!(
        line.points.len() <= 4 * GRAPH_COLUMNS as usize,
        "{}",
        line.points.len()
    );
    assert!(line.points.iter().any(|p| p.y == 1.0));
    assert_eq!(line.points.last().unwrap().x, 1.0);
    // (across goes on, never back)
    assert!(line.points.windows(2).all(|w| w[0].x <= w[1].x));
    // a value that is no number: a gap between two pieces
    let mut h = History::default();
    for (i, v) in [0.1, f32::NAN, 0.2].into_iter().enumerate() {
        let t = i as f64;
        sample.take(&reading(2, &names, &[v], &[], &[]), t, |_| String::new());
        h.take(None, &pins, &sample, t);
    }
    let ys: Vec<bool> = h.graph().unwrap().lines[0]
        .points
        .iter()
        .map(|p| p.y.is_finite())
        .collect();
    assert_eq!(ys, [true, false, true]);
}

/// The pin of a graphed variable takes its line's colour: the frame says which line.
#[test]
fn the_frame_says_which_line_a_pinned_variable_is() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["Door_Front", "Velocity", "Wiper"]);
    t.sample.take(
        &reading(1, &names, &[1.0, 12.0, 0.0], &[], &[]),
        0.0,
        |_| String::new(),
    );
    t.apply(DevEvent::PinVar(2));
    t.apply(DevEvent::PinVar(1));
    t.take_history(None, 0.1);
    let panel = t.frame(0.0).panel.unwrap();
    assert_eq!(panel.graphed, [None, Some(1), Some(0)]);
    t.apply(DevEvent::Tab(Tab::Text.index()));
    assert_eq!(t.frame(0.0).panel.unwrap().graphed, [None; 3]);
}

/// A click on the pin at a line's left pins, and one on the rest of the line edits.
#[test]
fn the_pin_and_the_line_take_their_own_clicks() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["Door_Front", "Engine_RPM"]);
    t.sample
        .take(&reading(1, &names, &[1.0, 850.5], &[], &[]), 0.0, |_| {
            String::new()
        });
    let frame = t.frame(0.0);
    let panel = panel_rect(SIZE);
    // (the first line of the list: below the title, the pages' buttons and the filter)
    let y = panel.y + 12.0 + BODY_TOP + 28.0 + 8.0 + 11.0;
    assert_eq!(
        click(&frame, Vec2::new(panel.x + 12.0 + 9.0, y)),
        [DevEvent::PinVar(0)]
    );
    assert_eq!(
        click(&frame, Vec2::new(panel.center().x, y)),
        [DevEvent::EditVar(0)]
    );
}

/// While a record is written the chosen vehicle's triggers are wanted too, and those that
/// ran are in the record as event lines, each followed by the macros it ran, after the
/// object's line.
#[test]
fn a_record_holds_the_triggers_that_ran() {
    let dir = std::env::temp_dir().join(format!("depot_dev_record_ev_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut t = tools();
    assert_eq!(t.wants_trace(), None);
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    // (the panel is closed: the record alone asks for the trace)
    assert_eq!(t.wants_trace(), Some(Target::Player));
    t.target = Target::Scenery(4);
    assert_eq!(t.wants_trace(), None);
    t.target = Target::Player;
    let mut rec = t.recording.take().unwrap();
    assert_eq!(t.wants_trace(), None);
    // (no trigger ran: nothing is written, not even the object's line)
    rec.triggers(at(99, 1.9), no_triggers()).unwrap();
    rec.triggers(
        at(100, 2.0),
        [
            ("bus_doorfront0", vec!["door_front"]),
            ("kw_m_enginestart", Vec::new()),
        ],
    )
    .unwrap();
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    s.take(&reading(1, &names, &[1.0, 2.0], &[], &[]), 1.0, |_| {
        String::new()
    });
    // (the first reading after the object's line still holds every value)
    s.take(&reading(1, &names, &[1.0, 2.0], &[], &[]), 2.0, |_| {
        String::new()
    });
    rec.write(at(100, 2.0), &s, None).unwrap();
    rec.triggers(at(101, 2.1), [("horn", Vec::new())]).unwrap();
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let json = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    assert_eq!(lines.len(), 7, "{text}");
    assert_eq!(lines[0]["t"], "run");
    assert_eq!(
        lines[1],
        json(r#"{"t":"obj","frame":100,"name":"Player's vehicle"}"#)
    );
    assert_eq!(
        lines[2],
        json(r#"{"t":"ev","frame":100,"kind":"trigger","name":"bus_doorfront0"}"#)
    );
    // (the macro the trigger's block ran comes right after it)
    assert_eq!(
        lines[3],
        json(r#"{"t":"ev","frame":100,"kind":"macro","name":"door_front"}"#)
    );
    assert_eq!(
        lines[4],
        json(r#"{"t":"ev","frame":100,"kind":"trigger","name":"kw_m_enginestart"}"#)
    );
    assert_eq!(
        lines[5],
        json(r#"{"t":"snap","frame":100,"sim_s":2.0,"vars":{"a":1.0,"b":2.0}}"#)
    );
    assert_eq!(
        lines[6],
        json(r#"{"t":"ev","frame":101,"kind":"trigger","name":"horn"}"#)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A snapshot of the record holds what changed in the reading it is made from, or all of
/// the object for its first one.
#[test]
fn a_record_s_snapshot_holds_what_changed() {
    use omsi_devtools_proto::VarValue;
    let names = strings(&["a", "b"]);
    let text_names = strings(&["label"]);
    let mut s = Sample::default();
    let texts = strings(&["92"]);
    s.take(
        &reading(1, &names, &[1.0, 2.0], &text_names, &texts),
        1.0,
        |_| String::new(),
    );
    let all = snapshot(&s, 10, 0.5, true);
    assert_eq!((all.frame, all.sim_time_s), (10, 0.5));
    assert_eq!(
        all.vars,
        [
            ("a".into(), VarValue::Float(1.0)),
            ("b".into(), VarValue::Float(2.0)),
            ("label".into(), VarValue::Text("92".into())),
        ]
    );
    assert!(snapshot(&s, 10, 0.5, false).vars.is_empty());
    let texts = strings(&["N92"]);
    s.take(
        &reading(1, &names, &[1.0, 5.0], &text_names, &texts),
        2.0,
        |_| String::new(),
    );
    assert_eq!(
        snapshot(&s, 11, 0.6, false).vars,
        [
            ("b".into(), VarValue::Float(5.0)),
            ("label".into(), VarValue::Text("N92".into())),
        ]
    );
    // (nothing changed in the next reading: nothing to write)
    s.take(
        &reading(1, &names, &[1.0, 5.0], &text_names, &texts),
        3.0,
        |_| String::new(),
    );
    assert!(snapshot(&s, 12, 0.7, false).vars.is_empty());
}

/// What a reading holds that was not written (the game stood still) is in the next
/// snapshot, and another vehicle under the same choice (the player changed buses) gets its
/// own line and all its values.
#[test]
fn a_record_loses_nothing_over_a_pause_or_a_change_of_vehicle() {
    let dir = std::env::temp_dir().join(format!("depot_dev_pause_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    let none = |_: usize| String::new();
    s.take(&reading(1, &names, &[1.0, 2.0], &[], &[]), 1.0, none);
    assert!(
        rec.names_next(Target::Player),
        "a new record names its object"
    );
    rec.write(at(100, 2.0), &s, None).unwrap();
    assert!(!rec.names_next(Target::Player), "the same object: no title");
    // paused: `a` changes in a reading that is not written
    s.take(&reading(1, &names, &[7.0, 2.0], &[], &[]), 2.0, none);
    rec.stood_still();
    // running again, nothing changes in this reading
    s.take(&reading(1, &names, &[7.0, 2.0], &[], &[]), 3.0, none);
    // (the same object: its name is not asked for)
    rec.write(
        RecordAt {
            label: &|| unreachable!("no title is due"),
            ..at(101, 2.1)
        },
        &s,
        None,
    )
    .unwrap();
    // the player sits in another bus: the reading starts afresh
    let other = strings(&["x"]);
    s.take(&reading(2, &other, &[4.0], &[], &[]), 4.0, none);
    rec.another_object();
    assert!(rec.names_next(Target::Player), "another vehicle is named");
    rec.write(at(102, 2.2), &s, None).unwrap();
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 6, "{text}");
    assert_eq!(lines[3]["vars"]["a"], 7.0, "{text}");
    assert_eq!(lines[3]["vars"]["b"], 2.0, "{text}");
    assert_eq!(lines[4]["t"], "obj", "{text}");
    assert_eq!(lines[5]["vars"]["x"], 4.0, "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A record is a file of JSON lines: its header, the object watched with all its values,
/// then what changes; another object chosen has its own line and all its values again.
#[test]
fn a_record_is_written_as_json_lines() {
    let dir = std::env::temp_dir().join(format!("depot_dev_record_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "0.3.0 (test)").unwrap();
    assert!(rec.file_name().starts_with("run-") && rec.file_name().ends_with(".jsonl"));
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    s.take(&reading(1, &names, &[1.0, 2.0], &[], &[]), 1.0, |_| {
        String::new()
    });
    rec.write(at(100, 2.0), &s, None).unwrap();
    s.take(&reading(1, &names, &[1.0, 3.0], &[], &[]), 2.0, |_| {
        String::new()
    });
    rec.write(at(101, 2.1), &s, None).unwrap();
    // (a frame in which nothing changed writes no line)
    s.take(&reading(1, &names, &[1.0, 3.0], &[], &[]), 3.0, |_| {
        String::new()
    });
    rec.write(at(102, 2.2), &s, None).unwrap();
    let other = strings(&["x"]);
    s.clear();
    s.take(&reading(2, &other, &[9.0], &[], &[]), 4.0, |_| {
        String::new()
    });
    rec.write(
        RecordAt {
            target: Target::Traffic(7),
            label: &|| "AI vehicle: Golf/golf.ovh".to_string(),
            frame: 103,
            sim_s: 2.3,
        },
        &s,
        None,
    )
    .unwrap();
    assert!(!rec.full());
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let json = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    assert_eq!(lines.len(), 6, "{text}");
    assert_eq!(lines[0]["t"], "run");
    assert_eq!(lines[0]["build"], "0.3.0 (test)");
    assert_eq!(
        lines[1],
        json(r#"{"t":"obj","frame":100,"name":"Player's vehicle"}"#)
    );
    assert_eq!(
        lines[2],
        json(r#"{"t":"snap","frame":100,"sim_s":2.0,"vars":{"a":1.0,"b":2.0}}"#)
    );
    assert_eq!(
        lines[3],
        json(r#"{"t":"snap","frame":101,"sim_s":2.1,"vars":{"b":3.0}}"#)
    );
    assert_eq!(
        lines[4],
        json(r#"{"t":"obj","frame":103,"name":"AI vehicle: Golf/golf.ovh"}"#)
    );
    assert_eq!(
        lines[5],
        json(r#"{"t":"snap","frame":103,"sim_s":2.3,"vars":{"x":9.0}}"#)
    );
    // (no command line: reading and recording change nothing, the run stays a 1:1 run)
    assert!(lines.iter().all(|l| l["t"] != "cmd"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Where a record's lines of the player's vehicle stand in the frame `frame`, `sim_s`
/// seconds into the simulation.
fn at(frame: u64, sim_s: f64) -> RecordAt<'static> {
    RecordAt {
        target: Target::Player,
        label: &player_s,
        frame,
        sim_s,
    }
}

/// A record holds the chosen vehicle's physics in its first snapshot and then ten times a
/// second of the simulation, as the Physics page reads it, its numbers rounded.
#[test]
fn a_record_holds_the_vehicle_s_physics_ten_times_a_second() {
    let dir = std::env::temp_dir().join(format!("depot_dev_record_phys_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    let names = strings(&["a"]);
    let mut s = Sample::default();
    let physics = physics_reading();
    // the first snapshot of an object holds its physics
    assert!(rec.physics_due(Target::Player, 2.0));
    s.take(&reading(1, &names, &[1.0], &[], &[]), 1.0, |_| {
        String::new()
    });
    rec.write(at(100, 2.0), &s, Some(&physics)).unwrap();
    // then not before a tenth of a second has passed in the simulation
    assert!(!rec.physics_due(Target::Player, 2.05));
    s.take(&reading(1, &names, &[2.0], &[], &[]), 2.0, |_| {
        String::new()
    });
    rec.write(at(101, 2.05), &s, None).unwrap();
    assert!(!rec.physics_due(Target::Player, 2.099));
    assert!(rec.physics_due(Target::Player, 2.0 + PHYSICS_EVERY_MS as f64 / 1000.0));
    // (a snapshot with the physics alone, nothing else changed, is a line too)
    s.take(&reading(1, &names, &[2.0], &[], &[]), 3.0, |_| {
        String::new()
    });
    rec.write(at(102, 2.1), &s, Some(&physics)).unwrap();
    // another object, or the simulation's time going back, wants them again at once
    assert!(rec.physics_due(Target::Traffic(7), 2.12));
    assert!(rec.physics_due(Target::Player, 1.0));
    let path = rec.path.clone();
    rec.end().unwrap();
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 5);
    let phys = &lines[2]["phys"];
    assert_eq!(
        phys["position"],
        serde_json::json!([1204.25, -310.5, 41.02])
    );
    assert_eq!(phys["heading_deg"], 91.5);
    assert_eq!(phys["speed_ms"], 10.0);
    assert_eq!(phys["steer_deg"], 3.25);
    assert_eq!(phys["controls"], serde_json::json!([0.5, 0.0, 0.0, 0.125]));
    assert_eq!(phys["grade_pct"], 1.5);
    assert_eq!(phys["skidding"], false);
    assert_eq!(phys["joints_deg"], serde_json::json!([-12.5]));
    // (the pitch is a float32: rounded, it reads as written)
    assert_eq!(phys["pitch_deg"], -0.4);
    assert_eq!(phys["accel"], serde_json::json!([0.1, 0.85, 0.0]));
    let axles = phys["wheels"].as_array().unwrap();
    assert_eq!(axles.len(), 2, "two axles");
    assert_eq!(axles[1].as_array().unwrap().len(), 2, "left and right");
    assert_eq!(
        axles[1][0],
        serde_json::json!({"rpm": 212.4, "suspension_m": 0.0314, "load_n": 34000.0,
            "on_ground": true, "tyre": "slip"})
    );
    assert!(lines[3].get("phys").is_none(), "{}", lines[3]);
    assert_eq!(lines[4]["sim_s"], 2.1);
    assert!(lines[4].get("vars").is_none(), "{}", lines[4]);
    assert_eq!(lines[4]["phys"]["speed_ms"], 10.0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The physics a record holds is what the Physics page reads, less what does not change.
#[test]
fn the_record_s_physics_is_the_page_s_reading() {
    let r = physics_reading();
    let p = physics_snapshot(&r);
    assert_eq!(p.position, r.position);
    assert_eq!(p.speed_ms, r.speed_ms);
    assert_eq!(p.wheels.len(), 2, "per axle");
    assert_eq!(p.wheels[0][1].load_n, Some(20500.0));
    let mut kinematic = r.clone();
    for axle in kinematic.wheels.iter_mut() {
        for w in axle.iter_mut() {
            w.tyre = None;
        }
    }
    let p = physics_snapshot(&kinematic);
    assert!(p
        .wheels
        .iter()
        .flatten()
        .all(|w| w.load_n.is_none() && w.tyre.is_none()));
}

/// The Record button asks the game for a record; while one is written the badge says so,
/// and the readings go on with the panel closed.
#[test]
fn the_record_button_and_the_badge_while_recording() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let panel = panel_rect(SIZE);
    // (the button: at the right of the title's line)
    let button = Vec2::new(panel.right() - 12.0 - 36.0, panel.y + 12.0 + 26.0 + 11.0);
    assert_eq!(click(&t.frame(0.0), button), [DevEvent::ToggleRecord]);
    // (the event itself changes nothing in the tools: the game opens the file)
    t.apply(DevEvent::ToggleRecord);
    assert!(t.recording.is_none());
    assert_eq!(t.frame(0.0).badge, BADGE);
    let dir = std::env::temp_dir().join(format!("depot_dev_badge_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    let frame = t.frame(0.0);
    assert_eq!(frame.badge, BADGE_RECORDING);
    let p = frame.panel.as_ref().unwrap();
    assert!(p.recording);
    assert!(matches!(
        p.record_note.as_ref().unwrap(),
        RecordNote::Recording { file } if file.starts_with("run-")
    ));
    let names = strings(&["a"]);
    t.sample
        .take(&reading(1, &names, &[1.0], &[], &[]), 0.0, |_| {
            String::new()
        });
    t.apply(DevEvent::TogglePanel);
    assert_eq!(t.sample.values, [1.0]);
    assert_eq!(t.frame(0.0).badge, BADGE_RECORDING);
    // a changed run stays marked as one while it is recorded
    t.applied = 1;
    assert_eq!(t.frame(0.0).badge, BADGE_CHANGED_RECORDING);
    let text = badge_text(&BADGE_CHANGED_RECORDING);
    assert!(text.contains("changed") && text.contains("REC"));
    t.recording.take().unwrap().end().unwrap();
    assert_eq!(t.frame(0.0).badge, BADGE_CHANGED);
    std::fs::remove_dir_all(&dir).unwrap();
}

fn set(name: &str, value: f32) -> omsi_devtools_proto::Command {
    omsi_devtools_proto::Command::SetVariable {
        name: name.into(),
        value: omsi_devtools_proto::VarValue::Float(value),
    }
}

#[test]
fn a_typed_number_takes_a_point_or_a_comma_and_must_be_finite() {
    assert_eq!(parse_number("0.8"), Some(0.8));
    assert_eq!(parse_number(" 0,8 "), Some(0.8));
    assert_eq!(parse_number("-3"), Some(-3.0));
    assert_eq!(parse_number("1e3"), Some(1000.0));
    assert_eq!(parse_number(""), None);
    assert_eq!(parse_number("abc"), None);
    assert_eq!(parse_number("NaN"), None);
    assert_eq!(parse_number("inf"), None);
    assert_eq!(parse_number("1e99"), None);
}

/// What is typed becomes the protocol's command only when it passes its check: a number
/// for a numeric variable, a text without control characters, a name that is no path.
#[test]
fn a_typed_value_becomes_a_checked_command() {
    use omsi_devtools_proto::{Command, VarValue};
    let mut e = Edit::open(EditTarget::Number(0), "throttle_in", "");
    e.type_text("0,8\n\u{7}");
    assert_eq!(e.text, "0,8");
    assert_eq!(e.command(), Ok(set("throttle_in", 0.8)));
    e.type_text(&"9".repeat(100));
    assert_eq!(e.text.chars().count(), NUMBER_MAX);
    e.text = "fast".into();
    assert_eq!(e.command(), Err(CommandNote::NotANumber("fast".into())));
    e.text = "1".into();
    e.name = "../x".into();
    assert!(e.command().is_err());
    let mut t = Edit::open(EditTarget::Text(0), "ident", "");
    t.type_text("B-AB 1234");
    assert_eq!(
        t.command(),
        Ok(Command::SetVariable {
            name: "ident".into(),
            value: VarValue::Text("B-AB 1234".into())
        })
    );
}

/// A command sets the one variable it names, and nothing when the object has none of that
/// name.
#[test]
fn a_command_sets_the_variable_it_names() {
    use omsi_devtools_proto::{Command, VarValue};
    let mut v = script_test_vehicle("{frame}\n{end}\n", "speed\nother\n", "label\n");
    let before = v.state.vars.clone();
    assert_eq!(apply_to(&mut v, &set("other", 7.5)), Outcome::Applied);
    assert_eq!(v.var("other"), Some(7.5));
    let changed: Vec<usize> = (0..before.len())
        .filter(|&i| before[i].to_bits() != v.state.vars[i].to_bits())
        .collect();
    assert_eq!(changed.len(), 1);
    assert_eq!(apply_to(&mut v, &set("nothing", 1.0)), Outcome::UnknownName);
    let text = Command::SetVariable {
        name: "label".into(),
        value: VarValue::Text("92".into()),
    };
    assert_eq!(apply_to(&mut v, &text), Outcome::Applied);
    assert_eq!(v.str_var("label"), "92");
    let no_text = Command::SetVariable {
        name: "speed".into(),
        value: VarValue::Text("92".into()),
    };
    assert_eq!(apply_to(&mut v, &no_text), Outcome::UnknownName);
    assert_eq!(
        apply_to(&mut v, &Command::Reload { file_index: 0 }),
        Outcome::Unsupported
    );
    // a state that has no slot for a string the program names: nothing written, no failure
    v.state.str_vars.clear();
    assert_eq!(apply_to(&mut v, &text), Outcome::Gone);
}

/// The readings of the inspector leave a vehicle's run as it is: two vehicles of the same
/// script and seed, one of them read every frame, hold the same values after the same
/// frames. (What a 1:1 run needs of the tools while no command is sent; the reading borrows
/// the vehicle without the right to change it, so the compiler holds it to that too.)
#[test]
fn a_vehicle_read_every_frame_runs_as_one_that_is_not() {
    let script =
        "{frame}\n(L.L.speed) 1.5 + (S.L.speed)\n(L.L.speed) (L.L.other) * (S.L.other)\n{end}\n";
    let mut plain = script_test_vehicle(script, "speed\nother\n", "label\n");
    let mut watched = script_test_vehicle(script, "speed\nother\n", "label\n");
    plain.set_var("other", 1.0);
    watched.set_var("other", 1.0);
    let mut s = Sample::default();
    for frame in 0..120 {
        plain.update(1.0 / 60.0);
        watched.update(1.0 / 60.0);
        read_vehicle(&watched, &mut s, frame as f64 / 60.0);
    }
    // (the script's own variables; the built-in ones that differ from one vehicle to the
    // next, such as its random numbers, are no part of the comparison)
    for name in ["speed", "other"] {
        assert_eq!(
            plain.var(name).unwrap().to_bits(),
            watched.var(name).unwrap().to_bits(),
            "{name}"
        );
    }
    assert_eq!(plain.state.str_vars, watched.state.str_vars);
    assert!(plain.var("speed").unwrap() > 0.0);
}

/// A click on a line starts typing its value; Enter makes it a command that waits for the
/// start of the next frame; Escape or a click elsewhere drops it. Nothing waits until Enter.
#[test]
fn a_value_is_typed_and_sent_with_enter() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["door", "throttle_in"]);
    let text_names = strings(&["ident"]);
    let texts = strings(&["B-AB 1234"]);
    t.sample.take(
        &reading(1, &names, &[1.0, 0.42], &text_names, &texts),
        0.0,
        |_| String::new(),
    );
    // (the second line of the list: below the filter's field)
    let panel = panel_rect(SIZE);
    let second = Vec2::new(
        panel.center().x,
        panel.y + 12.0 + BODY_TOP + 36.0 + 22.0 + 11.0,
    );
    assert_eq!(click(&t.frame(0.0), second), [DevEvent::EditVar(1)]);
    t.apply(DevEvent::EditVar(1));
    let edit = t.edit.clone().unwrap();
    assert_eq!(
        (edit.name.as_str(), edit.text.as_str()),
        ("throttle_in", "0.42")
    );
    assert_eq!(t.frame(0.0).panel.unwrap().edit, Some(edit));
    // (the field has the keyboard: the keys are not the game's)
    assert_eq!(t.key(KeyCode::KeyW, true), KeyAnswer::Taken);
    for _ in 0..4 {
        assert_eq!(t.key(KeyCode::Backspace, true), KeyAnswer::Taken);
    }
    assert!(t.type_text("0.8"));
    assert!(t.pending.is_empty());
    assert_eq!(t.key(KeyCode::Enter, true), KeyAnswer::Taken);
    assert!(t.edit.is_none());
    assert_eq!(
        t.pending,
        [Pending {
            part: 0,
            target: Target::Player,
            label: "Player's vehicle".into(),
            command: set("throttle_in", 0.8),
        }]
    );
    assert_eq!(t.applied, 0);
    assert_eq!(t.frame(0.0).badge, BADGE);
    // a value that is no number stays in its field, and nothing more waits
    t.apply(DevEvent::EditVar(0));
    t.edit.as_mut().unwrap().text = "open".into();
    t.key(KeyCode::Enter, true);
    assert!(t.edit.is_some());
    assert_eq!(t.pending.len(), 1);
    assert!(t.status().to_string().contains("is not a number"));
    assert_eq!(t.key(KeyCode::Escape, true), KeyAnswer::Taken);
    assert!(t.edit.is_none());
    // Enter on a value nobody typed over sends nothing (the field holds the shortened
    // value, not the variable's own)
    t.apply(DevEvent::EditVar(1));
    t.key(KeyCode::Enter, true);
    assert!(t.edit.is_none());
    assert_eq!(t.pending.len(), 1);
    // the lines became another vehicle's: a value being typed is dropped
    t.apply(DevEvent::EditVar(1));
    t.reading_afresh();
    assert!(t.edit.is_none());
    // a click elsewhere drops a value being typed
    t.apply(DevEvent::EditText(0));
    assert_eq!(t.edit.as_ref().unwrap().text, "B-AB 1234");
    assert_eq!(t.edit.as_ref().unwrap().target, EditTarget::Text(0));
    t.unfocus(false, false);
    assert!(t.edit.is_none());
    assert_eq!(t.pending.len(), 1);
    // (a line the list does not have starts nothing)
    t.apply(DevEvent::EditVar(40));
    assert!(t.edit.is_none());
}

/// Once the game applied a command the run is marked: the badge and the status line say
/// it is no 1:1 run, for the rest of the run. A refused command marks nothing.
#[test]
fn an_applied_command_marks_the_run() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    assert_eq!(t.status().to_string(), "Click a value to change it");
    let pending = Pending {
        part: 0,
        target: Target::Player,
        label: "Player's vehicle".into(),
        command: set("throttle_in", 0.8),
    };
    t.command_done(&pending, Outcome::UnknownName, 5119);
    assert_eq!(t.applied, 0);
    assert_eq!(
        t.status().to_string(),
        "throttle_in = 0.8: no such variable"
    );
    assert_eq!(t.frame(0.0).badge, BADGE);
    assert!(!t.frame(0.0).panel.unwrap().changed);
    t.command_done(&pending, Outcome::Gone, 5119);
    assert_eq!(t.applied, 0);
    t.command_done(&pending, Outcome::Applied, 5120);
    assert_eq!(t.applied, 1);
    assert_eq!(
        t.status().to_string(),
        "Commands applied: 1 · not a 1:1 run · throttle_in = 0.8 at frame 5120"
    );
    assert_eq!(t.frame(0.0).badge, BADGE_CHANGED);
    assert!(t.frame(0.0).panel.unwrap().changed);
    t.apply(DevEvent::TogglePanel);
    assert_eq!(t.frame(0.0).badge, BADGE_CHANGED);
}

/// The start of a frame hands each waiting command to its one object, once, after checking
/// its shape again there; one that does not pass reaches no object. With nothing waiting
/// nothing is handed on. (The game calls this from one place, with the tools it has only in
/// developer mode.)
#[test]
fn the_frame_s_start_applies_each_waiting_command_to_its_object_only() {
    use omsi_devtools_proto::{Command, VarValue};
    let script = "{frame}\n(L.L.a) (S.L.b)\n{end}\n";
    let mut player = script_test_vehicle(script, "a\nb\n", "label\n");
    let mut other = script_test_vehicle(script, "a\nb\n", "label\n");
    let mut t = tools();
    let mut calls = 0;
    t.begin_frame(1, |_, _, _| {
        calls += 1;
        Outcome::Applied
    });
    assert_eq!((calls, t.applied), (0, 0));
    let wait = |target, command| Pending {
        part: 0,
        target,
        label: "x".into(),
        command,
    };
    t.pending = vec![
        wait(Target::Placed(7), set("a", 0.5)),
        // (queued by whoever: not finite, too long, a path for a name)
        wait(Target::Placed(7), set("a", f32::NAN)),
        wait(
            Target::Placed(7),
            Command::SetVariable {
                name: "label".into(),
                value: VarValue::Text("x".repeat(5000)),
            },
        ),
        wait(Target::Placed(7), set("../a", 1.0)),
        wait(Target::Placed(7), Command::Reload { file_index: 0 }),
        wait(Target::Placed(8), set("a", 0.25)),
    ];
    let mut seen = Vec::new();
    t.begin_frame(2, |target, _, command| {
        seen.push(target);
        match target {
            Target::Player => apply_to(&mut player, command),
            Target::Placed(7) => apply_to(&mut other, command),
            _ => Outcome::Gone,
        }
    });
    assert_eq!(seen, [Target::Placed(7), Target::Placed(8)]);
    assert_eq!((other.var("a"), player.var("a")), (Some(0.5), Some(0.0)));
    assert_eq!(other.str_var("label"), "");
    assert_eq!(t.applied, 1);
    assert!(t.pending.is_empty());
}

/// A record started after a command was applied says that the run was changed before it:
/// its commands are no lines of that record.
#[test]
fn a_record_started_in_a_changed_run_is_marked() {
    let dir = std::env::temp_dir().join(format!("depot_dev_late_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    rec.changed_before(300, 2).unwrap();
    assert_eq!(rec.commands(), 0);
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!(
        last,
        serde_json::from_str::<serde_json::Value>(r#"{"t":"changed","frame":300,"commands":2}"#)
            .unwrap()
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A value changed while the game stands still is in the next snapshot: after a command's
/// line the object's values are written whole again.
#[test]
fn the_snapshot_after_a_command_holds_every_value() {
    let dir = std::env::temp_dir().join(format!("depot_dev_whole_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    let read = |s: &mut Sample, a: f32, now: f64| {
        s.take(&reading(1, &names, &[a, 2.0], &[], &[]), now, |_| {
            String::new()
        });
    };
    read(&mut s, 0.0, 1.0);
    rec.write(at(100, 2.0), &s, None).unwrap();
    // (paused: the command is applied and read back, and no snapshot is written)
    rec.command(Target::Player, "Player's vehicle", 101, &set("a", 0.5))
        .unwrap();
    read(&mut s, 0.5, 1.5);
    // (running again: nothing changed in this reading)
    read(&mut s, 0.5, 3.0);
    rec.write(at(102, 2.1), &s, None).unwrap();
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let last: serde_json::Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!(last["vars"]["a"], 0.5, "{text}");
    assert_eq!(last["vars"]["b"], 2.0, "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An applied command is a line of the run record, under its object's line, and marks the
/// record; the object's values are still written whole after it.
#[test]
fn an_applied_command_is_in_the_run_record() {
    let dir = std::env::temp_dir().join(format!("depot_dev_cmd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    assert_eq!(rec.commands(), 0);
    rec.command(Target::Player, "Player's vehicle", 100, &set("a", 0.5))
        .unwrap();
    assert_eq!(rec.commands(), 1);
    let names = strings(&["a", "b"]);
    let mut s = Sample::default();
    s.take(&reading(1, &names, &[0.5, 2.0], &[], &[]), 1.0, |_| {
        String::new()
    });
    rec.write(at(100, 2.0), &s, None).unwrap();
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let json = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(
        lines[1],
        json(r#"{"t":"obj","frame":100,"name":"Player's vehicle"}"#)
    );
    assert_eq!(
        lines[2],
        json(r#"{"t":"cmd","frame":100,"cmd":{"set":"a","value":0.5}}"#)
    );
    assert_eq!(
        lines[3],
        json(r#"{"t":"snap","frame":100,"sim_s":2.0,"vars":{"a":0.5,"b":2.0}}"#)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A vehicle type whose scripts are files in a folder of their own, as a loaded vehicle's
/// are: the script `osc` and the variables `varlist`. The folder comes with it.
fn file_vehicle_type(
    name: &str,
    osc: &str,
    varlist: &str,
) -> (std::sync::Arc<omsi_sim::VehicleType>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("depot_dev_reload_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.osc"), osc).unwrap();
    std::fs::write(dir.join("vars.txt"), varlist).unwrap();
    std::fs::write(dir.join("strings.txt"), "label\n").unwrap();
    let def = omsi_vehicle::Vehicle {
        path: dir.join("bus.bus"),
        scripts: omsi_vehicle::vehicle::ScriptSet {
            varlists: vec![dir.join("vars.txt")],
            stringvarlists: vec![dir.join("strings.txt")],
            scripts: vec![dir.join("main.osc")],
            constfiles: Vec::new(),
        },
        ..Default::default()
    };
    let program = omsi_sim::VehicleType::compile_scripts(&dir, &def);
    assert!(program.errors.is_empty(), "{:?}", program.errors);
    let ty = std::sync::Arc::new(omsi_sim::VehicleType {
        def: def.into(),
        model: Default::default(),
        model_dir: dir.clone(),
        program: program.into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    (ty, dir)
}

fn instance(ty: &std::sync::Arc<omsi_sim::VehicleType>) -> omsi_sim::VehicleInstance {
    omsi_sim::VehicleInstance::new(ty.clone(), omsi_sim::VehicleHost::new(Default::default()))
}

const COUNT_BY_ONE: &str =
    "{init}\n5 (S.L.start)\n{end}\n{frame}\n(L.L.count) 1 + (S.L.count)\n{end}\n";

/// A reload puts the scripts as their files are now in the running program's place, for
/// every vehicle of the type: the next frame runs the new script. The vehicles keep their
/// variables' values, and no `{init}` runs again.
#[test]
fn a_reload_runs_the_changed_script_and_keeps_the_values() {
    let (ty, dir) = file_vehicle_type("ok", COUNT_BY_ONE, "count\nstart\n");
    let mut a = instance(&ty);
    let mut b = instance(&ty);
    for _ in 0..3 {
        a.update(1.0 / 60.0);
    }
    b.update(1.0 / 60.0);
    assert_eq!((a.var("count"), a.var("start")), (Some(3.0), Some(5.0)));
    a.set_var("start", 7.0);
    std::fs::write(
        dir.join("main.osc"),
        "{init}\n99 (S.L.start)\n{end}\n{frame}\n(L.L.count) 10 + (S.L.count)\n{end}\n",
    )
    .unwrap();
    assert_eq!(reload_scripts(&[ty.clone()], &dir), Ok(1));
    assert_eq!(ty.program.replaced(), 1);
    // (nothing moved by the reload itself)
    assert_eq!((a.var("count"), a.var("start")), (Some(3.0), Some(7.0)));
    a.update(1.0 / 60.0);
    b.update(1.0 / 60.0);
    assert_eq!((a.var("count"), a.var("start")), (Some(13.0), Some(7.0)));
    assert_eq!((b.var("count"), b.var("start")), (Some(11.0), Some(5.0)));
    // a vehicle made after the reload starts with the new script's `{init}`
    assert_eq!(instance(&ty).var("start"), Some(99.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A script that does not compile is refused, with the error as the log writes it, and the
/// running program stays: the vehicle goes on as before.
#[test]
fn a_reload_of_a_script_with_an_error_keeps_the_running_one() {
    let (ty, dir) = file_vehicle_type("err", COUNT_BY_ONE, "count\nstart\n");
    let mut v = instance(&ty);
    v.update(1.0 / 60.0);
    std::fs::write(
        dir.join("main.osc"),
        "{frame}\n(L.L.count) (L.L.not_declared) + (S.L.count)\n{end}\n",
    )
    .unwrap();
    let why = reload_scripts(&[ty.clone()], &dir).unwrap_err();
    assert!(why.contains("main.osc"), "{why}");
    assert_eq!(ty.program.replaced(), 0);
    v.update(1.0 / 60.0);
    assert_eq!(v.var("count"), Some(2.0));
    // put right, it is taken
    std::fs::write(dir.join("main.osc"), COUNT_BY_ONE).unwrap();
    assert_eq!(reload_scripts(&[ty.clone()], &dir), Ok(1));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Other variables, or the same ones in another order, are refused: the running vehicles'
/// values would not fit the new program.
#[test]
fn a_reload_with_other_variables_is_refused() {
    let (ty, dir) = file_vehicle_type("vars", COUNT_BY_ONE, "count\nstart\n");
    for varlist in ["start\ncount\n", "count\nstart\nextra\n", "count\n"] {
        std::fs::write(dir.join("vars.txt"), varlist).unwrap();
        std::fs::write(
            dir.join("main.osc"),
            "{frame}\n(L.L.count) 1 + (S.L.count)\n{end}\n",
        )
        .unwrap();
        let why = reload_scripts(&[ty.clone()], &dir).unwrap_err();
        assert!(why.contains("variable lists changed"), "{why}");
        assert_eq!(ty.program.replaced(), 0);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A reload reaches every loaded type of the vehicle's file, also one no vehicle on the
/// road is of (the timetable's copy before its bus is sent out): the bus that appears
/// later runs the new scripts and their `{init}`. Types of other files are left alone.
#[test]
fn a_reload_reaches_a_type_of_the_file_that_has_no_vehicle_yet() {
    let (player_ty, dir) = file_vehicle_type("held", COUNT_BY_ONE, "count\nstart\n");
    // (the timetable's copy: another type of the same file)
    let timetable_ty = std::sync::Arc::new(omsi_sim::VehicleType {
        def: player_ty.def.clone().into(),
        model: Default::default(),
        model_dir: dir.clone(),
        program: omsi_sim::VehicleType::compile_scripts(&dir, &player_ty.def).into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    let (other_ty, other_dir) = file_vehicle_type("other", COUNT_BY_ONE, "count\nstart\n");
    let mut player = instance(&player_ty);
    // (each holder names its type: the player's is met twice)
    let loaded = [&player.ty, &timetable_ty, &other_ty, &player_ty];
    let types = types_of_files(&[player_ty.def.path.clone()], loaded);
    assert_eq!(types.len(), 2);
    std::fs::write(
        dir.join("main.osc"),
        "{init}\n99 (S.L.start)\n{end}\n{frame}\n(L.L.count) 10 + (S.L.count)\n{end}\n",
    )
    .unwrap();
    assert_eq!(reload_scripts(&types, &dir), Ok(2));
    assert_eq!(
        (
            player_ty.program.replaced(),
            timetable_ty.program.replaced(),
            other_ty.program.replaced()
        ),
        (1, 1, 0)
    );
    player.update(1.0 / 60.0);
    assert_eq!(player.var("count"), Some(10.0));
    // the bus the timetable sends out afterwards
    let mut later = instance(&timetable_ty);
    assert_eq!(later.var("start"), Some(99.0));
    later.update(1.0 / 60.0);
    assert_eq!(later.var("count"), Some(10.0));
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&other_dir).unwrap();
}

/// One more error of a kind the vehicle already had is a new error: the reload is refused.
#[test]
fn a_reload_with_one_more_of_a_known_error_is_refused() {
    let with_error = "{frame}\n(L.L.count) (L.L.nope) + (S.L.count)\n{end}\n";
    let dir = std::env::temp_dir().join(format!("depot_dev_reload_known_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.osc"), with_error).unwrap();
    std::fs::write(dir.join("vars.txt"), "count\n").unwrap();
    let def = omsi_vehicle::Vehicle {
        path: dir.join("bus.bus"),
        scripts: omsi_vehicle::vehicle::ScriptSet {
            varlists: vec![dir.join("vars.txt")],
            stringvarlists: Vec::new(),
            scripts: vec![dir.join("main.osc")],
            constfiles: Vec::new(),
        },
        ..Default::default()
    };
    let program = omsi_sim::VehicleType::compile_scripts(&dir, &def);
    let known = program.errors.len();
    assert!(known > 0);
    let ty = std::sync::Arc::new(omsi_sim::VehicleType {
        def: def.into(),
        model: Default::default(),
        model_dir: dir.clone(),
        program: program.into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    // the known error on another line passes
    std::fs::write(dir.join("main.osc"), format!("\n\n{with_error}")).unwrap();
    assert_eq!(reload_scripts(&[ty.clone()], &dir), Ok(1));
    // the same error once more does not
    std::fs::write(
        dir.join("main.osc"),
        format!("{with_error}{{macro:again}}\n(L.L.nope)\n{{end}}\n"),
    )
    .unwrap();
    assert!(reload_scripts(&[ty.clone()], &dir).is_err());
    assert_eq!(ty.program.replaced(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Whole or not at all: when one of the types cannot take its new program, none gets one.
#[test]
fn a_reload_one_type_cannot_take_changes_none() {
    let (good, dir) = file_vehicle_type("good", COUNT_BY_ONE, "count\nstart\n");
    let (bad, bad_dir) = file_vehicle_type("bad", COUNT_BY_ONE, "count\nstart\n");
    std::fs::write(dir.join("main.osc"), COUNT_BY_ONE.replace(" 1 +", " 2 +")).unwrap();
    std::fs::write(bad_dir.join("vars.txt"), "start\ncount\n").unwrap();
    assert!(reload_scripts(&[good.clone(), bad.clone()], &dir).is_err());
    assert_eq!((good.program.replaced(), bad.program.replaced()), (0, 0));
    let mut v = instance(&good);
    v.update(1.0 / 60.0);
    assert_eq!(v.var("count"), Some(1.0));
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&bad_dir).unwrap();
}

/// A reload of files that did not change changes nothing in the run: a vehicle whose
/// scripts were reloaded every few frames holds the values of one that was left alone.
#[test]
fn a_reload_of_unchanged_files_runs_as_no_reload() {
    let script =
        "{frame}\n(L.L.speed) 1.5 + (S.L.speed)\n(L.L.speed) (L.L.other) * (S.L.other)\n{end}\n";
    let (plain_ty, plain_dir) = file_vehicle_type("plain", script, "speed\nother\n");
    let (ty, dir) = file_vehicle_type("again", script, "speed\nother\n");
    let mut plain = instance(&plain_ty);
    let mut reloaded = instance(&ty);
    plain.set_var("other", 1.0);
    reloaded.set_var("other", 1.0);
    for frame in 0..120 {
        if frame % 7 == 0 {
            assert_eq!(reload_scripts(&[ty.clone()], &dir), Ok(1));
        }
        plain.update(1.0 / 60.0);
        reloaded.update(1.0 / 60.0);
    }
    for name in ["speed", "other"] {
        assert_eq!(
            plain.var(name).unwrap().to_bits(),
            reloaded.var(name).unwrap().to_bits(),
            "{name}"
        );
    }
    assert!(ty.program.replaced() > 10);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&plain_dir).unwrap();
}

/// The Reload button makes one command that waits for the start of the next frame, for a
/// vehicle only; refused by the game, the status line says why and the run is not marked.
#[test]
fn the_reload_button_sends_one_command_for_a_vehicle() {
    let mut t = tools();
    t.apply(DevEvent::ReloadScripts);
    assert!(t.pending.is_empty(), "the panel is closed");
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::ReloadScripts);
    t.apply(DevEvent::ReloadScripts);
    assert_eq!(t.pending.len(), 1);
    let pending = t.pending.remove(0);
    assert_eq!(pending.target, Target::Player);
    assert_eq!(pending.command, omsi_devtools_proto::Command::ReloadScripts);
    assert_eq!(command_text(&pending.command), "reload scripts");
    t.command_done(&pending, Outcome::Refused, 10);
    t.command_refused(&pending.command, "main.osc:2: unknown variable");
    assert_eq!(t.applied, 0);
    assert_eq!(t.frame(0.0).badge, BADGE);
    assert!(
        t.status().to_string().contains("main.osc:2"),
        "{}",
        t.status()
    );
    t.command_done(&pending, Outcome::Applied, 11);
    assert_eq!(t.applied, 1);
    assert_eq!(t.frame(0.0).badge, BADGE_CHANGED);
    // a scenery object's scripts are reloaded the same way
    let key = scenery_key(glam::DVec3::new(1.0, 2.0, 3.0));
    t.target = Target::Scenery(key);
    t.apply(DevEvent::ReloadScripts);
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].target, Target::Scenery(key));
    assert_eq!(
        t.pending[0].command,
        omsi_devtools_proto::Command::ReloadScripts
    );
}

/// A scenery object type whose scripts are files in a folder of their own, as a placed
/// object's `.sco` names them: its program's slot and its script files.
fn file_scenery_type(
    name: &str,
    osc: &str,
    varlist: &str,
) -> (
    omsi_sim::ProgramSlot,
    omsi_scenery::sco::ScriptSet,
    std::path::PathBuf,
) {
    let dir = std::env::temp_dir().join(format!(
        "depot_dev_reload_sco_{name}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("main.osc"), osc).unwrap();
    std::fs::write(dir.join("vars.txt"), varlist).unwrap();
    std::fs::write(dir.join("strings.txt"), "label\n").unwrap();
    let scripts = omsi_scenery::sco::ScriptSet {
        varlists: vec![dir.join("vars.txt")],
        stringvarlists: vec![dir.join("strings.txt")],
        scripts: vec![dir.join("main.osc")],
        constfiles: Vec::new(),
    };
    let program = omsi_sim::scenery::compile_scenery(&dir, &scripts);
    assert!(program.errors.is_empty(), "{:?}", program.errors);
    (program.into(), scripts, dir)
}

/// A placed object of the type `slot` holds, as the map places one: with the strings the
/// map gives it.
fn placed(slot: &omsi_sim::ProgramSlot) -> omsi_sim::scenery::SceneryInstance {
    omsi_sim::scenery::SceneryInstance::new(
        slot.current(),
        &[],
        Default::default(),
        &["from the map".to_string()],
    )
}

/// A scenery object's reload: every placed object of the type runs the new script from the
/// next frame, keeps its variables' values (also the strings the map gave it), and no
/// `{init}` runs again; an object placed afterwards starts with the new `{init}`. An
/// object of another type is left alone.
#[test]
fn a_scenery_reload_runs_the_changed_script_and_keeps_the_values() {
    let (slot, scripts, dir) = file_scenery_type("ok", COUNT_BY_ONE, "count\nstart\n");
    let (other_slot, _other_scripts, other_dir) =
        file_scenery_type("ok_other", COUNT_BY_ONE, "count\nstart\n");
    let mut a = placed(&slot);
    let mut b = placed(&slot);
    let mut other = placed(&other_slot);
    for _ in 0..3 {
        a.update(1.0 / 60.0, &Default::default());
    }
    b.update(1.0 / 60.0, &Default::default());
    other.update(1.0 / 60.0, &Default::default());
    assert_eq!((a.var("count"), a.var("start")), (Some(3.0), Some(5.0)));
    a.set_var("start", 7.0);
    std::fs::write(
        dir.join("main.osc"),
        "{init}\n99 (S.L.start)\n{end}\n{frame}\n(L.L.count) 10 + (S.L.count)\n{end}\n",
    )
    .unwrap();
    let programs = recompile_scenery(&[(&slot, &scripts)], &dir).unwrap();
    assert_eq!(programs.len(), 1);
    // (nothing changed before the slot is given the new program)
    assert_eq!(slot.replaced(), 0);
    for new in programs {
        slot.replace(new);
    }
    assert_eq!(slot.replaced(), 1);
    // the objects of the type, by their type (the other type's object is not one)
    give_new_program(&mut a, &slot);
    give_new_program(&mut b, &slot);
    // (nothing moved by the reload itself)
    assert_eq!((a.var("count"), a.var("start")), (Some(3.0), Some(7.0)));
    assert_eq!(a.str_var("label"), "from the map");
    a.update(1.0 / 60.0, &Default::default());
    b.update(1.0 / 60.0, &Default::default());
    other.update(1.0 / 60.0, &Default::default());
    assert_eq!((a.var("count"), a.var("start")), (Some(13.0), Some(7.0)));
    assert_eq!((b.var("count"), b.var("start")), (Some(11.0), Some(5.0)));
    assert_eq!(other.var("count"), Some(2.0));
    // an object placed after the reload starts with the new script's `{init}`
    assert_eq!(placed(&slot).var("start"), Some(99.0));
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&other_dir).unwrap();
}

/// An object made from the type before a reload and placed after it (a tile that was being
/// loaded) runs an older program: the next reload, which finds it by its type, gives it the
/// new one too.
#[test]
fn a_scenery_reload_reaches_an_object_of_an_older_program() {
    let (slot, scripts, dir) = file_scenery_type("older", COUNT_BY_ONE, "count\nstart\n");
    let mut late = placed(&slot);
    // a reload the late object missed
    for new in recompile_scenery(&[(&slot, &scripts)], &dir).unwrap() {
        slot.replace(new);
    }
    std::fs::write(
        dir.join("main.osc"),
        "{frame}\n(L.L.count) 10 + (S.L.count)\n{end}\n",
    )
    .unwrap();
    for new in recompile_scenery(&[(&slot, &scripts)], &dir).unwrap() {
        slot.replace(new);
    }
    give_new_program(&mut late, &slot);
    late.update(1.0 / 60.0, &Default::default());
    assert_eq!(late.var("count"), Some(10.0));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A scenery object's script with a new error, or with other variables, is refused with
/// the reason, and nothing is exchanged: the objects run the script they had.
#[test]
fn a_scenery_reload_that_does_not_fit_changes_nothing() {
    let (slot, scripts, dir) = file_scenery_type("bad", COUNT_BY_ONE, "count\nstart\n");
    let mut o = placed(&slot);
    o.update(1.0 / 60.0, &Default::default());
    std::fs::write(
        dir.join("main.osc"),
        "{frame}\n(L.L.count) (L.L.not_declared) + (S.L.count)\n{end}\n",
    )
    .unwrap();
    let why = recompile_scenery(&[(&slot, &scripts)], &dir).unwrap_err();
    assert!(why.contains("main.osc"), "{why}");
    std::fs::write(dir.join("main.osc"), COUNT_BY_ONE).unwrap();
    std::fs::write(dir.join("vars.txt"), "start\ncount\n").unwrap();
    let why = recompile_scenery(&[(&slot, &scripts)], &dir).unwrap_err();
    assert!(why.contains("variable lists changed"), "{why}");
    // whole or not at all: a good type beside a bad one is not reloaded either
    let (good, good_scripts, good_dir) = file_scenery_type("good", COUNT_BY_ONE, "count\nstart\n");
    assert!(recompile_scenery(&[(&good, &good_scripts), (&slot, &scripts)], &dir).is_err());
    assert_eq!((slot.replaced(), good.replaced()), (0, 0));
    o.update(1.0 / 60.0, &Default::default());
    assert_eq!(o.var("count"), Some(2.0));
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&good_dir).unwrap();
}

/// A scenery reload of files that did not change changes nothing in the run.
#[test]
fn a_scenery_reload_of_unchanged_files_runs_as_no_reload() {
    let script =
        "{frame}\n(L.L.speed) 1.5 + (S.L.speed)\n(L.L.speed) (L.L.other) * (S.L.other)\n{end}\n";
    let (plain_slot, _plain_scripts, plain_dir) =
        file_scenery_type("plain", script, "speed\nother\n");
    let (slot, scripts, dir) = file_scenery_type("again", script, "speed\nother\n");
    let mut plain = placed(&plain_slot);
    let mut reloaded = placed(&slot);
    plain.set_var("other", 1.0);
    reloaded.set_var("other", 1.0);
    for frame in 0..120 {
        if frame % 7 == 0 {
            for new in recompile_scenery(&[(&slot, &scripts)], &dir).unwrap() {
                slot.replace(new);
            }
            give_new_program(&mut reloaded, &slot);
        }
        plain.update(1.0 / 60.0, &Default::default());
        reloaded.update(1.0 / 60.0, &Default::default());
    }
    for name in ["speed", "other"] {
        assert_eq!(
            plain.var(name).unwrap().to_bits(),
            reloaded.var(name).unwrap().to_bits(),
            "{name}"
        );
    }
    assert!(slot.replaced() > 10);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&plain_dir).unwrap();
}

/// A sound file as the game reads one: 16 bit mono PCM, `samples` long.
fn wav_bytes(samples: &[i16]) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(22_050u32.to_le_bytes());
    b.extend(44_100u32.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    b
}

/// A folder with a sound configuration naming `engine.wav` (there) and `horn.wav`
/// (missing, as content often has one).
fn sound_folder(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("depot_dev_sounds_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("engine.wav"), wav_bytes(&[0, 1000, -1000, 0])).unwrap();
    let cfg = dir.join("sound.cfg");
    std::fs::write(&cfg, "[sound]\nengine.wav\n1\n\n[sound]\nhorn.wav\n1\n").unwrap();
    (dir, cfg)
}

/// The sounds are read again from the files as they are now: the configuration and the
/// clips it names, a missing one that was missing before included (as `None`).
#[test]
fn a_sound_reload_reads_the_configuration_and_its_files_again() {
    let (dir, cfg) = sound_folder("ok");
    let reload = read_sounds_again(std::slice::from_ref(&cfg), |_| false).unwrap();
    assert_eq!(reload.missing, vec![dir.join("horn.wav")]);
    assert_eq!(reload.configs.len(), 1);
    assert_eq!(reload.configs[0].1.sounds.len(), 2);
    let clip = |name: &str| {
        reload
            .clips
            .iter()
            .find(|(p, _)| *p == dir.join(name))
            .map(|(_, c)| c.clone())
    };
    assert_eq!(clip("engine.wav").unwrap().unwrap().frames(), 4);
    assert!(clip("horn.wav").unwrap().is_none());
    // a sound file changed on disk is read as it is now
    std::fs::write(dir.join("engine.wav"), wav_bytes(&[0; 10])).unwrap();
    let again = read_sounds_again(std::slice::from_ref(&cfg), |_| false).unwrap();
    let engine = again
        .clips
        .iter()
        .find(|(p, _)| *p == dir.join("engine.wav"));
    assert_eq!(engine.unwrap().1.as_ref().unwrap().frames(), 10);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Whole or not at all: a configuration that cannot be read, or a sound file that could be
/// read before and cannot now, refuses the reload, with the file in the reason. A file
/// named anew that is not there does not (the game plays on without it, as at load): it is
/// reported.
#[test]
fn a_sound_reload_with_a_file_lost_is_refused() {
    let (dir, cfg) = sound_folder("lost");
    // the configuration is gone
    let why = read_sounds_again(&[dir.join("nothing.cfg")], |_| false)
        .err()
        .unwrap();
    assert!(why.contains("nothing.cfg"), "{why}");
    // a file the game had read is broken now
    std::fs::write(dir.join("engine.wav"), b"not a sound").unwrap();
    let engine = dir.join("engine.wav");
    let why = read_sounds_again(std::slice::from_ref(&cfg), |p| p == engine)
        .err()
        .unwrap();
    assert!(why.contains("engine.wav"), "{why}");
    // a file the configuration names anew and that is not there
    std::fs::write(dir.join("engine.wav"), wav_bytes(&[0; 4])).unwrap();
    std::fs::write(
        &cfg,
        "[sound]\nengine.wav\n1\n\n[sound]\nhorn.wav\n1\n\n[sound]\nbell.wav\n1\n",
    )
    .unwrap();
    let reload = read_sounds_again(std::slice::from_ref(&cfg), |p| p == engine).unwrap();
    assert_eq!(
        reload.missing,
        vec![dir.join("horn.wav"), dir.join("bell.wav")]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The clips read anew take the cache's place: a sound set made afterwards plays them,
/// and names the files it was made from.
#[test]
fn reloaded_clips_take_the_cache_s_place() {
    let (dir, cfg) = sound_folder("cache");
    let engine = omsi_audio::AudioEngine::silent();
    let parsed = omsi_vehicle::SoundCfg::load(&cfg).unwrap();
    let before = omsi_audio::SoundSet::new(&engine, &parsed, &dir);
    assert_eq!(
        before.clip_files(),
        vec![dir.join("engine.wav"), dir.join("horn.wav")]
    );
    assert!(engine.has_clip(&dir.join("engine.wav")));
    assert!(!engine.has_clip(&dir.join("horn.wav")));
    std::fs::write(dir.join("engine.wav"), wav_bytes(&[0; 8])).unwrap();
    std::fs::write(dir.join("horn.wav"), wav_bytes(&[0; 6])).unwrap();
    let reload = read_sounds_again(std::slice::from_ref(&cfg), |p| engine.has_clip(p)).unwrap();
    // (until it is put in place the cache holds what it had)
    assert_eq!(
        engine.load_clip(&dir.join("engine.wav")).unwrap().frames(),
        4
    );
    engine.put_clips(reload.clips);
    assert_eq!(
        engine.load_clip(&dir.join("engine.wav")).unwrap().frames(),
        8
    );
    assert!(engine.has_clip(&dir.join("horn.wav")));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A clip cached under another spelling of the same file (a folder's letters in another
/// case, `\` for `/`, as two vehicles on Windows may name it) takes the reloaded clip too.
#[test]
fn a_reload_replaces_a_clip_cached_under_another_spelling() {
    let (dir, _cfg) = sound_folder("spelling");
    let engine = omsi_audio::AudioEngine::silent();
    std::fs::write(dir.join("old.wav"), wav_bytes(&[0; 4])).unwrap();
    std::fs::write(dir.join("new.wav"), wav_bytes(&[0; 8])).unwrap();
    let old = omsi_audio::mixer::read_clip(&dir.join("old.wav"));
    let new = omsi_audio::mixer::read_clip(&dir.join("new.wav"));
    let alias = std::path::PathBuf::from("Vehicles\\Bus\\Sound\\Engine.wav");
    let real = std::path::PathBuf::from("vehicles/Bus/sound/engine.wav");
    let other = std::path::PathBuf::from("vehicles/Bus/sound/horn.wav");
    engine.put_clips(vec![(alias.clone(), old.clone()), (other.clone(), old)]);
    engine.put_clips(vec![(real.clone(), new)]);
    assert_eq!(engine.load_clip(&alias).unwrap().frames(), 8);
    assert_eq!(engine.load_clip(&real).unwrap().frames(), 8);
    // (another file is left as it was)
    assert_eq!(engine.load_clip(&other).unwrap().frames(), 4);
    // (and a file read before under another spelling counts as read before: one that is
    // unreadable now refuses the reload instead of silencing the other holder)
    assert!(engine.has_clip(std::path::Path::new("VEHICLES/bus/SOUND/HORN.WAV")));
    assert!(!engine.has_clip(std::path::Path::new("vehicles/Bus/sound/gone.wav")));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A background reading of a file that was started before a reload does not put the
/// older sound over the one the reload read.
#[test]
fn a_background_reading_does_not_undo_a_reload() {
    let (dir, _cfg) = sound_folder("race");
    let engine = omsi_audio::AudioEngine::silent();
    let file = dir.join("big.wav");
    // (big enough that the reader is still at it when the reload comes)
    std::fs::write(&file, wav_bytes(&vec![0; 4_000_000])).unwrap();
    let edited = dir.join("edited.wav");
    std::fs::write(&edited, wav_bytes(&[0; 3])).unwrap();
    let fresh = omsi_audio::mixer::read_clip(&edited);
    assert!(!engine.clips_ready(std::slice::from_ref(&file)));
    // (the reload's reading of the file as it is now)
    engine.put_clips(vec![(file.clone(), fresh)]);
    for _ in 0..200 {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(engine.load_clip(&file).unwrap().frames(), 3);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What a sound reload did reads as one line: the configurations, the files, the missing
/// ones with the first named, and who made their sounds anew at once.
#[test]
fn a_sound_reload_says_what_it_did_in_one_line() {
    let mut done = SoundsReloaded {
        configs: vec!["sound.cfg".into(), "sound_ai.cfg".into()],
        clips: 12,
        ..Default::default()
    };
    assert_eq!(
        done.to_string(),
        "sound.cfg, sound_ai.cfg (12 sound file(s))"
    );
    done.missing = vec!["horn.wav".into(), "bell.wav".into()];
    done.made = vec!["the player's vehicle".into(), "3 AI vehicle(s)".into()];
    assert_eq!(
        done.to_string(),
        "sound.cfg, sound_ai.cfg (12 sound file(s), 2 not found: horn.wav), made anew for \
         the player's vehicle, 3 AI vehicle(s)"
    );
}

/// A vehicle's sound configurations: `[sound]` and `[sound_ai]` of it and of its coupled
/// parts, by their place next to the vehicle file.
#[test]
fn a_vehicle_s_sound_files_are_both_of_its_configurations() {
    let dir = std::path::PathBuf::from("/content/Vehicles/Bus");
    let def = omsi_vehicle::Vehicle {
        path: dir.join("bus.bus"),
        sound: Some("Sound\\sound.cfg".to_string()),
        sound_ai: Some("Sound\\sound_ai.cfg".to_string()),
        ..Default::default()
    };
    let ty = std::sync::Arc::new(omsi_sim::VehicleType {
        def: def.into(),
        model: Default::default(),
        model_dir: dir.clone(),
        program: omsi_script::Program::default().into(),
        meshes: Vec::new(),
        paint_schemes: Vec::new(),
        texchanges: Vec::new(),
        wheel_meshes: Vec::new(),
        suspension_axles: Vec::new(),
        missing_packs: Vec::new(),
        mesh_bounds: Vec::new(),
        mesh_boxes: Vec::new(),
    });
    let files = vehicle_sound_files(&instance(&ty));
    assert_eq!(files.len(), 2, "{files:?}");
    assert!(files[0].ends_with("sound.cfg"), "{files:?}");
    assert!(files[1].ends_with("sound_ai.cfg"), "{files:?}");
    assert!(files.iter().all(|f| f.starts_with(&dir)), "{files:?}");
}

/// The Sounds button makes one command that waits for the start of the next frame, for a
/// vehicle or a scenery object, beside a reload of the scripts; refused by the game, the
/// status line says why.
#[test]
fn the_sounds_button_sends_one_command() {
    let mut t = tools();
    t.apply(DevEvent::ReloadSounds);
    assert!(t.pending.is_empty(), "the panel is closed");
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::ReloadSounds);
    t.apply(DevEvent::ReloadSounds);
    t.apply(DevEvent::ReloadScripts);
    assert_eq!(t.pending.len(), 2);
    assert_eq!(
        t.pending[0].command,
        omsi_devtools_proto::Command::ReloadSounds
    );
    assert_eq!(command_text(&t.pending[0].command), "reload sounds");
    let pending = t.pending.remove(0);
    t.command_done(&pending, Outcome::Refused, 10);
    t.command_refused(&pending.command, "engine.wav: not readable");
    assert_eq!(t.applied, 0);
    assert!(
        t.status().to_string().contains("engine.wav"),
        "{}",
        t.status()
    );
    t.pending.clear();
    let key = scenery_key(glam::DVec3::new(4.0, 5.0, 6.0));
    t.target = Target::Scenery(key);
    t.apply(DevEvent::ReloadSounds);
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].target, Target::Scenery(key));
}

/// A reload is a line of the run record.
#[test]
fn a_reload_is_in_the_run_record() {
    let dir = std::env::temp_dir().join(format!("depot_dev_reload_rec_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    rec.command(
        Target::Player,
        "Player's vehicle",
        42,
        &omsi_devtools_proto::Command::ReloadScripts,
    )
    .unwrap();
    rec.command(
        Target::Player,
        "Player's vehicle",
        43,
        &omsi_devtools_proto::Command::ReloadSounds,
    )
    .unwrap();
    assert_eq!(rec.commands(), 2);
    let path = rec.path.clone();
    rec.end().unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let lines: Vec<serde_json::Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let n = lines.len();
    assert_eq!(
        lines[n - 2..],
        [
            serde_json::from_str::<serde_json::Value>(
                r#"{"t":"cmd","frame":42,"cmd":{"reload":"scripts"}}"#
            )
            .unwrap(),
            serde_json::from_str::<serde_json::Value>(
                r#"{"t":"cmd","frame":43,"cmd":{"reload":"sounds"}}"#
            )
            .unwrap()
        ]
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The developer tools over a picture, into PNGs (`DEPOT_DEV_PNG`: the folder; else they
/// are only drawn): the badge alone, and the panel's pages.
#[test]
#[ignore = "requires a graphics adapter; run with --ignored on a GPU host"]
fn the_tools_draw_over_the_game_s_picture() {
    use openomsi_game::testing::ui::overlay::NewUi;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let options = omsi_render::RenderOptions {
        msaa: 1,
        ssao: false,
        shadow_size: 1024,
        fxaa: false,
        render_scale: 1.0,
        ..Default::default()
    };
    let Ok(mut r) = pollster::block_on(omsi_render::Renderer::new_with(
        &instance,
        None,
        Some(wgpu::TextureFormat::Rgba8UnormSrgb),
        options,
    )) else {
        eprintln!("no graphics adapter: skipped");
        return;
    };
    let mut scene = r.new_scene();
    let camera = omsi_render::Camera {
        position: glam::DVec3::new(0.0, 0.0, 2.0),
        yaw: 0.0,
        pitch: 0.0,
        roll: 0.0,
        fov_deg: 60.0,
        near: 0.1,
        far: 2000.0,
    };
    let lighting = omsi_render::Lighting {
        shadows: false,
        ..Default::default()
    };
    let size = (1600u32, 900u32);
    let out = std::env::var("DEPOT_DEV_PNG").ok();
    let mut ui = NewUi::default();
    ui.install(&mut r, None);
    let away = Vec2::new(-100.0, -100.0);
    let mut shoot = |name: &str, dev: Option<DevFrame>| {
        ui.set(None, None, None, None, None, away, None, dev);
        let mut img = Vec::new();
        for _ in 0..3 {
            img = r
                .render_to_image(&mut scene, size.0, size.1, &camera, &lighting)
                .unwrap();
        }
        if let Some(dir) = out.as_ref() {
            std::fs::create_dir_all(dir).unwrap();
            image::save_buffer(
                format!("{dir}/{name}.png"),
                &img,
                size.0,
                size.1,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
        img
    };
    let plain = shoot("dev-0-off", None);
    let mut t = tools();
    let badge = shoot("dev-1-badge", Some(t.frame(0.0)));
    assert_ne!(plain, badge);
    t.apply(DevEvent::TogglePanel);
    let names: Vec<String> = (0..60)
        .map(|i| match i {
            0 => "Door_Front_Open".to_string(),
            1 => "Engine_RPM".to_string(),
            2 => "Velocity".to_string(),
            _ => format!("Cockpit_Switch_{i:02}"),
        })
        .collect();
    let values: Vec<f32> = (0..60).map(|i| i as f32 * 0.37).collect();
    let text_names = strings(&["ident", "number", "Line_Text"]);
    let texts = strings(&["B-AB 1234", "4711", "92 Stadtmitte"]);
    t.sample.take(
        &reading(1, &names, &values, &text_names, &texts),
        0.0,
        |_| String::new(),
    );
    let mut moved = values.clone();
    moved[1] = 912.0;
    moved[2] = 31.4;
    t.sample.take(
        &reading(1, &names, &moved, &text_names, &texts),
        5.0,
        |_| String::new(),
    );
    // (where the scripts last wrote the values: most, not all)
    t.sample.take_writers(
        |i| (i % 5 != 4).then_some(spot(i as u32 % 3, 40 + 17 * i as u32)),
        |i| Some(spot(0, 12 + i as u32)),
        |at| {
            let file = ["engine.osc", "cockpit.osc", "matrix_ibis.osc"][at.block as usize];
            format!("{file}:{}", at.op)
        },
    );
    let variables = shoot("dev-2-variables", Some(t.frame(5.2)));
    t.apply(DevEvent::PinVar(2));
    t.apply(DevEvent::PinVar(40));
    shoot("dev-14-pinned", Some(t.frame(5.2)));
    // the graph of the pinned variables: twenty seconds of a bus pulling away, a command
    // halfway
    t.apply(DevEvent::PinVar(1));
    for i in 0..=1200 {
        let s = f64::from(i) / 60.0;
        let mut v = values.clone();
        v[2] = (s * 2.2).min(36.0) as f32 + (s * 3.0).sin() as f32 * 0.4;
        v[40] = if (s as u32 / 3) % 2 == 0 { 0.0 } else { 1.0 };
        v[1] = 650.0 + ((s * 0.9).sin() as f32 + 1.0) * 700.0;
        t.sample
            .take(&reading(1, &names, &v, &text_names, &texts), s, |_| {
                String::new()
            });
        t.take_history(None, s);
        if i == 700 {
            t.history.mark(s);
        }
    }
    shoot("dev-15-history", Some(t.frame(20.0)));
    t.unpin_all();
    t.history.clear();
    assert_ne!(variables, badge);
    let dir = std::env::temp_dir().join(format!("depot_dev_shot_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    shoot("dev-5-recording", Some(t.frame(5.2)));
    t.recording.take().unwrap().end().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    t.apply(DevEvent::EditVar(1));
    t.edit.as_mut().unwrap().text = "1200".into();
    shoot("dev-6-editing", Some(t.frame(5.2)));
    t.edit = None;
    let pending = Pending {
        part: 0,
        target: Target::Player,
        label: "Player's vehicle".into(),
        command: set("Engine_RPM", 1200.0),
    };
    t.command_done(&pending, Outcome::Applied, 5120);
    shoot("dev-7-changed", Some(t.frame(5.2)));
    let dir = std::env::temp_dir().join(format!("depot_dev_shot2_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    shoot("dev-8-changed-recording", Some(t.frame(5.2)));
    t.recording.take().unwrap().end().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    t.apply(DevEvent::Tab(Tab::Text.index()));
    shoot("dev-3-text", Some(t.frame(5.2)));
    t.apply(DevEvent::Tab(Tab::Physics.index()));
    t.physics = Some(physics_reading());
    shoot("dev-10-physics", Some(t.frame(5.2)));
    // the Physics page's file values: two changed, one being typed
    let bus = "[mass]\n11.2\n[momentofintertia]\n14\n61\n58\n[cog]\n0\n-1\n0.92\n\
        [newachse]\nachse_long\n2.75\nachse_maxwidth\n2.5\nachse_minwidth\n1.8\n\
        achse_raddurchmesser\n1\nachse_feder\n300000\nachse_maxforce\n100000\n\
        achse_daempfer\n30000\n[newachse]\nachse_long\n-3.25\nachse_feder\n400000\n\
        achse_steer_angle\n15\nachse_steer_centring\n20\nachse_suspension\nmixed\n\
        achse_steel_share\n0.25\nachse_antiroll\n120\n[depot_physics]\n\
        [depot_design_travel]\n0.08\n";
    let file_def =
        omsi_vehicle::Vehicle::parse(&omsi_cfg::CfgFile::from_str("MAN_SD200/MAN_SD200.bus", bus));
    let mut changed = file_def.clone();
    changed.mass = 11.45;
    changed.axles[1].spring = 420000.0;
    let base = openomsi_game::testing::devtools::FileBase {
        path: file_def.path.clone(),
        def: file_def,
    };
    t.apply(DevEvent::PhysicsView(1));
    let given = omsi_vehicle::edit::keys_in_file(
        &omsi_cfg::CfgFile::from_str("MAN_SD200/MAN_SD200.bus", bus),
        &omsi_vehicle::edit::physics_keys(&changed),
    );
    t.file = Some(openomsi_game::testing::devtools::file_view(
        &changed,
        Some(&base),
        Some(&given),
        openomsi_game::testing::devtools::FileSet::Physics,
    ));
    shoot("dev-15-physics-file", Some(t.frame(5.2)));
    t.apply(DevEvent::EditFile(5));
    t.edit.as_mut().unwrap().text = "-0.5".into();
    t.save_note = Some("~/.depot/backups/vehicles/MAN_SD200/2026-12-10_16-05/MAN_SD200.bus".into());
    shoot("dev-16-physics-file-editing", Some(t.frame(5.2)));
    t.edit = None;
    t.save_note = None;
    t.apply(DevEvent::PhysicsView(0));
    // the Cameras page: the mirrors, one's heading changed, one's field of view being typed
    let mirrors = "[add_camera_reflexion]\n-1.2\n5.5\n2\n0\n30\n201\n-2\n\
        [add_camera_reflexion_2]\n1.2\n5.5\n2\n0\n30\n159\n-2\n0.2\n";
    let mirror_def = omsi_vehicle::Vehicle::parse(&omsi_cfg::CfgFile::from_str(
        "MAN_SD200/MAN_SD200.bus",
        mirrors,
    ));
    let mut turned = mirror_def.clone();
    turned.cameras_reflexion[1].yaw = 157.5;
    let base = openomsi_game::testing::devtools::FileBase {
        path: mirror_def.path.clone(),
        def: mirror_def,
    };
    t.apply(DevEvent::Tab(Tab::Cameras.index()));
    t.file = Some(openomsi_game::testing::devtools::file_view(
        &turned,
        Some(&base),
        None,
        openomsi_game::testing::devtools::FileSet::Cameras(omsi_vehicle::edit::CameraList::Mirror),
    ));
    t.apply(DevEvent::EditFile(11));
    t.edit.as_mut().unwrap().text = "34".into();
    shoot("dev-17-mirrors", Some(t.frame(5.2)));
    t.edit = None;
    // the Driver view: two driver's cameras, each to look through
    let cameras = "[add_camera_driver]\n-0.45\n5.2\n1.9\n0\n60\n0\n-8\n\
        [add_camera_driver]\n0\n3\n2.2\n0\n70\n180\n-20\n";
    let camera_def = omsi_vehicle::Vehicle::parse(&omsi_cfg::CfgFile::from_str(
        "MAN_SD200/MAN_SD200.bus",
        cameras,
    ));
    t.apply(DevEvent::CameraView(1));
    t.file = Some(openomsi_game::testing::devtools::file_view(
        &camera_def,
        None,
        None,
        openomsi_game::testing::devtools::FileSet::Cameras(omsi_vehicle::edit::CameraList::Driver),
    ));
    shoot("dev-18-cameras", Some(t.frame(5.2)));
    t.apply(DevEvent::CameraView(0));
    t.file = None;
    t.apply(DevEvent::Tab(Tab::Perf.index()));
    t.perf.show(perf_reading());
    shoot("dev-13-perf", Some(t.frame(5.2)));
    t.apply(DevEvent::Tab(Tab::World.index()));
    t.world = Some(world_reading());
    shoot("dev-12-world", Some(t.frame(5.2)));
    t.apply(DevEvent::Tab(Tab::Events.index()));
    t.frame_macros_taken(
        5100,
        85.0,
        shared(&["engine_frame", "doors_frame", "matrix_refresh"]),
        1,
    );
    t.triggers_taken(
        5120,
        85.33,
        &mut with_macros(
            asked(&[("bus_doorfront0", true), ("kw_m_enginestart", true)]),
            0,
            &[("door_front_toggle", 1), ("door_sound", 2)],
            0,
        ),
    );
    t.frame_macros_taken(
        5121,
        85.35,
        shared(&["engine_frame", "doors_frame", "engine_starter"]),
        1,
    );
    t.triggers_taken(5200, 86.66, &mut asked(&[("cp_wiper_toggle", false)]));
    shoot("dev-11-events", Some(t.frame(5.2)));
    t.apply(DevEvent::Tab(Tab::Objects.index()));
    t.targets = vec![
        TargetInfo {
            target: Target::Player,
            kind: Kind::Player,
            name: "MAN_SD200/MAN_SD80.bus".into(),
            distance_m: 4.0,
        },
        TargetInfo {
            target: Target::Traffic(3),
            kind: Kind::Traffic,
            name: "VW_Golf_2/Golf.ovh".into(),
            distance_m: 38.0,
        },
        TargetInfo {
            target: Target::Scenery(9),
            kind: Kind::Object,
            name: "Ampeln/Ampel_Mast.sco".into(),
            distance_m: 61.0,
        },
    ];
    shoot("dev-4-objects", Some(t.frame(5.2)));
    t.apply(DevEvent::Tab(Tab::Record.index()));
    shoot("dev-15-record-off", Some(t.frame(5.2)));
    let dir = std::env::temp_dir().join(format!("depot_dev_shot3_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    t.apply(DevEvent::ToggleMarker(MarkerKind::Skid));
    let found = [
        Marker {
            kind: MarkerKind::Doors,
            note: "open".into(),
        },
        Marker {
            kind: MarkerKind::Stop,
            note: "reached: Marktplatz".into(),
        },
        Marker {
            kind: MarkerKind::HardBrake,
            note: "3.4 m/s² at 42 km/h".into(),
        },
        Marker {
            kind: MarkerKind::Manual,
            note: "#1".into(),
        },
    ];
    for (i, m) in found.iter().enumerate() {
        t.marked(
            std::slice::from_ref(m),
            5120 + i as u64 * 300,
            85.3 + i as f64 * 5.0,
        );
    }
    shoot("dev-16-record-markers", Some(t.frame(5.2)));
    t.recording.take().unwrap().end().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    // the 3D page, and the drawings it switches on over the picture: a bus standing ahead
    // of the camera, its left front tyre slipping and its right rear one locked
    t.apply(DevEvent::Tab(Tab::Draw.index()));
    shoot("dev-15-3d-page", Some(t.frame(5.2)));
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Forces,
    ));
    let mut bus = openomsi_game::testing::rigid_test_vehicle();
    bus.position = glam::DVec3::new(1.5, 14.0, 0.0);
    bus.heading = 300.0;
    let mut wheels = openomsi_game::testing::devtools::wheel_forces(&bus).unwrap();
    for (k, w) in wheels.iter_mut().enumerate() {
        w.on_ground = true;
        w.load_n = [24_500.0, 26_100.0, 33_800.0, 35_200.0][k];
        w.slipping = k == 0;
        w.locked = k == 3;
    }
    let mut sketch = openomsi_game::testing::devtools::Sketch::new(camera.position);
    openomsi_game::testing::devtools::sketch_wheels(&mut sketch, &wheels);
    let mut frame = t.frame(5.2);
    frame.world =
        Some(sketch.project(camera.view_proj(size.0 as f32 / size.1 as f32, camera.position)));
    shoot("dev-16-wheel-forces", Some(frame));
    // the centre of gravity of the same bus, with the wheels' forces
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Mass,
    ));
    let mut bodies = openomsi_game::testing::devtools::body_masses(&bus).unwrap();
    // (people aboard at the back: the loaded centre lies behind and above the empty one's)
    bodies[0].cog += glam::DVec3::new(0.25, 0.43, 0.08);
    bodies[0].mass_kg = 15_200.0;
    let mut sketch = openomsi_game::testing::devtools::Sketch::new(camera.position);
    openomsi_game::testing::devtools::sketch_wheels(&mut sketch, &wheels);
    openomsi_game::testing::devtools::sketch_masses(&mut sketch, &bodies);
    let mut frame = t.frame(5.2);
    frame.world =
        Some(sketch.project(camera.view_proj(size.0 as f32 / size.1 as f32, camera.position)));
    shoot("dev-17-centre-of-gravity", Some(frame));
    // the lanes of a road running ahead and bending to the right, with its pavements; the
    // chosen vehicle on the right-hand lane
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Forces,
    ));
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Mass,
    ));
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Lanes,
    ));
    use omsi_sim::traffic::LaneKind;
    use openomsi_game::testing::devtools::LaneShape;
    let road = |offset: f64| -> Vec<glam::DVec3> {
        (0..=40)
            .map(|k| {
                let s = k as f64 * 3.0;
                // (straight for 30 m, then a bend of 120 m radius to the right)
                let (x, y, h) = if s < 30.0 {
                    (0.0, s + 4.0, 0.0)
                } else {
                    let t = (s - 30.0) / 120.0;
                    (120.0 * (1.0 - t.cos()), 34.0 + 120.0 * t.sin(), t)
                };
                glam::DVec3::new(x + offset * h.cos(), y - offset * h.sin(), 0.0)
            })
            .collect()
    };
    let lanes = vec![
        LaneShape {
            points: road(1.75),
            kind: LaneKind::Street,
            chosen: true,
        },
        LaneShape {
            points: road(-1.75).into_iter().rev().collect(),
            kind: LaneKind::Street,
            chosen: false,
        },
        LaneShape {
            points: road(5.0),
            kind: LaneKind::Sidewalk,
            chosen: false,
        },
        LaneShape {
            points: road(-5.0).into_iter().rev().collect(),
            kind: LaneKind::Sidewalk,
            chosen: false,
        },
    ];
    let mut sketch = openomsi_game::testing::devtools::Sketch::new(camera.position);
    openomsi_game::testing::devtools::sketch_lanes(&mut sketch, &lanes, &[road(0.0)]);
    let mut frame = t.frame(5.2);
    frame.world =
        Some(sketch.project(camera.view_proj(size.0 as f32 / size.1 as f32, camera.position)));
    shoot("dev-18-lanes", Some(frame));
    // the AI paths over the same road: two cars ahead in the right-hand lane, the nearer
    // following the other, which waits at a red light; one coming the other way, chosen
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Lanes,
    ));
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Paths,
    ));
    use openomsi_game::testing::devtools::{wait_point, way_along, AiPath};
    let lanes = [
        omsi_sim::traffic::LaneBuilder::polyline(
            road(1.75),
            omsi_sim::traffic::LaneKind::Street,
            3.5,
        ),
        omsi_sim::traffic::LaneBuilder::polyline(
            road(-1.75).into_iter().rev().collect(),
            omsi_sim::traffic::LaneKind::Street,
            3.5,
        ),
    ];
    let from = |lane: usize, m: f32| way_along(&lanes, lane, m, &[], 90.0);
    let first = from(0, 3.0);
    let second = from(0, 16.0);
    let paths = vec![
        AiPath {
            way: first.clone(),
            wait: None,
            lead: Some(second[0]),
            at: first[0],
            chosen: false,
        },
        AiPath {
            way: second.clone(),
            wait: wait_point(&lanes, 0, 16.0, &[], 12.0),
            lead: None,
            at: second[0],
            chosen: false,
        },
        AiPath {
            way: from(1, 50.0),
            wait: None,
            lead: None,
            at: from(1, 50.0)[0],
            chosen: true,
        },
    ];
    let mut sketch = openomsi_game::testing::devtools::Sketch::new(camera.position);
    openomsi_game::testing::devtools::sketch_paths(&mut sketch, &paths);
    let mut frame = t.frame(5.2);
    frame.world =
        Some(sketch.project(camera.view_proj(size.0 as f32 / size.1 as f32, camera.position)));
    shoot("dev-19-ai-paths", Some(frame));
    // the collision shapes beside the same road: a shelter and two posts on the pavement,
    // an AI car ahead and the player's bus box around the camera
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Paths,
    ));
    t.apply(DevEvent::Draw(
        openomsi_game::testing::devtools::Drawing::Collision,
    ));
    use openomsi_game::testing::devtools::{sketch_shapes, Shape, ShapeKind};
    let upright = |x: f64, y: f64, w: f64, l: f64, z1: f64, kind: ShapeKind| Shape {
        corners: [
            glam::DVec2::new(x - w / 2.0, y - l / 2.0),
            glam::DVec2::new(x + w / 2.0, y - l / 2.0),
            glam::DVec2::new(x + w / 2.0, y + l / 2.0),
            glam::DVec2::new(x - w / 2.0, y + l / 2.0),
        ],
        z0: 0.0,
        z1,
        kind,
    };
    let shapes = vec![
        upright(0.0, -2.0, 2.5, 12.0, 3.1, ShapeKind::Own),
        upright(1.75, 22.0, 1.8, 4.4, 1.5, ShapeKind::Vehicle),
        upright(7.0, 30.0, 1.6, 4.0, 2.6, ShapeKind::Solid),
        upright(5.6, 18.0, 0.15, 0.15, 2.4, ShapeKind::Pole),
        upright(5.6, 40.0, 0.15, 0.15, 2.4, ShapeKind::Pole),
    ];
    let mut sketch = openomsi_game::testing::devtools::Sketch::new(camera.position);
    sketch_shapes(&mut sketch, &shapes);
    let mut frame = t.frame(5.2);
    frame.world =
        Some(sketch.project(camera.view_proj(size.0 as f32 / size.1 as f32, camera.position)));
    shoot("dev-20-collision", Some(frame));
    // the system variables below a vehicle's own, the Constants and the Setvar pages
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["Door_Front_Open", "Engine_RPM", "Velocity", "Matrix_Line"]);
    t.sample.take(
        &reading(1, &names, &[1.0, 912.0, 31.4, 92.0], &[], &[]),
        0.0,
        |_| String::new(),
    );
    t.sample.take_system([
        ("Timegap", 0.0167),
        ("GetTime", 1843.2),
        ("Time", 29700.0),
        ("PrecipRate", 0.0),
        ("coll_energy", 0.0),
        ("Weather_Temperature", 18.5),
        ("wearlifespan", 1.0),
        ("AutoClutch", 1.0),
        ("SunAlt", 0.42),
    ]);
    shoot("dev-22-system-variables", Some(t.frame(0.0)));
    t.consts = ConstPage::default();
    t.consts.take(Target::Player, &Arc::default(), || {
        vec![
            const_file(
                "script/engine_OM447.txt",
                &[("engine_idle_rpm", 600.0), ("engine_max_rpm", 2400.0)],
                &[(
                    "engine_torque",
                    &[(0.0, 0.0), (800.0, 1050.0), (2400.0, 720.0)],
                )],
            ),
            const_file(
                "script/engine_OM447_hA.txt",
                &[("engine_max_rpm", 2600.0)],
                &[],
            ),
            const_file(
                "script/door_constfile.txt",
                &[("door_speed", 1.5), ("door_kickback", 0.2)],
                &[],
            ),
        ]
    });
    t.apply(DevEvent::Tab(Tab::Consts.index()));
    shoot("dev-23-constants", Some(t.frame(0.0)));
    t.apply(DevEvent::Tab(Tab::Setvars.index()));
    t.setvars = Some(SetvarReading {
        scheme: Some("BVG 3241".into()),
        schemes: 4,
        rows: vec![
            setvar_row("Display_Type", Some(1.0), Some(1.0)),
            setvar_row("Matrix_Colour", Some(2.0), Some(0.0)),
            setvar_row("Ticket_Printer", None, Some(1.0)),
            setvar_row("lost_option", None, None),
        ],
    });
    shoot("dev-24-setvar", Some(t.frame(0.0)));
}

mod drawings {
    use super::{tools, DevEvent, Tab, SIZE};
    use glam::{DVec2, DVec3, Vec2, Vec3, Vec4};
    use openomsi_game::testing::devtools::{
        body_masses, clip_segment, load_arrow_m, mass_text, sketch_masses, sketch_wheels,
        wheel_forces, wheel_ink, BodyMass, Drawing, Ink, Sketch, WheelForce, LINES_MOST,
    };
    use openomsi_game::testing::{rigid_test_vehicle, script_test_vehicle};

    /// A camera at the origin, 2 m up, looking north, as the game makes one.
    fn camera() -> omsi_render::Camera {
        omsi_render::Camera {
            position: DVec3::new(0.0, 0.0, 2.0),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
            fov_deg: 60.0,
            near: 0.1,
            far: 2000.0,
        }
    }

    fn picture_of(sketch: &Sketch) -> openomsi_game::testing::devtools::Picture {
        let cam = camera();
        let view_proj = cam.view_proj(SIZE.x / SIZE.y, sketch.origin);
        sketch.clone().project(view_proj)
    }

    /// The 3D page's switches: a drawing goes on and off with a click while the panel is
    /// open, stays on with the panel closed, and none is on at the start of a run.
    #[test]
    fn the_3d_page_switches_each_drawing_on_and_off() {
        let mut t = tools();
        assert!(!t.drawings.any());
        // (a click that reaches no open panel switches nothing)
        t.apply(DevEvent::Draw(Drawing::Forces));
        assert!(!t.drawings.any());
        t.apply(DevEvent::TogglePanel);
        t.apply(DevEvent::Tab(Tab::Draw.index()));
        assert_eq!(t.tab, Tab::Draw);
        assert_eq!(Tab::LABELS[Tab::Draw.index()], "3D");
        t.apply(DevEvent::Draw(Drawing::Forces));
        assert!(t.drawings.is_on(Drawing::Forces));
        let panel = t.frame(0.0).panel.unwrap();
        assert!(panel.drawings.is_on(Drawing::Forces));
        assert_eq!(panel.drawn_none, vec![None; Drawing::ALL.len()]);
        // (the tools lay no picture in themselves: the game does, from the world)
        assert_eq!(t.frame(0.0).world, None);
        t.apply(DevEvent::TogglePanel);
        assert!(t.drawings.is_on(Drawing::Forces));
        t.apply(DevEvent::TogglePanel);
        t.apply(DevEvent::Draw(Drawing::Forces));
        assert!(!t.drawings.any());
    }

    /// The 3D page draws its switches and takes their clicks.
    #[test]
    fn the_3d_page_draws_its_switches() {
        let mut t = tools();
        t.apply(DevEvent::TogglePanel);
        t.apply(DevEvent::Tab(Tab::Draw.index()));
        let draw = |frame: openomsi_game::testing::devtools::DevFrame| {
            let mut ui = omsi_ui::widgets::Ui::new();
            ui.begin(SIZE, 1.0, 0.0);
            assert!(frame.draw(&mut ui, SIZE).is_empty());
            let (_, verts, _) = ui.finish();
            verts.len()
        };
        let page = draw(t.frame(0.0));
        assert!(page > 0);
        // the game's picture of the drawings lies under the panel: more to draw
        let mut s = Sketch::new(camera().position);
        sketch_wheels(&mut s, &[wheel(40_000.0, true, false, false)]);
        let mut frame = t.frame(0.0);
        let view_proj = camera().view_proj(SIZE.x / SIZE.y, s.origin);
        frame.world = Some(s.project(view_proj));
        assert!(!frame.world.as_ref().unwrap().lines.is_empty());
        assert!(draw(frame) > page);
    }

    /// A drawing's number is its place in the list of drawings.
    #[test]
    fn a_drawing_s_number_is_its_place() {
        for (i, d) in Drawing::ALL.into_iter().enumerate() {
            assert_eq!(d.index(), i, "{d:?}");
        }
    }

    /// A segment wholly behind the camera is left out, one that crosses the camera's plane
    /// is cut where it does, one wholly beside the picture is left out too.
    #[test]
    fn a_segment_is_cut_at_the_camera() {
        let ahead = Vec4::new(0.0, 0.0, 0.5, 10.0);
        let behind = Vec4::new(0.0, 0.0, 0.5, -10.0);
        assert_eq!(clip_segment(behind, behind * 2.0), None);
        assert_eq!(clip_segment(ahead, ahead * 2.0), Some((ahead, ahead * 2.0)));
        let (a, b) = clip_segment(ahead, behind).unwrap();
        assert_eq!(a, ahead);
        assert!(b.w > 0.0 && b.w < 0.1, "{b:?}");
        let (a, _) = clip_segment(behind, ahead).unwrap();
        assert!(a.w > 0.0 && a.w < 0.1, "{a:?}");
        let right = Vec4::new(20.0, 0.0, 0.5, 10.0);
        assert_eq!(
            clip_segment(right, right + Vec4::new(5.0, 0.0, 0.0, 0.0)),
            None
        );
        // (from one side to the other it crosses the picture)
        let left = Vec4::new(-20.0, 0.0, 0.5, 10.0);
        let (a, b) = clip_segment(left, right).unwrap();
        // (and is cut a little past the picture's sides, not drawn out to them)
        assert!((a.x / a.w + 1.1).abs() < 1e-5 && (b.x / b.w - 1.1).abs() < 1e-5);
        // a segment ending just at the camera's plane is kept to there
        let at_plane = Vec4::new(0.0, 0.0, 0.5, 0.05);
        let (_, b) = clip_segment(ahead, at_plane).unwrap();
        assert!((b.w - 0.05).abs() < 1e-6, "{b:?}");
    }

    /// A line passing a few centimetres in front of the camera far to the side is cut at
    /// the picture's side: its ends stay within a little of the picture, not thousands of
    /// pictures away.
    #[test]
    fn a_line_close_to_the_camera_stays_near_the_picture() {
        let close = Vec4::new(500.0, 0.0, 0.5, 0.06);
        let ahead = Vec4::new(0.0, 0.0, 0.5, 10.0);
        let (a, b) = clip_segment(close, ahead).unwrap();
        for p in [a, b] {
            assert!(p.x.abs() / p.w <= 1.1 + 1e-4, "{p:?}");
            assert!(p.y.abs() / p.w <= 1.1 + 1e-4, "{p:?}");
        }
        assert_eq!(b, ahead);
        // the same seen through a camera: a lane crossing 6 cm in front of the lens
        let camera = camera();
        let view_proj = camera.view_proj(SIZE.x / SIZE.y, camera.position);
        let mut s = Sketch::new(camera.position);
        s.line(
            camera.position + DVec3::new(-40.0, 0.06, 0.0),
            camera.position + DVec3::new(40.0, 0.06, 0.0),
            Ink::Grip,
            2.0,
        );
        for l in s.project(view_proj).lines {
            assert!(l.a.abs().max_element() <= 1.1 + 1e-3, "{l:?}");
            assert!(l.b.abs().max_element() <= 1.1 + 1e-3, "{l:?}");
        }
    }

    /// A value that is not a number or is infinite (a vehicle whose physics blew up) is
    /// never drawn: no line, no dot, no text.
    #[test]
    fn values_that_are_not_numbers_are_not_drawn() {
        let ahead = Vec4::new(0.0, 0.0, 0.5, 10.0);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for k in 0..4 {
                let mut b = Vec4::new(1.0, 1.0, 0.5, 10.0);
                b[k] = bad;
                assert_eq!(clip_segment(ahead, b), None, "{b:?}");
                assert_eq!(clip_segment(b, ahead), None, "{b:?}");
            }
        }
        let camera = camera();
        let ahead = camera.position + DVec3::new(0.0, 10.0, 0.0);
        let mut s = Sketch::new(camera.position);
        for bad in [f64::NAN, f64::INFINITY] {
            let p = DVec3::new(bad, 10.0, 2.0);
            s.line(ahead, p, Ink::Grip, 2.0);
            s.arrow(ahead, p, Ink::Grip, 2.0);
            s.mark(p, Ink::Grip, 4.0);
            s.label(p, "x".into(), Ink::Grip);
        }
        let picture = s.project(camera.view_proj(SIZE.x / SIZE.y, camera.position));
        assert!(picture.lines.is_empty(), "{:?}", picture.lines);
        assert!(picture.marks.is_empty() && picture.labels.is_empty());
    }

    /// A point straight ahead of the camera lands in the middle of the picture, one above
    /// it higher up, one to the right to the right; what lies behind is not drawn.
    #[test]
    fn the_sketch_lands_where_the_camera_sees_it() {
        let mut s = Sketch::new(camera().position);
        s.mark(DVec3::new(0.0, 50.0, 2.0), Ink::Grip, 3.0);
        s.mark(DVec3::new(5.0, 50.0, 7.0), Ink::Grip, 3.0);
        s.mark(DVec3::new(0.0, -50.0, 2.0), Ink::Grip, 3.0);
        s.line(
            DVec3::new(0.0, -10.0, 2.0),
            DVec3::new(0.0, 10.0, 2.0),
            Ink::Grip,
            2.0,
        );
        let p = picture_of(&s);
        assert_eq!(p.marks.len(), 2);
        assert!(p.marks[0].at.length() < 1e-3, "{:?}", p.marks[0].at);
        assert!(
            p.marks[1].at.x > 0.05 && p.marks[1].at.y > 0.05,
            "{:?}",
            p.marks[1].at
        );
        // the line from behind to ahead: only its part ahead, which ends in the middle
        assert_eq!(p.lines.len(), 1);
        assert!(p.lines[0].b.length() < 1e-3, "{:?}", p.lines[0].b);
    }

    /// A box is its twelve edges; a sketch takes no line beyond its most.
    #[test]
    fn a_box_is_twelve_edges_and_a_sketch_has_a_most() {
        let mut s = Sketch::new(DVec3::ZERO);
        let c = [
            DVec2::new(1.0, 1.0),
            DVec2::new(-1.0, 1.0),
            DVec2::new(-1.0, -1.0),
            DVec2::new(1.0, -1.0),
        ];
        s.upright_box(c, 0.0, 2.0, Ink::Grip, 1.0);
        assert_eq!(s.lines.len(), 12);
        for _ in 0..LINES_MOST {
            s.line(DVec3::ZERO, DVec3::X, Ink::Grip, 1.0);
        }
        assert_eq!(s.lines.len(), LINES_MOST);
        assert!(s.is_full());
    }

    fn wheel(load_n: f32, on_ground: bool, slipping: bool, locked: bool) -> WheelForce {
        WheelForce {
            // (in front of the camera of these tests)
            contact: DVec3::new(1.0, 4.0, 0.0),
            up: DVec3::Z,
            rolling: DVec3::Y,
            load_n,
            on_ground,
            slipping,
            locked,
        }
    }

    /// A wheel's arrow is as long as its load (25 kN a metre), its colour says whether the
    /// tyre grips, slips or is locked, and a wheel in the air has no arrow.
    #[test]
    fn a_wheel_s_arrow_is_its_load() {
        assert_eq!(load_arrow_m(50_000.0), 2.0);
        assert_eq!(load_arrow_m(-5.0), 0.0);
        assert_eq!(load_arrow_m(f32::NAN), 0.0);
        assert_eq!(load_arrow_m(1e9), 6.0);
        assert_eq!(wheel_ink(&wheel(1.0, true, false, false)), Ink::Grip);
        assert_eq!(wheel_ink(&wheel(1.0, true, true, false)), Ink::Slip);
        assert_eq!(wheel_ink(&wheel(1.0, true, true, true)), Ink::Locked);
        assert_eq!(wheel_ink(&wheel(1.0, false, false, true)), Ink::Air);
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_wheels(&mut s, &[wheel(50_000.0, true, false, false)]);
        // the way it rolls, the shaft and the two strokes of the head
        assert_eq!(s.lines.len(), 4);
        let shaft = s.lines[1];
        assert_eq!(shaft.a, Vec3::new(1.0, 4.0, 0.0));
        assert_eq!(shaft.b, Vec3::new(1.0, 4.0, 2.0));
        assert_eq!(shaft.ink, Ink::Grip);
        assert_eq!(s.labels.len(), 1);
        assert_eq!(s.labels[0].text, "50.0 kN");
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_wheels(&mut s, &[wheel(50_000.0, false, false, false)]);
        assert_eq!((s.lines.len(), s.marks.len(), s.labels.len()), (1, 1, 0));
        assert_eq!(s.marks[0].ink, Ink::Air);
    }

    /// The wheels of a vehicle on its rigid body, where its axles are, read without a
    /// change to it; a vehicle on the kinematic model has none.
    #[test]
    fn the_forces_are_read_from_the_rigid_body_only() {
        assert!(wheel_forces(&script_test_vehicle("{frame}\n{end}\n", "a\n", "b\n")).is_none());
        let mut v = rigid_test_vehicle();
        v.position = DVec3::new(100.0, 200.0, 10.0);
        v.heading = 0.0;
        let before = (v.position, v.heading, v.pitch, v.bank);
        let wheels = wheel_forces(&v).unwrap();
        assert_eq!(before, (v.position, v.heading, v.pitch, v.bank));
        assert_eq!(wheels.len(), 4);
        let plan: Vec<Vec2> = wheels
            .iter()
            .map(|w| (w.contact - v.position).truncate().as_vec2())
            .collect();
        // two per axle, left then right, the front axle first; the tyres a track apart
        for (w, y) in plan.chunks(2).zip([4.0, -2.0]) {
            assert!(w[0].x < 0.0 && w[1].x > 0.0, "{w:?}");
            assert!(
                (w[0].y - y).abs() < 1e-3 && (w[1].y - y).abs() < 1e-3,
                "{w:?}"
            );
        }
        for w in &wheels {
            assert!((w.up - DVec3::Z).length() < 1e-6);
            assert!((w.rolling - DVec3::Y).length() < 1e-6);
            // (a tyre stands below the hub, about the model origin's plane)
            assert!((w.contact.z - v.position.z).abs() < 0.5, "{:?}", w.contact);
        }
    }

    /// The centre of gravity of a vehicle on its rigid body: one body, its whole mass,
    /// above the ground its tyres stand on; the empty body's is the same with nothing aboard.
    /// A vehicle on the kinematic model has none.
    #[test]
    fn the_centre_of_gravity_is_read_from_the_rigid_body_only() {
        assert!(body_masses(&script_test_vehicle("{frame}\n{end}\n", "a\n", "b\n")).is_none());
        let mut v = rigid_test_vehicle();
        v.position = DVec3::new(100.0, 200.0, 10.0);
        let bodies = body_masses(&v).unwrap();
        assert_eq!(bodies.len(), 1);
        let b = bodies[0];
        assert_eq!(b.mass_kg, 12_000.0);
        assert!((b.cog - b.empty).length() < 1e-6);
        assert!(b.ground_z.unwrap() < b.cog.z, "{b:?} {:?}", v.position);
        // (between the axles, on the body's middle line)
        let local = b.cog - v.position;
        assert!(
            local.x.abs() < 1e-3 && local.y > -2.0 && local.y < 4.0,
            "{local:?}"
        );
        assert!((b.axes[2] - DVec3::Z).length() < 1e-6);
    }

    /// The drawing of a body's centre: its axes, a plumb line to the ground, its mass; the
    /// empty body's centre only when the load moved it.
    #[test]
    fn the_centre_of_gravity_is_drawn_with_its_mass() {
        assert_eq!(mass_text(12_345.4), "12345 kg");
        let body = BodyMass {
            cog: DVec3::new(0.0, 10.0, 1.2),
            empty: DVec3::new(0.0, 10.0, 1.2),
            axes: [DVec3::X, DVec3::Y, DVec3::Z],
            mass_kg: 12_000.0,
            ground_z: Some(0.0),
        };
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_masses(&mut s, &[body]);
        assert_eq!((s.lines.len(), s.marks.len(), s.labels.len()), (4, 2, 1));
        assert_eq!(s.labels[0].text, "12000 kg");
        assert!(s.lines.iter().all(|l| l.ink == Ink::Mass));
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_masses(
            &mut s,
            &[BodyMass {
                empty: DVec3::new(0.0, 9.5, 1.1),
                ground_z: None,
                ..body
            }],
        );
        assert_eq!((s.lines.len(), s.marks.len()), (4, 2));
        assert_eq!(s.marks[0].ink, Ink::MassEmpty);
    }
}

mod lane_drawings {
    use glam::{DVec2, DVec3};
    use omsi_sim::traffic::LaneKind;
    use openomsi_game::testing::devtools::{
        near_stretch, sketch_lanes, spline_middle, Ink, LaneShape, Sketch, ARROW_EVERY_M,
    };

    /// A lane's middle line of its spline: back across by its offset, to the left of the
    /// spline's way for a lane to its right, and the other way for one that runs against it.
    #[test]
    fn a_spline_s_middle_line_is_its_lane_moved_back_by_its_offset() {
        // a spline running north along x = 0; a lane 1.75 m to its right runs north at
        // x = 1.75, the one coming back, 1.75 m to its left, runs south at x = -1.75 and was
        // laid with an offset of -1.75 (left of the spline's way)
        let north: Vec<DVec3> = (0..5)
            .map(|i| DVec3::new(1.75, i as f64 * 3.0, 0.0))
            .collect();
        for p in spline_middle(&north, &[0.0; 5], 1.75, false) {
            assert!(p.x.abs() < 1e-6, "{p:?}");
        }
        let south: Vec<DVec3> = (0..5)
            .rev()
            .map(|i| DVec3::new(-1.75, i as f64 * 3.0, 0.0))
            .collect();
        for p in spline_middle(&south, &[180.0; 5], -1.75, true) {
            assert!(p.x.abs() < 1e-6, "{p:?}");
        }
        // (a spline running east: right of it is south)
        let east = [DVec3::new(0.0, -2.0, 0.0)];
        let m = spline_middle(&east, &[90.0], 2.0, false);
        assert!((m[0] - DVec3::ZERO).length() < 1e-6, "{m:?}");
    }

    /// Only the stretch of a lane near the camera is drawn, a point beyond at either end.
    #[test]
    fn only_the_stretch_near_the_camera_is_drawn() {
        let pts: Vec<DVec3> = (0..100)
            .map(|i| DVec3::new(0.0, i as f64 * 10.0, 0.0))
            .collect();
        assert_eq!(near_stretch(&pts, DVec2::new(0.0, 500.0), 25.0).0, 47..54);
        assert_eq!(near_stretch(&pts, DVec2::new(0.0, 0.0), 15.0).0, 0..3);
        assert_eq!(near_stretch(&pts, DVec2::new(500.0, 0.0), 15.0).0, 0..0);
        assert_eq!(near_stretch(&pts, DVec2::new(0.0, 990.0), 5.0).0, 98..100);
        // (with how near the nearest point comes)
        assert_eq!(near_stretch(&pts, DVec2::new(3.0, 504.0), 25.0).1, 5.0);
        assert_eq!(near_stretch(&pts, DVec2::new(500.0, 0.0), 15.0).1, 500.0);
        assert_eq!(near_stretch(&[], DVec2::ZERO, 15.0), (0..0, f64::INFINITY));
    }

    /// A lane is a line with an arrow head every ten metres the way it runs, in its way's
    /// colour; the chosen vehicle's lane is drawn in its own; the splines' middle lines
    /// under them.
    #[test]
    fn a_lane_is_drawn_with_arrows_the_way_it_runs() {
        let lane = LaneShape {
            points: vec![DVec3::ZERO, DVec3::new(0.0, 25.0, 0.0)],
            kind: LaneKind::Sidewalk,
            chosen: false,
        };
        let middle = vec![DVec3::new(-2.0, 0.0, 0.0), DVec3::new(-2.0, 25.0, 0.0)];
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_lanes(&mut s, &[lane.clone()], &[middle]);
        assert_eq!(ARROW_EVERY_M, 10.0);
        // the middle line, the lane, and at 5, 15 and 25 m two strokes each
        assert_eq!(s.lines.len(), 1 + 1 + 2 * 3);
        assert_eq!(s.lines[0].ink, Ink::Spline);
        assert!(s.lines[1..].iter().all(|l| l.ink == Ink::Pavement));
        // (a stroke runs back from the tip)
        let stroke = s.lines[2];
        assert_eq!(stroke.a.y, 5.0);
        assert!(stroke.b.y < 5.0);
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_lanes(
            &mut s,
            &[LaneShape {
                chosen: true,
                ..lane
            }],
            &[],
        );
        assert!(s
            .lines
            .iter()
            .all(|l| l.ink == Ink::ChosenLane && l.width > 2.0));
    }
}

mod path_drawings {
    use glam::DVec3;
    use omsi_sim::traffic::{LaneBuilder, LaneKind};
    use openomsi_game::testing::devtools::{
        sketch_paths, wait_point, way_along, AiPath, Ink, Sketch,
    };

    /// A straight lane north along x = `x` from y = `y0`, `n` points 10 m apart.
    fn north(x: f64, y0: f64, n: usize) -> omsi_sim::traffic::Lane {
        let pts = (0..n)
            .map(|i| DVec3::new(x, y0 + i as f64 * 10.0, 0.0))
            .collect();
        LaneBuilder::polyline(pts, LaneKind::Street, 3.5)
    }

    /// An AI vehicle's way starts where it is on its lane, runs on along the lanes it
    /// chose, and ends as far ahead as is drawn.
    #[test]
    fn the_way_ahead_follows_the_lanes_chosen() {
        let lanes = vec![north(0.0, 0.0, 4), north(0.0, 30.0, 6), north(5.0, 0.0, 2)];
        let way = way_along(&lanes, 0, 12.5, &[1], 40.0);
        assert_eq!(way.first().copied(), Some(DVec3::new(0.0, 12.5, 0.0)));
        assert_eq!(way.last().copied(), Some(DVec3::new(0.0, 52.5, 0.0)));
        // (the second lane starts where the first ends: no step in between)
        assert!(way.windows(2).all(|w| w[1].y >= w[0].y));
        // without lanes after it, it ends with its own
        let way = way_along(&lanes, 0, 0.0, &[], 500.0);
        assert_eq!(way.last().copied(), Some(DVec3::new(0.0, 30.0, 0.0)));
        // a lane that is not there: no way
        assert!(way_along(&lanes, 9, 0.0, &[1], 40.0).is_empty());
        // past its end: its last point
        assert_eq!(
            way_along(&lanes, 2, 99.0, &[], 40.0),
            vec![DVec3::new(5.0, 10.0, 0.0)]
        );
    }

    /// Metres are counted as the traffic counts them: along each lane, slopes included,
    /// and nothing for going over from a lane's end to the next one's start.
    #[test]
    fn the_way_is_measured_as_the_traffic_measures_it() {
        // two lanes north with a 2 m gap between them (as `Network::link` joins them)
        let lanes = vec![north(0.0, 0.0, 4), north(0.0, 32.0, 6)];
        let way = way_along(&lanes, 0, 0.0, &[1], 50.0);
        assert!((*way.last().unwrap() - DVec3::new(0.0, 52.0, 0.0)).length() < 1e-9);
        // a wait 45 m ahead: 30 m on the first lane, 15 m on the second
        let (at, dir) = wait_point(&lanes, 0, 0.0, &[1], 45.0).unwrap();
        assert!((at - DVec3::new(0.0, 47.0, 0.0)).length() < 1e-9, "{at:?}");
        assert!((dir - DVec3::Y).length() < 1e-9);
        // beyond the lanes' end: no wait point
        assert!(wait_point(&lanes, 0, 0.0, &[1], 200.0).is_none());
        // on a slope: 75 m up a 60 m long, 45 m high climb is its top
        let up = vec![
            DVec3::ZERO,
            DVec3::new(0.0, 60.0, 45.0),
            DVec3::new(0.0, 100.0, 45.0),
        ];
        let lanes = vec![LaneBuilder::polyline(up.clone(), LaneKind::Street, 3.5)];
        assert!((lanes[0].dist[1] - 75.0).abs() < 1e-3);
        let way = way_along(&lanes, 0, 0.0, &[], 75.0);
        assert!((*way.last().unwrap() - up[1]).length() < 1e-6);
        let (at, _) = wait_point(&lanes, 0, 0.0, &[], 75.0).unwrap();
        assert!((at - up[1]).length() < 1e-6);
    }

    /// A way is a line, the chosen one wider; where it waits a red bar across it; a line to
    /// the vehicle it follows.
    #[test]
    fn a_path_shows_where_it_waits_and_whom_it_follows() {
        let path = AiPath {
            way: vec![DVec3::ZERO, DVec3::new(0.0, 30.0, 0.0)],
            wait: Some((DVec3::new(0.0, 20.0, 0.0), DVec3::Y)),
            lead: Some(DVec3::new(0.0, 12.0, 0.0)),
            at: DVec3::ZERO,
            chosen: false,
        };
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_paths(&mut s, &[path.clone()]);
        let inks: Vec<Ink> = s.lines.iter().map(|l| l.ink).collect();
        assert_eq!(inks, [Ink::Path, Ink::Wait, Ink::Lead]);
        // (the bar across the way, 20 m along it)
        let bar = s.lines[1];
        assert!((bar.a.y - 20.0).abs() < 1e-4 && (bar.b.y - 20.0).abs() < 1e-4);
        assert!((bar.a.x - bar.b.x).abs() > 2.0);
        let mut s = Sketch::new(DVec3::ZERO);
        sketch_paths(
            &mut s,
            &[AiPath {
                wait: None,
                lead: None,
                chosen: true,
                ..path
            }],
        );
        assert_eq!(s.lines.len(), 1);
        assert_eq!(s.lines[0].ink, Ink::ChosenPath);
    }
}

mod shape_drawings {
    use glam::{DVec2, DVec3};
    use omsi_sim::collision::Obb;
    use openomsi_game::testing::devtools::{
        shape_of, sketch_shapes, still_collides, Ink, ShapeKind, Sketch,
    };

    /// A post the player's vehicle knocked over is no longer drawn: the vehicle no longer
    /// collides with it. A box without a map id (a mesh part, -1) always is.
    #[test]
    fn a_knocked_over_post_is_not_drawn() {
        let mut post = Obb::point(DVec3::ZERO, 0.2);
        post.id = 7;
        assert!(still_collides(&post, &[]));
        assert!(still_collides(&post, &[3, 8]));
        assert!(!still_collides(&post, &[3, 7]));
        post.id = -1;
        assert!(still_collides(&post, &[-1]));
    }

    /// A collision box is drawn where the collisions have it: its footprint turned with
    /// its heading, from its floor to its top.
    #[test]
    fn a_collision_box_is_drawn_where_the_collisions_have_it() {
        // a box 2 m across and 4 m long, 3 m high, its middle 1 m ahead of an object at
        // (10, 20, 5) turned east
        let b = Obb::from_box(
            [2.0, 4.0, 3.0, 0.0, 1.0, 1.5],
            DVec3::new(10.0, 20.0, 5.0),
            90.0,
        );
        let s = shape_of(&b, ShapeKind::Solid);
        assert_eq!((s.z0, s.z1), (5.0, 8.0));
        let centre = s.corners.iter().copied().sum::<DVec2>() / 4.0;
        assert!(
            (centre - DVec2::new(11.0, 20.0)).length() < 1e-9,
            "{centre:?}"
        );
        // (turned east, it is long along x)
        let xs: Vec<f64> = s.corners.iter().map(|c| c.x).collect();
        let span = xs.iter().cloned().fold(f64::MIN, f64::max)
            - xs.iter().cloned().fold(f64::MAX, f64::min);
        assert!((span - 4.0).abs() < 1e-9, "{span}");
        let mut sk = Sketch::new(DVec3::ZERO);
        sketch_shapes(
            &mut sk,
            &[
                s,
                shape_of(&b, ShapeKind::Pole),
                shape_of(&b, ShapeKind::Vehicle),
                shape_of(&b, ShapeKind::Own),
            ],
        );
        assert_eq!(sk.lines.len(), 4 * 12);
        let inks: Vec<Ink> = sk.lines.chunks(12).map(|c| c[0].ink).collect();
        assert_eq!(inks, [Ink::Solid, Ink::Pole, Ink::Vehicle, Ink::Own]);
    }
}

/// What the markers' watch reads of a vehicle moving at `kmh` with the forward
/// acceleration `accel`.
fn motion(kmh: f32, accel: f32) -> MarkerInput<'static> {
    MarkerInput {
        speed_ms: kmh / 3.6,
        forward_accel: accel,
        ..Default::default()
    }
}

/// A hard braking is marked once when it starts, from the set deceleration, and again only
/// after it eased to half of it; the first reading of a vehicle marks nothing.
#[test]
fn a_hard_braking_is_marked_once_when_it_starts() {
    let settings = MarkerSettings::default();
    assert_eq!(settings.hard_brake_ms2, HARD_BRAKE_DEFAULT);
    let mut w = MarkerWatch::default();
    // (already braking hard when the record starts: no marker)
    assert!(w.step(&motion(50.0, -4.0), &settings).is_empty());
    assert!(w.step(&motion(40.0, -1.0), &settings).is_empty());
    // a braking from 3 m/s² is hard, against the direction of travel
    assert!(w.step(&motion(40.0, -2.9), &settings).is_empty());
    let found = w.step(&motion(40.0, -3.4), &settings);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, MarkerKind::HardBrake);
    assert_eq!(found[0].note, "3.4 m/s² at 40 km/h");
    // it lasts: no marker again until it eased to half the deceleration
    assert!(w.step(&motion(30.0, -5.0), &settings).is_empty());
    assert!(w.step(&motion(25.0, -1.6), &settings).is_empty());
    assert!(w.step(&motion(20.0, -3.1), &settings).is_empty());
    assert!(w.step(&motion(20.0, -1.4), &settings).is_empty());
    assert_eq!(w.step(&motion(18.0, -3.1), &settings).len(), 1);
    // backwards, the deceleration is a forward acceleration
    let mut w = MarkerWatch::default();
    w.step(&motion(-10.0, 0.0), &settings);
    assert_eq!(w.step(&motion(-10.0, 3.5), &settings).len(), 1);
    // standing, nothing is a braking; and a kind switched off marks nothing
    let mut w = MarkerWatch::default();
    w.step(&motion(0.0, 0.0), &settings);
    assert!(w.step(&motion(2.0, -6.0), &settings).is_empty());
    let mut off = settings;
    off.toggle(MarkerKind::HardBrake);
    let mut w = MarkerWatch::default();
    w.step(&motion(40.0, 0.0), &off);
    assert!(w.step(&motion(40.0, -6.0), &off).is_empty());
}

/// The hard braking's deceleration moves a step at a time within its bounds.
#[test]
fn the_hard_braking_s_deceleration_stays_in_its_bounds() {
    let mut s = MarkerSettings::default();
    s.step_hard_brake(true);
    assert_eq!(s.hard_brake_ms2, 3.5);
    for _ in 0..40 {
        s.step_hard_brake(true);
    }
    assert_eq!(s.hard_brake_ms2, HARD_BRAKE_MAX);
    for _ in 0..40 {
        s.step_hard_brake(false);
    }
    assert_eq!(s.hard_brake_ms2, HARD_BRAKE_MIN);
}

/// A skid, the doors and the stops are marked when they change, not while they last.
#[test]
fn skids_doors_and_stops_are_marked_when_they_change() {
    let settings = MarkerSettings::default();
    let mut w = MarkerWatch::default();
    let at = |skid: bool, doors: bool, stop: bool| MarkerInput {
        speed_ms: if stop { 0.0 } else { 10.0 },
        skidding: Some(skid),
        doors_open: Some(doors),
        at_stop: Some((stop, Some("Marktplatz"))),
        ..Default::default()
    };
    // (doors open at the start: where things stand, no marker)
    assert!(w.step(&at(false, true, false), &settings).is_empty());
    let found = w.step(&at(true, false, false), &settings);
    let kinds: Vec<MarkerKind> = found.iter().map(|m| m.kind).collect();
    assert_eq!(kinds, [MarkerKind::Skid, MarkerKind::Doors]);
    assert_eq!(found[0].note, "at 36 km/h");
    assert_eq!(found[1].note, "closed");
    assert!(w.step(&at(true, false, false), &settings).is_empty());
    let found = w.step(&at(false, false, true), &settings);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].note, "reached: Marktplatz");
    assert_eq!(w.step(&at(false, true, true), &settings)[0].note, "open");
    w.step(&at(false, false, true), &settings);
    // (left: named as when it was reached, though the duty names the next one now)
    let leaving = MarkerInput {
        at_stop: Some((false, Some("Rathaus"))),
        ..at(false, false, false)
    };
    let found = w.step(&leaving, &settings);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].note, "left: Marktplatz");
    // a vehicle that has none of these marks none of them
    let mut w = MarkerWatch::default();
    w.step(&MarkerInput::default(), &settings);
    assert!(w.step(&MarkerInput::default(), &settings).is_empty());
}

/// The markers are `mark` lines of the record, after the object's line, and the Record page
/// lists them newest first; the Mark button asks for one only while a record is written.
#[test]
fn markers_are_lines_of_the_record_and_lines_of_the_page() {
    let dir = std::env::temp_dir().join(format!("depot_dev_record_mark_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Record.index()));
    t.apply(DevEvent::Mark);
    assert!(t.frame(0.0).panel.unwrap().marks.is_empty());
    t.recording = Some(Recording::start(&dir, "test").unwrap());
    let mut rec = t.recording.take().unwrap();
    let settings = t.markers;
    rec.watch(at(10, 1.0), &motion(50.0, 0.0), &settings)
        .unwrap();
    let found = rec
        .watch(at(11, 1.1), &motion(50.0, -4.0), &settings)
        .unwrap();
    assert_eq!(found.len(), 1);
    t.marked(&found, 11, 1.1);
    let by_hand = Marker {
        kind: MarkerKind::Manual,
        note: "#1".into(),
    };
    rec.mark(at(12, 1.2), &by_hand).unwrap();
    t.marked(&[by_hand], 12, 1.2);
    // (another object: its first reading only sets where things stand)
    assert!(rec
        .watch(
            RecordAt {
                target: Target::Traffic(3),
                label: &|| "AI vehicle: Golf/golf.ovh".to_string(),
                frame: 13,
                sim_s: 1.3
            },
            &motion(50.0, -4.0),
            &settings
        )
        .unwrap()
        .is_empty());
    let path = rec.path.clone();
    rec.end().unwrap();
    let lines: Vec<serde_json::Value> = std::fs::read_to_string(&path)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert_eq!(lines[1]["t"], "obj");
    assert_eq!(
        lines[2],
        serde_json::json!({"t": "mark", "frame": 11, "sim_s": 1.1, "kind": "hard_brake",
            "note": "4.0 m/s² at 50 km/h"})
    );
    assert_eq!(lines[3]["kind"], "manual");
    let p = t.frame(0.0).panel.unwrap();
    assert_eq!(p.marks.len(), 2);
    assert_eq!(p.marks[0].kind, MarkerKind::Manual);
    assert_eq!(p.marks[0].when, "1.20 s · f12");
    // the page's switches
    t.apply(DevEvent::ToggleMarker(MarkerKind::Doors));
    assert!(!t.markers.watches(MarkerKind::Doors));
    assert!(t.markers.watches(MarkerKind::Manual));
    t.apply(DevEvent::HardBrake(false));
    assert_eq!(t.markers.hard_brake_ms2, 2.5);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_player_vehicle_starts_the_watch_afresh_and_markers_by_hand_count_on() {
    let dir = std::env::temp_dir().join(format!("depot_dev_record_swap_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut rec = Recording::start(&dir, "test").unwrap();
    let settings = MarkerSettings::default();
    let doors = |open: bool| MarkerInput {
        doors_open: Some(open),
        ..Default::default()
    };
    rec.player_vehicle_is(Some(1));
    assert!(rec
        .watch(at(1, 0.1), &doors(false), &settings)
        .unwrap()
        .is_empty());
    // the player takes another vehicle of the same type, whose doors are open: no marker
    rec.player_vehicle_is(Some(2));
    assert!(rec
        .watch(at(2, 0.2), &doors(true), &settings)
        .unwrap()
        .is_empty());
    // the same vehicle on: its doors closing is one
    rec.player_vehicle_is(Some(2));
    let found = rec.watch(at(3, 0.3), &doors(false), &settings).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].kind, MarkerKind::Doors);
    // markers by hand are numbered by the record, past any list of the page
    for n in 1..=3 {
        let m = rec.mark_by_hand(at(4, 0.4)).unwrap();
        assert_eq!(m.note, format!("#{n}"));
    }
    rec.end().unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The name the record gives the player's vehicle in these tests.
fn player_s() -> String {
    "Player's vehicle".to_string()
}

/// The Physics page shows every coupled part of an articulated vehicle: the rear section of
/// an articulated bus, and both of a bi-articulated one, each with its own wheels, whose
/// axles go on counting from the front part's.
#[test]
fn the_physics_page_shows_every_coupled_part() {
    use openomsi_game::testing::devtools::PartReading;
    let wheel = |rpm: f32| WheelReading {
        driven: false,
        rpm,
        suspension_m: -0.01,
        tyre: None,
    };
    let part = |first_axle: usize, rigid: bool| PartReading {
        model: if rigid {
            BodyModel::Rigid
        } else {
            BodyModel::Kinematic
        },
        mass_kg: rigid.then_some(7000.0),
        position: [1.0, 2.0, 3.0],
        heading_deg: 80.0,
        pitch_deg: 0.5,
        bank_deg: -0.25,
        road_grade: None,
        skidding: None,
        first_axle,
        wheels: if rigid {
            vec![[wheel(100.0), wheel(101.0)]]
        } else {
            Vec::new()
        },
    };
    let mut r = physics_reading();
    r.joints_deg = vec![-12.5, 4.0];
    r.parts = vec![part(2, true), part(3, false)];
    let lines = physics_lines(&r);
    let heads: Vec<&str> = lines
        .iter()
        .filter(|l| l.value.is_empty())
        .map(|l| l.label.as_str())
        .collect();
    assert!(heads.contains(&"Part 2 (behind joint 1)"));
    assert!(heads.contains(&"Part 3 (behind joint 2)"));
    // (the second part's axle is the vehicle's third, and the front's two are still there)
    assert!(heads.contains(&"Axle 3 left"));
    assert!(heads.contains(&"Axle 3 right"));
    assert!(heads.contains(&"Axle 1 left") && heads.contains(&"Axle 2 right, driven"));
    assert_eq!(heads.iter().filter(|h| h.starts_with("Part ")).count(), 2);
    // (a part that follows its joint has no body: no mass, no wheels, but its motion)
    let rear = lines
        .iter()
        .skip_while(|l| l.label != "Part 3 (behind joint 2)")
        .collect::<Vec<_>>();
    assert!(rear
        .iter()
        .any(|l| l.label == "Model" && l.value == "Kinematic model"));
    assert!(rear
        .iter()
        .any(|l| l.label == "Heading" && l.value == "80.00°"));
    assert!(!rear.iter().any(|l| l.label == "Mass"));
    assert!(!rear.iter().any(|l| l.label.starts_with("Axle")));
    // (a vehicle with no coupled part shows none)
    let alone = physics_lines(&physics_reading());
    assert!(!alone.iter().any(|l| l.label.starts_with("Part ")));
}

/// A value being typed has a cursor: the arrow keys, Home and End move it, typing goes in
/// at it, Backspace and Delete take the character before and after it, and a number or a
/// text that is too long is cut at the limit wherever it goes in.
#[test]
fn a_value_being_typed_has_a_cursor() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["throttle_in"]);
    t.sample
        .take(&reading(1, &names, &[0.42], &[], &[]), 0.0, |_| {
            String::new()
        });
    t.apply(DevEvent::EditVar(0));
    assert_eq!(t.edit.as_ref().unwrap().cursor, 4);
    for _ in 0..2 {
        assert_eq!(t.key(KeyCode::ArrowLeft, true), KeyAnswer::Taken);
    }
    assert_eq!(t.edit.as_ref().unwrap().cursor, 2);
    assert!(t.type_text("9"));
    assert_eq!(t.edit.as_ref().unwrap().text, "0.942");
    assert_eq!(t.edit.as_ref().unwrap().cursor, 3);
    t.key(KeyCode::Delete, true);
    assert_eq!(t.edit.as_ref().unwrap().text, "0.92");
    t.key(KeyCode::Backspace, true);
    assert_eq!(t.edit.as_ref().unwrap().text, "0.2");
    t.key(KeyCode::Home, true);
    t.key(KeyCode::Backspace, true);
    assert_eq!(t.edit.as_ref().unwrap().text, "0.2");
    assert_eq!(t.edit.as_ref().unwrap().cursor, 0);
    t.key(KeyCode::ArrowLeft, true);
    assert_eq!(t.edit.as_ref().unwrap().cursor, 0);
    t.key(KeyCode::End, true);
    t.key(KeyCode::ArrowRight, true);
    assert_eq!(t.edit.as_ref().unwrap().cursor, 3);
    // (a place past the end, or none at all, is the end)
    t.apply(DevEvent::EditCursor(1));
    assert_eq!(t.edit.as_ref().unwrap().cursor, 1);
    t.apply(DevEvent::EditCursor(99));
    assert_eq!(t.edit.as_ref().unwrap().cursor, 3);
    // (the limit holds when typing goes in the middle)
    t.apply(DevEvent::EditCursor(1));
    t.type_text(&"7".repeat(100));
    assert_eq!(t.edit.as_ref().unwrap().text.chars().count(), NUMBER_MAX);
    // (characters of more than one byte)
    t.apply(DevEvent::EditVar(0));
    t.edit.as_mut().unwrap().text = "ação".into();
    t.apply(DevEvent::EditCursor(2));
    t.type_text("é");
    t.key(KeyCode::Delete, true);
    assert_eq!(t.edit.as_ref().unwrap().text, "açéo");
    t.key(KeyCode::Backspace, true);
    assert_eq!(t.edit.as_ref().unwrap().text, "aço");
    // (Enter still sends the whole text, wherever the cursor stands)
    t.edit.as_mut().unwrap().text = "0.8".into();
    t.apply(DevEvent::EditCursor(1));
    t.key(KeyCode::Enter, true);
    assert_eq!(t.pending.len(), 1);
}

/// A click in the field a value is typed in moves the cursor and keeps the typing; a click
/// anywhere else ends it. The field's place is the one the last frame drew.
#[test]
fn a_click_in_the_field_moves_the_cursor_and_keeps_the_typing() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["throttle_in"]);
    t.sample
        .take(&reading(1, &names, &[0.42], &[], &[]), 0.0, |_| {
            String::new()
        });
    t.apply(DevEvent::EditVar(0));
    let (inside, outside) = (Vec2::new(30.0, 30.0), Vec2::new(500.0, 500.0));
    // (the field was not drawn yet: nothing is inside it)
    assert!(!t.over_edit_field(inside));
    t.set_edit_field(Some(omsi_ui::Rect::new(20.0, 20.0, 100.5, 20.0)));
    // (the field's last part of a pixel is inside it too)
    assert!(t.over_edit_field(Vec2::new(120.4, 30.0)));
    assert!(!t.over_edit_field(Vec2::new(120.6, 30.0)));
    assert!(t.over_edit_field(inside));
    assert!(!t.over_edit_field(outside));
    t.unfocus(false, t.over_edit_field(inside));
    assert!(t.edit.is_some());
    t.unfocus(false, t.over_edit_field(outside));
    assert!(t.edit.is_none());
    assert!(!t.over_edit_field(inside));
    // (a drawn field says where it stands and where a press in it puts the cursor)
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let names = strings(&["throttle_in"]);
    t.sample
        .take(&reading(1, &names, &[0.42], &[], &[]), 0.0, |_| {
            String::new()
        });
    t.apply(DevEvent::EditVar(0));
    let frame = t.frame(0.0);
    // (where the field stands is what the interface drew, away from any click)
    let mut ui = omsi_ui::widgets::Ui::new();
    ui.begin(SIZE, 1.0, 0.016);
    let (drawn, field) = frame.draw_with_field(&mut ui, SIZE);
    let field = field.expect("the field is drawn");
    ui.finish();
    assert!(drawn.is_empty(), "a frame nobody clicks in asks nothing");
    assert!(field.w > 0.0 && field.h > 0.0);
    let inside = Vec2::new(field.right() - 4.0, field.center().y);
    let events = click(&frame, inside);
    // (the press puts the cursor where it was, before the text's end or at it)
    assert!(events.iter().any(|e| matches!(e, DevEvent::EditCursor(_))));
    assert!(!events.iter().any(|e| matches!(e, DevEvent::EditVar(_))));
}

fn const_file(
    file: &str,
    consts: &[(&str, f32)],
    curves: &[(&str, &[(f32, f32)])],
) -> ConstFileShown {
    ConstFileShown {
        file: file.to_string(),
        read: true,
        consts: consts.iter().map(|(n, v)| (n.to_string(), *v)).collect(),
        curves: curves
            .iter()
            .map(|(n, p)| (n.to_string(), p.to_vec()))
            .collect(),
    }
}

/// The Constants page lists every file with its constants and curves; a name given again
/// later, in any case, marks the earlier line as replaced, as the scripts use the later.
#[test]
fn the_constants_page_lists_each_file_and_marks_what_a_later_line_replaced() {
    let files = [
        const_file(
            "script/engine.txt",
            &[("idle_rpm", 600.0), ("max_rpm", 2400.0)],
            &[("torque", &[(0.0, 0.0), (1000.0, 800.0)])],
        ),
        const_file(
            "script/gearbox.txt",
            &[("MAX_RPM", 2600.0)],
            &[("torque", &[])],
        ),
        ConstFileShown {
            file: "script/missing.txt".into(),
            ..Default::default()
        },
    ];
    let rows = const_rows(&files);
    let konst = |name: &str, value: f32, replaced: bool| ConstRow::Const {
        name: name.into(),
        value,
        replaced,
    };
    let file = |file: &str, read: bool| ConstRow::File {
        file: file.into(),
        read,
    };
    assert_eq!(
        rows,
        [
            file("script/engine.txt", true),
            konst("idle_rpm", 600.0, false),
            konst("max_rpm", 2400.0, true),
            ConstRow::Curve {
                name: "torque".into(),
                points: 2,
                replaced: true,
            },
            ConstRow::Point { x: 0.0, y: 0.0 },
            ConstRow::Point {
                x: 1000.0,
                y: 800.0
            },
            file("script/gearbox.txt", true),
            konst("MAX_RPM", 2600.0, false),
            ConstRow::Curve {
                name: "torque".into(),
                points: 0,
                replaced: false,
            },
            file("script/missing.txt", false),
        ]
    );
    // (the filter keeps the lines whose name has it, each under its file, a curve with its
    // points; an empty filter keeps everything)
    assert_eq!(const_rows_shown(&rows, "").len(), rows.len());
    assert_eq!(const_rows_shown(&rows, "max"), [0, 2, 6, 7]);
    assert_eq!(const_rows_shown(&rows, "TORQUE"), [0, 3, 4, 5, 6, 8]);
    assert!(const_rows_shown(&rows, "brake").is_empty());
}

/// The page shows the constfiles the scripts were compiled with, and makes its lines again
/// only for another object or another program.
#[test]
fn the_constants_page_is_made_from_the_compiled_scripts() {
    let dir = std::env::temp_dir().join(format!("dev_consts_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("script")).unwrap();
    let path = dir.join("script").join("door.txt");
    std::fs::write(
        &path,
        "[const]\ndoor_speed\n1.5\n\n[newcurve]\npush\n[pnt]\n0\n0\n[pnt]\n1\n2\n",
    )
    .unwrap();
    let program = omsi_script::compile(&omsi_script::CompileInput {
        constfiles: vec![path],
        ..Default::default()
    });
    let files = constfiles_of(&program);
    assert_eq!(
        files,
        [const_file(
            "script/door.txt",
            &[("door_speed", 1.5)],
            &[("push", &[(0.0, 0.0), (1.0, 2.0)])]
        )]
    );
    let program = Arc::new(program);
    let mut page = ConstPage::default();
    let mut made = 0;
    page.take(Target::Player, &program, || {
        made += 1;
        files.clone()
    });
    page.take(Target::Player, &program, || {
        made += 1;
        files.clone()
    });
    assert_eq!(made, 1);
    // another program in its place (a reload): the lines are made again, also when the
    // new one is equal in every value
    let reloaded = Arc::new((*program).clone());
    page.take(Target::Player, &reloaded, || {
        made += 1;
        files.clone()
    });
    assert_eq!(made, 2);
    // (the page holds the program it shows: it cannot be dropped and its place taken)
    assert_eq!(Arc::strong_count(&reloaded), 2);
    assert_eq!(Arc::strong_count(&program), 1);
    page.take(Target::Traffic(4), &reloaded, || {
        made += 1;
        Vec::new()
    });
    assert_eq!(made, 3);
    assert!(page.rows.is_empty());
    page.clear();
    assert!(page.rows.is_empty());
    assert_eq!(Arc::strong_count(&reloaded), 1);
}

/// The Constants page has the filter's field, as the Variables page has.
#[test]
fn the_constants_page_has_the_filter() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    let panel = panel_rect(SIZE);
    t.apply(DevEvent::Tab(Tab::Consts.index()));
    let field = Vec2::new(panel.center().x, panel.y + 12.0 + BODY_TOP + 14.0);
    let layout = Layout::new(SIZE);
    assert!(layout.over_filter(Some(Tab::Consts), field));
    assert!(!layout.over_filter(Some(Tab::World), field));
    assert_eq!(click(&t.frame(0.0), field), [DevEvent::FocusFilter(true)]);
}

fn setvar_row(name: &str, scheme: Option<f32>, value: Option<f32>) -> SetvarRow {
    SetvarRow {
        name: name.into(),
        scheme,
        value,
    }
}

/// The Setvar page lists the variables of the vehicle's own scheme first, then those only
/// other schemes set, each once in any case; a name the scripts do not have holds nothing.
#[test]
fn the_setvar_page_lists_the_own_scheme_first() {
    let vars = |list: &[(&str, f32)]| -> Vec<(String, f32)> {
        list.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    };
    let bvg = vars(&[("Display_Type", 1.0), ("lost", 0.0)]);
    let hvl = vars(&[
        ("display_type", 2.0),
        ("Display_Type", 3.0),
        ("Matrix_On", 1.0),
    ]);
    let schemes = [("BVG", bvg.as_slice()), ("HVL", hvl.as_slice())];
    let value_of = |name: &str| match name.to_lowercase().as_str() {
        "display_type" => Some(2.0),
        "matrix_on" => Some(0.0),
        _ => None,
    };
    let r = setvar_reading(schemes, Some(1), value_of);
    assert_eq!(r.scheme.as_deref(), Some("HVL"));
    assert_eq!(r.schemes, 2);
    assert_eq!(
        r.rows,
        [
            // (the later line of the own scheme holds, as when the vehicle is made)
            setvar_row("display_type", Some(3.0), Some(2.0)),
            setvar_row("Matrix_On", Some(1.0), Some(0.0)),
            setvar_row("lost", None, None),
        ]
    );
    let differing: Vec<&str> = r.differing().map(|r| r.name.as_str()).collect();
    assert_eq!(differing, ["display_type", "Matrix_On"]);
    // (the model's own textures: no scheme of its own, every value only listed)
    let r = setvar_reading(schemes, None, value_of);
    assert_eq!(r.scheme, None);
    assert!(r.rows.iter().all(|row| row.scheme.is_none()));
    assert_eq!(r.differing().count(), 0);
    // (a scheme the vehicle lists no more counts as none)
    assert_eq!(setvar_reading(schemes, Some(7), value_of).scheme, None);
}

/// Reading a vehicle's Setvar page reads its scheme's lines and its variables, and changes
/// nothing in it.
#[test]
fn reading_a_vehicle_s_setvars_changes_nothing_in_it() {
    let mut v = script_test_vehicle("{frame}\n{end}\n", "Display_Type\nColorscheme\n", "");
    std::sync::Arc::get_mut(&mut v.ty).unwrap().paint_schemes = vec![
        omsi_sim::vehicle::PaintScheme {
            name: "BVG".into(),
            set_vars: vec![("Display_Type".into(), 1.0)],
            ..Default::default()
        },
        omsi_sim::vehicle::PaintScheme {
            name: "HVL".into(),
            set_vars: vec![("Display_Type".into(), 2.0)],
            ..Default::default()
        },
    ];
    v.host.paint_scheme = Some(Some(1));
    v.set_var("Display_Type", 2.0);
    let before = v.state.vars.clone();
    let r = read_setvars(&v);
    assert_eq!(v.state.vars, before);
    assert_eq!(r.scheme.as_deref(), Some("HVL"));
    assert_eq!(r.rows, [setvar_row("Display_Type", Some(2.0), Some(2.0))]);
    // (a vehicle made before its scheme was known: the scheme its `Colorscheme` names)
    v.host.paint_scheme = None;
    v.set_var("Colorscheme", 0.0);
    assert_eq!(read_setvars(&v).scheme.as_deref(), Some("BVG"));
    v.set_var("Colorscheme", -1.0);
    assert_eq!(read_setvars(&v).scheme, None);
}

/// A line of the Setvar page is typed and sent as a variable is; Revert sends the scheme's
/// value of every variable that holds another, each as a command of its own.
#[test]
fn a_setvar_is_changed_and_reverted_with_commands() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.apply(DevEvent::Tab(Tab::Setvars.index()));
    t.setvars = Some(SetvarReading {
        scheme: Some("HVL".into()),
        schemes: 2,
        rows: vec![
            setvar_row("Display_Type", Some(2.0), Some(2.0)),
            setvar_row("Matrix_On", Some(1.0), Some(0.0)),
            setvar_row("lost", None, None),
        ],
    });
    // (below the scheme's name and the columns' heads: the first line)
    let panel = panel_rect(SIZE);
    let line = |n: f32| {
        Vec2::new(
            panel.center().x,
            panel.y + 12.0 + BODY_TOP + 18.0 + 6.0 + 22.0 + n * 22.0 + 11.0,
        )
    };
    let frame = t.frame(0.0);
    assert_eq!(click(&frame, line(0.0)), [DevEvent::EditSetvar(0)]);
    // (a name the scripts do not have takes no typing)
    assert!(click(&frame, line(2.0)).is_empty());
    t.apply(DevEvent::EditSetvar(2));
    assert!(t.edit.is_none());
    t.apply(DevEvent::EditSetvar(0));
    assert_eq!(t.edit.as_ref().unwrap().text, "2");
    // (the page's own row, not the variable in that place of the Variables page's list)
    assert_eq!(t.edit.as_ref().unwrap().target, EditTarget::Setvar(0));
    assert_ne!(t.edit.as_ref().unwrap().target, EditTarget::Number(0));
    t.key(KeyCode::Backspace, true);
    t.type_text("4");
    t.key(KeyCode::Enter, true);
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].command, set("Display_Type", 4.0));
    t.pending.clear();
    t.apply(DevEvent::RevertSetvars);
    assert_eq!(t.pending.len(), 1);
    assert_eq!(t.pending[0].command, set("Matrix_On", 1.0));
    assert_eq!(t.pending[0].target, Target::Player);
    // (asked again before the frame: it waits once)
    t.apply(DevEvent::RevertSetvars);
    assert_eq!(t.pending.len(), 1);
    // (a scenery object has no paint schemes: nothing to revert)
    t.setvars = None;
    t.pending.clear();
    t.apply(DevEvent::RevertSetvars);
    assert!(t.pending.is_empty());
}

/// The game applies a Setvar page's command as any variable's: the vehicle's variable gets
/// the value, and its paint scheme's files are not touched.
#[test]
fn a_setvar_command_writes_only_the_variable() {
    let mut v = script_test_vehicle("{frame}\n{end}\n", "Display_Type\n", "");
    assert_eq!(
        apply_to(&mut v, &set("Display_Type", 3.0)),
        Outcome::Applied
    );
    assert_eq!(v.var("Display_Type"), Some(3.0));
    assert_eq!(read_setvars(&v).rows, []);
}

/// Names are compared as the compiler compares them: only ASCII letters in any case, so
/// `Ä` and `ä` are two constants the scripts both use.
#[test]
fn the_constants_page_compares_names_as_the_compiler_does() {
    let consts = [("Ä", 1.0), ("ä", 2.0), ("Max", 3.0), ("max", 4.0)];
    let files = [const_file("script/a.txt", &consts, &[])];
    let replaced: Vec<bool> = const_rows(&files)
        .iter()
        .filter_map(|r| match r {
            ConstRow::Const { replaced, .. } => Some(*replaced),
            _ => None,
        })
        .collect();
    assert_eq!(replaced, [false, false, true, false]);
}

/// The player's vehicle chosen from the list is whichever the player sits in: after a
/// change of vehicle the title names the new one, not the one listed when it was chosen.
#[test]
fn the_title_follows_the_player_s_vehicle_when_it_is_another_one() {
    let mut t = tools();
    t.apply(DevEvent::TogglePanel);
    t.player_vehicle_is(Some(1), || "first/first.bus".into());
    t.targets = vec![
        TargetInfo {
            name: "first/first.bus".into(),
            ..info(Target::Player, 0.0)
        },
        info(Target::Traffic(3), 12.0),
    ];
    t.apply(DevEvent::Select(Target::Player));
    assert_eq!(t.title().name, "first/first.bus");
    // (the same vehicle: its name is not asked again)
    t.player_vehicle_is(Some(1), || unreachable!());
    // another vehicle
    t.player_vehicle_is(Some(2), || "second/second.bus".into());
    assert_eq!(t.title().name, "second/second.bus");
    // (another object chosen: its name is its own, whatever the player sits in)
    t.apply(DevEvent::Select(Target::Traffic(3)));
    let traffic = t.title();
    t.player_vehicle_is(Some(3), || "third/third.bus".into());
    assert_eq!(t.title(), traffic);
    // no vehicle: the plain title
    t.target_lost();
    t.targets = vec![info(Target::Player, 0.0)];
    t.apply(DevEvent::Select(Target::Player));
    t.player_vehicle_is(None, String::new);
    assert_eq!(t.title(), Title::player());
}
