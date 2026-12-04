//! G-writer: random inputs of the Report_Writer (`build_report`) for both
//! Result_Status values (tasks 17.5 to 17.7).
//!
//! The test kit cannot name the report crate's input types (the report crate
//! depends on the test kit for its tests), so a [`WriterCase`] holds the
//! owned parts and the tests assemble `ReportInput` and `RunFacts` from it.
//!
//! Two sources of cases, mixed by [`writer_case`]:
//!
//! - **From a generated report** ([`crate::gen_report`]): the report's
//!   functions, elements, Trusted_Items and verified sections are turned back
//!   into a SourceModel, a TrustMap and an analysis. Each span becomes the
//!   candidates that select it again: a direct span, a macro_rules
//!   invocation site with the definition span as the element's own span, a
//!   non-macro_rules invocation site, or nothing. This gives the verified
//!   sections their full variety (cores, every Check kind, both warnings,
//!   Precondition_Satisfiability, divergences).
//! - **From a generated SourceModel** ([`crate::gen_source`]): nested
//!   modules, inline modules, invocation chains, spans outside the
//!   Source_Files, elements with no function, Trust_Mapper notes. The
//!   analysis has no Proof_Obligation; each element's statuses follow its
//!   Trust_Class.
//!
//! A verification_failed case carries Failed_Obligations whose `verus_order`
//! is a permutation of `0..n`, given in a shuffled order.

use crate::gen_report::{REPORT_FILES, REPORT_MODULES, ReportParams, coverage_report};
use crate::gen_source::{SourceParams, source_model};
use proptest::prelude::*;
use std::collections::BTreeMap;
use verus_cov_core::driver_api::RawFailedObligation;
use verus_cov_model::analysis::AnalysisResult;
use verus_cov_model::check::{CheckKind, CheckRecord};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ProofObligation};
use verus_cov_model::report::{
    BodyIndependenceDetail, CoverageReport, PreconditionResult, RequiresClauseRef, ResultStatus,
    RunMetadata, VacuityWarning,
};
use verus_cov_model::source::{
    AssumingAttribute, DeclarationForm, ElementKind, ElementTrust, FunctionClass, FunctionMode,
    FunctionTrust, MacroInvocation, SourceFunction, SourceModel, SourceModelElement, SourceModule,
    SourceTrustedItem, SpanCandidates, TrustClass, TrustMap, TrustNote, TrustNoteKind,
    TrustedBaseReason, UnsupportedCause,
};
use verus_cov_model::span::{SourceSpan, SpanMark};
use verus_cov_model::status::{ElementStatus, ElementStatusEntry};

/// The Target_Crate_Root of every case. Relative spans name files under it.
pub const WRITER_ROOT: &str = "/w/demo";

/// The number of lines of every Source_File the selector reads, and the
/// length of each line: every generated span lies within them.
pub const FILE_LINES: usize = 300;
pub const LINE_LENGTH: usize = 200;

/// The text of every Source_File: [`FILE_LINES`] lines of [`LINE_LENGTH`]
/// characters, so every generated span in a Source_File is in range.
pub fn file_text() -> String {
    format!("{}\n", "x".repeat(LINE_LENGTH)).repeat(FILE_LINES)
}

/// The owned inputs of one `build_report` call.
#[derive(Debug, Clone)]
pub struct WriterCase {
    pub result_status: ResultStatus,
    pub crate_name: String,
    pub source: SourceModel,
    pub trust: TrustMap,
    /// Diagnostics of stages outside the analysis, such as the driver.
    pub driver_diagnostics: Vec<Diagnostic>,
    /// The run facts, as the metadata of a report (the writer recomputes
    /// the version, the budget fields and the sums).
    pub metadata: RunMetadata,
    // Verified only.
    pub analysis: AnalysisResult,
    pub vacuity_warnings: Vec<VacuityWarning>,
    pub preconditions: Vec<PreconditionResult>,
    pub precondition_checks: Vec<CheckRecord>,
    // Verification_failed only.
    pub failed: Vec<RawFailedObligation>,
}

/// Cases of both origins and both Result_Status values.
pub fn writer_case() -> impl Strategy<Value = WriterCase> {
    prop_oneof![
        3 => from_report(),
        2 => from_source(),
    ]
}

