//! G-report: random, valid `CoverageReport` values for both Result_Status
//! values (task 5.4; design, Testing Strategy).
//!
//! A report is built from random seeds by simulating the analysis, so it is
//! consistent rather than merely well typed:
//!
//! - every Proof_Obligation runs an Initial_Check; an unsat one runs a
//!   Confirmation_Check on its Initial_Core, then, when it is confirmed and
//!   the Shrinking_Pass is enabled, one Shrink_Check per core Label against
//!   the Working_Core, which loses each Label whose Shrink_Check returned
//!   unsat; a stopped Shrink_Check exhausts the Time_Budget, and the Labels
//!   after it get budget_exhausted without a Check;
//! - Obligation_Statuses follow those results, and each supporting Check_Record
//!   belongs to the same Proof_Obligation; for Redundant and Unused it is unsat
//!   with the element's Label disabled;
//! - Element_Statuses, Rollups, the Trusted_Base_Section, Vacuity_Warnings,
//!   Precondition_Satisfiability, Diagnostic counts and the timing sums are
//!   derived from the rest.
//!
//! [`report_is_consistent`] states the invariants; the tests below check it.
//! The Element_Statuses take the precedence of Requirement 11 over the
//! element's Obligation_Statuses but do not model every condition of
//! Requirements 11 and 21.2; the Core_Analyzer's own tests cover those.

use crate::gen_source::{SpanSeed, span_seed};
use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use verus_cov_model::check::{CheckKind, CheckOutcomeData, CheckRecord, CheckResult};
use verus_cov_model::defaults::{self, TimeBudgetSetting};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{
    FailedObligation, InstrumentationDivergence, ObligationCategory, ObligationKind,
    ProofObligation, category_of,
};
use verus_cov_model::report::{
    BodyIndependenceDetail, CoverageReport, CrateRollup, FunctionRollup, ModuleRollup,
    ModuleTrustedBase, OverApproxNotes, PreconditionResult, PreconditionSatisfiability,
    RecordedArgument, RequiresClauseRef, ResultStatus, RollupCounts, Rollups, RunMetadata,
    TEMPORARY_PATH_PLACEHOLDER, TrustedBaseCounts, TrustedBaseFunction, TrustedBaseLineCounts,
    TrustedBaseSection, TrustedElement, TrustedElementUse, VacuityKind, VacuityWarning,
    is_schema_version,
};
use verus_cov_model::source::{
    ElementKind, FlagReason, FunctionClass, FunctionInfo, SourceElement, TrustClass,
    TrustedBaseReason, TrustedItem, TrustedItemKind,
};
use verus_cov_model::span::{SourceSpan, SpanMark, cmp_spans_nulls_last};
use verus_cov_model::status::{
    ASSUMED_REASON_PRECEDENCE, ElementStatus, ElementStatusEntry, ObligationStatus,
    ObligationStatusEntry, StatusKind, StatusReason,
};

/// Files that report spans may name: two Source_Files and one file outside
/// the Target_Crate_Root (written absolute, Requirement 17.2).
pub const REPORT_FILES: [&str; 3] = ["src/lib.rs", "src/m0.rs", "/opt/verus/vstd/seq.rs"];

/// Module paths of generated functions.
pub const REPORT_MODULES: [&str; 3] = ["crate", "crate::m0", "crate::m0::inner"];

/// Sizes of a generated report.
#[derive(Debug, Clone, Copy)]
pub struct ReportParams {
    /// Functions (at least 1).
    pub max_functions: usize,
    /// Source_Elements; at most 64.
    pub max_elements: usize,
    pub max_obligations: usize,
    pub max_diagnostics: usize,
}

impl Default for ReportParams {
    fn default() -> Self {
        Self {
            max_functions: 5,
            max_elements: 12,
            max_obligations: 6,
            max_diagnostics: 3,
        }
    }
}

// ---------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct FnSeed {
    class: FunctionClass,
    module: Index,
    missing: Option<FlagReason>,
    mark: SpanMark,
    span: SpanSeed,
    /// 0 sat, 1 unsat, 2 unknown, 3 not checked.
    precondition: u8,
}

#[derive(Debug, Clone)]
struct ElSeed {
    kind: ElementKind,
    owner: Option<Index>,
    mark: SpanMark,
    span: SpanSeed,
    definition: Option<SpanSeed>,
    trust: TrustClass,
    excluded: bool,
}

#[derive(Debug, Clone)]
struct ObSeed {
    kind: ObligationKind,
    owner: Option<Index>,
    goal_mark: SpanMark,
    goal_span: SpanSeed,
    /// The goal's span inside a macro_rules definition, used when
    /// `goal_mark` is the invocation site.
    goal_definition: Option<SpanSeed>,
    per_width: Option<bool>,
    query_bits: u64,
    core_bits: u64,
    initial: CheckResult,
    confirmation: CheckResult,
    shrinks: Vec<CheckResult>,
    resources: u64,
}

#[derive(Debug, Clone)]
struct MetaSeed {
    cost_multiplier: f64,
    seed: u32,
    shrinking: bool,
    supplied_budget: Option<f64>,
    verus_wall_ms: u64,
    extra_ms: u64,
    user_args: Vec<String>,
    odd_arg: bool,
}

#[derive(Debug, Clone)]
struct ReportSeed {
    status: ResultStatus,
    functions: Vec<FnSeed>,
    elements: Vec<ElSeed>,
    obligations: Vec<ObSeed>,
    diagnostics: Vec<(Index, Option<SpanSeed>)>,
    /// Each failure's span, and its span inside a macro_rules definition
    /// (which makes the span an invocation site).
    failed: Vec<(Option<SpanSeed>, Option<SpanSeed>)>,
    items: Vec<(TrustedItemKind, Option<SpanSeed>)>,
    durations: Vec<u64>,
    meta: MetaSeed,
}

fn mark() -> impl Strategy<Value = SpanMark> {
    prop::sample::select(vec![
        SpanMark::Direct,
        SpanMark::Direct,
        SpanMark::MacroInvocationSite,
        SpanMark::Unmapped,
    ])
}

fn fn_seed() -> impl Strategy<Value = FnSeed> {
    (
        prop::sample::select(vec![
            FunctionClass::Verified,
            FunctionClass::Verified,
            FunctionClass::Verified,
            FunctionClass::ExternalBody,
            FunctionClass::External,
            FunctionClass::ContainsAssume,
        ]),
        any::<Index>(),
        prop::option::weighted(
            0.3,
            prop::sample::select(vec![FlagReason::NoEnsures, FlagReason::TraitSpecUnknown]),
        ),
        mark(),
        span_seed(),
        0u8..5,
    )
        .prop_map(
            |(class, module, missing, mark, span, precondition)| FnSeed {
                class,
                module,
                missing,
                mark,
                span,
                precondition,
            },
        )
}

