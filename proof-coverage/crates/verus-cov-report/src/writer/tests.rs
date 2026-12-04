use super::*;
use crate::atomic::report_bytes;
use crate::parser::parse_report;
use crate::schema;
use proptest::prelude::*;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;
use verus_cov_model::check::{CheckOutcomeData, CheckResult};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::ids::{CheckId, ObligationId};
use verus_cov_model::obligation::{
    InstrumentationDivergence, ObligationCategory, ObligationKind, ProofObligation,
};
use verus_cov_model::report::{
    BodyIndependenceDetail, PreconditionSatisfiability, RequiresClauseRef, VacuityKind,
};
use verus_cov_model::source::{
    DeclarationForm, ElementKind, ElementTrust, FlagReason, FunctionClass, FunctionMode,
    FunctionTrust, MacroInvocation, SourceFunction, SourceModelElement, SourceModule,
    SourceTrustedItem, TrustClass, TrustNote, TrustNoteKind, TrustedItemKind,
};
use verus_cov_model::span::SpanMark;
use verus_cov_model::status::{
    ElementStatus, ElementStatusEntry, ObligationStatus, ObligationStatusEntry, StatusReason,
};
use verus_cov_testkit::gen_source::{SourceParams, source_model};

const ROOT: &str = "/w/demo";

fn fid(s: &str) -> FunctionId {
    FunctionId::new(s)
}
fn eid(s: &str) -> ElementId {
    ElementId::new(s)
}
fn oid(s: &str) -> ObligationId {
    ObligationId::new(s)
}
fn cid(s: &str) -> CheckId {
    CheckId::new(s)
}

/// A span in `src/lib.rs` as the report writes it.
fn span(line: u32) -> SourceSpan {
    SourceSpan::new("src/lib.rs", line, 1, line, 9).unwrap()
}

fn at(line: u32) -> SpanCandidates {
    SpanCandidates {
        span: Some(span(line)),
        invocation_chain: vec![],
    }
}

/// Every file has 300 lines of 200 characters.
fn selector() -> SpanSelector<impl SourceReader> {
    selector_for(["src/lib.rs"])
}

fn selector_for<'a>(files: impl IntoIterator<Item = &'a str>) -> SpanSelector<impl SourceReader> {
    SpanSelector::new(
        ROOT,
        Path::new(ROOT),
        files,
        defaults::COLUMN_UNIT,
        |_: &str| Some(format!("{}\n", "x".repeat(200)).repeat(300)),
    )
}

fn function(id: &str, module: &str, span: SpanCandidates) -> SourceFunction {
    SourceFunction {
        bit_vector: false,
        literal_true_ensures: false,
        id: fid(id),
        rust_path: format!("{module}::{id}"),
        module_path: module.into(),
        mode: FunctionMode::Exec,
        form: DeclarationForm::FnItem,
        in_verus_macro: true,
        attributes: vec![],
        has_body: true,
        body_span: None,
        span,
        parent_function: None,
        is_trait_method_declaration: false,
        implements: None,
        has_returns_clause: false,
        default_ensures_clauses: 0,
        elements: vec![],
        assume_sites: vec![],
        uninspected: vec![],
    }
}

fn element(
    id: &str,
    kind: ElementKind,
    f: Option<&str>,
    span: SpanCandidates,
) -> SourceModelElement {
    SourceModelElement {
        id: eid(id),
        kind,
        function: f.map(fid),
        span,
        in_body: false,
    }
}