/// Cases built back from a generated report.
pub fn from_report() -> impl Strategy<Value = WriterCase> {
    (
        coverage_report(ReportParams::default()),
        any::<prop::sample::Index>(),
        prop::bool::ANY,
    )
        .prop_map(|(r, shuffle, with_driver_note)| case_from_report(r, shuffle, with_driver_note))
}

/// Cases built from a generated SourceModel.
pub fn from_source() -> impl Strategy<Value = WriterCase> {
    (
        source_model(SourceParams::default()),
        prop::bool::ANY,
        coverage_report(ReportParams {
            max_functions: 1,
            max_elements: 1,
            max_obligations: 1,
            max_diagnostics: 1,
        }),
        any::<prop::sample::Index>(),
    )
        .prop_map(|(m, verified, r, shuffle)| {
            case_from_source(m, verified, r.run_metadata, shuffle)
        })
}

// ---------------------------------------------------------------------------
// From a report
// ---------------------------------------------------------------------------

/// The report's obligations, plus, in a run whose Time_Budget ran out, one
/// whose Initial_Check did not run (Requirement 16.14): a copy of the first
/// obligation with every Check-derived field null and no Check_Record or
/// status of its own.
fn with_unrun_obligation(r: &CoverageReport) -> Vec<ProofObligation> {
    let mut obligations = r.obligations.clone().unwrap_or_default();
    if r.run_metadata.time_budget_exhausted
        && let Some(first) = obligations.first()
    {
        let mut unrun = ProofObligation::new(
            ObligationId::new("o_unrun"),
            first.kind,
            first.owning_function.clone(),
            first.goal_span.clone(),
            first.goal_span_mark,
        );
        unrun.goal_definition_span = first.goal_definition_span.clone();
        unrun.pointer_width = first.pointer_width;
        obligations.push(unrun);
    }
    obligations
}

/// The candidates that select `span` with `mark` again, and for a
/// macro_rules element or goal its definition span.
fn candidates(
    span: &Option<SourceSpan>,
    mark: SpanMark,
    definition: &Option<SourceSpan>,
) -> SpanCandidates {
    match (mark, span) {
        (SpanMark::Direct, Some(_)) => SpanCandidates {
            span: span.clone(),
            invocation_chain: vec![],
        },
        (SpanMark::MacroInvocationSite, Some(_)) => SpanCandidates {
            span: definition.clone(),
            invocation_chain: vec![MacroInvocation {
                macro_name: if definition.is_some() { "wrap" } else { "calc" }.into(),
                is_macro_rules: definition.is_some(),
                span: span.clone(),
            }],
        },
        _ => SpanCandidates::default(),
    }
}

fn module_of(rust_path: &str) -> String {
    rust_path
        .rsplit_once("::")
        .map_or("crate", |(m, _)| m)
        .to_owned()
}