fn el_seed() -> impl Strategy<Value = ElSeed> {
    (
        prop::sample::select(vec![
            ElementKind::ExecStatement,
            ElementKind::ExecStatement,
            ElementKind::ProofStatement,
            ElementKind::RequiresClause,
            ElementKind::EnsuresClause,
            ElementKind::LoopInvariantClause,
            ElementKind::DecreasesClause,
        ]),
        prop::option::weighted(0.9, any::<Index>()),
        mark(),
        span_seed(),
        prop::option::weighted(0.5, span_seed()),
        prop::sample::select(vec![
            TrustClass::Checked,
            TrustClass::Checked,
            TrustClass::Checked,
            TrustClass::Trusted,
            TrustClass::NotVerified,
        ]),
        any::<bool>(),
    )
        .prop_map(
            |(kind, owner, mark, span, definition, trust, excluded)| ElSeed {
                kind,
                owner,
                mark,
                span,
                definition,
                trust,
                excluded,
            },
        )
}

fn check_result() -> impl Strategy<Value = CheckResult> {
    prop::sample::select(vec![
        CheckResult::Sat,
        CheckResult::Unknown,
        CheckResult::Incomplete,
        CheckResult::ResourceLimitExceeded,
        CheckResult::SolverError,
        CheckResult::Stopped,
    ])
}

fn mostly_unsat(weight: u32) -> impl Strategy<Value = CheckResult> {
    prop_oneof![weight => Just(CheckResult::Unsat), 1 => check_result()]
}

fn ob_seed() -> impl Strategy<Value = ObSeed> {
    (
        (
            prop::sample::select(ObligationKind::ALL.to_vec()),
            prop::option::weighted(0.9, any::<Index>()),
            mark(),
            span_seed(),
            prop::option::weighted(0.6, span_seed()),
            prop::option::weighted(0.15, any::<bool>()),
        ),
        (
            any::<u64>(),
            any::<u64>(),
            mostly_unsat(8),
            mostly_unsat(8),
            prop::collection::vec(
                prop_oneof![
                    3 => Just(CheckResult::Unsat),
                    3 => Just(CheckResult::Sat),
                    2 => Just(CheckResult::Incomplete),
                    1 => check_result(),
                ],
                1..8,
            ),
            1u64..5_000_000,
        ),
    )
        .prop_map(
            |(
                (kind, owner, goal_mark, goal_span, goal_definition, per_width),
                (query_bits, core_bits, initial, confirmation, shrinks, resources),
            )| ObSeed {
                kind,
                owner,
                goal_mark,
                goal_span,
                goal_definition,
                per_width,
                query_bits,
                core_bits,
                initial,
                confirmation,
                shrinks,
                resources,
            },
        )
}

fn meta_seed() -> impl Strategy<Value = MetaSeed> {
    (
        prop_oneof![Just(3.0), 0.001f64..100.0],
        prop_oneof![Just(0u32), 0u32..=defaults::SOLVER_SEED_MAX],
        prop::bool::weighted(0.8),
        prop::option::weighted(0.5, 0.5f64..10_000.0),
        0u64..600_000,
        0u64..600_000,
        prop::collection::vec("[a-z./=-]{1,12}|[a-z]{1,4} [a-z'\"$]{1,4}", 0..4),
        prop::bool::weighted(0.2),
    )
        .prop_map(
            |(
                cost_multiplier,
                seed,
                shrinking,
                supplied_budget,
                verus_wall_ms,
                extra_ms,
                user_args,
                odd_arg,
            )| MetaSeed {
                cost_multiplier,
                seed,
                shrinking,
                supplied_budget,
                verus_wall_ms,
                extra_ms,
                user_args,
                odd_arg,
            },
        )
}

fn report_seed(status: ResultStatus, p: ReportParams) -> impl Strategy<Value = ReportSeed> {
    assert!(
        p.max_elements <= 64,
        "elements are chosen with 64-bit masks"
    );
    (
        prop::collection::vec(fn_seed(), 1..=p.max_functions.max(1)),
        prop::collection::vec(el_seed(), 0..=p.max_elements),
        prop::collection::vec(ob_seed(), 0..=p.max_obligations),
        prop::collection::vec(
            (any::<Index>(), prop::option::weighted(0.7, span_seed())),
            0..=p.max_diagnostics,
        ),
        prop::collection::vec(
            (
                prop::option::weighted(0.7, span_seed()),
                prop::option::weighted(0.3, span_seed()),
            ),
            1..5,
        ),
        prop::collection::vec(
            (
                prop::sample::select(vec![
                    TrustedItemKind::Constant,
                    TrustedItemKind::Datatype,
                    TrustedItemKind::TypeSpecification,
                ]),
                prop::option::weighted(0.8, span_seed()),
            ),
            0..3,
        ),
        prop::collection::vec(0u64..5_000, 1..16),
        meta_seed(),
    )
        .prop_map(
            move |(
                functions,
                elements,
                obligations,
                diagnostics,
                failed,
                items,
                durations,
                meta,
            )| {
                ReportSeed {
                    status,
                    functions,
                    elements,
                    obligations,
                    diagnostics,
                    failed,
                    items,
                    durations,
                    meta,
                }
            },
        )
}

// ---------------------------------------------------------------------------
// Strategies
// ---------------------------------------------------------------------------

/// Valid reports with Result_Status verified.
pub fn verified_report(params: ReportParams) -> impl Strategy<Value = CoverageReport> {
    report_seed(ResultStatus::Verified, params).prop_map(build)
}

/// Valid reports with Result_Status verification_failed.
pub fn failed_report(params: ReportParams) -> impl Strategy<Value = CoverageReport> {
    report_seed(ResultStatus::VerificationFailed, params).prop_map(build)
}

/// Valid reports of either Result_Status.
pub fn coverage_report(params: ReportParams) -> impl Strategy<Value = CoverageReport> {
    prop_oneof![verified_report(params), failed_report(params)]
}

/// Valid reports of either Result_Status with the default sizes.
pub fn any_coverage_report() -> impl Strategy<Value = CoverageReport> {
    coverage_report(ReportParams::default())
}

// ---------------------------------------------------------------------------
// Building
// ---------------------------------------------------------------------------

fn files() -> Vec<String> {
    REPORT_FILES.iter().map(|s| s.to_string()).collect()
}

/// A span and mark that agree: null exactly for unmapped.
fn marked(mark: SpanMark, seed: SpanSeed) -> (Option<SourceSpan>, SpanMark) {
    match mark {
        SpanMark::Unmapped => (None, SpanMark::Unmapped),
        m => (Some(seed.build(&files())), m),
    }
}

fn module_of(rust_path: &str) -> &str {
    rust_path.rsplit_once("::").map_or("crate", |(m, _)| m)
}

/// The Assumed_Necessary reason a non-unsat Shrink_Check result gives.
fn assumed_reason(r: CheckResult) -> StatusReason {
    match r {
        CheckResult::Unknown => StatusReason::Unknown,
        CheckResult::ResourceLimitExceeded => StatusReason::ResourceLimitExceeded,
        CheckResult::SolverError => StatusReason::SolverError,
        CheckResult::Stopped => StatusReason::BudgetExhausted,
        CheckResult::Sat | CheckResult::Incomplete | CheckResult::Unsat => {
            unreachable!("not an assumed result")
        }
    }
}

struct Checks {
    records: Vec<CheckRecord>,
    durations: Vec<u64>,
}