/// Three functions (f3 without a span), five elements (e4 without a span or
/// function, e5 from a macro_rules expansion) and one Trusted_Item.
fn source() -> SourceModel {
    let mut f1 = function("f1", "crate", at(1));
    f1.elements = vec![eid("e1"), eid("e2"), eid("e5")];
    let mut f2 = function("f2", "crate::m", at(10));
    f2.body_span = Some(SourceSpan::new("src/lib.rs", 10, 20, 12, 2).unwrap());
    f2.elements = vec![eid("e3")];
    let f3 = function("f3", "crate", SpanCandidates::default());
    let e5 = element(
        "e5",
        ElementKind::ExecStatement,
        Some("f1"),
        SpanCandidates {
            span: Some(span(6)),
            invocation_chain: vec![MacroInvocation {
                macro_name: "wrap".into(),
                is_macro_rules: true,
                span: Some(span(5)),
            }],
        },
    );
    SourceModel {
        source_files: ["src/lib.rs".to_owned()].into(),
        modules: vec![
            SourceModule {
                path: "crate".into(),
                file: Some("src/lib.rs".into()),
            },
            SourceModule {
                path: "crate::m".into(),
                file: None,
            },
        ],
        functions: vec![f1, f2, f3],
        elements: vec![
            element("e1", ElementKind::RequiresClause, Some("f1"), at(2)),
            element("e2", ElementKind::ExecStatement, Some("f1"), at(3)),
            element("e3", ElementKind::EnsuresClause, Some("f2"), at(11)),
            element(
                "e4",
                ElementKind::ProofStatement,
                None,
                SpanCandidates::default(),
            ),
            e5,
        ],
        trusted_items: vec![SourceTrustedItem {
            rust_path: "crate::LIMIT".into(),
            kind: TrustedItemKind::Constant,
            module_path: "crate".into(),
            span: at(20),
        }],
    }
}

fn trust() -> TrustMap {
    let plain = |class| FunctionTrust {
        class,
        missing_ensures: None,
        trusted_base_reasons: vec![],
        assuming_attributes: vec![],
    };
    // The note's span is absolute, as the source walk may report it.
    let raw = SourceSpan::new(format!("{ROOT}/src/lib.rs"), 9, 1, 9, 17).unwrap();
    let unknown = TrustedBaseReason::UnsupportedFeature {
        cause: UnsupportedCause::UnknownAttribute {
            attribute_text: "#[verifier::new_thing]".into(),
            span: Some(raw.clone()),
        },
    };
    let checked = ElementTrust {
        class: TrustClass::Checked,
        excluded_by_arguments: false,
    };
    TrustMap {
        functions: [
            (
                fid("f1"),
                FunctionTrust {
                    missing_ensures: Some(FlagReason::NoEnsures),
                    ..plain(FunctionClass::Verified)
                },
            ),
            (
                fid("f2"),
                FunctionTrust {
                    // Unsorted: the writer puts external_body first.
                    trusted_base_reasons: vec![unknown, TrustedBaseReason::ExternalBody],
                    ..plain(FunctionClass::ExternalBody)
                },
            ),
            (fid("f3"), plain(FunctionClass::Verified)),
        ]
        .into(),
        elements: ["e1", "e2", "e4", "e5"]
            .map(|e| (eid(e), checked))
            .into_iter()
            .chain([(
                eid("e3"),
                ElementTrust {
                    class: TrustClass::Trusted,
                    excluded_by_arguments: false,
                },
            )])
            .collect(),
        trusted_items: source().trusted_items,
        notes: vec![TrustNote {
            kind: TrustNoteKind::UnsupportedFeature,
            function: fid("f2"),
            message: "unknown Verus attribute #[verifier::new_thing] on crate::m::f2".into(),
            span: Some(raw),
        }],
    }
}

fn facts() -> RunFacts {
    let arg = |s: &str| RecordedArgument::from_os_str(OsStr::new(s));
    RunFacts {
        verus_version: "0.2026.10.04.426d8b0".into(),
        z3_version: "4.16.0".into(),
        z3_sha256: "ab".repeat(32),
        platform_os: "macos".into(),
        platform_arch: "aarch64".into(),
        verus_arguments: vec![arg("src/lib.rs"), arg("--crate-type=lib")],
        added_verus_arguments: vec![arg("--output-json")],
        solver_seed: 7,
        cost_multiplier: 3.0,
        shrinking_enabled: true,
        time_budget_setting: TimeBudgetSetting::Seconds { seconds: 90.0 },
        time_budget_in_effect_seconds: 90.0,
        verus_wall_ms: 2000,
        total_run_ms: 5000,
    }
}

