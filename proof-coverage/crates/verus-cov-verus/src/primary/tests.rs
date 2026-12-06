//! The driver side on a small hand-written sidecar: element mapping,
//! obligation enumeration, attribution through the Labeler, and the
//! Obligation_Query and Precondition_Check scripts. The real patched Verus
//! is exercised by `tests/primary_driver.rs`.

use super::*;
use crate::source_model::ExtractConfig;
use verus_cov_core::driver_api::QueryAccess;
use verus_cov_core::labeler::label_for;
use verus_cov_core::solver_api::{QueryError, QueryRef};
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_model::sidecar::{
    ChunkPrefix, ContextChunk, Expansion, FunctionElements, Hypothesis, HypothesisClass,
    SIDECAR_VERSION, SidecarGoal, SidecarQuery, VirElement, VirElementKind,
};
use verus_cov_model::source::ElementKind;
use verus_cov_model::span::SourceSpan;

const SOURCE: &str = "use vstd::prelude::*;
verus! {
fn f(x: u8) -> (r: u8)
    requires x < 10,
    ensures r == x + 1,
{
    let y = x + 1;
    y
}
}
";

fn model() -> SourceModel {
    let reader = |p: &Path| (p == Path::new("/w/lib.rs")).then(|| SOURCE.to_owned());
    source_model::extract(&ExtractConfig::new("/w/lib.rs"), &reader).model
}

/// Verus's text form of a SourceModel span, relative to `/w`.
fn verus_text(s: &SourceSpan) -> String {
    format!(
        "{}:{}:{}: {}:{} (#0)",
        s.file().strip_prefix("/w/").unwrap(),
        s.start_line(),
        s.start_col(),
        s.end_line(),
        s.end_col()
    )
}

fn span_of(m: &SourceModel, kind: ElementKind, nth: usize) -> SourceSpan {
    m.elements
        .iter()
        .filter(|e| e.kind == kind)
        .nth(nth)
        .and_then(|e| e.span.span.clone())
        .expect("element")
}

fn el(id: u64, kind: VirElementKind, span: String) -> VirElement {
    VirElement {
        vir_id: id,
        label: verus_cov_model::sidecar::vir_label(id),
        kind,
        depth: 0,
        span: Some(span.clone()),
        source_callsite: Some(span),
        from_expansion: false,
        expansion_chain: vec![],
    }
}

fn hyp(class: HypothesisClass, labels: &[&str]) -> Hypothesis {
    Hypothesis {
        class,
        labels: labels.iter().map(|s| s.to_string()).collect(),
        origin: "test".into(),
    }
}

