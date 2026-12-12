//! The OpenWeather key is kept in a file of its own in `~/.depot`, never in the settings.
//! One test in its own program: it points HOME at a folder of its own.

use omsi_launcher_lib::realworld::*;

#[test]
fn the_key_is_kept_cleaned_and_forgotten() {
    let home = std::env::temp_dir().join(format!("depot-realworld-key-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::env::set_var("HOME", &home);
    std::env::set_var("USERPROFILE", &home);

    assert!(!key_present());
    assert_eq!(load_key(), None);
    assert!(!save_key("short"));
    assert!(save_key("  \"0123456789abcdef0123456789abcdef\"\n"));
    assert!(key_present());
    assert_eq!(
        load_key().as_deref(),
        Some("0123456789abcdef0123456789abcdef")
    );
    // the key is in no settings file
    let settings = home.join(".depot").join("settings.cfg");
    assert!(
        !settings.exists()
            || !std::fs::read_to_string(settings)
                .unwrap()
                .contains("0123456789abcdef")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.join(".depot").join("openweather.key"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
    }
    forget_key();
    assert!(!key_present());
    let _ = std::fs::remove_dir_all(&home);
}
