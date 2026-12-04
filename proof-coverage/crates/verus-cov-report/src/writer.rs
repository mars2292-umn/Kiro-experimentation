//! The Report_Writer's assembly of a Coverage_Report (task 17.4;
//! Requirements 2.4, 4.3, 9.4, 16, 19.3, 19.4, 19.8, 21.4, 21.5, 21.7, 22.2
//! to 22.4).
//!
//! [`build_report`] turns what one run produced into the [`CoverageReport`]
//! value: it selects the spans of the functions, Source_Elements, Trusted_Items
//! and Failed_Obligations, collects every Diagnostic, builds the
//! Trusted_Base_Section and the Rollups, fills the run metadata, and sorts
//! every array by its schema sort key. Writing the file is
//! [`crate::atomic::write_report`]; the Terminal_Summary is
//! [`crate::summary::terminal_summary`].
//!
//! Spans that earlier stages selected through the same [`SpanSelector`] (the
//! Goal_Element of each Proof_Obligation, the requires-clause spans of the
//! Vacuity_Warnings) are taken as given. Spans the Trust_Mapper copied from
//! the source walk without selection (Trust_Mapper notes, unsupported-feature
//! causes, assuming attributes) are normalized here with the same rules
//! (Requirements 17.1, 17.2), so that every span of the report is.
//!
//! The report is checked with [`check_integrity`] before it is returned, so a
//! producer bug that duplicates an identifier or leaves a reference dangling
//! is an error here rather than an unreadable report.

use crate::failed::{RawFailure, list_failed_obligations};
use crate::parser::{IntegrityError, check_integrity};
use crate::rollup::{RollupError, RollupInput, build_rollups};
use crate::schema::SCHEMA_VERSION;
use crate::spans::{SourceReader, SpanSelector, Subject};
use crate::trusted_base::{TrustedBaseError, TrustedBaseInput, build_trusted_base};
use std::cmp::Ordering;
use std::fmt;
use verus_cov_core::driver_api::RawFailedObligation;
use verus_cov_model::analysis::AnalysisResult;
use verus_cov_model::check::{CheckKind, CheckRecord};
use verus_cov_model::defaults::{self, TimeBudgetSetting};
use verus_cov_model::diagnostic::Diagnostic;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::report::{
    CoverageReport, OverApproxNotes, PreconditionResult, RecordedArgument, ResultStatus,
    RunMetadata, TrustedBaseSection, VacuityWarning,
};
use verus_cov_model::source::{
    FunctionInfo, SourceElement, SourceModel, SpanCandidates, TrustMap, TrustedBaseReason,
    TrustedItem, UnsupportedCause,
};
use verus_cov_model::span::{SourceSpan, cmp_spans_nulls_last};

/// The run metadata that the CLI knows and the analysis does not
/// (Requirement 19.3). The Report_Writer adds the Verus_Cov version, the
/// Time_Budget exhaustion, the budget_exhausted count and the per-group Check
/// duration sums.
#[derive(Debug, Clone, PartialEq)]
pub struct RunFacts {
    pub verus_version: String,
    pub z3_version: String,
    /// SHA-256 of the Z3 executable used, lower-case hex.
    pub z3_sha256: String,
    pub platform_os: String,
    pub platform_arch: String,
    /// The user's Verus_Arguments, in order.
    pub verus_arguments: Vec<RecordedArgument>,
    /// The arguments Verus_Cov added, as the driver records them.
    pub added_verus_arguments: Vec<RecordedArgument>,
    pub solver_seed: u32,
    pub cost_multiplier: f64,
    pub shrinking_enabled: bool,
    /// The Time_Budget setting; not a Timing_Field (Requirement 19.6).
    pub time_budget_setting: TimeBudgetSetting,
    /// The Time_Budget in effect, in seconds; a Timing_Field (19.8).
    pub time_budget_in_effect_seconds: f64,
    pub verus_wall_ms: u64,
    pub total_run_ms: u64,
}

