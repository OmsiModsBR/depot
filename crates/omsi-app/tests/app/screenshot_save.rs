use openomsi_game::testing::screenshot_save::*;

/// A small picture with some detail: a gradient with a stripe, all opaque.
fn picture(w: u32, h: u32, alpha: u8) -> Vec<u8> {
    (0..w * h)
        .flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let stripe = if y % 7 == 0 { 255 } else { 0 };
            [(x * 3) as u8, (y * 5) as u8, stripe, alpha]
        })
        .collect()
}

#[test]
fn an_opaque_picture_is_saved_as_rgb_and_reads_back_the_same() {
    let (w, h) = (64, 48);
    let px = picture(w, h, 255);
    let png = encode_png(w, h, &px).unwrap();
    let back = image::load_from_memory(&png).unwrap();
    assert_eq!(back.color(), image::ColorType::Rgb8);
    assert_eq!(back.to_rgba8().into_raw(), px);
}

#[test]
fn a_picture_with_transparency_keeps_its_alpha() {
    let (w, h) = (32, 32);
    let mut px = picture(w, h, 255);
    px[3] = 128;
    let png = encode_png(w, h, &px).unwrap();
    let back = image::load_from_memory(&png).unwrap();
    assert_eq!(back.color(), image::ColorType::Rgba8);
    assert_eq!(back.to_rgba8().into_raw(), px);
}

#[test]
fn a_saved_picture_leaves_no_temporary_file() {
    let dir = std::env::temp_dir().join(format!("depot-shot-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("omsi_1.png");
    let mut saves = ShotSaves::default();
    saves.start(path.clone(), 16, 16, picture(16, 16, 255));
    let done = saves.wait();
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].0, path);
    assert!(done[0].1.is_ok());
    assert!(image::open(&path).is_ok());
    assert!(!dir.join("omsi_1.png.part").exists());
    assert!(saves.finished().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_picture_that_cannot_be_written_reports_why() {
    let path = std::path::Path::new("/nonexistent-depot-folder/omsi_1.png");
    assert!(write_png(path, 4, 4, &picture(4, 4, 255)).is_err());
}
