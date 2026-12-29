//! UI tests (task 11.1): each fixture under `fixtures/ui` declares its scope
//! and the lint runs over it; the expected findings are listed here as
//! (rule, line) pairs and must match exactly, so every lint has at least
//! one rejected program and the positive fixture has none.
#![forbid(unsafe_code)]

use std::path::Path;

fn core_items() -> Vec<rsk_lint::core_subset::Item> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profile/core_subset.toml");
    rsk_lint::core_subset::parse(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn run(name: &str) -> (Vec<(String, usize)>, rsk_lint::Report) {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/ui").join(name);
    let text = std::fs::read_to_string(&p).unwrap();
    let scope = match text.lines().next().unwrap().trim_start_matches("//@ scope: ").trim() {
        "kernel" => rsk_lint::Scope::Kernel,
        "kernel-unsafe" => rsk_lint::Scope::KernelUnsafe,
        "generated" => rsk_lint::Scope::Generated,
        _ => rsk_lint::Scope::Application,
    };
    let mut report = rsk_lint::Report::default();
    rsk_lint::lint_source(name, &text, scope, &core_items(), &mut report).unwrap();
    let mut found: Vec<(String, usize)> = report.findings.iter().map(|f| (f.rule.to_string(), f.line)).collect();
    found.sort();
    (found, report)
}

fn expect(name: &str, expected: &[(&str, usize)]) -> rsk_lint::Report {
    let (found, report) = run(name);
    let mut expected: Vec<(String, usize)> = expected.iter().map(|(r, l)| (r.to_string(), *l)).collect();
    expected.sort();
    assert_eq!(found, expected, "{name}: {:#?}", report.findings);
    report
}

#[test]
fn pr09_async() {
    expect("async_task.rs", &[("PR-09", 3), ("PR-09", 6), ("PR-09", 8), ("PR-09", 9)]);
}

/// PR-21, PR-05 (audit of 2026-12-20, low): `core` given another name (by
/// `use`, with a leading `::`, by `extern crate`, inside `verus!`) is
/// reported, and so is a static whose type is one this file defines with
/// an interior-mutable type inside it, through any number of the file's
/// types. `extern crate core;` and a static of a plain type are not.
#[test]
fn pr21_core_alias_and_pr05_through_a_type() {
    expect("core_alias.rs", &[("PR-21", 3), ("PR-21", 4), ("PR-21", 5), ("PR-05", 14), ("PR-05", 15), ("PR-05", 16), ("PR-05", 17), ("PR-21", 21)]);
}

/// R35.1: each loop with neither a Loop_Bound_Annotation nor an iteration
/// count derivable from compile-time constants is reported naming PR-16;
/// annotated and derived loops are accepted.
#[test]
fn pr16_loops() {
    // 2026-12-21 (audit of 2026-12-20, M9): lines 49, 50 and 81 are
    // reported too. Until then the loop of line 49 was exempt by the name
    // of the function it calls although the file defines that function
    // itself (line 81, called bare at line 50).
    let r = expect("loops.rs", &[("PR-16", 7), ("PR-16", 10), ("PR-16", 11), ("PR-16", 49), ("PR-16", 50), ("PR-16", 55), ("PR-16", 59), ("PR-16", 69), ("PR-16", 81), ("PR-16", 87), ("PR-16", 92), ("PR-16", 95), ("PR-16", 99), ("PR-16", 105), ("PR-16", 135), ("PR-16", 143), ("PR-16", 144)]);
    let kinds: Vec<(&str, Option<&str>)> = r.loops.iter().map(|l| (l.kind, l.bound.as_deref())).collect();
    assert!(kinds.contains(&("annotated", Some("N * 2"))) && kinds.contains(&("annotated", Some("3"))));
    assert!(kinds.contains(&("derived", Some("N"))) && kinds.contains(&("derived", Some("10_000"))) && kinds.contains(&("derived", Some("3"))));
    assert_eq!(kinds.iter().filter(|(k, _)| *k == "exempt").count(), 2);
    // An inclusive range counts one more than its end.
    assert!(kinds.contains(&("derived", Some("(u32::MAX) + 1"))));
    // Audit of 2026-12-03: the counters that advance on every pass, and
    // `<=` counted as one more than its constant.
    for b in ["16", "32", "64", "100"] {
        assert!(kinds.contains(&("derived", Some(b))), "{b}");
    }
    assert!(!kinds.contains(&("derived", Some("8"))));
}

/// R35.1 (audit of 2026-12-20, M9): the six forms that were given a
/// derived bound they do not have: a counter bound by `ref mut`, a
/// wrapping or saturating step under `<=` (and a wrapping step above 1
/// under `<`), a counter started below zero
/// or at an unknown signed value, an inclusive range counted one short, a
/// loop exempt by the name of a function of the Task's own, and a local
/// in capitals read as a constant.
#[test]
fn pr16_derived_bounds_are_not_given_where_they_do_not_hold() {
    let r = expect("loop_holes.rs", &[("PR-16", 7), ("PR-16", 16), ("PR-16", 20), ("PR-16", 27), ("PR-16", 31), ("PR-16", 41), ("PR-16", 44), ("PR-16", 45), ("PR-16", 52), ("PR-16", 55), ("PR-16", 77)]);
    let kinds: Vec<(usize, &str, Option<&str>)> = r.loops.iter().map(|l| (l.line, l.kind, l.bound.as_deref())).collect();
    assert!(kinds.contains(&(37, "derived", Some("(10u32) + 1"))), "{kinds:?}");
    assert!(kinds.contains(&(38, "derived", Some("(N) + 1"))), "{kinds:?}");
    for (line, b) in [(62, "16"), (66, "32"), (70, "64")] {
        assert!(kinds.contains(&(line, "derived", Some(b))), "{line}: {kinds:?}");
    }
    assert!(!kinds.iter().any(|(_, k, _)| *k == "exempt"));
}

/// R35.1: the Kernel's two loop functions called through a path keep the
/// exemption in Application code (a system crate's safe state).
#[test]
fn pr16_the_kernels_loops_called_through_a_path_stay_exempt() {
    let r = expect("loop_kernel_names.rs", &[]);
    assert_eq!(r.loops.iter().filter(|l| l.kind == "exempt").count(), 2);
}

/// R35.2: a loop whose App_Prover `variant` (direct or under `cfg_attr(creusot, ..)`, of the form `<bound> - <count>`) states the loop's Loop_Bound_Annotation is recorded with that proof; a variant stating another bound, or not of that form, is reported naming PR-16; a loop without a variant is recorded without a proof.
#[test]
fn r35_2_loop_variants_match_the_bound() {
    let r = expect("loop_variants.rs", &[("PR-16", 28), ("PR-16", 32)]);
    let proofs: Vec<(usize, Option<&str>)> = r.loops.iter().map(|l| (l.line, l.proof.as_deref())).collect();
    assert!(proofs.contains(&(9, Some("10_000 - i @"))));
    assert!(proofs.contains(&(13, Some("N - i @"))));
    assert!(proofs.contains(&(20, Some("N * 2 - i @"))));
    assert!(proofs.contains(&(28, None)) && proofs.contains(&(32, None)) && proofs.contains(&(39, None)));
    assert_eq!(r.loops.iter().filter(|l| l.proof.is_some()).count(), 3);
}

/// R35.1: a loop inside `verus!` in a Kernel function without a `decreases`
/// clause is reported naming PR-16; `decreases` and a range `for` are bounds.
#[test]
fn pr16_verus_decreases() {
    let r = expect("verus_loops.rs", &[("PR-16", 22)]);
    assert_eq!(r.loops.iter().filter(|l| l.kind == "verus").count(), 2);
    assert!(r.loops.iter().all(|l| l.function == "ok"));
}

/// PR-16, R35.1 (audit of 2026-12-22, H10): in Application code a loop
/// without an end (`loop {}`, the two loops exempt by the name of the
/// Kernel function they call) is admitted only in a function that returns
/// `!`, the safe state; in a function that is to return it is reported,
/// whatever stands before it and whatever `#[rsk::bounds]` says of it
/// (lines 5, 10, 17). And no function that is to return names a function
/// of the Application that returns `!`: by a call (31), as a value (35),
/// as a method (53), in a macro's tokens (67), in a closure (71). Until
/// 2026-12-29 the file had no finding. Not reported: the loops of the
/// functions that return `!` (three, recorded as exempt), a `!` function
/// called by another, and a local that has a `!` function's name.
#[test]
fn pr16_a_loop_without_an_end_only_where_nothing_returns() {
    let r = expect("loop_never.rs", &[("PR-16", 5), ("PR-16", 10), ("PR-16", 17), ("PR-16", 31), ("PR-16", 35), ("PR-16", 53), ("PR-16", 67), ("PR-16", 71)]);
    let exempt: Vec<(usize, &str)> = r.loops.iter().filter(|l| l.kind == "exempt").map(|l| (l.line, l.function.as_str())).collect();
    assert_eq!(exempt, [(21, "safe"), (25, "halt"), (50, "stop")]);
    assert_eq!(r.loops.len(), 3);
}

/// The same inside `verus!` in Application code (the bodies are tokens,
/// not syntax): the empty loop of a function that is to return (line 7)
/// and the call of a `!` function from one (16) are reported; the empty
/// loop of a `!` function is exempt and a `!` function calls another.
#[test]
fn pr16_a_loop_without_an_end_inside_verus_in_application_code() {
    let r = expect("verus_loop_never.rs", &[("PR-16", 7), ("PR-16", 16)]);
    let exempt: Vec<(usize, &str)> = r.loops.iter().filter(|l| l.kind == "exempt").map(|l| (l.line, l.function.as_str())).collect();
    assert_eq!(exempt, [(12, "safe")]);
}

/// R57.2: each use of a core item outside the Core_Subset, in Application
/// and Kernel_Unsafe_Module scope, is reported naming PR-21.
#[test]
fn pr21_core_subset_scopes() {
    expect("core_subset.rs", &[("PR-21", 3), ("PR-21", 5), ("PR-21", 8)]);
    expect("kernel_unsafe_core.rs", &[("PR-21", 4)]);
}

#[test]
fn pr22_assembly_in_application_code() {
    expect("asm_in_task.rs", &[("PR-21", 5), ("PR-22", 5)]);
}

#[test]
fn r3_4_lint_lowering_attributes_are_rejected() {
    expect("lint_lowering.rs", &[("R3.4", 3), ("R3.4", 6), ("R3.4", 9), ("R3.4", 12), ("R3.4", 18), ("R3.4", 24), ("R3.4", 30), ("R3.4", 35), ("R3.4", 40), ("R3.4", 45)]);
}

/// R17.5 (audit of 2026-12-03): the Generator's constructors are not
/// named in Partition code, in any of four forms.
#[test]
fn r17_5_generated_constructors_are_the_generators() {
    expect("dma_channel_forged.rs", &[("R17.5", 5), ("R17.5", 6), ("R17.5", 7), ("R17.5", 8)]);
}

/// Audit of 2026-12-20 (M1; A-P8): nor is the receipt that opens a gate.
#[test]
fn r17_5_a_receipt_is_the_generators() {
    expect("receipt_forged.rs", &[("R17.5", 7)]);
}

#[test]
fn pr05_pr17_pr18() {
    expect("statics_recursion_dyn.rs", &[("PR-21", 3), ("PR-05", 5), ("PR-05", 6), ("PR-05", 8), ("PR-17", 11), ("PR-18", 18), ("PR-18", 22), ("PR-17", 28)]);
}

/// PR-16: loops under `cfg(test)` and `cfg(kani)` are outside the
/// Flight_Build and not reported; loops in feature-gated code are.
#[test]
fn cfg_gated_code() {
    expect("cfg_gated.rs", &[("PR-16", 19), ("PR-16", 30)]);
}

#[test]
fn positive_task_body_has_no_finding() {
    let r = expect("positive.rs", &[]);
    assert_eq!(r.loops.len(), 2);
}

/// Bypass fixtures of R3.4: a `.cargo/config.toml` that caps lints and a
/// `[lints]` table that allows a deny-list lint are both rejected.
#[test]
fn configuration_bypasses_are_rejected() {
    let dir = std::env::temp_dir().join(format!("rsk-lint-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::create_dir_all(dir.join("app/src")).unwrap();
    std::fs::write(dir.join(".cargo/config.toml"), "[build]\nrustflags = [\"--cap-lints\", \"warn\"]\n").unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[workspace]\nmembers = [\"app\"]\n[workspace.lints.clippy]\ndisallowed_methods = \"allow\"\n").unwrap();
    std::fs::write(dir.join("app/Cargo.toml"), "[package]\nname = \"app\"\n[lints.clippy]\ndisallowed_types = \"warn\"\n").unwrap();
    std::fs::write(dir.join("app/src/lib.rs"), "pub fn f() {}\n").unwrap();
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../profile/core_subset.toml");
    let opts = rsk_lint::Options { app_dirs: vec![dir.join("app")], root: Some(dir.clone()), core_subset_toml: std::fs::read_to_string(core).unwrap(), ..Default::default() };
    let report = rsk_lint::run(&opts).unwrap();
    let mut rules: Vec<(&str, String)> = report.findings.iter().map(|f| (f.rule, f.file.clone())).collect();
    rules.sort();
    assert_eq!(rules, vec![("R3.4", ".cargo/config.toml".to_string()), ("R3.4", "Cargo.toml".to_string()), ("R3.4", "app/Cargo.toml".to_string())], "{:#?}", report.findings);
    let _ = std::fs::remove_dir_all(&dir);
}