impl Checks {
    fn push(
        &mut self,
        kind: CheckKind,
        subject: Result<ObligationId, FunctionId>,
        enabled: &BTreeSet<ElementId>,
        result: CheckResult,
        resources: u64,
    ) -> CheckId {
        let n = self.records.len();
        let id = CheckId::new(format!("c{n}"));
        let data = CheckOutcomeData {
            enabled_labels: enabled.iter().cloned().collect(),
            result,
            resource_limit: (!n.is_multiple_of(5))
                .then_some(defaults::MINIMUM_RESOURCE_LIMIT + resources),
            resources_consumed: resources / 2,
            duration_ms: self.durations[n % self.durations.len()],
        };
        self.records.push(match subject {
            Ok(o) => CheckRecord::for_obligation(id.clone(), kind, o, data),
            Err(f) => CheckRecord::for_precondition(id.clone(), f, data),
        });
        id
    }
}

fn build(seed: ReportSeed) -> CoverageReport {
    let verified = seed.status == ResultStatus::Verified;

    // Functions.
    let functions: Vec<FunctionInfo> = seed
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let (span, span_mark) = marked(f.mark, f.span);
            let module = REPORT_MODULES[f.module.index(REPORT_MODULES.len())];
            FunctionInfo {
                id: FunctionId::new(format!("f{i}")),
                rust_path: format!("{module}::f{i}"),
                class: f.class,
                span,
                span_mark,
                missing_ensures: f.missing.is_some(),
                flag_reason: f.missing,
            }
        })
        .collect();

    // Source_Elements. Only an unmapped element may have an unknown owner.
    let elements: Vec<SourceElement> = seed
        .elements
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let owner = match (e.owner, e.mark) {
                (None, SpanMark::Unmapped) => None,
                (o, _) => Some(o.map_or(0, |o| o.index(functions.len()))),
            };
            let (span, span_mark) = marked(e.mark, e.span);
            let definition_span = (span_mark == SpanMark::MacroInvocationSite)
                .then(|| e.definition.map(|d| d.build(&files())))
                .flatten();
            SourceElement {
                id: ElementId::new(format!("e{i}")),
                kind: e.kind,
                owning_function: owner.map(|o| functions[o].id.clone()),
                span,
                span_mark,
                trust: e.trust,
                definition_span,
            }
        })
        .collect();

    let mut report = CoverageReport {
        schema_version: "2.1.0".into(),
        result_status: seed.status,
        column_unit: defaults::COLUMN_UNIT,
        target_crate_root: "/work/target-crate".into(),
        over_approximation_notes: OverApproxNotes::current(),
        run_metadata: metadata(&seed.meta),
        diagnostics: diagnostics(&seed.diagnostics),
        trusted_base: TrustedBaseSection {
            functions: vec![],
            items: vec![],
            elements: vec![],
            crate_counts: TrustedBaseCounts::default(),
            crate_line_counts: TrustedBaseLineCounts::default(),
            modules: vec![],
        },
        functions,
        source_elements: elements,
        obligations: None,
        instrumentation_divergences: None,
        check_records: None,
        element_statuses: None,
        obligation_statuses: None,
        rollups: None,
        vacuity_warnings: None,
        precondition_satisfiability: None,
        failed_obligations: None,
    };

    if verified {
        analyze(&mut report, &seed);
    } else {
        let mut failed: Vec<FailedObligation> = seed
            .failed
            .iter()
            .enumerate()
            .map(|(i, (s, d))| {
                let (span, span_mark, definition_span) = match (s, d) {
                    (Some(s), Some(d)) => (
                        Some(s.build(&files())),
                        SpanMark::MacroInvocationSite,
                        Some(d.build(&files())),
                    ),
                    (Some(s), None) => (Some(s.build(&files())), SpanMark::Direct, None),
                    (None, _) => (None, SpanMark::Unmapped, None),
                };
                FailedObligation {
                    span,
                    span_mark,
                    definition_span,
                    message: format!("error: postcondition not satisfied ({i})"),
                    verus_order: i as u32,
                }
            })
            .collect();
        failed.sort_by(|a, b| {
            cmp_spans_nulls_last(a.span.as_ref(), b.span.as_ref())
                .then(a.verus_order.cmp(&b.verus_order))
        });
        report.failed_obligations = Some(failed);
    }
    trusted_base(&mut report, &seed.items);
    report
}

fn metadata(m: &MetaSeed) -> RunMetadata {
    let mut verus_arguments: Vec<RecordedArgument> = m
        .user_args
        .iter()
        .map(|a| RecordedArgument::from_os_str(OsStr::new(a)))
        .collect();
    if m.odd_arg {
        verus_arguments.push(RecordedArgument::NonUtf8 {
            non_utf8_hex: "61ff62".into(),
        });
    }
    let time_budget_setting = match m.supplied_budget {
        Some(seconds) => TimeBudgetSetting::Seconds { seconds },
        None => defaults::TIME_BUDGET,
    };
    RunMetadata {
        verus_version: "0.2026.10.04.426d8b0".into(),
        z3_version: "4.16.0".into(),
        verus_cov_version: "0.1.0".into(),
        z3_sha256: "ab".repeat(32),
        platform_os: "macos".into(),
        platform_arch: "aarch64".into(),
        verus_arguments,
        added_verus_arguments: vec![
            RecordedArgument::Text("--output-json".into()),
            RecordedArgument::Text("--error-format=json".into()),
            RecordedArgument::Text(format!("--emit=dep-info={TEMPORARY_PATH_PLACEHOLDER}")),
        ],
        solver_seed: m.seed,
        cost_multiplier: m.cost_multiplier,
        shrinking_enabled: m.shrinking,
        time_budget_setting,
        time_budget_in_effect_seconds: time_budget_setting
            .in_effect_seconds(m.verus_wall_ms as f64 / 1000.0),
        time_budget_exhausted: false,
        budget_exhausted_status_count: 0,
        verus_wall_ms: m.verus_wall_ms,
        total_run_ms: m.verus_wall_ms + m.extra_ms,
        sum_initial_ms: 0,
        sum_confirmation_ms: 0,
        sum_shrink_ms: 0,
        sum_precondition_ms: 0,
    }
}

fn diagnostics(seeds: &[(Index, Option<SpanSeed>)]) -> Vec<Diagnostic> {
    let mut d: Vec<Diagnostic> = seeds
        .iter()
        .enumerate()
        .map(|(i, (kind, span))| {
            let kind = DiagnosticKind::ALL[kind.index(DiagnosticKind::ALL.len())];
            Diagnostic::new(
                kind,
                format!("diagnostic {i}: {kind:?}"),
                span.map(|s| s.build(&files())),
            )
            .expect("non-empty message")
        })
        .collect();
    d.sort();
    d
}

