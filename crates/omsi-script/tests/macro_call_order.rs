//! Macro calls that come after every definition of the macro. Synthetic scripts only.

use omsi_script::{compile, CompileInput, NullHost, Program, State, Vm};
use std::path::PathBuf;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "omsi_macro_call_order_{}_{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Compiles the scripts in list order, with a varlist holding `x`.
fn build(tag: &str, scripts: &[(&str, &str)]) -> Program {
    let dir = scratch(tag);
    std::fs::write(dir.join("v.txt"), "x\n").unwrap();
    let paths = scripts
        .iter()
        .map(|(name, src)| {
            let path = dir.join(name);
            std::fs::write(&path, src).unwrap();
            path
        })
        .collect();
    compile(&CompileInput {
        varlists: vec![dir.join("v.txt")],
        scripts: paths,
        ..Default::default()
    })
}

fn x_after_init(p: &Program) -> f64 {
    let mut st = State::new(p);
    Vm::new().run_init(p, &mut st, &mut NullHost);
    st.vars[p.var("x").unwrap() as usize] as f64
}

#[test]
fn a_call_before_the_definition_is_not_reported() {
    let p = build(
        "below",
        &[(
            "main.osc",
            "{init}\n(M.L.set_x)\n{end}\n{macro:set_x}\n7 (S.L.x)\n{end}\n",
        )],
    );
    assert!(p.calls_after_definition.is_empty());
    assert_eq!(x_after_init(&p), 7.0);
}

#[test]
fn a_call_below_the_definition_is_reported_and_still_runs() {
    let p = build(
        "above",
        &[(
            "main.osc",
            "{macro:set_x}\n7 (S.L.x)\n{end}\n{init}\n(M.L.set_x)\n(M.L.set_x)\n{end}\n",
        )],
    );
    assert_eq!(p.calls_after_definition.len(), 1);
    let c = &p.calls_after_definition[0];
    assert_eq!(
        (c.name.as_str(), c.calls, c.first_block.as_str()),
        ("set_x", 2, "init")
    );
    assert!(c.file.ends_with("main.osc"));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert_eq!(x_after_init(&p), 7.0);
}

#[test]
fn a_definition_in_an_earlier_script_is_reported() {
    let p = build(
        "files",
        &[
            ("lib.osc", "{macro:set_x}\n7 (S.L.x)\n{end}\n"),
            ("main.osc", "{init}\n(M.L.set_x)\n{end}\n"),
        ],
    );
    assert_eq!(p.calls_after_definition.len(), 1);
    assert!(p.calls_after_definition[0].file.ends_with("main.osc"));
}

#[test]
fn a_second_definition_below_the_call_is_enough() {
    // the same macro defined in an earlier script and again below the call
    let p = build(
        "twice",
        &[
            ("lib.osc", "{macro:set_x}\n7 (S.L.x)\n{end}\n"),
            (
                "main.osc",
                "{init}\n(M.L.set_x)\n{end}\n{macro:set_x}\n7 (S.L.x)\n{end}\n",
            ),
        ],
    );
    assert!(p.calls_after_definition.is_empty());
}