/// What a verified run adds to the report.
#[derive(Debug, Clone, Copy)]
pub struct VerifiedInput<'a> {
    pub analysis: &'a AnalysisResult,
    /// Every Vacuity_Warning, of both kinds.
    pub vacuity_warnings: &'a [VacuityWarning],
    /// The Precondition_Satisfiability of each selected function.
    pub preconditions: &'a [PreconditionResult],
    /// The Check_Records of the Precondition_Checks, which the analysis does
    /// not hold.
    pub precondition_checks: &'a [CheckRecord],
}

/// How Verus ended, with what each Result_Status adds.
#[derive(Debug, Clone, Copy)]
pub enum RunOutcome<'a> {
    Verified(VerifiedInput<'a>),
    /// The goals Verus reported as not verified, as the Verus_Driver read
    /// them; `verus_order` runs from 0 without gaps.
    VerificationFailed {
        failed: &'a [RawFailedObligation],
    },
}

/// Everything one Coverage_Report is built from.
#[derive(Debug, Clone, Copy)]
pub struct ReportInput<'a> {
    pub crate_name: &'a str,
    /// The normalized absolute Target_Crate_Root (Requirement 17.8).
    pub target_crate_root: &'a str,
    pub facts: &'a RunFacts,
    pub source: &'a SourceModel,
    pub trust: &'a TrustMap,
    /// Diagnostics recorded by stages that are not part of `outcome` or the
    /// span selection, such as the Verus_Driver.
    pub diagnostics: &'a [Diagnostic],
    pub outcome: RunOutcome<'a>,
}

/// An input that is not consistent with itself: a producer bug, which the
/// CLI reports as Internal_Error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// A function of the SourceModel that the TrustMap does not classify.
    MissingFunctionTrust(FunctionId),
    /// A Source_Element of the SourceModel without a Trust_Class.
    MissingElementTrust(ElementId),
    /// A Trust_Mapper note with an empty message, which no Diagnostic can
    /// carry (Requirement 20.3).
    EmptyTrustNote(FunctionId),
    /// The Failed_Obligations' `verus_order` values are not 0, 1, 2, ... in
    /// some order.
    FailedOrder,
    Rollup(RollupError),
    TrustedBase(TrustedBaseError),
    Integrity(IntegrityError),
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::MissingFunctionTrust(id) => {
                write!(f, "function {} has no Function_Class", id.as_str())
            }
            BuildError::MissingElementTrust(id) => {
                write!(f, "Source_Element {} has no Trust_Class", id.as_str())
            }
            BuildError::EmptyTrustNote(id) => {
                write!(
                    f,
                    "a Trust_Mapper note on function {} has no message",
                    id.as_str()
                )
            }
            BuildError::FailedOrder => write!(
                f,
                "the Failed_Obligations are not numbered 0 to n - 1 in Verus's order"
            ),
            BuildError::Rollup(e) => write!(f, "Rollups: {e}"),
            BuildError::TrustedBase(e) => write!(f, "Trusted_Base_Section: {e}"),
            BuildError::Integrity(e) => write!(f, "identifier integrity: {e}"),
        }
    }
}

impl std::error::Error for BuildError {}

impl From<RollupError> for BuildError {
    fn from(e: RollupError) -> Self {
        BuildError::Rollup(e)
    }
}

impl From<TrustedBaseError> for BuildError {
    fn from(e: TrustedBaseError) -> Self {
        BuildError::TrustedBase(e)
    }
}

