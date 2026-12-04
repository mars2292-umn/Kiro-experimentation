//! The fallback driver (task 22.7).
//!
//! - On captured `--log smt` text in `tests/data/fallback/` (see its
//!   README), without the tools: attribution, labeling, other goals
//!   disabled, Precondition_Check queries.
//! - With the pinned Verus and Z3 (`VERUS` and `VERUS_Z3_PATH` set, as
//!   `.tools/env.sh` sets them; otherwise those tests pass without running
//!   anything): the driver runs Verus on the task 22.5 test crate
//!   (`tests/data/obligations/lib.rs`, Spike 4's crate) and on Spike 6's
//!   crate (`tests/data/fallback/prelude/lib.rs`); every obligation's
//!   Initial_Check with the real Z3 is unsat (no Instrumentation_Divergence)
//!   and every Label of its Unsat_Core maps to a Source_Element of the
//!   SourceModel.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use verus_cov_core::driver_api::{DriverConfig, QueryAccess, VerusResult};
use verus_cov_core::solver_api::{LabelSet, QueryError, QueryRef, SolverProvider};
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::initial_check_limit;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::source::{ElementKind, SourceModel};
use verus_cov_solver::z3_session::Z3Provider;
use verus_cov_verus::fallback::{AttributionCounts, FallbackCapture, FallbackDriver, FallbackRun};
use verus_cov_verus::preflight::ToolEnv;
use verus_cov_verus::source_model::{ExtractConfig, FsReader, extract};

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

// ---------------------------------------------------------------------------
// Captured logs
// ---------------------------------------------------------------------------

fn model_of(lib: &str) -> SourceModel {
    extract(&ExtractConfig::new(data_dir().join(lib)), &FsReader).model
}

fn capture(log: &str, lib: &str) -> FallbackCapture {
    FallbackCapture::from_log_dir(&data_dir().join(log), model_of(lib), "lib").unwrap()
}

/// A function's own clauses of one kind, in source order.
fn clauses(m: &SourceModel, f: &str, kind: ElementKind) -> Vec<ElementId> {
    let f = m.function(&FunctionId::new(f)).expect("function");
    f.elements
        .iter()
        .filter(|e| m.element(e).is_some_and(|x| x.kind == kind && !x.in_body))
        .cloned()
        .collect()
}

fn id(s: &str) -> ObligationId {
    ObligationId::new(s)
}

#[test]
fn captured_mixed_function_requires_and_callee_ensures_are_labeled() {
    let c = capture("fallback/obligations-log", "obligations/lib.rs");
    let q = &c.queries;
    let m = &model_of("obligations/lib.rs");
    let req = clauses(m, "crate::g_mixed", ElementKind::RequiresClause);
    let ens = clauses(m, "crate::g_mixed", ElementKind::EnsuresClause);
    assert_eq!((req.len(), ens.len()), (2, 1));
    let ids: Vec<&str> = c
        .enumeration
        .obligations
        .iter()
        .map(|o| o.id.as_str())
        .filter(|i| i.starts_with("lib::g_mixed/"))
        .collect();
    assert_eq!(ids.len(), 5);
    for (k, o) in ids.iter().enumerate() {
        let map = q.hypotheses(&id(o)).unwrap();
        let labeled: BTreeSet<&ElementId> = map.labels.keys().collect();
        let want: BTreeSet<&ElementId> = req.iter().chain(&ens).collect();
        assert_eq!(labeled, want, "{o}");
        assert!(map.unlabelable.is_empty());
        // The body's Hypotheses, inside the negated goal: the callee
        // ensures of `v[i]`, the `let` equalities of x and y, the assumed
        // copies of the assertion and the overflow check, and the return
        // value. The definition of the temporary tmp%2 is part of the goal
        // (Requirement 5.10), not a Hypothesis.
        let counts = q.attribution_counts(&id(o)).unwrap();
        assert_eq!(counts.uncertain, 0, "{o}");
        assert_eq!(counts.body_hypotheses, 6, "{o}");
        assert_eq!(map.unattributed_hypotheses, 6, "{o}");
        // requires 0 and 1, and the ensures conjunct of `ens%lib!g_mixed.`.
        assert_eq!(counts.attributed, 3, "{o}");

        let s = q.query(QueryRef::Obligation(&id(o))).unwrap();
        assert_eq!(s.labels, map.labels.values().cloned().collect::<LabelSet>());
        let l = |e: &ElementId| map.labels[e].as_str().to_owned();
        for e in map.labels.keys() {
            assert!(s.script.contains(&format!("(declare-const {} Bool)", l(e))));
        }
        assert!(
            s.script
                .contains(&format!("(assert (=> {} (< a! 100)))", l(&req[1])))
        );
        assert!(
            s.script
                .contains(&format!("(assert (=> {} (< i! (vstd!", l(&req[0])))
        );
        // Guarded inside the definition; the return type's invariant is not.
        assert!(
            s.script
                .contains(&format!("(=> {} (>= r! a!))", l(&ens[0])))
        );
        assert!(s.script.contains("(and\n     (uInv 8 r!)\n     (=> "));
        // The type invariants and the fuel switch stay unguarded.
        assert!(s.script.contains("(assert (uInv 8 a!))"));
        assert!(s.script.contains("(assert fuel_defaults)"));
        // Every other goal of the query is disabled; this one is free.
        for other in 0..5 {
            let d = format!("(assert (not %%location_label%%{other}))");
            assert_eq!(s.script.contains(&d), other != k, "{o}: {d}");
        }
        for gone in ["(push)", "(pop)", "check-sat", "get-info", ":rlimit"] {
            assert!(!s.script.contains(gone), "{o}: {gone}");
        }
        // Earlier query blocks are not part of the context.
        assert!(!s.script.contains("decrease%init0%0"));
    }
}