/// Simulate the analysis of a verified run and fill the verified-only
/// sections.
fn analyze(report: &mut CoverageReport, seed: &ReportSeed) {
    let shrinking = report.run_metadata.shrinking_enabled;
    let element_ids: Vec<ElementId> = report
        .source_elements
        .iter()
        .map(|e| e.id.clone())
        .collect();
    let mut checks = Checks {
        records: vec![],
        durations: seed.durations.clone(),
    };
    let mut obligations = Vec::new();
    let mut divergences = Vec::new();
    let mut statuses: Vec<ObligationStatusEntry> = Vec::new();
    let mut warnings = Vec::new();
    let mut exhausted = false;

    for (j, o) in seed.obligations.iter().enumerate() {
        let oid = ObligationId::new(format!("o{j}"));
        let owner = o.owner.map(|ix| {
            report.functions[ix.index(report.functions.len())]
                .id
                .clone()
        });
        let (goal_span, goal_mark) = marked(o.goal_mark, o.goal_span);
        let mut ob = ProofObligation::new(oid.clone(), o.kind, owner.clone(), goal_span, goal_mark);
        ob.goal_definition_span = (goal_mark == SpanMark::MacroInvocationSite)
            .then(|| o.goal_definition.map(|d| d.build(&files())))
            .flatten();
        ob.pointer_width = o.per_width.map(|w| if w { 64 } else { 32 });
        let pick = |bits: u64| -> BTreeSet<ElementId> {
            element_ids
                .iter()
                .enumerate()
                .filter(|(i, _)| bits >> i & 1 == 1)
                .map(|(_, e)| e.clone())
                .collect()
        };
        let query = pick(o.query_bits);
        let mut status = |e: &ElementId, s: ObligationStatus, check: Option<CheckId>| {
            let check = check.filter(|_| s.has_supporting_check());
            statuses.push(
                ObligationStatusEntry::new(e.clone(), oid.clone(), s, check)
                    .expect("supporting check matches the status"),
            );
        };
        let assumed = |r| ObligationStatus::assumed(r).expect("assumed reason");

        let initial = checks.push(
            CheckKind::Initial,
            Ok(oid.clone()),
            &query,
            o.initial,
            o.resources,
        );
        ob.initial_check = Some(o.initial);
        if o.initial != CheckResult::Unsat {
            divergences.push(InstrumentationDivergence {
                obligation: oid.clone(),
                initial_check_result: o.initial,
                initial_check: initial.clone(),
            });
            for e in &query {
                status(
                    e,
                    assumed(StatusReason::InstrumentationDivergence),
                    Some(initial.clone()),
                );
            }
            obligations.push(ob);
            continue;
        }
        let core: BTreeSet<ElementId> = query.intersection(&pick(o.core_bits)).cloned().collect();
        ob.baseline_cost = Some(o.resources);
        ob.initial_core = Some(core.iter().cloned().collect());
        let confirmation = checks.push(
            CheckKind::Confirmation,
            Ok(oid.clone()),
            &core,
            o.confirmation,
            o.resources,
        );
        ob.confirmation_check = Some(o.confirmation);
        if o.confirmation != CheckResult::Unsat {
            for e in &query {
                status(
                    e,
                    assumed(StatusReason::CoreNotConfirmed),
                    Some(confirmation.clone()),
                );
            }
            obligations.push(ob);
            continue;
        }
        for e in query.difference(&core) {
            status(e, ObligationStatus::Unused, Some(confirmation.clone()));
        }
        // The Shrinking_Pass, in identifier order.
        let mut working = core.clone();
        let mut final_check = confirmation.clone();
        for (k, x) in core.iter().enumerate() {
            if !shrinking {
                status(x, assumed(StatusReason::ShrinkingDisabled), None);
                continue;
            }
            if exhausted {
                status(x, assumed(StatusReason::BudgetExhausted), None);
                continue;
            }
            let mut enabled = working.clone();
            enabled.remove(x);
            let r = o.shrinks[k % o.shrinks.len()];
            let c = checks.push(CheckKind::Shrink, Ok(oid.clone()), &enabled, r, o.resources);
            match r {
                CheckResult::Unsat => {
                    status(x, ObligationStatus::Redundant, Some(c.clone()));
                    working = enabled;
                    final_check = c;
                }
                CheckResult::Sat | CheckResult::Incomplete => {
                    status(x, ObligationStatus::Necessary, Some(c))
                }
                other => {
                    exhausted |= other == CheckResult::Stopped;
                    status(x, assumed(assumed_reason(other)), Some(c));
                }
            }
        }
        // Body independence (Requirement 15): a postcondition whose Final_Core
        // holds only requires clauses of the owning function.
        let requires_of_owner = |e: &ElementId| {
            report.source_elements.iter().any(|el| {
                &el.id == e
                    && el.kind == ElementKind::RequiresClause
                    && el.owning_function.is_some()
                    && el.owning_function == owner
            })
        };
        if o.kind == ObligationKind::Postcondition && working.iter().all(requires_of_owner) {
            warnings.push(VacuityWarning::BodyIndependentPostcondition {
                obligation: oid.clone(),
                function: owner.clone(),
                goal_span: ob.goal_span.clone(),
                detail: if working.is_empty() {
                    BodyIndependenceDetail::PreludeOnly
                } else {
                    BodyIndependenceDetail::RequiresOnly
                },
                requires_clauses: working
                    .iter()
                    .map(|e| RequiresClauseRef {
                        element: e.clone(),
                        span: span_of(report, e),
                    })
                    .collect(),
                check: final_check,
            });
        }
        ob.final_core = Some(working.into_iter().collect());
        obligations.push(ob);
    }

    // Precondition_Checks.
    let mut preconditions = Vec::new();
    for (i, f) in report.functions.iter().enumerate() {
        let requires: Vec<&SourceElement> = report
            .source_elements
            .iter()
            .filter(|e| {
                e.kind == ElementKind::RequiresClause && e.owning_function.as_ref() == Some(&f.id)
            })
            .collect();
        let selected = matches!(
            f.class,
            FunctionClass::Verified | FunctionClass::ContainsAssume
        );
        if !selected || requires.is_empty() {
            continue;
        }
        let satisfiability = match seed.functions[i].precondition {
            0 => PreconditionSatisfiability::Satisfiable,
            1 => PreconditionSatisfiability::Unsatisfiable,
            2 => PreconditionSatisfiability::unknown(CheckResult::Unknown).expect("unknown"),
            3 => PreconditionSatisfiability::unknown(CheckResult::Incomplete).expect("unknown"),
            _ => PreconditionSatisfiability::NotChecked,
        };
        let check = satisfiability.was_checked().then(|| {
            let result = match satisfiability {
                PreconditionSatisfiability::Satisfiable => CheckResult::Sat,
                PreconditionSatisfiability::Unsatisfiable => CheckResult::Unsat,
                PreconditionSatisfiability::Unknown { reason } => reason,
                PreconditionSatisfiability::NotChecked => unreachable!("was checked"),
            };
            checks.push(
                CheckKind::Precondition,
                Err(f.id.clone()),
                &BTreeSet::new(),
                result,
                1000,
            )
        });
        if satisfiability == PreconditionSatisfiability::Unsatisfiable {
            let mut spans: Vec<Option<SourceSpan>> =
                requires.iter().map(|e| e.span.clone()).collect();
            spans.sort_by(|a, b| cmp_spans_nulls_last(a.as_ref(), b.as_ref()));
            warnings.push(VacuityWarning::UnsatisfiablePreconditions {
                function: f.id.clone(),
                requires_spans: spans,
                check: check.clone().expect("checked"),
            });
        }
        preconditions.push(
            PreconditionResult::new(f.id.clone(), satisfiability, check).expect("check matches"),
        );
    }

    // Timing sums and budget accounting (Requirements 9.4, 22.3, 22.4).
    let m = &mut report.run_metadata;
    for r in &checks.records {
        let sum = match r.kind {
            CheckKind::Initial => &mut m.sum_initial_ms,
            CheckKind::Confirmation => &mut m.sum_confirmation_ms,
            CheckKind::Shrink => &mut m.sum_shrink_ms,
            CheckKind::Precondition => &mut m.sum_precondition_ms,
        };
        *sum += r.duration_ms;
    }
    m.time_budget_exhausted = exhausted;
    m.budget_exhausted_status_count = statuses
        .iter()
        .filter(|s| {
            s.status
                == ObligationStatus::Assumed {
                    reason: StatusReason::BudgetExhausted,
                }
        })
        .count();

    statuses.sort_by(|a, b| (&a.obligation, &a.element).cmp(&(&b.obligation, &b.element)));
    warnings.sort_by_key(warning_key);
    let element_statuses = element_statuses(report, seed, &obligations, &statuses);
    report.rollups = Some(rollups(report, &obligations, &element_statuses, &warnings));
    report.obligations = Some(obligations);
    report.instrumentation_divergences = Some(divergences);
    report.check_records = Some(checks.records);
    report.element_statuses = Some(element_statuses);
    report.obligation_statuses = Some(statuses);
    report.vacuity_warnings = Some(warnings);
    report.precondition_satisfiability = Some(preconditions);
}