fn function(id: FunctionId, rust_path: String, span: SpanCandidates) -> SourceFunction {
    SourceFunction {
        bit_vector: false,
        literal_true_ensures: false,
        id,
        module_path: module_of(&rust_path),
        rust_path,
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

/// Failed_Obligations from the report's list, in a shuffled order.
fn raw_failures(r: &CoverageReport, shuffle: prop::sample::Index) -> Vec<RawFailedObligation> {
    let mut raw: Vec<RawFailedObligation> = r
        .failed_obligations
        .iter()
        .flatten()
        .enumerate()
        .map(|(i, f)| RawFailedObligation {
            span: candidates(&f.span, f.span_mark, &f.definition_span),
            message: f.message.clone(),
            verus_order: u32::try_from(i).expect("few failures"),
        })
        .collect();
    if !raw.is_empty() {
        let k = shuffle.index(raw.len());
        raw.rotate_left(k);
        if raw.len() > 2 {
            let last = raw.len() - 1;
            raw.swap(0, last);
        }
    }
    raw
}

/// The report's Vacuity_Warnings, with each body_independent_postcondition
/// warning that names no requires clause given every requires clause of its
/// function, in reverse order (the writer sorts them). The report generator
/// rarely makes a warning with more than one; the writer does not check the
/// clauses against the Final_Core.
fn with_requires_clauses(r: &CoverageReport) -> Vec<VacuityWarning> {
    let mut warnings = r.vacuity_warnings.clone().unwrap_or_default();
    for w in &mut warnings {
        if let VacuityWarning::BodyIndependentPostcondition {
            function: Some(f),
            detail,
            requires_clauses,
            ..
        } = w
            && requires_clauses.is_empty()
        {
            let mut found: Vec<RequiresClauseRef> = r
                .source_elements
                .iter()
                .filter(|e| {
                    e.kind == ElementKind::RequiresClause && e.owning_function.as_ref() == Some(f)
                })
                .map(|e| RequiresClauseRef {
                    element: e.id.clone(),
                    span: e.span.clone(),
                })
                .collect();
            found.reverse();
            if !found.is_empty() {
                *detail = BodyIndependenceDetail::RequiresOnly;
                *requires_clauses = found;
            }
        }
    }
    warnings
}

fn case_from_report(
    r: CoverageReport,
    shuffle: prop::sample::Index,
    driver_note: bool,
) -> WriterCase {
    let source_files = REPORT_FILES
        .iter()
        .filter(|f| !f.starts_with('/'))
        .map(|f| f.to_string())
        .collect();
    let modules = REPORT_MODULES
        .iter()
        .map(|m| SourceModule {
            path: m.to_string(),
            file: match *m {
                "crate" => Some("src/lib.rs".into()),
                "crate::m0" => Some("src/m0.rs".into()),
                _ => None,
            },
        })
        .collect();
    let mut functions: Vec<SourceFunction> = r
        .functions
        .iter()
        .map(|f| {
            let mut s = function(
                f.id.clone(),
                f.rust_path.clone(),
                candidates(&f.span, f.span_mark, &None),
            );
            // A body span for the line counts of the Trusted_Base.
            s.body_span = f.span.clone();
            s
        })
        .collect();
    let elements: Vec<SourceModelElement> = r
        .source_elements
        .iter()
        .map(|e| SourceModelElement {
            id: e.id.clone(),
            kind: e.kind,
            function: e.owning_function.clone(),
            span: candidates(&e.span, e.span_mark, &e.definition_span),
            in_body: false,
        })
        .collect();
    for e in &elements {
        if let Some(f) = functions
            .iter_mut()
            .find(|f| Some(&f.id) == e.function.as_ref())
        {
            f.elements.push(e.id.clone());
        }
    }
    let trusted_items: Vec<SourceTrustedItem> = r
        .trusted_base
        .items
        .iter()
        .map(|i| SourceTrustedItem {
            rust_path: i.rust_path.clone(),
            kind: i.kind,
            module_path: "crate".into(),
            span: candidates(&i.span, i.span_mark, &None),
        })
        .collect();
    let mut source = SourceModel {
        source_files,
        modules,
        functions,
        elements,
        trusted_items: trusted_items.clone(),
    };
    source.normalize();

    let reasons: BTreeMap<&FunctionId, _> = r
        .trusted_base
        .functions
        .iter()
        .map(|f| (&f.function, (&f.reasons, &f.assuming_attributes)))
        .collect();
    let trust = TrustMap {
        functions: r
            .functions
            .iter()
            .map(|f| {
                let (reasons, assuming) = reasons
                    .get(&f.id)
                    .map(|(r, a)| ((*r).clone(), (*a).clone()))
                    .unwrap_or_default();
                (
                    f.id.clone(),
                    FunctionTrust {
                        class: f.class,
                        missing_ensures: f.flag_reason,
                        trusted_base_reasons: reasons,
                        assuming_attributes: assuming,
                    },
                )
            })
            .collect(),
        elements: r
            .source_elements
            .iter()
            .map(|e| {
                (
                    e.id.clone(),
                    ElementTrust {
                        // An element with no function is Checked (3.10);
                        // the report generator does not hold to that.
                        class: if e.owning_function.is_none() {
                            TrustClass::Checked
                        } else {
                            e.trust
                        },
                        excluded_by_arguments: false,
                    },
                )
            })
            .collect(),
        trusted_items,
        notes: vec![],
    };

    let driver_diagnostics = if driver_note {
        r.diagnostics.clone()
    } else {
        vec![]
    };
    let failed = raw_failures(&r, shuffle);
    let (analysis, warnings, preconditions, precondition_checks) = match r.result_status {
        ResultStatus::Verified => {
            let (pre_checks, checks): (Vec<CheckRecord>, Vec<CheckRecord>) = r
                .check_records
                .clone()
                .unwrap_or_default()
                .into_iter()
                .partition(|c| c.kind == CheckKind::Precondition);
            (
                AnalysisResult {
                    obligations: with_unrun_obligation(&r),
                    check_records: checks,
                    obligation_statuses: r.obligation_statuses.clone().unwrap_or_default(),
                    element_statuses: r.element_statuses.clone().unwrap_or_default(),
                    divergences: r.instrumentation_divergences.clone().unwrap_or_default(),
                    unlabelable: BTreeMap::new(),
                    diagnostics: vec![],
                    time_budget_exhausted: r.run_metadata.time_budget_exhausted,
                },
                with_requires_clauses(&r),
                r.precondition_satisfiability.clone().unwrap_or_default(),
                pre_checks,
            )
        }
        ResultStatus::VerificationFailed => Default::default(),
    };
    WriterCase {
        result_status: r.result_status,
        crate_name: "demo".into(),
        source,
        trust,
        driver_diagnostics,
        metadata: r.run_metadata,
        analysis,
        vacuity_warnings: warnings,
        preconditions,
        precondition_checks,
        failed,
    }
}

// ---------------------------------------------------------------------------
// From a SourceModel
// ---------------------------------------------------------------------------

/// A TrustMap for `m`: Function_Classes in rotation, the Trust_Class rules of
/// Requirement 3 for the elements, an uninspected construct on every fifth
/// function, a Missing_Ensures_Flag on every third, and a Trust_Mapper note
/// on every seventh.
fn rotating_trust(m: &SourceModel) -> TrustMap {
    const CLASSES: [FunctionClass; 4] = [
        FunctionClass::Verified,
        FunctionClass::ExternalBody,
        FunctionClass::External,
        FunctionClass::ContainsAssume,
    ];
    let mut functions = BTreeMap::new();
    let mut notes = Vec::new();
    for (i, f) in m.functions.iter().enumerate() {
        let class = CLASSES[i % CLASSES.len()];
        let mut reasons = match class {
            FunctionClass::Verified => vec![],
            FunctionClass::ExternalBody => vec![TrustedBaseReason::ExternalBody],
            FunctionClass::External => vec![TrustedBaseReason::External],
            FunctionClass::ContainsAssume => vec![TrustedBaseReason::ContainsAssume],
        };
        // Unsupported-feature reasons, written before the class reason and
        // out of order, which the writer must sort.
        if i % 2 == 1 {
            reasons.insert(
                0,
                TrustedBaseReason::UnsupportedFeature {
                    cause: UnsupportedCause::UninspectedConstruct {
                        description: "macro invocation opaque!".into(),
                        span: f.span.span.clone(),
                    },
                },
            );
            reasons.insert(
                0,
                TrustedBaseReason::UnsupportedFeature {
                    cause: UnsupportedCause::UnknownAttribute {
                        attribute_text: "#[verifier::new_thing]".into(),
                        span: None,
                    },
                },
            );
        }
        if i % 7 == 6 {
            notes.push(TrustNote {
                kind: TrustNoteKind::SpecAlias,
                function: f.id.clone(),
                message: format!("{} is specified by a spec function", f.rust_path),
                span: f.span.span.clone(),
            });
        }
        functions.insert(
            f.id.clone(),
            FunctionTrust {
                class,
                missing_ensures: (i % 3 == 0)
                    .then_some(verus_cov_model::source::FlagReason::NoEnsures),
                trusted_base_reasons: reasons,
                assuming_attributes: assuming_attributes(class, f),
            },
        );
    }
    let elements = m
        .elements
        .iter()
        .map(|e| {
            let owner = e.function.as_ref().and_then(|f| functions.get(f));
            let class = match owner.map(|t: &FunctionTrust| t.class) {
                Some(FunctionClass::External) => TrustClass::NotVerified,
                Some(FunctionClass::ExternalBody) => match e.kind {
                    ElementKind::RequiresClause | ElementKind::EnsuresClause if !e.in_body => {
                        TrustClass::Trusted
                    }
                    _ => TrustClass::NotVerified,
                },
                Some(FunctionClass::ContainsAssume)
                    if m.function(e.function.as_ref().expect("owned"))
                        .is_some_and(|f| {
                            f.assume_sites
                                .iter()
                                .any(|s| s.element.as_ref() == Some(&e.id))
                        }) =>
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
        notes,
    }
}

/// For a Contains_Assume function, the attributes that made it so, out of
/// order: one with no span and one at the function's span.
fn assuming_attributes(class: FunctionClass, f: &SourceFunction) -> Vec<AssumingAttribute> {
    if class != FunctionClass::ContainsAssume {
        return vec![];
    }
    vec![
        AssumingAttribute {
            attribute_text: "#[verifier::assume_termination]".into(),
            span: None,
        },
        AssumingAttribute {
            attribute_text: "#[verifier::external_fn_specification]".into(),
            span: f.span.span.clone(),
        },
    ]
}

/// Each element's three Element_Statuses, following its Trust_Class.
fn statuses_by_trust(m: &SourceModel, t: &TrustMap) -> Vec<ElementStatusEntry> {
    m.elements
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
        .collect()
}

fn case_from_source(
    m: SourceModel,
    verified: bool,
    metadata: RunMetadata,
    shuffle: prop::sample::Index,
) -> WriterCase {
    let trust = rotating_trust(&m);
    let driver_diagnostics = m
        .elements
        .first()
        .and_then(|e| {
            Diagnostic::new(
                DiagnosticKind::UnsupportedFeature,
                format!("{}: goal note matches no Obligation_Kind", e.id.as_str()),
                e.span.span.clone(),
            )
        })
        .into_iter()
        .collect();
    let analysis = if verified {
        AnalysisResult {
            element_statuses: statuses_by_trust(&m, &trust),
            ..Default::default()
        }
    } else {
        AnalysisResult::default()
    };
    // One failure per element, at most four, with the element's candidates.
    let mut failed: Vec<RawFailedObligation> = if verified {
        vec![]
    } else {
        m.elements
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, e)| RawFailedObligation {
                span: e.span.clone(),
                message: format!("postcondition not satisfied ({})", e.id.as_str()),
                verus_order: u32::try_from(i).expect("few failures"),
            })
            .collect()
    };
    if !failed.is_empty() {
        let k = shuffle.index(failed.len());
        failed.rotate_left(k);
    }
    WriterCase {
        result_status: if verified {
            ResultStatus::Verified
        } else {
            ResultStatus::VerificationFailed
        },
        crate_name: "demo".into(),
        source: m,
        trust,
        driver_diagnostics,
        metadata,
        analysis,
        vacuity_warnings: vec![],
        preconditions: vec![],
        precondition_checks: vec![],
        failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    /// The Failed_Obligations of a report-derived case carry the candidates
    /// that select the report's span, mark and definition span again: a
    /// failed goal from a macro_rules expansion has its definition span as
    /// its own span, under a macro_rules invocation at the report's span
    /// (Requirement 17.4). Over many draws such goals occur.
    #[test]
    fn failed_candidates_keep_the_definition_span() {
        let mut runner = TestRunner::deterministic();
        let strategy = coverage_report(ReportParams::default());
        let mut with_definition = 0;
        for _ in 0..400 {
            let r = strategy.new_tree(&mut runner).unwrap().current();
            let shuffle = any::<prop::sample::Index>()
                .new_tree(&mut runner)
                .unwrap()
                .current();
            let raw = raw_failures(&r, shuffle);
            let failed = r.failed_obligations.as_deref().unwrap_or_default();
            assert_eq!(raw.len(), failed.len());
            for x in &raw {
                let f = &failed[x.verus_order as usize];
                let Some(def) = &f.definition_span else {
                    continue;
                };
                with_definition += 1;
                assert_eq!(f.span_mark, SpanMark::MacroInvocationSite, "{f:?}");
                assert_eq!(x.span.span.as_ref(), Some(def), "{f:?}");
                assert!(
                    x.span
                        .invocation_chain
                        .iter()
                        .any(|m| m.is_macro_rules && m.span == f.span),
                    "{f:?}: {:?}",
                    x.span
                );
            }
        }
        assert!(
            with_definition > 0,
            "no Failed_Obligation with a definition span was generated"
        );
    }
}