fn record(
    id: &str,
    kind: CheckKind,
    o: &str,
    labels: &[&str],
    r: CheckResult,
    ms: u64,
) -> CheckRecord {
    CheckRecord::for_obligation(
        cid(id),
        kind,
        oid(o),
        CheckOutcomeData {
            enabled_labels: labels.iter().map(|l| eid(l)).collect(),
            result: r,
            resource_limit: Some(1000),
            resources_consumed: 10,
            duration_ms: ms,
        },
    )
}

fn analysis() -> AnalysisResult {
    let mut o2 = ProofObligation::new(
        oid("o2"),
        ObligationKind::Postcondition,
        Some(fid("f1")),
        Some(span(3)),
        SpanMark::Direct,
    );
    o2.initial_check = Some(CheckResult::Unsat);
    o2.baseline_cost = Some(10);
    o2.initial_core = Some(vec![eid("e2"), eid("e1")]);
    o2.confirmation_check = Some(CheckResult::Unsat);
    o2.final_core = Some(vec![eid("e5"), eid("e1")]);
    let mut o1 = ProofObligation::new(
        oid("o1"),
        ObligationKind::Assertion,
        Some(fid("f1")),
        Some(span(4)),
        SpanMark::Direct,
    );
    o1.initial_check = Some(CheckResult::Sat);
    let mut element_statuses = Vec::new();
    for e in ["e5", "e4", "e3", "e2", "e1"] {
        for c in ObligationCategory::ALL {
            element_statuses.push(ElementStatusEntry {
                element: eid(e),
                category: c,
                status: if e == "e3" {
                    ElementStatus::Trusted
                } else {
                    ElementStatus::Unused { reason: None }
                },
            });
        }
    }
    AnalysisResult {
        obligations: vec![o2, o1],
        check_records: vec![
            record(
                "c4",
                CheckKind::Shrink,
                "o2",
                &["e5"],
                CheckResult::Unsat,
                4,
            ),
            record(
                "c1",
                CheckKind::Initial,
                "o2",
                &["e5", "e2", "e1"],
                CheckResult::Unsat,
                1,
            ),
            record(
                "c2",
                CheckKind::Confirmation,
                "o2",
                &["e2", "e1"],
                CheckResult::Unsat,
                2,
            ),
            record("c3", CheckKind::Initial, "o1", &[], CheckResult::Sat, 3),
        ],
        obligation_statuses: vec![
            ObligationStatusEntry::new(
                eid("e5"),
                oid("o2"),
                ObligationStatus::assumed(StatusReason::BudgetExhausted).unwrap(),
                None,
            )
            .unwrap(),
            ObligationStatusEntry::new(
                eid("e1"),
                oid("o2"),
                ObligationStatus::Necessary,
                Some(cid("c4")),
            )
            .unwrap(),
        ],
        element_statuses,
        divergences: vec![InstrumentationDivergence {
            obligation: oid("o1"),
            initial_check_result: CheckResult::Sat,
            initial_check: cid("c3"),
        }],
        unlabelable: BTreeMap::new(),
        diagnostics: vec![driver_note()],
        time_budget_exhausted: true,
    }
}

/// A Diagnostic both the analysis and the driver record.
fn driver_note() -> Diagnostic {
    Diagnostic::new(
        DiagnosticKind::UnsupportedFeature,
        "goal note matches no Obligation_Kind",
        Some(span(4)),
    )
    .unwrap()
}

fn warnings() -> Vec<VacuityWarning> {
    vec![
        VacuityWarning::BodyIndependentPostcondition {
            obligation: oid("o2"),
            function: Some(fid("f1")),
            goal_span: Some(span(3)),
            detail: BodyIndependenceDetail::RequiresOnly,
            requires_clauses: vec![RequiresClauseRef {
                element: eid("e1"),
                span: Some(span(2)),
            }],
            check: cid("c4"),
        },
        VacuityWarning::UnsatisfiablePreconditions {
            function: fid("f1"),
            requires_spans: vec![None, Some(span(2))],
            check: cid("c5"),
        },
    ]
}