fn span_of(report: &CoverageReport, e: &ElementId) -> Option<SourceSpan> {
    report
        .source_elements
        .iter()
        .find(|x| &x.id == e)
        .and_then(|x| x.span.clone())
}

fn warning_key(w: &VacuityWarning) -> (VacuityKind, String) {
    match w {
        VacuityWarning::UnsatisfiablePreconditions { function, .. } => {
            (w.kind(), function.as_str().to_owned())
        }
        VacuityWarning::BodyIndependentPostcondition { obligation, .. } => {
            (w.kind(), obligation.as_str().to_owned())
        }
    }
}

/// Three Element_Statuses per element, from its trust class and its
/// Obligation_Statuses in each category, by the status precedence.
fn element_statuses(
    report: &CoverageReport,
    seed: &ReportSeed,
    obligations: &[ProofObligation],
    statuses: &[ObligationStatusEntry],
) -> Vec<ElementStatusEntry> {
    let seed_excluded: Vec<bool> = seed.elements.iter().map(|e| e.excluded).collect();
    let category: BTreeMap<&ObligationId, ObligationCategory> =
        obligations.iter().map(|o| (&o.id, o.category)).collect();
    let mut out = Vec::new();
    for (e, s) in report.source_elements.iter().zip(&seed_excluded) {
        for c in ObligationCategory::ALL {
            let status = match e.trust {
                TrustClass::Trusted => ElementStatus::Trusted,
                TrustClass::NotVerified => ElementStatus::NotVerified {
                    reason: s.then_some(StatusReason::ExcludedByArguments),
                },
                TrustClass::Checked => {
                    let mine: Vec<ObligationStatus> = statuses
                        .iter()
                        .filter(|s| s.element == e.id && category[&s.obligation] == c)
                        .map(|s| s.status)
                        .collect();
                    let reason = ASSUMED_REASON_PRECEDENCE
                        .iter()
                        .find(|r| mine.contains(&ObligationStatus::Assumed { reason: **r }));
                    if let Some(r) = reason {
                        ElementStatus::assumed(*r).expect("assumed reason")
                    } else if mine.contains(&ObligationStatus::Necessary) {
                        ElementStatus::Necessary
                    } else if mine.contains(&ObligationStatus::Redundant) {
                        ElementStatus::Redundant
                    } else if mine.contains(&ObligationStatus::Unused) {
                        ElementStatus::Unused { reason: None }
                    } else {
                        ElementStatus::Unused {
                            reason: Some(StatusReason::NoHypothesisOccurrence),
                        }
                    }
                }
            };
            out.push(ElementStatusEntry {
                element: e.id.clone(),
                category: c,
                status,
            });
        }
    }
    out.sort_by(|a, b| (&a.element, a.category).cmp(&(&b.element, b.category)));
    out
}

/// Rollups from the element statuses, obligations and warnings, meeting the
/// count and aggregation invariants (Requirements 12.6, 12.7).
fn rollups(
    report: &CoverageReport,
    obligations: &[ProofObligation],
    element_statuses: &[ElementStatusEntry],
    warnings: &[VacuityWarning],
) -> Rollups {
    let module_of_fn: BTreeMap<&FunctionId, &str> = report
        .functions
        .iter()
        .map(|f| (&f.id, module_of(&f.rust_path)))
        .collect();
    let mut by_fn: BTreeMap<FunctionId, RollupCounts> = report
        .functions
        .iter()
        .map(|f| (f.id.clone(), RollupCounts::empty()))
        .collect();
    let mut by_module: BTreeMap<String, RollupCounts> = REPORT_MODULES
        .iter()
        .map(|m| (m.to_string(), RollupCounts::empty()))
        .collect();
    let mut crate_rollup = CrateRollup::empty("target_crate");

    // Add one fact to the function, its module, and the crate.
    let mut apply = |f: Option<&FunctionId>, add: &dyn Fn(&mut RollupCounts)| {
        if let Some(f) = f {
            add(by_fn.get_mut(f).expect("function rollup"));
            add(by_module.get_mut(module_of_fn[f]).expect("module rollup"));
        }
        add(&mut crate_rollup.counts);
    };
    let owner: BTreeMap<&ElementId, Option<&FunctionId>> = report
        .source_elements
        .iter()
        .map(|e| (&e.id, e.owning_function.as_ref()))
        .collect();
    for e in &report.source_elements {
        let unmapped = e.span_mark == SpanMark::Unmapped;
        apply(e.owning_function.as_ref(), &|c| {
            c.element_count += 1;
            c.unmapped_element_count += usize::from(unmapped);
        });
    }
    for s in element_statuses {
        let kind = s.status.kind();
        let reason = s
            .status
            .reason()
            .filter(|_| kind == StatusKind::AssumedNecessary);
        let category = s.category;
        apply(owner[&s.element], &|c| {
            let cat = c.per_category.get_mut(&category).expect("category");
            cat.statuses.add(kind, 1);
            if let Some(r) = reason {
                *cat.assumed_reason_counts.entry(r).or_default() += 1;
            }
        });
        if owner[&s.element].is_none() {
            crate_rollup
                .unknown_function_elements
                .get_mut(&category)
                .expect("category")
                .add(kind, 1);
        }
    }
    for o in obligations {
        let (kind, category) = (o.kind, o.category);
        apply(o.owning_function.as_ref(), &|c| {
            *c.obligation_kind_counts.get_mut(&kind).expect("kind") += 1;
            *c.per_category
                .get_mut(&category)
                .expect("category")
                .obligation_kind_counts
                .get_mut(&kind)
                .expect("kind of category") += 1;
        });
    }
    for w in warnings {
        let f = match w {
            VacuityWarning::UnsatisfiablePreconditions { function, .. } => Some(function),
            VacuityWarning::BodyIndependentPostcondition { function, .. } => function.as_ref(),
        };
        let kind = w.kind();
        apply(f, &|c| {
            *c.vacuity_warning_counts.get_mut(&kind).expect("kind") += 1
        });
    }
    for f in &report.functions {
        if f.missing_ensures {
            apply(Some(&f.id), &|c| c.missing_ensures_count += 1);
        }
    }
    for d in &report.diagnostics {
        *crate_rollup
            .diagnostic_kind_counts
            .get_mut(&d.kind())
            .expect("kind") += 1;
    }
    let ratios = |c: &mut RollupCounts| {
        for cat in c.per_category.values_mut() {
            cat.coverage_ratio = cat.statuses.coverage_ratio();
        }
    };
    ratios(&mut crate_rollup.counts);
    Rollups {
        functions: report
            .functions
            .iter()
            .map(|f| {
                let mut counts = by_fn[&f.id].clone();
                ratios(&mut counts);
                FunctionRollup {
                    function: f.id.clone(),
                    rust_path: f.rust_path.clone(),
                    span: f.span.clone(),
                    counts,
                }
            })
            .collect(),
        modules: by_module
            .into_iter()
            .map(|(module_path, mut counts)| {
                ratios(&mut counts);
                ModuleRollup {
                    module_path,
                    counts,
                }
            })
            .collect(),
        target_crate: crate_rollup,
    }
}

