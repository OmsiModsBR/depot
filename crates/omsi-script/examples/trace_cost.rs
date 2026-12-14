//! What a trace of the script machine costs: a synthetic script (a `{frame}` that calls 40
//! macros of about 27 lines each, over 200 variables) run for 20 000 frames, best of 7.
//!
//! `cargo run --release -p omsi-script --example trace_cost` runs it without a trace (as
//! every machine of a game without `--dev` does); add `-- trace` for a traced machine
//! whose trace is taken after every frame, as the developer tools take it.

use omsi_script::{compile, CompileInput, NullHost, State, Vm};
use std::path::PathBuf;
use std::time::Instant;

/// The scratch folder the script is written to, removed when this is dropped (also when
/// the example stops early).
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn main() -> std::io::Result<()> {
    let traced = std::env::args().nth(1).as_deref() == Some("trace");
    let scratch =
        Scratch(std::env::temp_dir().join(format!("omsi_trace_cost_{}", std::process::id())));
    let dir = &scratch.0;
    std::fs::create_dir_all(dir)?;
    let vars: String = (0..200).map(|i| format!("v{i}\n")).collect();
    let mut src = String::new();
    for m in 0..40 {
        src += &format!("{{macro:m{m}}}\n");
        for k in 0..25 {
            let (a, b) = ((m * 7 + k) % 200, (m * 13 + k * 3) % 200);
            src += &format!("(L.L.v{a}) 0.5 * (L.L.v{b}) + 1 min (S.L.v{b})\n");
        }
        src += "(L.L.v1) 0 > {if} (L.L.v2) 1 + (S.L.v2) {else} 0 (S.L.v3) {endif}\n{end}\n";
    }
    src += "{frame}\n";
    for m in 0..40 {
        src += &format!("(M.L.m{m})\n");
        for k in 0..10 {
            let a = (m + k * 11) % 200;
            src += &format!("(L.L.v{a}) 2 / 0.1 + (S.L.v{a})\n");
        }
    }
    src += "{end}\n";
    std::fs::write(dir.join("s.osc"), src)?;
    std::fs::write(dir.join("v.txt"), vars)?;
    let p = compile(&CompileInput {
        scripts: vec![dir.join("s.osc")],
        varlists: vec![dir.join("v.txt")],
        ..Default::default()
    });
    drop(scratch);
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let ops: usize = p.blocks.iter().map(|b| b.ops.len()).sum();
    let lines: usize = p.blocks.iter().map(|b| b.lines.len()).sum();
    println!(
        "instructions: {ops} ({} KiB); line table: {lines} entries ({} KiB)",
        ops * std::mem::size_of::<omsi_script::Op>() / 1024,
        lines * std::mem::size_of::<(u32, u32)>() / 1024
    );
    let frames = 20_000;
    let mut best = f64::MAX;
    for _ in 0..7 {
        let mut vm = Vm::new();
        vm.trace(traced);
        let mut st = State::new(&p);
        let start = Instant::now();
        for _ in 0..frames {
            vm.run_frame(&p, &mut st, &mut NullHost);
            if let Some(t) = vm.traced_mut() {
                std::hint::black_box(t.take());
            }
        }
        best = best.min(start.elapsed().as_secs_f64());
        std::hint::black_box(&st);
    }
    println!(
        "{}: {:.2} µs per frame (best of 7, {frames} frames)",
        if traced { "traced" } else { "untraced" },
        best * 1e6 / frames as f64
    );
    Ok(())
}