fn preconditions() -> (Vec<PreconditionResult>, Vec<CheckRecord>) {
    let c5 = CheckRecord::for_precondition(
        cid("c5"),
        fid("f1"),
        CheckOutcomeData {
            enabled_labels: vec![],
            result: CheckResult::Unsat,
            resource_limit: None,
            resources_consumed: 5,
            duration_ms: 5,
        },
    );
    (
        vec![
            PreconditionResult::new(fid("f3"), PreconditionSatisfiability::NotChecked, None)
                .unwrap(),
            PreconditionResult::new(
                fid("f1"),
                PreconditionSatisfiability::Unsatisfiable,
                Some(cid("c5")),
            )
            .unwrap(),
        ],
        vec![c5],
    )
}

fn assert_valid(r: &CoverageReport) {
    let v = serde_json::to_value(r).unwrap();
    let errors: Vec<String> = schema::validator(schema::SCHEMA_VERSION)
        .unwrap()
        .iter_errors(&v)
        .map(|e| format!("{e} at {}", e.instance_path()))
        .collect();
    assert!(errors.is_empty(), "{errors:#?}");
    assert_eq!(parse_report(&report_bytes(r).unwrap()).as_ref(), Ok(r));
}

fn build_verified() -> CoverageReport {
    let (source, trust, facts, analysis, warnings) =
        (source(), trust(), facts(), analysis(), warnings());
    let (pre, pre_checks) = preconditions();
    let driver = [driver_note()];
    let input = ReportInput {
        crate_name: "demo",
        target_crate_root: ROOT,
        facts: &facts,
        source: &source,
        trust: &trust,
        diagnostics: &driver,
        outcome: RunOutcome::Verified(VerifiedInput {
            analysis: &analysis,
            vacuity_warnings: &warnings,
            preconditions: &pre,
            precondition_checks: &pre_checks,
        }),
    };
    build_report(&input, selector()).unwrap()
}

#[test]
fn verified_report_validates_and_round_trips() {
    let r = build_verified();
    assert_valid(&r);
    assert!(r.sections_match_result_status());
    assert_eq!(r.result_status, ResultStatus::Verified);
    assert_eq!(r.schema_version, SCHEMA_VERSION);
    assert_eq!(r.target_crate_root, ROOT);
}