#[test]
fn captured_type_constraints_and_loop_queries_are_prelude() {
    let c = capture("fallback/obligations-log", "obligations/lib.rs");
    let q = &c.queries;
    for o in &c.enumeration.obligations {
        let i = o.id.as_str();
        if !(i.starts_with("lib::g_loop/") || i.starts_with("lib::g_decreases_spec/")) {
            continue;
        }
        let counts = q.attribution_counts(&o.id).unwrap();
        assert_eq!(counts.uncertain, 0, "{i}");
        assert_eq!(
            counts.attributed, 0,
            "{i}: no requires, no crate ensures yet"
        );
        assert!(q.hypotheses(&o.id).unwrap().labels.is_empty());
    }
    // g_loop has no requires: its main query is its last one, which has no
    // loop variable invariant and keeps no goal.
    let pre = q
        .query(QueryRef::Precondition(&FunctionId::new("crate::g_loop")))
        .unwrap();
    assert!(pre.labels.is_empty());
    assert!(pre.script.contains("(assert (uInv 32 n!))"));
    assert!(!pre.script.contains("(uInv 32 i@0)"));
    assert!(!pre.script.contains("%%location_label%%"));
}

#[test]
fn captured_precondition_query_is_the_main_query_without_its_goal() {
    let c = capture("fallback/obligations-log", "obligations/lib.rs");
    let pre = c
        .queries
        .query(QueryRef::Precondition(&FunctionId::new("crate::g_mixed")))
        .unwrap();
    assert!(pre.labels.is_empty());
    assert!(pre.script.contains("(assert (< a! 100))"));
    assert!(pre.script.contains("(assert (uInv SZ i!))"));
    assert!(!pre.script.contains("%%location_label%%"));
    assert!(!pre.script.contains("(assert (not"));
    assert!(!pre.script.contains("cov%"));
    // No query at all: Requirement 14.6's Diagnostic.
    let e = c
        .queries
        .query(QueryRef::Precondition(&FunctionId::new(
            "crate::g_callee_local",
        )))
        .unwrap_err();
    assert!(matches!(e, QueryError::Unavailable { .. }), "{e}");
    assert!(e.to_string().contains("no body query"), "{e}");
    let e = c
        .queries
        .query(QueryRef::Obligation(&id("lib::nope/Function-Def/0/0")))
        .unwrap_err();
    assert!(matches!(e, QueryError::Unavailable { .. }));
}

