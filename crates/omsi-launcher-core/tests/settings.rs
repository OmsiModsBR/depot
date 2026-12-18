//! The settings both the launcher and the game read (`omsi_launcher_lib::settings`).

use omsi_launcher_lib::settings::*;
use serde_json::json;

/// The window sizes start with the automatic one, and every other is "<width>x<height>".
#[test]
fn the_window_sizes_are_automatic_or_a_width_by_a_height() {
    assert_eq!(RESOLUTIONS[0].0, "auto");
    for (key, _) in &RESOLUTIONS[1..] {
        let (w, h) = key.split_once('x').unwrap();
        assert!(
            w.parse::<u32>().is_ok() && h.parse::<u32>().is_ok(),
            "{key}"
        );
    }
}

/// Vanilla is drawn by Direct3D 9Ex on Windows, whatever the graphics API or VR say; the other
/// modes never are.
#[test]
fn vanilla_is_the_direct3d9ex_renderer_on_windows() {
    for spelling in ["vanilla", "classic", "omsi2"] {
        for extra in [json!({}), json!({"graphics_api": "vulkan", "vr": true})] {
            let mut s = extra;
            s["graphics"] = json!(spelling);
            assert_eq!(vanilla_on_d3d9(&s), cfg!(windows), "{s}");
        }
    }
    assert!(!vanilla_on_d3d9(&json!({"graphics": "vanilla_plus"})));
    assert!(!vanilla_on_d3d9(&json!({"graphics": "enhanced"})));
    assert!(!vanilla_on_d3d9(&json!({})));
}

/// A saved `graphics_api=d3d9` (any spelling) is read as `graphics=vanilla` with
/// `graphics_api=auto` on Windows, whatever `graphics` said; elsewhere the API is `auto` and
/// the mode stays. "DirectX9 (D3D9Ex)" is never written again (spec 001, settings-cfg).
#[test]
fn a_saved_directx9_api_is_read_as_vanilla() {
    use omsi_launcher_lib::{settings_from_text, settings_to_text};
    for api in ["d3d9", "D3D9Ex", "dx9"] {
        for graphics in ["vanilla_plus", "enhanced"] {
            let v = settings_from_text(Some(&format!("graphics={graphics}\ngraphics_api={api}\n")));
            assert_eq!(v["graphics_api"], "auto");
            let want = if cfg!(windows) { "vanilla" } else { graphics };
            assert_eq!(v["graphics"], want, "{api} {graphics}");
            let text = settings_to_text(&v, None);
            assert!(text.contains("graphics_api=auto\n"), "{text}");
            assert!(text.contains(&format!("graphics={want}\n")), "{text}");
        }
    }
    for api in ["auto", "vulkan", "dx12", "gl"] {
        let v = settings_from_text(Some(&format!("graphics=enhanced\ngraphics_api={api}\n")));
        assert_eq!(
            (v["graphics"].as_str(), v["graphics_api"].as_str()),
            (Some("enhanced"), Some(api))
        );
    }
}

/// The `physics` key (spec 002, `contracts/settings-cfg.md`): a file without it is OMSI
/// Classic, every spelling of the contract reads as its mode, and what is saved is one of the
/// two canonical spellings.
#[test]
fn the_physics_setting_reads_and_is_saved_as_the_contract_says() {
    use omsi_launcher_lib::{settings_from_text, settings_to_text};
    assert_eq!(settings_from_text(None)["physics"], "classic");
    assert_eq!(settings_from_text(Some("msaa=4\n"))["physics"], "classic");
    for (saved, want) in [
        ("classic", "classic"),
        ("omsi", "classic"),
        ("omsi2", "classic"),
        ("OMSI_Classic", "classic"),
        ("depot", "depot"),
        ("Project-Depot", "depot"),
        ("nonsense", "classic"),
        ("", "classic"),
    ] {
        let v = settings_from_text(Some(&format!("physics={saved}\n")));
        assert_eq!(v["physics"], want, "physics={saved}");
    }
    for mode in ["classic", "depot"] {
        let v = json!({ "physics": mode });
        let text = settings_to_text(&v, None);
        assert!(
            text.lines().any(|l| l == format!("physics={mode}")),
            "{text}"
        );
        assert_eq!(settings_from_text(Some(&text))["physics"], mode);
    }
    // a value that is not a mode is not written as it is
    let text = settings_to_text(&json!({ "physics": "nonsense" }), None);
    assert!(text.lines().any(|l| l == "physics=classic"), "{text}");
}

