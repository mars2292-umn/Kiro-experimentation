//! The inputs the Lean tree evaluates the analysis on are the Analyzer's
//! (audit of 2026-12-20, a low item of the Lean tree).
//!
//! `proofs/aeneas/lean/Tab/Qemu/WitnessAnalysis.lean` evaluates the compiled
//! `analyse_all` on `tasksQ`, `sitesQ`, `windowsQ` and `paramsQ`, written
//! there by hand, and its theorems (and those of `WitnessTiming.lean`) are
//! about those values. Nothing compared them with what `prepare` hands to
//! the analysis for the QEMU demo with the placeholder timing data; a
//! change of the demo or of the placeholders left them as they were. This
//! test renders the four from `prepare`'s result, and the bounds from the
//! verdicts, as the Lean file writes them, and requires the file to hold
//! that text (spaces and line breaks apart).

#![forbid(unsafe_code)]

use std::path::Path;

use rsk_analyzer::inputs::{prepare, Options};
use rsk_analyzer::placeholders;

const DEMO: &str = include_str!("../../../apps/p1-demo/gen/task_model.json");
const HASH: &str = "sha256:demo";
const LEAN: &str = "proofs/aeneas/lean/Tab/Qemu/WitnessAnalysis.lean";

fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[test]
fn the_lean_copies_of_the_demo_analysis_inputs_are_the_analyzers() {
    let m = rsk_model::read_task_model(DEMO).unwrap();
    let (w, t) = placeholders::make(&m, HASH, "off");
    let manifest = serde_json::json!({
        "schema": "rsk-build-manifest/1",
        "source": {"revision": "0000000000000000000000000000000000000000", "dirty": false, "tracked": true},
        "lock_file": {"hash": "sha256:lock"},
        "toolchain": {"rustc": "rustc 1.95.0", "cargo": "cargo 1.95.0"},
        "profile": {"version": m.profile.version, "variant": m.profile.variant},
        "build": {"target": "thumbv7em-none-eabihf", "cargo_profile": "release", "panic": "abort", "icache": "off"},
        "generated_config_checksum": m.config_checksum,
        "binaries": [{"package": "p1-demo", "target": "p1-demo", "file": "p1-demo", "hash": HASH, "loadable_bytes": 1, "config_checksum": m.config_checksum}]
    });
    let options = Options { allow_placeholders: true, prefer_method: None, measured_on: Vec::new() };
    let p = prepare(&m, &w, &t, &manifest, &options).expect("the demo is analysed");

    let tasks: Vec<String> =
        p.task_in.iter().map(|t| format!("⟨{}#u8, {}#u32, {}#u64, {}, {}, {}, {}#u64⟩", t.priority, t.partition, t.budget, t.stops_overruns, t.periodic, t.defer, t.endpoint_cost)).collect();
    let sites: Vec<String> = p.sites.iter().map(|s| format!("⟨{}#usize, {}#u8, {}#u64, {}⟩", s.task, s.ceiling, s.wcet, s.endpoint)).collect();
    let windows: Vec<String> = p.windows.iter().map(|w| format!("⟨{}#u64, {}#u64⟩", w.period, w.deadline)).collect();
    let q = p.params;
    let params: Vec<String> = [
        q.release, q.dispatch, q.complete, q.wake, q.timer, q.fp_save, q.fp_restore, q.lock_in, q.lock_out, q.detect, q.enforce, q.hm, q.irq, q.stamp, q.entry, q.l_kernel, q.j_rel, q.restart,
        q.stop, q.send, q.recv, q.hk_period,
    ]
    .iter()
    .map(|v| format!("{v}#u64"))
    .collect();
    let bounds: Vec<String> = p.verdicts.iter().map(|v| format!("({}, {})", v.r, v.schedulable)).collect();
    assert!(p.any_fpu, "the Lean file evaluates the analysis with an FPU-using Task");

    let expected = [
        format!("def tasksQ : alloc.vec.Vec TaskIn := mkv [{}] (by decide)", tasks.join(", ")),
        format!("def sitesL : List Site := [{}]", sites.join(", ")),
        format!("def windowsQ : alloc.vec.Vec Window := mkv [{}] (by decide)", windows.join(", ")),
        format!("def paramsQ : rsk_analyzer.terms.Params := ⟨{}⟩", params.join(", ")),
        format!("def boundsQ : List (Nat × Bool) := [{}]", bounds.join(", ")),
    ];
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(LEAN);
    let lean = squeeze(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
    for e in &expected {
        assert!(lean.contains(&squeeze(e)), "{LEAN} does not hold the Analyzer's value; it should read:\n{e}");
    }
}