#[test]
fn captured_broadcasts_mutable_parameters_and_inherited_requires() {
    let c = capture("fallback/prelude/log", "fallback/prelude/lib.rs");
    let m = model_of("fallback/prelude/lib.rs");
    let q = &c.queries;
    let ens = |f: &str| clauses(&m, f, ElementKind::EnsuresClause);
    let req = |f: &str| clauses(&m, f, ElementKind::RequiresClause);

    // sat_mut: `*old(v) < 100` is `v!@0` in the body and `v!` in `req%`.
    let o = id("lib::sat_mut/Function-Def/0/1");
    let map = q.hypotheses(&o).unwrap();
    let labeled: BTreeSet<ElementId> = map.labels.keys().cloned().collect();
    let mut want: BTreeSet<ElementId> = req("crate::sat_mut").into_iter().collect();
    for f in [
        "crate::sat_mut",
        "crate::axiom_g_mono",
        "crate::lemma_sum_to_ge",
        "crate::lemma_sum_to_mono",
    ] {
        want.extend(ens(f));
    }
    assert_eq!(want.len(), 6);
    assert_eq!(labeled, want);
    let counts = q.attribution_counts(&o).unwrap();
    // The two requires, sat_mut's `ens%`, both of lemma_sum_to_mono's
    // definitions, and the consequents of the three broadcast axioms.
    assert_eq!((counts.attributed, counts.uncertain), (7, 0));
    // The assumed overflow check, the update of v, its type and its
    // resolution.
    assert_eq!(counts.body_hypotheses, 4);
    let s = q.query(QueryRef::Obligation(&o)).unwrap();
    let l = |e: &ElementId| map.labels[e].as_str().to_owned();
    // A broadcast axiom is guarded on its consequent only.
    let g = &ens("crate::axiom_g_mono")[0];
    assert!(s.script.contains(&format!(
        "(<= (%I a!) (%I b!))\n      (=> {} (<= (lib!g.? a!) (lib!g.? b!)))\n",
        l(g)
    )));
    let g = &ens("crate::lemma_sum_to_ge")[0];
    assert!(s.script.contains(&format!(
        "(has_type n! NAT)\n     (=> {} (>= (lib!sum_to.? n!) (%I n!)))\n",
        l(g)
    )));
    assert!(s.script.contains("(assert (sized T&.))"));
    assert!(s.script.contains("(assert (tr_bound%lib!Measure. T&. T&))"));

    // A trait method implementation inherits its requires: the log does not
    // say which assertion that is, so it is Uncertain.
    let o = id("lib::Small::measure/Function-Def/0/0");
    let counts = q.attribution_counts(&o).unwrap();
    assert_eq!(counts.uncertain, 1);
    assert!(q.hypotheses(&o).unwrap().unattributed_hypotheses >= 1);

    // contra_nat: `(<= 0 n!)` is n's type, `(<= 0 i!)` its first requires.
    let pre = q
        .query(QueryRef::Precondition(&FunctionId::new(
            "crate::contra_nat",
        )))
        .unwrap();
    assert!(pre.script.contains("(assert (<= 0 n!))"));
    assert!(pre.script.contains("(assert (<= 0 i!))"));
    assert!(!pre.script.contains("(assert (not true))"));
}

// ---------------------------------------------------------------------------
// Live runs
// ---------------------------------------------------------------------------

/// The pinned tools, when the environment names them.
fn tools() -> Option<(PathBuf, PathBuf)> {
    let verus = PathBuf::from(std::env::var_os("VERUS")?);
    let z3 = PathBuf::from(std::env::var_os("VERUS_Z3_PATH")?);
    (verus.is_file() && z3.is_file()).then_some((verus, z3))
}

/// Runs the driver on a copy of `source` in a fresh directory.
fn live_run(verus: &Path, z3: &Path, source: &Path, work: &str) -> FallbackRun {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(work);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.join("lib.rs");
    std::fs::copy(source, &root).unwrap();
    let driver = FallbackDriver::new(verus, ToolEnv::from_process());
    let args: Vec<OsString> = vec![root.into_os_string(), "--crate-type=lib".into()];
    let cfg = DriverConfig {
        z3_path: z3.to_path_buf(),
    };
    match driver.run_capture(&args, &cfg).map_err(|e| *e) {
        Ok(run) => run,
        Err(VerusResult::VerusError { stderr }) => {
            panic!("Verus error:\n{}", String::from_utf8_lossy(&stderr))
        }
        Err(other) => panic!("{other:?}"),
    }
}