/// The Trusted_Base_Section, with counts that meet Requirement 13.7.
fn trusted_base(report: &mut CoverageReport, items: &[(TrustedItemKind, Option<SpanSeed>)]) {
    let verified = report.result_status == ResultStatus::Verified;
    let mut modules: BTreeMap<String, TrustedBaseCounts> = REPORT_MODULES
        .iter()
        .map(|m| (m.to_string(), TrustedBaseCounts::default()))
        .collect();
    let mut functions = Vec::new();
    for f in &report.functions {
        let reason = match f.class {
            FunctionClass::Verified => continue,
            FunctionClass::ExternalBody => TrustedBaseReason::ExternalBody,
            FunctionClass::External => TrustedBaseReason::External,
            FunctionClass::ContainsAssume => TrustedBaseReason::ContainsAssume,
        };
        let c = modules.get_mut(module_of(&f.rust_path)).expect("module");
        match f.class {
            FunctionClass::ExternalBody => c.external_body_functions += 1,
            FunctionClass::External => c.external_functions += 1,
            _ => {
                c.contains_assume_functions += 1;
                c.assume_statements += 1;
            }
        }
        c.trusted_base_functions += 1;
        functions.push(TrustedBaseFunction {
            function: f.id.clone(),
            class: f.class,
            span: f.span.clone(),
            reasons: vec![reason],
            assuming_attributes: vec![],
        });
    }
    let owner_module: BTreeMap<&FunctionId, &str> = report
        .functions
        .iter()
        .map(|f| (&f.id, module_of(&f.rust_path)))
        .collect();
    let mut elements = Vec::new();
    for e in report
        .source_elements
        .iter()
        .filter(|e| e.trust == TrustClass::Trusted)
    {
        if let Some(f) = &e.owning_function {
            modules
                .get_mut(owner_module[f])
                .expect("module")
                .trusted_elements += 1;
        }
        let covered_obligations = verified.then(|| {
            report
                .obligation_statuses
                .as_deref()
                .unwrap_or_default()
                .iter()
                .filter(|s| s.element == e.id && s.status.is_covered())
                .map(|s| TrustedElementUse::new(s.obligation.clone(), s.status).expect("covered"))
                .collect::<Vec<_>>()
        });
        let mut covered_obligations = covered_obligations;
        if let Some(uses) = covered_obligations.as_mut() {
            uses.sort_by(|a, b| a.obligation().cmp(b.obligation()));
        }
        elements.push(TrustedElement {
            element: e.id.clone(),
            kind: e.kind,
            span: e.span.clone(),
            owning_function: e.owning_function.clone(),
            covered_obligations,
        });
    }
    let items: Vec<TrustedItem> = items
        .iter()
        .enumerate()
        .map(|(k, (kind, span))| {
            let (span, span_mark) = match span {
                Some(s) => (Some(s.build(&files())), SpanMark::Direct),
                None => (None, SpanMark::Unmapped),
            };
            TrustedItem {
                rust_path: format!("crate::Item{k}"),
                kind: *kind,
                span,
                span_mark,
            }
        })
        .collect();
    modules.get_mut("crate").expect("crate").trusted_items += items.len();
    let mut crate_counts = TrustedBaseCounts::default();
    for c in modules.values() {
        crate_counts.merge(c);
    }
    // A Trusted element with an unknown owner is in no module, so the crate
    // count (the module sum, Requirement 13.7) leaves it out too.
    report.trusted_base = TrustedBaseSection {
        functions,
        items,
        elements,
        crate_counts,
        crate_line_counts: TrustedBaseLineCounts::default(),
        modules: modules
            .into_iter()
            .map(|(module_path, counts)| ModuleTrustedBase {
                module_path,
                counts,
                line_counts: TrustedBaseLineCounts::default(),
            })
            .collect(),
    };
}

// ---------------------------------------------------------------------------
// Invariants
// ---------------------------------------------------------------------------