fn sidecar(m: &SourceModel) -> Sidecar {
    let req = span_of(m, ElementKind::RequiresClause, 0);
    let ens = span_of(m, ElementKind::EnsuresClause, 0);
    let let_stmt = span_of(m, ElementKind::ExecStatement, 0);
    let tail = span_of(m, ElementKind::ExecStatement, 1);
    // VIR's let span covers the pattern only: `y`, four columns in.
    let pattern = SourceSpan::new(
        let_stmt.file(),
        let_stmt.start_line(),
        let_stmt.start_col() + 4,
        let_stmt.start_line(),
        let_stmt.start_col() + 5,
    )
    .unwrap();
    let elements = ElementsFile {
        version: SIDECAR_VERSION,
        crate_name: "lib".into(),
        working_dir: "/w".into(),
        functions: vec![FunctionElements {
            function: "lib::f".into(),
            span: Some("lib.rs:3:1: 9:2 (#0)".into()),
            elements: vec![
                el(2, VirElementKind::Requires, verus_text(&req)),
                el(3, VirElementKind::Ensures, verus_text(&ens)),
                el(5, VirElementKind::StmtDecl, verus_text(&pattern)),
                el(6, VirElementKind::Tail, verus_text(&tail)),
                el(7, VirElementKind::StmtExpr, "other.rs:1:1: 1:2 (#0)".into()),
            ],
            outside_trait_requires: None,
        }],
        tracked_crates: vec![],
        external: vec![],
    };
    let context = "(set-option :auto_config false)\n(declare-const cov%v3 Bool)\n\
                   (assert (=> cov%v3 E))\n(assert P)\n";
    let body = "(declare-const cov%v2 Bool)\n(declare-const cov%v5 Bool)\n\
                (declare-const cov%v7 Bool)\n(assert fuel_defaults)\n(assert (=> cov%v2 R))\n\
                (declare-const %%location_label%%0 Bool)\n(declare-const %%location_label%%1 Bool)\n";
    let goal = "(assert (not (and (=> %%location_label%%0 (=> (and cov%v5 cov%v7) L) G0) \
                (=> %%location_label%%1 (=> cov%v7 M) G1))))\n";
    let file = QueryFile {
        version: SIDECAR_VERSION,
        source: "queries-root".into(),
        bucket: "root".into(),
        spinoff: false,
        chunks: vec![ContextChunk {
            text: context.into(),
            hypotheses: vec![
                hyp(HypothesisClass::Hypothesis, &["cov%v3"]),
                hyp(HypothesisClass::Prelude, &[]),
            ],
        }],
        queries: vec![SidecarQuery {
            ordinal: 0,
            description: "Function-Def".into(),
            function: "lib::f".into(),
            location: Some("lib.rs:3:1: 9:2 (#0)".into()),
            rlimit: Some(30_000_000),
            context: vec![ChunkPrefix {
                chunk: 0,
                text_len: context.len(),
                hypotheses: 2,
            }],
            body: format!("{body}{goal}"),
            goal_offset: body.len(),
            hypotheses: vec![
                hyp(HypothesisClass::Prelude, &[]),
                hyp(HypothesisClass::Hypothesis, &["cov%v2"]),
                hyp(HypothesisClass::Hypothesis, &["cov%v5", "cov%v7"]),
                hyp(HypothesisClass::Hypothesis, &["cov%v7"]),
                hyp(HypothesisClass::Uncertain, &[]),
                hyp(HypothesisClass::ControlFlow, &[]),
            ],
            goals: vec![
                SidecarGoal {
                    label: 0,
                    note: "postcondition not satisfied".into(),
                    callee: None,
                    span: Some(verus_text(&ens)),
                    source_callsite: Some(verus_text(&ens)),
                    expansion_chain: vec![],
                    pointer_width: None,
                },
                // A goal from a macro_rules expansion: its span lies in the
                // macro's definition, its chain names the invocations.
                SidecarGoal {
                    label: 1,
                    note: "assertion failed".into(),
                    callee: None,
                    span: Some("macros.rs:3:9: 3:20 (#4)".into()),
                    source_callsite: Some(verus_text(&ens)),
                    expansion_chain: vec![
                        Expansion {
                            kind: "Desugaring(QuestionMark)".into(),
                            macro_name: None,
                            is_macro_rules: false,
                            call_site: Some("macros.rs:3:9: 3:20".into()),
                            def_site: None,
                        },
                        Expansion {
                            kind: "Macro(Bang, \"m\")".into(),
                            macro_name: Some("m".into()),
                            is_macro_rules: true,
                            call_site: Some(verus_text(&ens)),
                            def_site: Some("macros.rs:1:1: 5:2".into()),
                        },
                    ],
                    pointer_width: None,
                },
            ],
            unlabelable: vec![],
        }],
    };
    Sidecar {
        elements,
        files: vec![file],
    }
}

#[test]
fn vir_elements_map_to_the_source_model_by_span() {
    let m = model();
    let q = PrimaryQueries::new(sidecar(&m), &m).unwrap();
    let map = q.mapping();
    let id = |kind, n| {
        m.elements
            .iter()
            .filter(|e| e.kind == kind)
            .nth(n)
            .unwrap()
            .id
            .clone()
    };
    assert_eq!(map.by_label["cov%v2"], id(ElementKind::RequiresClause, 0));
    assert_eq!(map.by_label["cov%v3"], id(ElementKind::EnsuresClause, 0));
    assert_eq!(
        map.by_label["cov%v5"],
        id(ElementKind::ExecStatement, 0),
        "let pattern"
    );
    assert_eq!(map.by_label["cov%v6"], id(ElementKind::ExecStatement, 1));
    assert!(map.unmapped.contains("cov%v7"));
    assert_eq!(map.functions["lib::f"], FunctionId::new("crate::f"));
}

