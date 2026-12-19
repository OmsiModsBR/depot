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
    assert_eq!(save_key("short"), None);
    // a link is never squeezed into a "key": nothing is kept
    assert_eq!(
        save_key("https://openweathermap.org/api/some/page?lat=25.77&lon=-80.19"),
        None
    );
    assert!(!key_present());
    assert_eq!(
        save_key("  \"0123456789abcdef0123456789abcdef\"\n"),
        Some(KeyFrom::Typed)
    );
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
    // the key pasted inside a link of the service is found and kept
    assert_eq!(
        save_key("https://api.openweathermap.org/data/2.5/weather?lat=25.77&lon=-80.19&units=metric&appid=FEDCBA9876543210fedcba9876543210&x=1"),
        Some(KeyFrom::Link)
    );
    assert_eq!(
        load_key().as_deref(),
        Some("FEDCBA9876543210fedcba9876543210")
    );
    forget_key();
    let _ = std::fs::remove_dir_all(&home);
}
