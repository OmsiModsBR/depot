//! The trace a script machine can keep for the developer tools: what it notes, and that it
//! changes nothing the scripts compute. Synthetic scripts only.

use omsi_script::{
    compile, CompileInput, MacroRun, NullHost, Program, State, Vm, MACRO_TRACE_MOST,
};

/// Compiles `src` with a varlist of `a`, `b` and `result`.
fn build(tag: &str, src: &str) -> Program {
    let dir = std::env::temp_dir().join(format!("omsi_vm_trace_{}_{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.osc"), src).unwrap();
    std::fs::write(dir.join("v.txt"), "a\nb\nresult\n").unwrap();
    let p = compile(&CompileInput {
        varlists: vec![dir.join("v.txt")],
        scripts: vec![dir.join("t.osc")],
        ..Default::default()
    });
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    p
}

/// A traced machine notes every macro it runs, in order and how deep, and the frames; the
/// variables, the stacks and the random numbers come out the same as untraced.
#[test]
fn a_trace_notes_the_macros_and_changes_nothing() {
    let p = build(
        "notes",
        "{frame}\n(M.L.outer) 3 random (S.L.result)\n{end}\n\
         {macro:inner}\n(L.L.a) 1 + (S.L.a)\n{end}\n\
         {macro:outer}\n(M.L.inner) (M.L.inner) (L.L.a) 2 * (S.L.b)\n{end}\n\
         {trigger:t}\n(M.L.inner) 1000 random (S.L.result)\n{end}\n",
    );
    let (mut plain, mut traced) = (Vm::new(), Vm::new());
    plain.seed(7);
    traced.seed(7);
    traced.trace(true);
    let (mut a, mut b) = (State::new(&p), State::new(&p));
    for _ in 0..3 {
        plain.run_frame(&p, &mut a, &mut NullHost);
        traced.run_frame(&p, &mut b, &mut NullHost);
    }
    let mark = traced.traced().unwrap().mark();
    plain.run_trigger(&p, "t", &mut a, &mut NullHost);
    traced.run_trigger(&p, "t", &mut b, &mut NullHost);
    assert_eq!(a.vars, b.vars);
    assert_eq!(plain.stacks.st, traced.stacks.st);
    let outer = p.macro_block("outer").unwrap();
    let inner = p.macro_block("inner").unwrap();
    let t = traced.traced_mut().unwrap();
    assert_eq!(t.len(), 3 * 3 + 1);
    // (the trigger's own macros are those since the mark; the trace keeps those before)
    let (from_trigger, lost) = t.take_since(mark);
    let from_trigger: Vec<MacroRun> = from_trigger.collect();
    assert_eq!(
        from_trigger,
        vec![MacroRun {
            block: inner,
            depth: 1
        }]
    );
    assert_eq!(lost, 0);
    let (runs, lost, frames) = t.take();
    let runs: Vec<MacroRun> = runs.collect();
    assert_eq!((lost, frames), (0, 3));
    assert_eq!(
        &runs[..3],
        &[
            MacroRun {
                block: outer,
                depth: 1
            },
            MacroRun {
                block: inner,
                depth: 2
            },
            MacroRun {
                block: inner,
                depth: 2
            },
        ]
    );
    assert!(traced.traced().unwrap().is_empty());
    // (switched off, the machine keeps nothing)
    traced.trace(false);
    traced.run_frame(&p, &mut b, &mut NullHost);
    assert!(traced.traced().is_none());
    assert!(plain.traced().is_none());
}

/// A trace nobody takes stays bounded: the runs past the most kept are counted only, and
/// those lost since a mark go with what is taken since it.
#[test]
fn a_full_trace_counts_what_it_cannot_keep() {
    let p = build(
        "full",
        "{frame}\n(M.L.m)\n{end}\n{macro:m}\n1 (S.L.a)\n{end}\n{trigger:t}\n(M.L.m) (M.L.m)\n{end}\n",
    );
    let mut vm = Vm::new();
    vm.trace(true);
    let mut st = State::new(&p);
    for _ in 0..MACRO_TRACE_MOST + 5 {
        vm.run_frame(&p, &mut st, &mut NullHost);
    }
    let mark = vm.traced().unwrap().mark();
    vm.run_trigger(&p, "t", &mut st, &mut NullHost);
    let (since, lost) = vm.traced_mut().unwrap().take_since(mark);
    assert_eq!(since.len(), 0);
    drop(since);
    assert_eq!(lost, 2);
    let (runs, lost, frames) = vm.traced_mut().unwrap().take();
    assert_eq!(runs.len(), MACRO_TRACE_MOST);
    drop(runs);
    assert_eq!(lost, 5);
    assert_eq!(frames as usize, MACRO_TRACE_MOST + 5);
}

/// A macro that the recursion guard refuses does not run, and the trace does not list it.
#[test]
fn a_macro_refused_for_depth_is_not_noted() {
    let p = build(
        "deep",
        "{frame}\n(M.L.r)\n{end}\n{macro:r}\n(L.L.a) 1 + (S.L.a) (M.L.r)\n{end}\n",
    );
    let mut vm = Vm::new();
    vm.trace(true);
    let mut st = State::new(&p);
    vm.run_frame(&p, &mut st, &mut NullHost);
    let ran = st.vars[p.var("a").unwrap() as usize] as usize;
    let (runs, lost, _) = vm.traced_mut().unwrap().take();
    assert_eq!(lost, 0);
    // (every run noted is one that ran: as many as the times `a` was counted up)
    assert_eq!(runs.len(), ran);
}