#[test]
fn obligations_and_their_attribution() {
    let m = model();
    let q = PrimaryQueries::new(sidecar(&m), &m).unwrap();
    let obs = &q.enumeration().obligations;
    assert_eq!(obs.len(), 2);
    assert_eq!(obs[0].id.as_str(), "lib::f/Function-Def/0/0");
    assert_eq!(obs[0].owning_function, Some(FunctionId::new("crate::f")));
    assert_eq!(obs[0].normal_rlimit, Some(30_000_000));
    assert_eq!(
        obs[0].goal_span.span.as_ref().map(|s| s.file()),
        Some("/w/lib.rs")
    );
    assert!(obs[0].goal_span.invocation_chain.is_empty());
    // The goal from a macro expansion keeps its span in the definition and
    // gets the macro invocations of its chain, innermost first, each at its
    // call site; the desugaring is not a macro invocation.
    let g = &obs[1].goal_span;
    assert_eq!(g.span.as_ref().map(|s| s.file()), Some("/w/macros.rs"));
    let chain: Vec<(&str, bool, Option<&str>)> = g
        .invocation_chain
        .iter()
        .map(|m| {
            (
                m.macro_name.as_str(),
                m.is_macro_rules,
                m.span.as_ref().map(|s| s.file()),
            )
        })
        .collect();
    assert_eq!(chain, [("m", true, Some("/w/lib.rs"))]);
    let map = q.hypotheses(&obs[0].id).unwrap();
    assert!(map.is_well_formed());
    let labeled: Vec<&str> = map.labels.keys().map(|e| e.as_str()).collect();
    let mut want: Vec<String> = ["cov%v2", "cov%v3", "cov%v5"]
        .iter()
        .map(|l| q.mapping().by_label[*l].as_str().to_owned())
        .collect();
    want.sort();
    assert_eq!(labeled, want, "the tail owns no hypothesis");
    for (e, l) in &map.labels {
        assert_eq!(l, &label_for(e));
    }
    assert!(map.unlabelable.is_empty());
    // The Uncertain assertion and the one owned only by the unmapped element.
    assert_eq!(map.unattributed_hypotheses, 2);
    // The Labeler guards the shared hypothesis by its mapped owner only.
    let lq = q.labeled(&obs[0].id).unwrap();
    let guards: Vec<usize> = lq.assertions.iter().map(|a| a.guard.len()).collect();
    assert_eq!(guards, [1, 0, 0, 1, 1, 0, 0, 0, 0]);
}

/// An assertion guarded only by Labels of a function Verus synthesizes for
/// a standard-library `#[derive]` is Prelude (Requirement 5.10), not an
/// Unattributed_Hypothesis; one that also carries another unmapped Label
/// stays unattributed.
#[test]
fn assertions_of_a_derived_function_are_prelude() {
    let m = model();
    let mut sc = sidecar(&m);
    let derived = &mut sc.elements.functions[0].elements[4];
    assert_eq!(derived.label, "cov%v7");
    derived.from_expansion = true;
    derived.expansion_chain = vec![Expansion {
        kind: "Macro(Derive, \"Clone\")".into(),
        macro_name: Some("Clone".into()),
        is_macro_rules: false,
        call_site: Some("other.rs:1:1: 1:2".into()),
        def_site: Some("/rustc/0000/library/core/src/clone.rs:289:1: 289:16".into()),
    }];
    let q = PrimaryQueries::new(sc, &m).unwrap();
    assert!(q.mapping().prelude.contains("cov%v7"));
    let ob = &q.enumeration().obligations[0].id;
    // Only the Uncertain assertion is left.
    assert_eq!(q.hypotheses(ob).unwrap().unattributed_hypotheses, 1);
    // The guards are those of the plain fixture: the derived Labels guard
    // nothing either way, and the mapped cov%v5 still guards its assertion.
    let lq = q.labeled(ob).unwrap();
    let guards: Vec<usize> = lq.assertions.iter().map(|a| a.guard.len()).collect();
    assert_eq!(guards, [1, 0, 0, 1, 1, 0, 0, 0, 0]);
}