#[test]
fn metadata_sums_and_budget_fields() {
    let m = build_verified().run_metadata;
    assert_eq!(
        (
            m.sum_initial_ms,
            m.sum_confirmation_ms,
            m.sum_shrink_ms,
            m.sum_precondition_ms
        ),
        (1 + 3, 2, 4, 5)
    );
    assert!(m.time_budget_exhausted);
    assert_eq!(m.budget_exhausted_status_count, 1);
    assert_eq!(m.verus_cov_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(m.solver_seed, 7);
    assert_eq!(m.verus_arguments, facts().verus_arguments);
}

#[test]
fn every_array_is_sorted_by_its_key() {
    let r = build_verified();
    let ids = |v: Vec<&str>| v.into_iter().map(str::to_owned).collect::<Vec<_>>();
    let obligations = r.obligations.as_ref().unwrap();
    assert_eq!(
        ids(obligations.iter().map(|o| o.id.as_str()).collect()),
        ["o1", "o2"]
    );
    assert_eq!(
        obligations[1].initial_core,
        Some(vec![eid("e1"), eid("e2")])
    );
    assert_eq!(obligations[1].final_core, Some(vec![eid("e1"), eid("e5")]));
    let checks = r.check_records.as_ref().unwrap();
    assert_eq!(
        ids(checks.iter().map(|c| c.id.as_str()).collect()),
        ["c1", "c2", "c3", "c4", "c5"]
    );
    assert_eq!(checks[0].enabled_labels, [eid("e1"), eid("e2"), eid("e5")]);
    let statuses = r.obligation_statuses.as_ref().unwrap();
    assert_eq!(statuses[0].element, eid("e1"));
    let es = r.element_statuses.as_ref().unwrap();
    assert_eq!(
        (&es[0].element, es[0].category),
        (&eid("e1"), ObligationCategory::Spec)
    );
    assert_eq!(
        (&es[1].element, es[1].category),
        (&eid("e1"), ObligationCategory::Safety)
    );
    let kinds: Vec<VacuityKind> = r
        .vacuity_warnings
        .as_ref()
        .unwrap()
        .iter()
        .map(|w| w.kind())
        .collect();
    assert_eq!(
        kinds,
        [
            VacuityKind::UnsatisfiablePreconditions,
            VacuityKind::BodyIndependentPostcondition
        ]
    );
    match &r.vacuity_warnings.as_ref().unwrap()[0] {
        VacuityWarning::UnsatisfiablePreconditions { requires_spans, .. } => {
            assert_eq!(requires_spans, &[Some(span(2)), None])
        }
        w => panic!("{w:?}"),
    }
    let pre: Vec<&str> = r
        .precondition_satisfiability
        .as_ref()
        .unwrap()
        .iter()
        .map(|p| p.function().as_str())
        .collect();
    assert_eq!(pre, ["f1", "f3"]);
    let reasons = &r.trusted_base.functions[0].reasons;
    assert_eq!(reasons[0], TrustedBaseReason::ExternalBody);
    let mut sorted = r.diagnostics.clone();
    sorted.sort();
    assert_eq!(sorted, r.diagnostics);
}

#[test]
fn spans_and_marks_of_functions_elements_and_items() {
    let r = build_verified();
    let f = |id: &str| r.functions.iter().find(|f| f.id == fid(id)).unwrap();
    let e = |id: &str| r.source_elements.iter().find(|e| e.id == eid(id)).unwrap();
    assert_eq!(f("f1").span, Some(span(1)));
    assert!(f("f1").missing_ensures);
    assert_eq!(f("f1").flag_reason, Some(FlagReason::NoEnsures));
    assert_eq!(f("f3").span_mark, SpanMark::Unmapped);
    assert_eq!(f("f2").class, FunctionClass::ExternalBody);
    assert_eq!(e("e3").trust, TrustClass::Trusted);
    assert_eq!(e("e4").span_mark, SpanMark::Unmapped);
    assert_eq!(e("e4").owning_function, None);
    assert_eq!(e("e5").span, Some(span(5)));
    assert_eq!(e("e5").span_mark, SpanMark::MacroInvocationSite);
    assert_eq!(e("e5").definition_span, Some(span(6)));
    assert_eq!(r.trusted_base.items[0].span, Some(span(20)));
    // The Trust_Mapper's absolute span is written relative to the root.
    let normalized = SourceSpan::new("src/lib.rs", 9, 1, 9, 17).unwrap();
    let note = r
        .diagnostics
        .iter()
        .find(|d| d.message().contains("new_thing"))
        .unwrap();
    assert_eq!(note.span(), Some(&normalized));
    match &r.trusted_base.functions[0].reasons[1] {
        TrustedBaseReason::UnsupportedFeature {
            cause: UnsupportedCause::UnknownAttribute { span, .. },
        } => assert_eq!(span.as_ref(), Some(&normalized)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn diagnostics_are_collected_once_each() {
    let r = build_verified();
    let same: Vec<&Diagnostic> = r
        .diagnostics
        .iter()
        .filter(|d| **d == driver_note())
        .collect();
    assert_eq!(same.len(), 1, "recorded by the driver and the analysis");
    let unmapped: Vec<&Diagnostic> = r
        .diagnostics
        .iter()
        .filter(|d| d.kind() == DiagnosticKind::UnmappedElement)
        .collect();
    assert_eq!(unmapped.len(), 1, "{unmapped:?}");
    assert!(unmapped[0].message().contains("e4"));
    let counts = &r
        .rollups
        .as_ref()
        .unwrap()
        .target_crate
        .diagnostic_kind_counts;
    assert_eq!(counts.values().sum::<usize>(), r.diagnostics.len());
    assert_eq!(
        r.rollups
            .as_ref()
            .unwrap()
            .target_crate
            .counts
            .element_count,
        5
    );
}

fn raw(order: u32, span: Option<SourceSpan>, msg: &str) -> RawFailedObligation {
    RawFailedObligation {
        span: SpanCandidates {
            span,
            invocation_chain: vec![],
        },
        message: msg.into(),
        verus_order: order,
    }
}

fn build_failed(failed: &[RawFailedObligation]) -> Result<CoverageReport, BuildError> {
    let (source, trust, facts) = (source(), trust(), facts());
    let input = ReportInput {
        crate_name: "demo",
        target_crate_root: ROOT,
        facts: &facts,
        source: &source,
        trust: &trust,
        diagnostics: &[],
        outcome: RunOutcome::VerificationFailed { failed },
    };
    build_report(&input, selector())
}

#[test]
fn failed_report_validates_and_lists_failures_in_order() {
    let r = build_failed(&[
        raw(1, Some(span(4)), "assertion failed"),
        raw(0, None, "rlimit exceeded"),
        raw(2, Some(span(2)), "postcondition not satisfied"),
    ])
    .unwrap();
    assert_valid(&r);
    assert!(r.sections_match_result_status());
    let listed: Vec<(u32, &str)> = r
        .failed_obligations
        .as_ref()
        .unwrap()
        .iter()
        .map(|f| (f.verus_order, f.message.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            (2, "postcondition not satisfied"),
            (1, "assertion failed"),
            (0, "rlimit exceeded")
        ]
    );
    let m = &r.run_metadata;
    assert_eq!(
        (
            m.sum_initial_ms,
            m.sum_shrink_ms,
            m.budget_exhausted_status_count
        ),
        (0, 0, 0)
    );
    assert!(!m.time_budget_exhausted);
    assert!(
        r.trusted_base
            .elements
            .iter()
            .all(|e| e.covered_obligations.is_none())
    );
}

#[test]
fn failed_order_must_be_verus_positions() {
    assert_eq!(
        build_failed(&[raw(0, None, "a"), raw(2, None, "b")]),
        Err(BuildError::FailedOrder)
    );
    assert_eq!(
        build_failed(&[raw(0, None, "a"), raw(0, None, "b")]),
        Err(BuildError::FailedOrder)
    );
}

#[test]
fn producer_bugs_are_errors() {
    let (source, facts) = (source(), facts());
    let mut trust = trust();
    trust.elements.remove(&eid("e2"));
    let input = ReportInput {
        crate_name: "demo",
        target_crate_root: ROOT,
        facts: &facts,
        source: &source,
        trust: &trust,
        diagnostics: &[],
        outcome: RunOutcome::VerificationFailed { failed: &[] },
    };
    assert_eq!(
        build_report(&input, selector()),
        Err(BuildError::MissingElementTrust(eid("e2")))
    );

    // A Precondition_Check record that reuses an analysis Check identifier.
    let (trust, analysis, warnings) = (self::trust(), self::analysis(), self::warnings());
    let (pre, mut pre_checks) = preconditions();
    pre_checks[0].id = cid("c1");
    let input = ReportInput {
        trust: &trust,
        outcome: RunOutcome::Verified(VerifiedInput {
            analysis: &analysis,
            vacuity_warnings: &warnings,
            preconditions: &pre,
            precondition_checks: &pre_checks,
        }),
        ..input
    };
    assert!(matches!(
        build_report(&input, selector()),
        Err(BuildError::Integrity(IntegrityError::Duplicate {
            what: "Check_Record",
            ..
        }))
    ));
}

// ---------------------------------------------------------------------------
// Generated source models
// ---------------------------------------------------------------------------

/// A TrustMap for a generated model: Function_Classes in turn, Trust_Classes
/// by the rules of Requirement 3, a Trusted_Base reason per non-Verified
/// class, an unknown attribute on every fifth function, and a
/// Missing_Ensures_Flag on every third.
fn simple_trust(m: &SourceModel) -> TrustMap {
    let classes = [
        FunctionClass::Verified,
        FunctionClass::ExternalBody,
        FunctionClass::External,
        FunctionClass::ContainsAssume,
    ];
    let mut functions = BTreeMap::new();
    for (i, f) in m.functions.iter().enumerate() {
        let class = classes[i % classes.len()];
        let mut reasons = match class {
            FunctionClass::Verified => vec![],
            FunctionClass::ExternalBody => vec![TrustedBaseReason::ExternalBody],
            FunctionClass::External => vec![TrustedBaseReason::External],
            FunctionClass::ContainsAssume => vec![TrustedBaseReason::ContainsAssume],
        };
        if i % 5 == 4 {
            reasons.push(TrustedBaseReason::UnsupportedFeature {
                cause: UnsupportedCause::UninspectedConstruct {
                    description: "macro invocation opaque!".into(),
                    span: f.span.span.clone(),
                },
            });
        }
        functions.insert(
            f.id.clone(),
            FunctionTrust {
                class,
                missing_ensures: (i % 3 == 0).then_some(FlagReason::NoEnsures),
                trusted_base_reasons: reasons,
                assuming_attributes: vec![],
            },
        );
    }
    let elements = m
        .elements
        .iter()
        .map(|e| {
            let class = match e.function.as_ref().map(|f| functions[f].class) {
                Some(FunctionClass::External) => TrustClass::NotVerified,
                Some(FunctionClass::ExternalBody) => match e.kind {
                    ElementKind::RequiresClause | ElementKind::EnsuresClause => TrustClass::Trusted,
                    _ => TrustClass::NotVerified,
                },
                Some(FunctionClass::ContainsAssume)
                    if m.function(e.function.as_ref().unwrap())
                        .unwrap()
                        .assume_sites
                        .iter()
                        .any(|s| s.element.as_ref() == Some(&e.id)) =>
                {
                    TrustClass::Trusted
                }
                _ => TrustClass::Checked,
            };
            (
                e.id.clone(),
                ElementTrust {
                    class,
                    excluded_by_arguments: false,
                },
            )
        })
        .collect();
    TrustMap {
        functions,
        elements,
        trusted_items: m.trusted_items.clone(),
        notes: vec![],
    }
}

/// An analysis with no obligations: each element's three Element_Statuses
/// follow its Trust_Class.
fn simple_analysis(m: &SourceModel, t: &TrustMap) -> AnalysisResult {
    let element_statuses = m
        .elements
        .iter()
        .flat_map(|e| {
            let status = match t.elements[&e.id].class {
                TrustClass::Trusted => ElementStatus::Trusted,
                TrustClass::NotVerified => ElementStatus::NotVerified { reason: None },
                TrustClass::Checked => ElementStatus::Unused { reason: None },
            };
            ObligationCategory::ALL.map(|category| ElementStatusEntry {
                element: e.id.clone(),
                category,
                status,
            })
        })
        .collect();
    AnalysisResult {
        element_statuses,
        ..Default::default()
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// For generated source models, both kinds of report validate against
    /// the schema and parse back to themselves.
    #[test]
    fn generated_models_give_valid_reports(m in source_model(SourceParams::default()), verified in any::<bool>()) {
        let trust = simple_trust(&m);
        let facts = facts();
        let analysis = simple_analysis(&m, &trust);
        let failed = [raw(0, m.elements.first().and_then(|e| e.span.span.clone()), "failed")];
        let outcome = if verified {
            RunOutcome::Verified(VerifiedInput {
                analysis: &analysis,
                vacuity_warnings: &[],
                preconditions: &[],
                precondition_checks: &[],
            })
        } else {
            RunOutcome::VerificationFailed { failed: &failed }
        };
        let input = ReportInput {
            crate_name: "demo",
            target_crate_root: ROOT,
            facts: &facts,
            source: &m,
            trust: &trust,
            diagnostics: &[],
            outcome,
        };
        let files: Vec<&str> = m.source_files.iter().map(String::as_str).collect();
        let r = build_report(&input, selector_for(files)).unwrap();
        prop_assert!(r.sections_match_result_status());
        let v = serde_json::to_value(&r).unwrap();
        let validator = schema::validator(schema::SCHEMA_VERSION).unwrap();
        let first = validator.iter_errors(&v).next().map(|e| format!("{e} at {}", e.instance_path()));
        prop_assert_eq!(first, None);
        prop_assert_eq!(parse_report(&report_bytes(&r).unwrap()), Ok(r));
    }
}