/// Build the Coverage_Report of one run (Requirement 16). `selector` is the
/// run's span selector; its Diagnostics, including those of earlier stages
/// that used it, go into the report.
pub fn build_report<R: SourceReader>(
    input: &ReportInput<'_>,
    mut selector: SpanSelector<R>,
) -> Result<CoverageReport, BuildError> {
    let trust = normalize_trust_spans(input.trust, &mut selector);
    let functions = function_list(input.source, &trust, &mut selector)?;
    let source_elements = element_list(input.source, &trust, &mut selector)?;
    let items = trusted_items(&trust, &mut selector);
    let failed_obligations = match input.outcome {
        RunOutcome::VerificationFailed { failed } => Some(failed_list(failed, &mut selector)?),
        RunOutcome::Verified(_) => None,
    };
    let verified = match input.outcome {
        RunOutcome::Verified(v) => Some(v),
        RunOutcome::VerificationFailed { .. } => None,
    };

    // Every Diagnostic, once each (an element selected by two stages records
    // its unmapped Diagnostic twice), in the schema order.
    let mut diagnostics = Vec::new();
    for note in &trust.notes {
        diagnostics.push(
            Diagnostic::new(note.kind.into(), note.message.clone(), note.span.clone())
                .ok_or_else(|| BuildError::EmptyTrustNote(note.function.clone()))?,
        );
    }
    diagnostics.extend_from_slice(input.diagnostics);
    if let Some(v) = verified {
        diagnostics.extend_from_slice(&v.analysis.diagnostics);
    }
    diagnostics.extend(selector.into_diagnostics());
    diagnostics.sort();
    diagnostics.dedup();

    let mut trusted_base = build_trusted_base(&TrustedBaseInput {
        source: input.source,
        trust: &trust,
        functions: &functions,
        elements: &source_elements,
        items: &items,
        analysis: verified.map(|v| v.analysis),
    })?;
    sort_trusted_base(&mut trusted_base);

    let mut report = CoverageReport {
        schema_version: SCHEMA_VERSION.to_owned(),
        result_status: if verified.is_some() {
            ResultStatus::Verified
        } else {
            ResultStatus::VerificationFailed
        },
        column_unit: defaults::COLUMN_UNIT,
        target_crate_root: input.target_crate_root.to_owned(),
        over_approximation_notes: OverApproxNotes::current(),
        run_metadata: metadata(input.facts, verified),
        diagnostics,
        trusted_base,
        functions,
        source_elements,
        obligations: None,
        instrumentation_divergences: None,
        check_records: None,
        element_statuses: None,
        obligation_statuses: None,
        rollups: None,
        vacuity_warnings: None,
        precondition_satisfiability: None,
        failed_obligations,
    };
    if let Some(v) = verified {
        add_verified_sections(&mut report, input, v)?;
    }
    check_integrity(&report).map_err(BuildError::Integrity)?;
    Ok(report)
}

// ---------------------------------------------------------------------------
// Spans
// ---------------------------------------------------------------------------

/// `span`, if usable, with the rules of Requirements 17.1, 17.2 and 17.9.
fn normalize<R: SourceReader>(
    selector: &mut SpanSelector<R>,
    subject: Subject<'_>,
    span: &Option<SourceSpan>,
) -> Option<SourceSpan> {
    let span = span.as_ref()?;
    let candidates = SpanCandidates {
        span: Some(span.clone()),
        invocation_chain: Vec::new(),
    };
    selector.select(subject, &candidates).span
}

/// The TrustMap with the spans of its notes, unsupported-feature causes and
/// assuming attributes normalized.
fn normalize_trust_spans<R: SourceReader>(
    trust: &TrustMap,
    selector: &mut SpanSelector<R>,
) -> TrustMap {
    let mut trust = trust.clone();
    for note in &mut trust.notes {
        note.span = normalize(
            selector,
            Subject::Function(note.function.as_str()),
            &note.span,
        );
    }
    for (id, f) in &mut trust.functions {
        let subject = Subject::Function(id.as_str());
        for reason in &mut f.trusted_base_reasons {
            if let TrustedBaseReason::UnsupportedFeature { cause } = reason {
                let span = match cause {
                    UnsupportedCause::UnknownAttribute { span, .. }
                    | UnsupportedCause::UninspectedConstruct { span, .. } => span,
                };
                *span = normalize(selector, subject, span);
            }
        }
        for a in &mut f.assuming_attributes {
            a.span = normalize(selector, subject, &a.span);
        }
    }
    trust
}