/// The invariants of a generated report, or the first one that fails:
///
/// - the Schema_Version has the documented form, and each section is present
///   exactly for its Result_Status;
/// - function, element, obligation and Check_Record identifiers are unique,
///   and every reference names an object of the report;
/// - spans and Span_Marks agree (null exactly for unmapped; a definition span
///   only for macro_invocation_site; an unknown owner only when unmapped);
/// - a Flag_Reason is set exactly with the Missing_Ensures_Flag;
/// - each Check_Record names the subject its kind requires;
/// - every supporting Check_Record belongs to the same obligation, and for
///   Redundant and Unused it is unsat with the element's Label disabled;
/// - the cores and Check results of each obligation agree (Requirement 16.14);
/// - every f64 is finite and Coverage_Ratios lie in [0, 1];
/// - every Rollup map has the keys of `RollupCounts::empty`, the six status
///   counts sum to the element count, and the crate counts equal the module
///   sums plus the unknown-function correction term;
/// - Diagnostic kind counts sum to the number of Diagnostics, and the timing
///   sums equal the Check_Record durations per kind.
pub fn report_is_consistent(r: &CoverageReport) -> Result<(), String> {
    fn unique<'a>(
        ids: impl Iterator<Item = &'a str>,
        what: &str,
    ) -> Result<BTreeSet<&'a str>, String> {
        let mut set = BTreeSet::new();
        for id in ids {
            if !set.insert(id) {
                return Err(format!("duplicate {what} id {id}"));
            }
        }
        Ok(set)
    }
    let need = |ok: bool, msg: &dyn Fn() -> String| if ok { Ok(()) } else { Err(msg()) };

    need(is_schema_version(&r.schema_version), &|| {
        "schema version form".into()
    })?;
    need(r.sections_match_result_status(), &|| {
        "sections do not match the result status".into()
    })?;
    let functions = unique(r.functions.iter().map(|f| f.id.as_str()), "function")?;
    let elements = unique(r.source_elements.iter().map(|e| e.id.as_str()), "element")?;
    let no_obligations = Vec::new();
    let obligations = r.obligations.as_ref().unwrap_or(&no_obligations);
    let obligation_ids = unique(obligations.iter().map(|o| o.id.as_str()), "obligation")?;
    let no_records = Vec::new();
    let records = r.check_records.as_ref().unwrap_or(&no_records);
    unique(records.iter().map(|c| c.id.as_str()), "check record")?;
    let record: BTreeMap<&str, &CheckRecord> = records.iter().map(|c| (c.id.as_str(), c)).collect();
    let has_fn = |f: &FunctionId| functions.contains(f.as_str());
    let has_el = |e: &ElementId| elements.contains(e.as_str());

    let mark_ok =
        |span: &Option<SourceSpan>, mark: SpanMark| span.is_none() == (mark == SpanMark::Unmapped);
    for f in &r.functions {
        need(mark_ok(&f.span, f.span_mark), &|| {
            format!("{:?} span and mark", f.id)
        })?;
        need(f.missing_ensures == f.flag_reason.is_some(), &|| {
            format!("{:?} flag reason", f.id)
        })?;
    }
    for e in &r.source_elements {
        need(mark_ok(&e.span, e.span_mark), &|| {
            format!("{:?} span and mark", e.id)
        })?;
        need(
            e.definition_span.is_none() || e.span_mark == SpanMark::MacroInvocationSite,
            &|| format!("{:?} definition span", e.id),
        )?;
        need(
            e.owning_function
                .as_ref()
                .map_or(e.span_mark == SpanMark::Unmapped, has_fn),
            &|| format!("{:?} owner", e.id),
        )?;
    }
    for f in r.failed_obligations.iter().flatten() {
        need(mark_ok(&f.span, f.span_mark), &|| {
            format!("failed obligation {} span and mark", f.verus_order)
        })?;
        need(
            f.definition_span.is_none() || f.span_mark == SpanMark::MacroInvocationSite,
            &|| format!("failed obligation {} definition span", f.verus_order),
        )?;
    }
    for o in obligations {
        need(o.category == category_of(o.kind), &|| {
            format!("{:?} category", o.id)
        })?;
        need(o.owning_function.as_ref().is_none_or(has_fn), &|| {
            format!("{:?} owner", o.id)
        })?;
        need(mark_ok(&o.goal_span, o.goal_span_mark), &|| {
            format!("{:?} goal span", o.id)
        })?;
        need(
            o.goal_definition_span.is_none() || o.goal_span_mark == SpanMark::MacroInvocationSite,
            &|| format!("{:?} goal definition span", o.id),
        )?;
        let unsat = o.initial_check == Some(CheckResult::Unsat);
        need(
            o.baseline_cost.is_some() == unsat && o.initial_core.is_some() == unsat,
            &|| format!("{:?} baseline and core", o.id),
        )?;
        need(
            o.final_core.is_none() || o.confirmation_check == Some(CheckResult::Unsat),
            &|| format!("{:?} final core", o.id),
        )?;
        for e in o.initial_core.iter().chain(o.final_core.iter()).flatten() {
            need(has_el(e), &|| format!("{:?} core names {e:?}", o.id))?;
        }
        need(o.pointer_width.is_none_or(|w| w == 32 || w == 64), &|| {
            format!("{:?} width", o.id)
        })?;
    }
    for c in records {
        need(c.subject_is_consistent(), &|| format!("{:?} subject", c.id))?;
        need(
            c.obligation
                .as_ref()
                .is_none_or(|o| obligation_ids.contains(o.as_str())),
            &|| format!("{:?} obligation", c.id),
        )?;
        need(c.function.as_ref().is_none_or(has_fn), &|| {
            format!("{:?} function", c.id)
        })?;
        need(c.enabled_labels.iter().all(has_el), &|| {
            format!("{:?} labels", c.id)
        })?;
    }
    for d in r.instrumentation_divergences.iter().flatten() {
        let c = record
            .get(d.initial_check.as_str())
            .ok_or("divergence check missing")?;
        need(
            c.kind == CheckKind::Initial
                && c.obligation.as_ref() == Some(&d.obligation)
                && c.result == d.initial_check_result
                && !c.result.is_unsat(),
            &|| format!("divergence {:?}", d.obligation),
        )?;
    }
    let mut pairs = BTreeSet::new();
    for s in r.obligation_statuses.iter().flatten() {
        need(
            has_el(&s.element) && obligation_ids.contains(s.obligation.as_str()),
            &|| format!("status {:?}/{:?} references", s.element, s.obligation),
        )?;
        need(pairs.insert((&s.element, &s.obligation)), &|| {
            "duplicate status pair".into()
        })?;
        if let Some(c) = &s.supporting_check {
            let c = record.get(c.as_str()).ok_or("supporting check missing")?;
            need(c.obligation.as_ref() == Some(&s.obligation), &|| {
                format!("{:?} supporting check of another obligation", c.id)
            })?;
            if s.status.is_not_covered() {
                need(
                    c.result.is_unsat() && !c.enabled_labels.contains(&s.element),
                    &|| format!("{:?} does not back {:?}", c.id, s.element),
                )?;
            }
        }
    }
    for s in r.element_statuses.iter().flatten() {
        need(has_el(&s.element) && s.status.is_well_formed(), &|| {
            format!("{:?} status", s.element)
        })?;
    }
    for p in r.precondition_satisfiability.iter().flatten() {
        need(has_fn(p.function()), &|| "precondition function".into())?;
        if let Some(c) = p.check() {
            let c = record.get(c.as_str()).ok_or("precondition check missing")?;
            need(
                c.kind == CheckKind::Precondition && c.function.as_ref() == Some(p.function()),
                &|| format!("{:?} precondition check", c.id),
            )?;
        }
    }
    for w in r.vacuity_warnings.iter().flatten() {
        let (check, ok) = match w {
            VacuityWarning::UnsatisfiablePreconditions {
                function, check, ..
            } => (check, has_fn(function)),
            VacuityWarning::BodyIndependentPostcondition {
                obligation,
                function,
                requires_clauses,
                check,
                ..
            } => (
                check,
                obligation_ids.contains(obligation.as_str())
                    && function.as_ref().is_none_or(has_fn)
                    && requires_clauses.iter().all(|c| has_el(&c.element)),
            ),
        };
        need(
            ok && record
                .get(check.as_str())
                .is_some_and(|c| c.result.is_unsat()),
            &|| format!("vacuity warning {w:?}"),
        )?;
    }
    for f in &r.trusted_base.functions {
        need(has_fn(&f.function) && !f.reasons.is_empty(), &|| {
            format!("trusted {:?}", f.function)
        })?;
    }
    for e in &r.trusted_base.elements {
        need(has_el(&e.element), &|| format!("trusted {:?}", e.element))?;
        for u in e.covered_obligations.iter().flatten() {
            need(obligation_ids.contains(u.obligation().as_str()), &|| {
                "trusted use obligation".into()
            })?;
        }
    }

    // Floats.
    let m = &r.run_metadata;
    need(
        m.cost_multiplier.is_finite() && m.cost_multiplier > 0.0,
        &|| "cost multiplier".into(),
    )?;
    need(m.time_budget_in_effect_seconds.is_finite(), &|| {
        "time budget".into()
    })?;

    // Rollups.
    if let Some(ro) = &r.rollups {
        let empty = RollupCounts::empty();
        let keys_ok = |c: &RollupCounts| {
            c.per_category.keys().eq(empty.per_category.keys())
                && c.obligation_kind_counts
                    .keys()
                    .eq(empty.obligation_kind_counts.keys())
                && c.vacuity_warning_counts
                    .keys()
                    .eq(empty.vacuity_warning_counts.keys())
                && c.per_category.iter().all(|(k, v)| {
                    v.obligation_kind_counts
                        .keys()
                        .eq(empty.per_category[k].obligation_kind_counts.keys())
                        && v.statuses.total() == c.element_count
                        && v.coverage_ratio
                            .is_none_or(|x| x.is_finite() && (0.0..=1.0).contains(&x))
                })
        };
        let all = ro
            .functions
            .iter()
            .map(|f| &f.counts)
            .chain(ro.modules.iter().map(|m| &m.counts))
            .chain([&ro.target_crate.counts]);
        for c in all {
            need(keys_ok(c), &|| "rollup keys or count invariant".into())?;
        }
        for f in &ro.functions {
            need(has_fn(&f.function), &|| "rollup function".into())?;
        }
        for cat in ObligationCategory::ALL {
            for k in StatusKind::ALL {
                let modules: usize = ro
                    .modules
                    .iter()
                    .map(|m| m.counts.per_category[&cat].statuses.get(k))
                    .sum();
                let correction = ro.target_crate.unknown_function_elements[&cat].get(k);
                need(
                    ro.target_crate.counts.per_category[&cat].statuses.get(k)
                        == modules + correction,
                    &|| format!("aggregation invariant {cat:?} {k:?}"),
                )?;
            }
        }
        let kinds = &ro.target_crate.diagnostic_kind_counts;
        need(
            kinds.keys().copied().eq(DiagnosticKind::ALL)
                && kinds.values().sum::<usize>() == r.diagnostics.len(),
            &|| "diagnostic kind counts".into(),
        )?;
    }

    // Timing sums.
    let sum = |k: CheckKind| {
        records
            .iter()
            .filter(|c| c.kind == k)
            .map(|c| c.duration_ms)
            .sum::<u64>()
    };
    need(
        m.sum_initial_ms == sum(CheckKind::Initial)
            && m.sum_confirmation_ms == sum(CheckKind::Confirmation)
            && m.sum_shrink_ms == sum(CheckKind::Shrink)
            && m.sum_precondition_ms == sum(CheckKind::Precondition),
        &|| "timing sums".into(),
    )?;

    // Trusted_Base counts: the crate equals the module sums (Requirement 13.7).
    let mut module_sum = TrustedBaseCounts::default();
    for mt in &r.trusted_base.modules {
        module_sum.merge(&mt.counts);
    }
    need(module_sum == r.trusted_base.crate_counts, &|| {
        "trusted base aggregation".into()
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        #[test]
        fn generated_reports_are_consistent(r in any_coverage_report()) {
            prop_assert_eq!(report_is_consistent(&r), Ok(()));
            let json = serde_json::to_string(&r).unwrap();
            prop_assert_eq!(serde_json::from_str::<CoverageReport>(&json).unwrap(), r);
        }
    }

    #[test]
    fn small_and_large_sizes_work() {
        let mut runner = TestRunner::deterministic();
        let tiny = ReportParams {
            max_functions: 1,
            max_elements: 0,
            max_obligations: 0,
            max_diagnostics: 0,
        };
        let big = ReportParams {
            max_functions: 10,
            max_elements: 64,
            max_obligations: 20,
            max_diagnostics: 10,
        };
        for p in [tiny, big] {
            for _ in 0..30 {
                let r = coverage_report(p).new_tree(&mut runner).unwrap().current();
                assert_eq!(report_is_consistent(&r), Ok(()));
            }
        }
    }

    /// Over many draws the generator reaches every status, every Check kind,
    /// both warning kinds, divergences, budget exhaustion and both result
    /// statuses.
    #[test]
    fn generator_covers_the_interesting_cases() {
        let mut runner = TestRunner::deterministic();
        let strategy = any_coverage_report();
        let mut seen = BTreeSet::new();
        for _ in 0..400 {
            let r = strategy.new_tree(&mut runner).unwrap().current();
            seen.insert(format!("{:?}", r.result_status));
            for s in r.obligation_statuses.iter().flatten() {
                seen.insert(format!("{:?}", s.status.kind()));
                if let Some(reason) = s.status.reason() {
                    seen.insert(format!("{reason:?}"));
                }
            }
            for c in r.check_records.iter().flatten() {
                seen.insert(format!("{:?}", c.kind));
                if c.resource_limit.is_none() {
                    seen.insert("no limit".into());
                }
            }
            for w in r.vacuity_warnings.iter().flatten() {
                seen.insert(format!("{:?}", w.kind()));
            }
            if r.instrumentation_divergences
                .as_ref()
                .is_some_and(|d| !d.is_empty())
            {
                seen.insert("divergence".into());
            }
            if r.run_metadata.time_budget_exhausted {
                seen.insert("exhausted".into());
            }
            if r.failed_obligations
                .iter()
                .flatten()
                .any(|f| f.span.is_none())
            {
                seen.insert("failed null span".into());
            }
            if r.failed_obligations
                .iter()
                .flatten()
                .any(|f| f.definition_span.is_some())
            {
                seen.insert("failed definition span".into());
            }
            if r.obligations
                .iter()
                .flatten()
                .any(|o| o.goal_definition_span.is_some())
            {
                seen.insert("goal definition span".into());
            }
            if r.source_elements
                .iter()
                .any(|e| e.owning_function.is_none())
            {
                seen.insert("unknown owner".into());
            }
            if r.run_metadata
                .verus_arguments
                .iter()
                .any(|a| matches!(a, RecordedArgument::NonUtf8 { .. }))
            {
                seen.insert("non-utf8 argument".into());
            }
            for e in r.element_statuses.iter().flatten() {
                if e.status
                    == (ElementStatus::Unused {
                        reason: Some(StatusReason::NoHypothesisOccurrence),
                    })
                {
                    seen.insert("no hypothesis occurrence".into());
                }
            }
        }
        for case in [
            "Verified",
            "VerificationFailed",
            "Necessary",
            "Redundant",
            "Unused",
            "AssumedNecessary",
            "InstrumentationDivergence",
            "CoreNotConfirmed",
            "ShrinkingDisabled",
            "BudgetExhausted",
            "Unknown",
            "ResourceLimitExceeded",
            "SolverError",
            "Initial",
            "Confirmation",
            "Shrink",
            "Precondition",
            "no limit",
            "UnsatisfiablePreconditions",
            "BodyIndependentPostcondition",
            "divergence",
            "exhausted",
            "failed null span",
            "failed definition span",
            "goal definition span",
            "unknown owner",
            "non-utf8 argument",
            "no hypothesis occurrence",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
    }

    /// Breaking one reference is caught.
    #[test]
    fn consistency_check_detects_a_dangling_reference() {
        let mut runner = TestRunner::deterministic();
        let strategy = verified_report(ReportParams::default());
        let r = loop {
            let r = strategy.new_tree(&mut runner).unwrap().current();
            if r.obligation_statuses
                .as_ref()
                .is_some_and(|s| !s.is_empty())
            {
                break r;
            }
        };
        let mut bad = r.clone();
        bad.source_elements.clear();
        assert!(report_is_consistent(&bad).is_err());
        let mut bad = r;
        bad.check_records.as_mut().unwrap().clear();
        assert!(report_is_consistent(&bad).is_err());
    }
}