#[derive(Default)]
struct Tally {
    obligations: usize,
    counts: AttributionCounts,
    with_labels: usize,
    core_labels: usize,
    /// Obligations with no Unattributed_Hypothesis.
    fully_attributed: usize,
}

/// Every obligation's Initial_Check is unsat and its core maps to
/// Source_Elements; returns the attribution counts summed over obligations.
fn check_every_obligation(run: &FallbackRun, z3: &Path) -> Tally {
    let q = &run.capture.queries;
    let mut provider = Z3Provider::new(z3, q);
    let mut t = Tally::default();
    assert!(!run.obligations().is_empty());
    for o in run.obligations() {
        let map = q.hypotheses(&o.id).unwrap();
        assert!(map.is_well_formed());
        assert!(map.unlabelable.is_empty(), "{}", o.id.as_str());
        let c = q.attribution_counts(&o.id).unwrap();
        assert_eq!(
            map.unattributed_hypotheses,
            c.unattributed(),
            "{}",
            o.id.as_str()
        );
        let query = q.query(QueryRef::Obligation(&o.id)).unwrap();
        assert_eq!(
            query.labels,
            map.labels.values().cloned().collect::<LabelSet>()
        );
        let mut session = provider.open(QueryRef::Obligation(&o.id)).unwrap();
        let outcome = session.initial_check(initial_check_limit(o.normal_rlimit), 0);
        assert_eq!(
            outcome.result,
            CheckResult::Unsat,
            "Instrumentation_Divergence on {}",
            o.id.as_str()
        );
        let core = outcome.core.expect("the Initial_Check asks for a core");
        for l in &core {
            let e = map.element_of(l).unwrap_or_else(|| {
                panic!("{}: core Label {l:?} is not the query's", o.id.as_str())
            });
            assert!(
                run.source_model.element(e).is_some(),
                "{}: {} is not in the SourceModel",
                o.id.as_str(),
                e.as_str()
            );
        }
        t.obligations += 1;
        t.with_labels += usize::from(!map.labels.is_empty());
        t.core_labels += core.len();
        t.fully_attributed += usize::from(map.unattributed_hypotheses == 0);
        t.counts.prelude += c.prelude;
        t.counts.attributed += c.attributed;
        t.counts.uncertain += c.uncertain;
        t.counts.body_hypotheses += c.body_hypotheses;
    }
    t
}

fn report(name: &str, t: &Tally) {
    let c = &t.counts;
    let hyps = c.attributed + c.unattributed();
    eprintln!(
        "{name}: {} obligations, {} with Labels, {} with no Unattributed_Hypothesis, \
         {} core Labels; per-query sums: {} Prelude, {} attributed, {} uncertain, \
         {} body Hypotheses; {:.1}% of Hypotheses attributed",
        t.obligations,
        t.with_labels,
        t.fully_attributed,
        t.core_labels,
        c.prelude,
        c.attributed,
        c.uncertain,
        c.body_hypotheses,
        100.0 * c.attributed as f64 / hyps.max(1) as f64
    );
}

/// The functions with requires clauses of their own.
fn functions_with_requires(run: &FallbackRun) -> Vec<FunctionId> {
    let m = &run.source_model;
    m.functions
        .iter()
        .filter(|f| {
            f.elements.iter().any(|e| {
                m.element(e)
                    .is_some_and(|x| x.kind == ElementKind::RequiresClause && !x.in_body)
            })
        })
        .map(|f| f.id.clone())
        .collect()
}