/// The goals of a function Verus synthesizes for a standard-library derive
/// are not Proof_Obligations (Requirement 6.1); a derive defined elsewhere
/// does not count.
#[test]
fn goals_of_a_std_derive_are_not_obligations() {
    let m = model();
    let derive = |def_site: &str| Expansion {
        kind: "Macro(Derive, \"Clone\")".into(),
        macro_name: Some("Clone".into()),
        is_macro_rules: false,
        call_site: Some("lib.rs:1:10: 1:15".into()),
        def_site: Some(def_site.into()),
    };
    let ids = |def_site: &str| {
        let mut sc = sidecar(&m);
        sc.files[0].queries[0].goals[0].expansion_chain = vec![derive(def_site)];
        let q = PrimaryQueries::new(sc, &m).unwrap();
        q.enumeration()
            .obligations
            .iter()
            .map(|o| o.id.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids("/rustc/0000/library/core/src/clone.rs:289:1: 289:16"),
        ["lib::f/Function-Def/0/1"]
    );
    assert_eq!(ids("/x/my_derive/src/lib.rs:1:1: 1:10").len(), 2);
}

#[test]
fn obligation_query_disables_the_other_goals_and_renames_labels() {
    let m = model();
    let q = PrimaryQueries::new(sidecar(&m), &m).unwrap();
    let ob = ObligationId::new("lib::f/Function-Def/0/1");
    let sq = q.query(QueryRef::Obligation(&ob)).unwrap();
    assert!(sq.script.contains("(assert (not %%location_label%%0))"));
    assert!(!sq.script.contains("(assert (not %%location_label%%1))"));
    assert!(
        !sq.script.contains("cov%v"),
        "every patch Label renamed or dropped"
    );
    assert!(
        sq.script.contains("(=> true M)"),
        "the unmapped element's guard is free"
    );
    for l in &sq.labels {
        assert!(
            sq.script
                .contains(&format!("(declare-const {} Bool)", l.as_str()))
        );
    }
    let map = q.hypotheses(&ob).unwrap();
    let want: std::collections::BTreeSet<_> = map.labels.values().cloned().collect();
    assert_eq!(sq.labels, want);
    // The tail guards nothing, so its Label is not in the script.
    let tail = label_for(&q.mapping().by_label["cov%v6"]);
    assert!(!sq.script.contains(tail.as_str()));
    // Declarations come after the option settings.
    assert!(
        sq.script
            .starts_with("(set-option :auto_config false)\n(declare-const cov%")
    );
}

#[test]
fn precondition_query_is_the_main_query_without_its_goal() {
    let m = model();
    let q = PrimaryQueries::new(sidecar(&m), &m).unwrap();
    let f = FunctionId::new("crate::f");
    let sq = q.query(QueryRef::Precondition(&f)).unwrap();
    assert!(sq.labels.is_empty());
    assert!(!sq.script.contains("(assert (not (and"));
    assert!(sq.script.contains("R))"), "the requires clause stays");
    let req = label_for(&q.mapping().by_label["cov%v2"]);
    assert!(sq.script.contains(&format!("(assert {})", req.as_str())));
    let missing = FunctionId::new("crate::g");
    assert!(matches!(
        q.query(QueryRef::Precondition(&missing)),
        Err(QueryError::Unavailable { .. })
    ));
    assert!(matches!(
        q.hypotheses(&ObligationId::new("nope")),
        Err(QueryError::Unavailable { .. })
    ));
}

#[test]
fn function_rlimits_and_verified_run() {
    let m = model();
    let run = verified_run(sidecar(&m), m).unwrap();
    assert_eq!(run.obligations.len(), 2);
    assert_eq!(
        run.function_rlimits[&FunctionId::new("crate::f")],
        30_000_000
    );
    assert!(run.outside_trait_requires.is_empty());
}

#[test]
fn outside_trait_requires_of_mapped_functions() {
    let m = model();
    let with = |n: Option<u32>| {
        let mut s = sidecar(&m);
        s.elements.functions[0].outside_trait_requires = n;
        verified_run(s, m.clone()).unwrap().outside_trait_requires
    };
    assert_eq!(
        with(Some(2)).into_iter().collect::<Vec<_>>(),
        [(FunctionId::new("crate::f"), 2)]
    );
    // None and zero inherit nothing; an unmapped function is left out.
    assert!(with(None).is_empty());
    assert!(with(Some(0)).is_empty());
    let mut s = sidecar(&m);
    s.elements.functions[0].function = "lib::nowhere".into();
    s.elements.functions[0].span = None;
    s.elements.functions[0].outside_trait_requires = Some(1);
    assert!(
        PrimaryQueries::new(s, &m)
            .unwrap()
            .outside_trait_requires()
            .is_empty()
    );
}

#[test]
fn reading_a_sidecar_directory() {
    let m = model();
    let s = sidecar(&m);
    let dir = CaptureDir::new().unwrap();
    std::fs::write(
        dir.path().join(ELEMENTS_FILE),
        serde_json::to_string(&s.elements).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("queries-root.json"),
        serde_json::to_string(&s.files[0]).unwrap(),
    )
    .unwrap();
    std::fs::write(dir.path().join("other.json"), "not read").unwrap();
    assert_eq!(read_sidecar(dir.path()).unwrap(), s);
    std::fs::write(dir.path().join("queries-x.json"), "{").unwrap();
    assert!(matches!(
        read_sidecar(dir.path()),
        Err(PrimaryError::Json { .. })
    ));
}

/// A fake `verus` that appends `labelled` or `plain` to `calls` (whether
/// the sidecar directory is set), then replays the canned case `labelled`
/// or `plain` of `tests/data`. A labelled run copies the files of
/// `sidecar-src`, when there are any, into the sidecar directory.
#[cfg(unix)]
fn verdict_fake(dir: &Path, labelled: &str, plain: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let q = |p: PathBuf| format!("'{}'", p.to_str().unwrap());
    let replay = |case: &str| {
        let code = std::fs::read_to_string(data.join(format!("{case}.exit"))).unwrap();
        format!(
            "cat {}; cat {} >&2; exit {}",
            q(data.join(format!("{case}.stdout.json"))),
            q(data.join(format!("{case}.stderr"))),
            code.trim()
        )
    };
    let body = format!(
        "#!/bin/sh\nif [ -n \"${{{env}+x}}\" ]; then echo labelled >> {calls}; \
         cp {src}/* \"${env}\" 2>/dev/null; {l}; \
         else echo plain >> {calls}; {p}; fi\n",
        env = SIDECAR_DIR_ENV,
        calls = q(dir.join("calls")),
        src = q(dir.join("sidecar-src")),
        l = replay(labelled),
        p = replay(plain),
    );
    let path = dir.join("verus");
    std::fs::write(&path, body).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// Requirement 2.9: a labelled run that fails is run again without the
/// sidecar directory, and the verdict is that run's.
#[cfg(unix)]
#[test]
fn a_labelled_failure_is_judged_by_a_run_without_labels() {
    let run = |labelled: &str, plain: &str| {
        let dir = CaptureDir::new().unwrap();
        // The crate and the sidecar of `sidecar()`, moved from /w to `dir`.
        let root = dir.path().to_str().unwrap();
        std::fs::write(dir.path().join("lib.rs"), SOURCE).unwrap();
        let src = dir.path().join("sidecar-src");
        std::fs::create_dir(&src).unwrap();
        let s = sidecar(&model());
        let moved = |json: String| json.replace("\"/w\"", &format!("{root:?}"));
        std::fs::write(
            src.join(ELEMENTS_FILE),
            moved(serde_json::to_string(&s.elements).unwrap()),
        )
        .unwrap();
        std::fs::write(
            src.join("queries-root.json"),
            moved(serde_json::to_string(&s.files[0]).unwrap()),
        )
        .unwrap();
        let driver = PrimaryDriver {
            verus: verdict_fake(dir.path(), labelled, plain),
            extract: ExtractConfig::new(dir.path().join("lib.rs")),
        };
        let cfg = DriverConfig {
            z3_path: PathBuf::from("z3"),
        };
        let result = driver.run(&["lib.rs".into()], &cfg);
        let calls = std::fs::read_to_string(dir.path().join("calls")).unwrap();
        (result, calls)
    };

    // Verified with Labels: one run.
    let (result, calls) = run("pass", "fail");
    assert_eq!(calls, "labelled\n");
    let VerusResult::Verified(v) = result else {
        panic!("{result:?}");
    };
    assert_eq!(v.obligations.len(), 2);
    assert!(v.label_only_failures.is_empty());

    // Failed both ways: the verdict run's failures.
    let (result, calls) = run("fail", "fail");
    assert_eq!(calls, "labelled\nplain\n");
    assert!(
        matches!(&result, VerusResult::VerificationFailed { failed, .. } if !failed.is_empty()),
        "{result:?}"
    );

    // Failed only with Labels: the verdict is verified, the result is built
    // from the labelled run's sidecar, and the labelled failures go along.
    let (result, calls) = run("fail", "pass");
    assert_eq!(calls, "labelled\nplain\n");
    let VerusResult::Verified(v) = result else {
        panic!("{result:?}");
    };
    assert_eq!(v.obligations.len(), 2);
    assert!(!v.label_only_failures.is_empty());

    // A Verus error with Labels is final.
    let (result, calls) = run("usage", "pass");
    assert_eq!(calls, "labelled\n");
    assert!(matches!(result, VerusResult::VerusError { .. }));
}