/// Every function with its selected span, Function_Class and
/// Missing_Ensures_Flag, sorted by identifier (Requirements 4.3, 16.6).
fn function_list<R: SourceReader>(
    source: &SourceModel,
    trust: &TrustMap,
    selector: &mut SpanSelector<R>,
) -> Result<Vec<FunctionInfo>, BuildError> {
    let mut list = source
        .functions
        .iter()
        .map(|f| {
            let t = trust
                .functions
                .get(&f.id)
                .ok_or_else(|| BuildError::MissingFunctionTrust(f.id.clone()))?;
            let selected = selector.select(Subject::Function(f.id.as_str()), &f.span);
            Ok(FunctionInfo {
                id: f.id.clone(),
                rust_path: f.rust_path.clone(),
                class: t.class,
                span: selected.span,
                span_mark: selected.mark,
                missing_ensures: t.missing_ensures.is_some(),
                flag_reason: t.missing_ensures,
            })
        })
        .collect::<Result<Vec<_>, BuildError>>()?;
    list.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(list)
}

/// Every Source_Element with its selected span, Span_Mark, definition span
/// and Trust_Class, sorted by identifier (Requirements 16.6, 17).
fn element_list<R: SourceReader>(
    source: &SourceModel,
    trust: &TrustMap,
    selector: &mut SpanSelector<R>,
) -> Result<Vec<SourceElement>, BuildError> {
    let mut list = source
        .elements
        .iter()
        .map(|e| {
            let t = trust
                .elements
                .get(&e.id)
                .ok_or_else(|| BuildError::MissingElementTrust(e.id.clone()))?;
            let selected = selector.select(Subject::Element(e.id.as_str()), &e.span);
            Ok(SourceElement {
                id: e.id.clone(),
                kind: e.kind,
                owning_function: e.function.clone(),
                span: selected.span,
                span_mark: selected.mark,
                trust: t.class,
                definition_span: selected.definition_span,
            })
        })
        .collect::<Result<Vec<_>, BuildError>>()?;
    list.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(list)
}

/// The Trusted_Items with their selected spans (Requirement 13.6).
fn trusted_items<R: SourceReader>(
    trust: &TrustMap,
    selector: &mut SpanSelector<R>,
) -> Vec<TrustedItem> {
    trust
        .trusted_items
        .iter()
        .map(|i| {
            let selected = selector.select(Subject::TrustedItem(&i.rust_path), &i.span);
            TrustedItem {
                rust_path: i.rust_path.clone(),
                kind: i.kind,
                span: selected.span,
                span_mark: selected.mark,
            }
        })
        .collect()
}