/// The log level: `info` without a file, one of the four names kept, anything else `info`;
/// the switch "Detailed log" of older files is read as `debug` when it was on, and its line
/// is gone once the file is written again.
#[test]
fn the_log_level_is_kept_and_the_old_detailed_log_switch_becomes_debug() {
    use omsi_launcher_lib::{log_level_of, settings_from_text, settings_to_text};
    assert_eq!(settings_from_text(None)["log_level"], "info");
    for (text, level) in [
        ("log_level=error\n", "error"),
        ("log_level=WARN\n", "warn"),
        ("log_level=debug\n", "debug"),
        ("log_level=loud\n", "info"),
        ("detailed_log=1\n", "debug"),
        ("detailed_log=0\n", "info"),
    ] {
        let v = settings_from_text(Some(text));
        assert_eq!(v["log_level"], level, "{text}");
        let written = settings_to_text(&v, Some(text));
        assert!(
            written.contains(&format!("log_level={level}\n")),
            "{written}"
        );
        assert!(!written.contains("detailed_log"), "{written}");
        assert_eq!(settings_from_text(Some(&written))["log_level"], level);
    }
    assert_eq!(log_level_of("yes").name(), "debug");
    assert_eq!(log_level_of("").name(), "info");
}

/// OMSI 2's sound options come over on a first start: the stereo width, how many sounds are
/// heard at once, and the echo, which `[sound_noreverb]` switches off.
#[test]
fn the_originals_sound_options_are_read() {
    let root = std::env::temp_dir().join(format!("omsi-sound-opts-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("options.cfg"),
        "[sound_vol_master]\r\n0.8\r\n\r\n[sound_stereo]\r\n14\r\n\r\n[sound_maxcount]\r\n120\r\n\r\n[sound_noreverb]\r\n\r\n",
    )
    .unwrap();
    let o = omsi_launcher_lib::omsi_options(&root).unwrap();
    assert_eq!(o.settings["stereo"], 14);
    assert_eq!(o.settings["max_sounds"], 120);
    assert_eq!(o.settings["reverb"], false);
    std::fs::write(root.join("options.cfg"), "[sound_stereo]\r\n40\r\n").unwrap();
    let o = omsi_launcher_lib::omsi_options(&root).unwrap();
    assert_eq!(o.settings["stereo"], 20);
    assert_eq!(o.settings["reverb"], true);
    let _ = std::fs::remove_dir_all(&root);
}

/// The sound options survive the settings file, kept within OMSI 2's ranges.
#[test]
fn the_sound_options_go_through_the_settings_file() {
    use omsi_launcher_lib::{settings_from_text, settings_to_text};
    let v = settings_from_text(Some("stereo=3\nmax_sounds=5000\nreverb=0\n"));
    assert_eq!(
        (
            v["stereo"].clone(),
            v["max_sounds"].clone(),
            v["reverb"].clone()
        ),
        (json!(3), json!(1000), json!(false))
    );
    let text = settings_to_text(&v, None);
    for line in ["stereo=3", "max_sounds=1000", "reverb=0"] {
        assert!(text.lines().any(|l| l == line), "{line} in\n{text}");
    }
    // (an unreadable value is the default, not 0)
    let nan = settings_from_text(Some("stereo=NaN\nmax_sounds=inf\n"));
    assert_eq!(
        (nan["stereo"].clone(), nan["max_sounds"].clone()),
        (json!(10), json!(200))
    );
    let d = settings_from_text(None);
    assert_eq!(
        (
            d["stereo"].clone(),
            d["max_sounds"].clone(),
            d["reverb"].clone()
        ),
        (json!(10), json!(200), json!(true))
    );
}
