//! What the compiler keeps of each constfile: its constants and curves, file by file, in the
//! order the files were read. Synthetic files only.

use omsi_script::{compile, CompileInput};

#[test]
fn every_constfile_is_kept_with_what_it_gave() {
    let dir = std::env::temp_dir().join(format!("constfiles_read_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let first = dir.join("engine.txt");
    let second = dir.join("gearbox.txt");
    std::fs::write(
        &first,
        "[const]\nidle_rpm\n600\n\n[const]\nmax_rpm\n2400\n\n[newcurve]\ntorque\n[pnt]\n0\n0\n[pnt]\n1000\n800\n",
    )
    .unwrap();
    std::fs::write(
        &second,
        "[const]\nmax_rpm\n2600\n\n[newcurve]\nratio\n[pnt]\n1\n3.5\n",
    )
    .unwrap();
    let missing = dir.join("missing.txt");
    let p = compile(&CompileInput {
        constfiles: vec![first.clone(), second.clone(), missing.clone()],
        ..Default::default()
    });
    assert_eq!(p.constfiles.len(), 3);
    let engine = &p.constfiles[0];
    assert_eq!(engine.path, first);
    assert!(engine.read);
    assert_eq!(
        p.consts_of(engine),
        [
            ("idle_rpm".to_string(), 600.0),
            ("max_rpm".to_string(), 2400.0)
        ]
    );
    let torque: Vec<&str> = p.curves[engine.curves.start as usize..engine.curves.end as usize]
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(torque, ["torque"]);
    let gearbox = &p.constfiles[1];
    assert_eq!(p.consts_of(gearbox), [("max_rpm".to_string(), 2600.0)]);
    assert_eq!(p.curves[gearbox.curves.start as usize].name, "ratio");
    // (the later file's value of a name is the one in use, as before)
    assert_eq!(p.constant("max_rpm"), Some(2600.0));
    assert_eq!(p.constant("MAX_RPM"), Some(2600.0));
    assert_eq!(p.constant("idle_rpm"), Some(600.0));
    assert_eq!(p.constant("none"), None);
    // (a file that cannot be read is listed, with nothing, and its error is kept)
    assert_eq!(p.constfiles[2].path, missing);
    assert!(!p.constfiles[2].read);
    assert!(p.consts_of(&p.constfiles[2]).is_empty());
    assert!(p.errors.iter().any(|e| e.file == missing));
}
