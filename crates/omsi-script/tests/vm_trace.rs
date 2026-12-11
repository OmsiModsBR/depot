//! The trace a script machine can keep for the developer tools: what it notes, and that it
//! changes nothing the scripts compute. Synthetic scripts only.

use omsi_script::{
    compile, CompileInput, MacroRun, NullHost, Program, Spot, State, Vm, MACRO_TRACE_MOST,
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

/// A traced machine says which instruction last wrote each variable, and the program says
/// the file, the line and the block it was written in.
#[test]
fn a_trace_says_where_a_variable_was_written() {
    let src = "{frame}\n(M.L.set_b)\n1 (S.L.a)\n\n(L.L.a) 1 +\n  (S.L.result)\n\"x\" (S.$.label)\n{end}\n\
               {macro:set_b}\n' a comment\n2 (S.L.b) 3 (S.L.a)\n{end}\n\
               {trigger:menu}\n\"first\nsecond\nthird\" (S.$.label) 4 (S.L.b)\n{end}\n";
    let dir = std::env::temp_dir().join(format!("omsi_vm_writer_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.osc"), src).unwrap();
    std::fs::write(dir.join("v.txt"), "a\nb\nresult\n").unwrap();
    std::fs::write(dir.join("s.txt"), "label\n").unwrap();
    let p = compile(&CompileInput {
        varlists: vec![dir.join("v.txt")],
        stringvarlists: vec![dir.join("s.txt")],
        scripts: vec![dir.join("t.osc")],
        ..Default::default()
    });
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let mut vm = Vm::new();
    let mut st = State::new(&p);
    vm.run_frame(&p, &mut st, &mut NullHost);
    assert!(vm.traced().is_none());
    vm.trace(true);
    vm.run_frame(&p, &mut st, &mut NullHost);
    let place = |s: Spot| {
        let (file, line, block) = p.place(s).unwrap();
        let file = file.file_name().unwrap().to_string_lossy().to_string();
        (file, line, block.to_string())
    };
    {
        let t = vm.traced().unwrap();
        let w = |name: &str| place(t.writer(p.var(name).unwrap()).unwrap());
        // (the frame's own store comes after the macro's: the frame's line is the last)
        assert_eq!(w("a"), ("t.osc".into(), 3, "frame".into()));
        assert_eq!(w("b"), ("t.osc".into(), 11, "set_b".into()));
        // (a store on the line after the one its value was made on)
        assert_eq!(w("result"), ("t.osc".into(), 6, "frame".into()));
        let label = t.str_writer(p.str_var("label").unwrap()).unwrap();
        assert_eq!(place(label), ("t.osc".into(), 7, "frame".into()));
    }
    // a string over three lines: what follows its closing quote is on the third
    vm.run_trigger(&p, "menu", &mut st, &mut NullHost);
    {
        let t = vm.traced().unwrap();
        let label = t.str_writer(p.str_var("label").unwrap()).unwrap();
        assert_eq!(place(label), ("t.osc".into(), 16, "menu".into()));
        let b = t.writer(p.var("b").unwrap()).unwrap();
        assert_eq!(place(b), ("t.osc".into(), 16, "menu".into()));
    }
    // (a place the program does not have)
    assert_eq!(p.place(Spot { block: 99, op: 0 }), None);
    vm.traced_mut().unwrap().forget_writers();
    assert_eq!(vm.traced().unwrap().writer(p.var("a").unwrap()), None);
    // (the trace switched off and on again starts with no writer)
    vm.run_frame(&p, &mut st, &mut NullHost);
    vm.trace(false);
    vm.trace(true);
    assert_eq!(vm.traced().unwrap().writer(p.var("b").unwrap()), None);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The lines of a block's instructions, with lines that give none in between.
#[test]
fn a_block_knows_the_line_of_each_instruction() {
    let p = build(
        "lines",
        "{init}\n1 (S.L.a)\n' nothing\n\n{if}\n2\n(S.L.b)\n{endif}\n{end}\n",
    );
    let b = &p.blocks[p.init[0] as usize];
    let lines: Vec<usize> = (0..b.ops.len() as u32).map(|op| b.line_of(op)).collect();
    // 1, store a (line 2); {if} (line 5); 2 (line 6); store b (line 7)
    assert_eq!(lines, [2, 2, 5, 6, 7]);
    // (a block built by hand has no table: its own line)
    let hand = omsi_script::compile::Block {
        line: 9,
        ..Default::default()
    };
    assert_eq!(hand.line_of(0), 9);
}

/// A trace told not to note macros notes where the variables were written all the same,
/// and no macro; switched back, it notes them again.
#[test]
fn a_trace_can_leave_the_macros_out() {
    let p = build(
        "writers",
        "{frame}\n(M.L.m)\n{end}\n{macro:m}\n1 (S.L.a)\n{end}\n",
    );
    let mut vm = Vm::new();
    vm.trace(true);
    let mut st = State::new(&p);
    vm.run_frame(&p, &mut st, &mut NullHost);
    let t = vm.traced_mut().unwrap();
    assert!(t.notes_macros());
    assert_eq!(t.len(), 1);
    // (switched off, the macros noted go)
    t.note_macros(false);
    assert!(t.is_empty());
    vm.run_frame(&p, &mut st, &mut NullHost);
    let t = vm.traced_mut().unwrap();
    assert!(t.is_empty());
    assert!(t.writer(p.var("a").unwrap()).is_some());
    t.note_macros(true);
    vm.run_frame(&p, &mut st, &mut NullHost);
    assert_eq!(vm.traced().unwrap().len(), 1);
}