/// Precondition_Check queries run; returns each function's result, `None`
/// when the driver has no query for it (Requirement 14.6). A function with
/// obligations always has one.
fn precondition_results(run: &FallbackRun, z3: &Path) -> BTreeMap<String, Option<CheckResult>> {
    let q = &run.capture.queries;
    let owners: BTreeSet<&FunctionId> = run
        .obligations()
        .iter()
        .filter_map(|o| o.owning_function.as_ref())
        .collect();
    let mut provider = Z3Provider::new(z3, q);
    let mut out = BTreeMap::new();
    for f in functions_with_requires(run) {
        let result = match provider.open(QueryRef::Precondition(&f)) {
            Ok(mut s) => {
                let rlimit = run.capture.function_rlimits.get(&f).copied();
                Some(s.check_with_labels(&LabelSet::new(), rlimit, 0).result)
            }
            Err(e) => {
                assert!(!owners.contains(&f), "{}: {e}", f.as_str());
                None
            }
        };
        assert_ne!(result, Some(CheckResult::SolverError), "{}", f.as_str());
        out.insert(f.as_str().to_owned(), result);
    }
    out
}

#[test]
fn live_obligations_crate_replays_without_divergence() {
    let Some((verus, z3)) = tools() else {
        eprintln!("skipped: VERUS or VERUS_Z3_PATH is not set (source .tools/env.sh)");
        return;
    };
    let run = live_run(
        &verus,
        &z3,
        &data_dir().join("obligations/lib.rs"),
        "fallback_obligations",
    );
    // Spike 4 counted 55 obligations in this crate (task 22.5's capture).
    assert_eq!(run.obligations().len(), 55);
    let t = check_every_obligation(&run, &z3);
    report("obligations crate", &t);
    assert!(t.counts.attributed > 0);
    let pre = precondition_results(&run, &z3);
    eprintln!("precondition checks: {pre:?}");
}

#[test]
fn live_prelude_crate_replays_without_divergence() {
    let Some((verus, z3)) = tools() else {
        eprintln!("skipped: VERUS or VERUS_Z3_PATH is not set (source .tools/env.sh)");
        return;
    };
    let run = live_run(
        &verus,
        &z3,
        &data_dir().join("fallback/prelude/lib.rs"),
        "fallback_prelude",
    );
    let t = check_every_obligation(&run, &z3);
    report("prelude crate", &t);
    let pre = precondition_results(&run, &z3);
    eprintln!("precondition checks: {pre:?}");
    let unsat: BTreeSet<&str> = pre
        .iter()
        .filter(|(_, r)| **r == Some(CheckResult::Unsat))
        .map(|(f, _)| f.as_str())
        .collect();
    // Spike 6, section 4, variant V5 (the whole module context): the same
    // nine functions are unsat; the four whose contradiction needs a body
    // statement, and every satisfiable one, are unknown.
    assert_eq!(
        unsat,
        BTreeSet::from([
            "crate::contra_arith",
            "crate::contra_forall",
            "crate::contra_generic",
            "crate::contra_mut",
            "crate::contra_nat",
            "crate::contra_spec",
            "crate::contra_type",
            "crate::m2::contra_broadcast_mod",
            "crate::m3::contra_vec",
        ])
    );
}

/// The fallback finds the requires clauses a trait method impl inherits from
/// vstd's `ResourceAlgebra::valid_op` by the declaration's `req%` definition
/// (Requirements 14.1, 15.7), on the `inherited_requires` integration
/// fixture.
#[test]
fn live_inherited_requires_of_an_outside_trait_method() {
    let Some((verus, z3)) = tools() else {
        eprintln!("skipped: VERUS or VERUS_Z3_PATH is not set (source .tools/env.sh)");
        return;
    };
    let run = live_run(
        &verus,
        &z3,
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/inherited_requires/src/lib.rs"),
        "fallback_inherited_requires",
    );
    let got: Vec<(String, usize)> = run
        .capture
        .outside_trait_requires
        .iter()
        .map(|(id, n)| {
            let f = run
                .source_model
                .function(id)
                .expect("a SourceModel function");
            (f.rust_path.clone(), *n)
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                "crate::<Always as ResourceAlgebra>::valid_op".to_string(),
                1
            ),
            ("crate::<Never as ResourceAlgebra>::valid_op".to_string(), 1),
        ]
    );
}