/// The Failed_Obligations (Requirements 2.3, 2.6), from the driver's records
/// put back in Verus's order.
fn failed_list<R: SourceReader>(
    failed: &[RawFailedObligation],
    selector: &mut SpanSelector<R>,
) -> Result<Vec<verus_cov_model::obligation::FailedObligation>, BuildError> {
    let mut in_order: Vec<&RawFailedObligation> = failed.iter().collect();
    in_order.sort_by_key(|f| f.verus_order);
    if in_order
        .iter()
        .enumerate()
        .any(|(i, f)| usize::try_from(f.verus_order).ok() != Some(i))
    {
        return Err(BuildError::FailedOrder);
    }
    let failures: Vec<RawFailure> = in_order
        .into_iter()
        .map(|f| RawFailure {
            goal: f.span.clone(),
            message: f.message.clone(),
        })
        .collect();
    Ok(list_failed_obligations(&failures, selector))
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

/// The run metadata (Requirements 9.4, 19.3, 19.8, 22.2 to 22.4). A
/// verification_failed run ran no Check, so its sums are 0 and the
/// Time_Budget was not exhausted.
fn metadata(facts: &RunFacts, verified: Option<VerifiedInput<'_>>) -> RunMetadata {
    let records = verified
        .into_iter()
        .flat_map(|v| v.analysis.check_records.iter().chain(v.precondition_checks));
    let mut sums = [0u64; 4];
    for r in records {
        let slot = match r.kind {
            CheckKind::Initial => 0,
            CheckKind::Confirmation => 1,
            CheckKind::Shrink => 2,
            CheckKind::Precondition => 3,
        };
        sums[slot] = sums[slot].saturating_add(r.duration_ms);
    }
    let f = facts.clone();
    RunMetadata {
        verus_version: f.verus_version,
        z3_version: f.z3_version,
        verus_cov_version: env!("CARGO_PKG_VERSION").to_owned(),
        z3_sha256: f.z3_sha256,
        platform_os: f.platform_os,
        platform_arch: f.platform_arch,
        verus_arguments: f.verus_arguments,
        added_verus_arguments: f.added_verus_arguments,
        solver_seed: f.solver_seed,
        cost_multiplier: f.cost_multiplier,
        shrinking_enabled: f.shrinking_enabled,
        time_budget_setting: f.time_budget_setting,
        time_budget_in_effect_seconds: f.time_budget_in_effect_seconds,
        time_budget_exhausted: verified.is_some_and(|v| v.analysis.time_budget_exhausted),
        budget_exhausted_status_count: verified
            .map_or(0, |v| v.analysis.budget_exhausted_status_count()),
        verus_wall_ms: f.verus_wall_ms,
        total_run_ms: f.total_run_ms,
        sum_initial_ms: sums[0],
        sum_confirmation_ms: sums[1],
        sum_shrink_ms: sums[2],
        sum_precondition_ms: sums[3],
    }
}

/// The sections of a verified report (Requirements 16.7, 16.8), each sorted
/// by its schema sort key.
fn add_verified_sections(
    report: &mut CoverageReport,
    input: &ReportInput<'_>,
    v: VerifiedInput<'_>,
) -> Result<(), BuildError> {
    let a = v.analysis;

    let mut obligations = a.obligations.clone();
    for o in &mut obligations {
        for core in [&mut o.initial_core, &mut o.final_core]
            .into_iter()
            .flatten()
        {
            core.sort();
        }
    }
    obligations.sort_by(|x, y| x.id.cmp(&y.id));

    let mut divergences = a.divergences.clone();
    divergences.sort_by(|x, y| x.obligation.cmp(&y.obligation));

    let mut checks: Vec<CheckRecord> = a
        .check_records
        .iter()
        .chain(v.precondition_checks)
        .cloned()
        .collect();
    for c in &mut checks {
        c.enabled_labels.sort();
    }
    checks.sort_by(|x, y| x.id.cmp(&y.id));

    let mut element_statuses = a.element_statuses.clone();
    element_statuses.sort_by(|x, y| (&x.element, x.category).cmp(&(&y.element, y.category)));

    let mut obligation_statuses = a.obligation_statuses.clone();
    obligation_statuses
        .sort_by(|x, y| (&x.obligation, &x.element).cmp(&(&y.obligation, &y.element)));

    let mut warnings = v.vacuity_warnings.to_vec();
    for w in &mut warnings {
        match w {
            VacuityWarning::UnsatisfiablePreconditions { requires_spans, .. } => {
                requires_spans.sort_by(|x, y| cmp_spans_nulls_last(x.as_ref(), y.as_ref()));
            }
            VacuityWarning::BodyIndependentPostcondition {
                requires_clauses, ..
            } => requires_clauses.sort_by(|x, y| x.element.cmp(&y.element)),
        }
    }
    warnings.sort_by(cmp_warnings);

    let mut preconditions = v.preconditions.to_vec();
    preconditions.sort_by(|x, y| x.function().cmp(y.function()));

    let rollups = build_rollups(&RollupInput {
        crate_name: input.crate_name,
        source: input.source,
        functions: &report.functions,
        elements: &report.source_elements,
        analysis: a,
        vacuity_warnings: &warnings,
        diagnostics: &report.diagnostics,
    })?;

    report.obligations = Some(obligations);
    report.instrumentation_divergences = Some(divergences);
    report.check_records = Some(checks);
    report.element_statuses = Some(element_statuses);
    report.obligation_statuses = Some(obligation_statuses);
    report.rollups = Some(rollups);
    report.vacuity_warnings = Some(warnings);
    report.precondition_satisfiability = Some(preconditions);
    Ok(())
}

/// The Vacuity_Warning order: kind, then the function of an
/// unsatisfiable_preconditions warning or the obligation of a
/// body_independent_postcondition warning.
fn cmp_warnings(a: &VacuityWarning, b: &VacuityWarning) -> Ordering {
    fn key(w: &VacuityWarning) -> &str {
        match w {
            VacuityWarning::UnsatisfiablePreconditions { function, .. } => function.as_str(),
            VacuityWarning::BodyIndependentPostcondition { obligation, .. } => obligation.as_str(),
        }
    }
    a.kind().cmp(&b.kind()).then_with(|| key(a).cmp(key(b)))
}

/// Sort the arrays inside the Trusted_Base_Section that
/// [`build_trusted_base`] copies from the TrustMap unsorted.
fn sort_trusted_base(section: &mut TrustedBaseSection) {
    for f in &mut section.functions {
        f.reasons.sort_by(cmp_reasons);
        f.assuming_attributes.sort_by(|a, b| {
            cmp_spans_nulls_last(a.span.as_ref(), b.span.as_ref())
                .then_with(|| a.attribute_text.as_bytes().cmp(b.attribute_text.as_bytes()))
        });
    }
    section.items.sort_by(|a, b| {
        a.rust_path
            .as_bytes()
            .cmp(b.rust_path.as_bytes())
            .then(a.kind.cmp(&b.kind))
            .then_with(|| cmp_spans_nulls_last(a.span.as_ref(), b.span.as_ref()))
    });
}

/// The order of Trusted_Base reasons: kind, then for unsupported_feature the
/// cause kind, cause span with nulls last, and attribute text or description.
fn cmp_reasons(a: &TrustedBaseReason, b: &TrustedBaseReason) -> Ordering {
    fn rank(r: &TrustedBaseReason) -> u8 {
        match r {
            TrustedBaseReason::ExternalBody => 0,
            TrustedBaseReason::External => 1,
            TrustedBaseReason::ContainsAssume => 2,
            TrustedBaseReason::UnsupportedFeature { .. } => 3,
        }
    }
    fn cause(r: &TrustedBaseReason) -> Option<(u8, Option<&SourceSpan>, &str)> {
        match r {
            TrustedBaseReason::UnsupportedFeature { cause } => Some(match cause {
                UnsupportedCause::UnknownAttribute {
                    attribute_text,
                    span,
                } => (0, span.as_ref(), attribute_text.as_str()),
                UnsupportedCause::UninspectedConstruct { description, span } => {
                    (1, span.as_ref(), description.as_str())
                }
            }),
            _ => None,
        }
    }
    rank(a)
        .cmp(&rank(b))
        .then_with(|| match (cause(a), cause(b)) {
            (Some((ka, sa, ta)), Some((kb, sb, tb))) => ka
                .cmp(&kb)
                .then_with(|| cmp_spans_nulls_last(sa, sb))
                .then_with(|| ta.as_bytes().cmp(tb.as_bytes())),
            _ => Ordering::Equal,
        })
}

#[cfg(test)]
mod tests;
