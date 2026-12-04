//! Rollups per function, module and Target_Crate (task 16.1; Requirements
//! 6.6, 6.9, 12, 17.7, 17.10, 20.4).
//!
//! Scopes:
//!
//! - A function Rollup holds the Source_Elements whose owning function
//!   (innermost Enclosing_Function) is that function: its Body_Elements, its
//!   requires and ensures clauses and its own decreases clause. Elements of a
//!   nested function item belong to the nested function only, so every
//!   element with a known function is in exactly one function Rollup.
//! - A module Rollup holds the functions whose `module_path` is that module
//!   (Requirement 12.2); it is the sum of their function Rollups.
//! - The Target_Crate Rollup is the sum of the module Rollups plus everything
//!   with no owning function: Source_Elements, mapped or unmapped (the
//!   correction term of Requirement 12.7), Proof_Obligations and
//!   Vacuity_Warnings.
//!
//! Summing function counts into modules and modules into the crate makes the
//! aggregation invariant (12.7) hold by construction, and counting one
//! Element_Status per element and category makes the count invariant (12.6)
//! hold.

use std::collections::BTreeMap;
use std::fmt;
use verus_cov_model::analysis::AnalysisResult;
use verus_cov_model::diagnostic::Diagnostic;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, category_of};
use verus_cov_model::report::{
    CrateRollup, FunctionRollup, ModuleRollup, RollupCounts, Rollups, StatusCounts, VacuityWarning,
};
use verus_cov_model::source::{FunctionInfo, SourceElement, SourceModel};
use verus_cov_model::span::SpanMark;
use verus_cov_model::status::ElementStatus;

/// What the Rollups are built from. Rollups exist only for a verified run,
/// so the analysis is required.
#[derive(Debug, Clone, Copy)]
pub struct RollupInput<'a> {
    pub crate_name: &'a str,
    /// For the modules (including those with no function) and for each
    /// function's module.
    pub source: &'a SourceModel,
    /// Every function, with its selected span (Requirement 12.10).
    pub functions: &'a [FunctionInfo],
    /// Every Source_Element, with its selected span and Span_Mark.
    pub elements: &'a [SourceElement],
    pub analysis: &'a AnalysisResult,
    pub vacuity_warnings: &'a [VacuityWarning],
    /// Every Diagnostic of the report, counted per kind (Requirement 20.4).
    pub diagnostics: &'a [Diagnostic],
}

/// An input that is not consistent with itself: a producer bug, which the
/// CLI reports as Internal_Error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollupError {
    /// A function referenced by an element, obligation or warning, or listed
    /// in `functions`, that is missing from `functions` or the SourceModel.
    UnknownFunction(FunctionId),
    /// A function whose module is not among the SourceModel's modules.
    UnknownModule {
        function: FunctionId,
        module_path: String,
    },
    /// A Source_Element without an Element_Status for a category
    /// (Requirement 11 gives every element three).
    MissingElementStatus {
        element: ElementId,
        category: ObligationCategory,
    },
}

impl fmt::Display for RollupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RollupError::UnknownFunction(id) => {
                write!(f, "function {} is not in the function list", id.as_str())
            }
            RollupError::UnknownModule {
                function,
                module_path,
            } => write!(
                f,
                "function {} is defined in module {module_path}, which is not in the module list",
                function.as_str()
            ),
            RollupError::MissingElementStatus { element, category } => write!(
                f,
                "Source_Element {} has no Element_Status for category {category:?}",
                element.as_str()
            ),
        }
    }
}

impl std::error::Error for RollupError {}

/// Every Rollup of a verified run (Requirement 12.1): function Rollups sorted
/// by function identifier, module Rollups sorted by module path, and the
/// Target_Crate Rollup.
pub fn build_rollups(input: &RollupInput<'_>) -> Result<Rollups, RollupError> {
    let module_of: BTreeMap<&FunctionId, &str> = input
        .source
        .functions
        .iter()
        .map(|f| (&f.id, f.module_path.as_str()))
        .collect();
    let mut per_module: BTreeMap<&str, Vec<&FunctionId>> = input
        .source
        .modules
        .iter()
        .map(|m| (m.path.as_str(), Vec::new()))
        .collect();
    for f in input.functions {
        let module_path = *module_of
            .get(&f.id)
            .ok_or_else(|| RollupError::UnknownFunction(f.id.clone()))?;
        per_module
            .get_mut(module_path)
            .ok_or_else(|| RollupError::UnknownModule {
                function: f.id.clone(),
                module_path: module_path.to_owned(),
            })?
            .push(&f.id);
    }

    let mut acc = Accumulator {
        per_function: input
            .functions
            .iter()
            .map(|f| (&f.id, RollupCounts::empty()))
            .collect(),
        no_function: RollupCounts::empty(),
    };

    for f in input.functions {
        if f.missing_ensures {
            acc.scope(Some(&f.id))?.missing_ensures_count += 1;
        }
    }

    let statuses: BTreeMap<(&ElementId, ObligationCategory), ElementStatus> = input
        .analysis
        .element_statuses
        .iter()
        .map(|e| ((&e.element, e.category), e.status))
        .collect();
    let mut correction: BTreeMap<ObligationCategory, StatusCounts> = ObligationCategory::ALL
        .into_iter()
        .map(|c| (c, StatusCounts::default()))
        .collect();
    for e in input.elements {
        let counts = acc.scope(e.owning_function.as_ref())?;
        counts.element_count += 1;
        if e.span_mark == SpanMark::Unmapped {
            counts.unmapped_element_count += 1;
        }
        for category in ObligationCategory::ALL {
            let status = *statuses.get(&(&e.id, category)).ok_or_else(|| {
                RollupError::MissingElementStatus {
                    element: e.id.clone(),
                    category,
                }
            })?;
            let cat = counts
                .per_category
                .get_mut(&category)
                .expect("every category present");
            cat.statuses.add(status.kind(), 1);
            if let ElementStatus::Assumed { reason } = status {
                *cat.assumed_reason_counts.entry(reason).or_insert(0) += 1;
            }
            if e.owning_function.is_none() {
                correction
                    .get_mut(&category)
                    .expect("every category present")
                    .add(status.kind(), 1);
            }
        }
    }

    let mut obligation_owner: BTreeMap<&ObligationId, Option<&FunctionId>> = BTreeMap::new();
    for o in &input.analysis.obligations {
        obligation_owner.insert(&o.id, o.owning_function.as_ref());
        let counts = acc.scope(o.owning_function.as_ref())?;
        *counts
            .obligation_kind_counts
            .get_mut(&o.kind)
            .expect("every kind present") += 1;
        *counts
            .per_category
            .get_mut(&category_of(o.kind))
            .expect("every category present")
            .obligation_kind_counts
            .get_mut(&o.kind)
            .expect("the category's kinds present") += 1;
    }

    for w in input.vacuity_warnings {
        let owner = match w {
            VacuityWarning::UnsatisfiablePreconditions { function, .. } => Some(function),
            // The owning function of the obligation; the warning's own field
            // when the obligation is not in the analysis.
            VacuityWarning::BodyIndependentPostcondition {
                obligation,
                function,
                ..
            } => obligation_owner
                .get(obligation)
                .copied()
                .unwrap_or(function.as_ref()),
        };
        *acc.scope(owner)?
            .vacuity_warning_counts
            .get_mut(&w.kind())
            .expect("every kind present") += 1;
    }

    let mut functions: Vec<FunctionRollup> = input
        .functions
        .iter()
        .map(|f| FunctionRollup {
            function: f.id.clone(),
            rust_path: f.rust_path.clone(),
            span: f.span.clone(),
            counts: finalized(acc.per_function[&f.id].clone()),
        })
        .collect();
    functions.sort_by(|a, b| a.function.cmp(&b.function));

    let mut crate_counts = acc.no_function.clone();
    let mut modules = Vec::with_capacity(per_module.len());
    for (module_path, members) in &per_module {
        let mut counts = RollupCounts::empty();
        for f in members {
            merge(&mut counts, &acc.per_function[f]);
        }
        merge(&mut crate_counts, &counts);
        modules.push(ModuleRollup {
            module_path: (*module_path).to_owned(),
            counts: finalized(counts),
        });
    }

    let mut target_crate = CrateRollup::empty(input.crate_name);
    target_crate.counts = finalized(crate_counts);
    target_crate.unknown_function_elements = correction;
    for d in input.diagnostics {
        *target_crate
            .diagnostic_kind_counts
            .get_mut(&d.kind())
            .expect("every kind present") += 1;
    }

    Ok(Rollups {
        functions,
        modules,
        target_crate,
    })
}

struct Accumulator<'a> {
    per_function: BTreeMap<&'a FunctionId, RollupCounts>,
    /// What has no owning function: counted in the Target_Crate only.
    no_function: RollupCounts,
}

impl Accumulator<'_> {
    fn scope(&mut self, owner: Option<&FunctionId>) -> Result<&mut RollupCounts, RollupError> {
        match owner {
            None => Ok(&mut self.no_function),
            Some(f) => self
                .per_function
                .get_mut(f)
                .ok_or_else(|| RollupError::UnknownFunction(f.clone())),
        }
    }
}

/// Add every count of `b` to `a`. Coverage_Ratios are recomputed by
/// [`finalized`].
fn merge(a: &mut RollupCounts, b: &RollupCounts) {
    a.element_count += b.element_count;
    a.missing_ensures_count += b.missing_ensures_count;
    a.unmapped_element_count += b.unmapped_element_count;
    add_maps(&mut a.obligation_kind_counts, &b.obligation_kind_counts);
    add_maps(&mut a.vacuity_warning_counts, &b.vacuity_warning_counts);
    for (category, bc) in &b.per_category {
        let ac = a
            .per_category
            .get_mut(category)
            .expect("every category present");
        ac.statuses.merge(&bc.statuses);
        add_maps(&mut ac.obligation_kind_counts, &bc.obligation_kind_counts);
        add_maps(&mut ac.assumed_reason_counts, &bc.assumed_reason_counts);
    }
}

fn add_maps<K: Ord + Copy>(a: &mut BTreeMap<K, usize>, b: &BTreeMap<K, usize>) {
    for (k, n) in b {
        *a.entry(*k).or_insert(0) += n;
    }
}

/// The counts with each Coverage_Ratio computed from the status counts
/// (Requirements 12.3, 12.4).
fn finalized(mut counts: RollupCounts) -> RollupCounts {
    for c in counts.per_category.values_mut() {
        c.coverage_ratio = c.statuses.coverage_ratio();
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::diagnostic::DiagnosticKind;
    use verus_cov_model::ids::CheckId;
    use verus_cov_model::obligation::{ObligationKind, ProofObligation};
    use verus_cov_model::report::{BodyIndependenceDetail, VacuityKind};
    use verus_cov_model::source::{
        DeclarationForm, ElementKind, FunctionClass, FunctionMode, SourceFunction, SourceModule,
        SpanCandidates, TrustClass,
    };
    use verus_cov_model::span::SourceSpan;
    use verus_cov_model::status::{ElementStatusEntry, StatusKind, StatusReason};

    fn fid(s: &str) -> FunctionId {
        FunctionId::new(s)
    }

    fn eid(s: &str) -> ElementId {
        ElementId::new(s)
    }

    fn source_function(id: &str, module: &str) -> SourceFunction {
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
            span: SpanCandidates::default(),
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

    fn info(id: &str, missing_ensures: bool) -> FunctionInfo {
        FunctionInfo {
            id: fid(id),
            rust_path: format!("crate::{id}"),
            class: FunctionClass::Verified,
            span: SourceSpan::new("src/lib.rs", 1, 1, 2, 2).ok(),
            span_mark: SpanMark::Direct,
            missing_ensures,
            flag_reason: None,
        }
    }

    fn element(id: &str, function: Option<&str>, mark: SpanMark) -> SourceElement {
        SourceElement {
            id: eid(id),
            kind: ElementKind::ExecStatement,
            owning_function: function.map(fid),
            span: None,
            span_mark: mark,
            trust: TrustClass::Checked,
            definition_span: None,
        }
    }

    struct Fixture {
        source: SourceModel,
        functions: Vec<FunctionInfo>,
        elements: Vec<SourceElement>,
        analysis: AnalysisResult,
        warnings: Vec<VacuityWarning>,
        diagnostics: Vec<Diagnostic>,
    }

    impl Fixture {
        fn input(&self) -> RollupInput<'_> {
            RollupInput {
                crate_name: "demo",
                source: &self.source,
                functions: &self.functions,
                elements: &self.elements,
                analysis: &self.analysis,
                vacuity_warnings: &self.warnings,
                diagnostics: &self.diagnostics,
            }
        }
    }

    /// Modules `crate`, `crate::a`, `crate::a::b` (no functions); f1 and f3
    /// in `crate`, f2 in `crate::a`; e4 has no function and is unmapped.
    fn fixture() -> Fixture {
        let module = |p: &str| SourceModule {
            path: p.into(),
            file: None,
        };
        let source = SourceModel {
            modules: vec![module("crate"), module("crate::a"), module("crate::a::b")],
            functions: vec![
                source_function("f1", "crate"),
                source_function("f2", "crate::a"),
                source_function("f3", "crate"),
            ],
            ..Default::default()
        };
        let elements = vec![
            element("e1", Some("f1"), SpanMark::Direct),
            element("e2", Some("f1"), SpanMark::Unmapped),
            element("e3", Some("f2"), SpanMark::MacroInvocationSite),
            element("e4", None, SpanMark::Unmapped),
        ];
        let st = |e: &str, c, s| ElementStatusEntry {
            element: eid(e),
            category: c,
            status: s,
        };
        use ObligationCategory::*;
        let budget = ElementStatus::assumed(StatusReason::BudgetExhausted).unwrap();
        let unused = ElementStatus::Unused { reason: None };
        let element_statuses = vec![
            st("e1", Spec, ElementStatus::Necessary),
            st("e1", Safety, budget),
            st("e1", Unclassified, unused),
            st("e2", Spec, ElementStatus::Redundant),
            st("e2", Safety, budget),
            st("e2", Unclassified, unused),
            st("e3", Spec, ElementStatus::Trusted),
            st("e3", Safety, ElementStatus::Trusted),
            st("e3", Unclassified, ElementStatus::Trusted),
            st("e4", Spec, budget),
            st("e4", Safety, ElementStatus::Necessary),
            st("e4", Unclassified, unused),
        ];
        let obligation = |id: &str, kind, owner: Option<&str>| {
            ProofObligation::new(
                ObligationId::new(id),
                kind,
                owner.map(fid),
                None,
                SpanMark::Unmapped,
            )
        };
        let analysis = AnalysisResult {
            obligations: vec![
                obligation("o1", ObligationKind::Postcondition, Some("f1")),
                obligation("o2", ObligationKind::Bounds, Some("f1")),
                obligation("o3", ObligationKind::Postcondition, Some("f2")),
                obligation("o4", ObligationKind::Unclassified, None),
            ],
            element_statuses,
            ..Default::default()
        };
        let warnings = vec![
            VacuityWarning::UnsatisfiablePreconditions {
                function: fid("f2"),
                requires_spans: vec![],
                check: CheckId::new("c1"),
            },
            // The warning's function field is wrong on purpose: the
            // obligation's owner (f1) wins.
            VacuityWarning::BodyIndependentPostcondition {
                obligation: ObligationId::new("o1"),
                function: Some(fid("f2")),
                goal_span: None,
                detail: BodyIndependenceDetail::PreludeOnly,
                requires_clauses: vec![],
                check: CheckId::new("c2"),
            },
        ];
        let diagnostics = vec![
            Diagnostic::new(DiagnosticKind::UnmappedElement, "e2", None).unwrap(),
            Diagnostic::new(DiagnosticKind::UnmappedElement, "e4", None).unwrap(),
            Diagnostic::new(DiagnosticKind::SpecAlias, "f3", None).unwrap(),
        ];
        Fixture {
            source,
            functions: vec![info("f3", false), info("f1", true), info("f2", false)],
            elements,
            analysis,
            warnings,
            diagnostics,
        }
    }

    fn all_counts(r: &Rollups) -> Vec<&RollupCounts> {
        r.functions
            .iter()
            .map(|f| &f.counts)
            .chain(r.modules.iter().map(|m| &m.counts))
            .chain([&r.target_crate.counts])
            .collect()
    }

    #[test]
    fn one_rollup_per_function_and_module_sorted() {
        let r = build_rollups(&fixture().input()).unwrap();
        let ids: Vec<&str> = r.functions.iter().map(|f| f.function.as_str()).collect();
        assert_eq!(ids, ["f1", "f2", "f3"]);
        let paths: Vec<&str> = r.modules.iter().map(|m| m.module_path.as_str()).collect();
        assert_eq!(paths, ["crate", "crate::a", "crate::a::b"]);
        assert_eq!(r.target_crate.crate_name, "demo");
        assert_eq!(r.functions[0].rust_path, "crate::f1");
        assert!(r.functions[0].span.is_some());
        // The module with no functions has all-zero counts and every key.
        let empty = &r.modules[2].counts;
        assert_eq!(*empty, RollupCounts::empty());
        // f3 has no elements and no obligations.
        assert_eq!(r.functions[2].counts.element_count, 0);
    }

    #[test]
    fn count_invariant_holds_for_every_rollup_and_category() {
        let r = build_rollups(&fixture().input()).unwrap();
        for counts in all_counts(&r) {
            assert_eq!(counts.per_category.len(), 3);
            for c in counts.per_category.values() {
                assert_eq!(c.statuses.total(), counts.element_count);
            }
        }
    }

    #[test]
    fn aggregation_invariant_with_the_unknown_function_correction() {
        let r = build_rollups(&fixture().input()).unwrap();
        for category in ObligationCategory::ALL {
            for kind in StatusKind::ALL {
                let modules: usize = r
                    .modules
                    .iter()
                    .map(|m| m.counts.per_category[&category].statuses.get(kind))
                    .sum();
                let correction = r.target_crate.unknown_function_elements[&category].get(kind);
                let crate_count = r.target_crate.counts.per_category[&category]
                    .statuses
                    .get(kind);
                assert_eq!(crate_count, modules + correction, "{category:?} {kind:?}");
            }
        }
        // e4 is the only element without a function.
        let spec = &r.target_crate.unknown_function_elements[&ObligationCategory::Spec];
        assert_eq!(spec.total(), 1);
        assert_eq!(spec.assumed_necessary, 1);
        assert_eq!(r.target_crate.counts.element_count, 4);
    }

    #[test]
    fn element_scopes_and_unmapped_counts() {
        let r = build_rollups(&fixture().input()).unwrap();
        let f1 = &r.functions[0].counts;
        assert_eq!(f1.element_count, 2);
        assert_eq!(f1.unmapped_element_count, 1);
        // e3 is macro_invocation_site, which does not count as unmapped.
        assert_eq!(r.functions[1].counts.unmapped_element_count, 0);
        assert_eq!(r.modules[0].counts.element_count, 2);
        assert_eq!(r.modules[1].counts.element_count, 1);
        assert_eq!(r.target_crate.counts.unmapped_element_count, 2);
        assert_eq!(f1.missing_ensures_count, 1);
        assert_eq!(r.modules[0].counts.missing_ensures_count, 1);
        assert_eq!(r.target_crate.counts.missing_ensures_count, 1);
    }

    #[test]
    fn ratios_and_reason_counts() {
        let r = build_rollups(&fixture().input()).unwrap();
        let f1 = &r.functions[0].counts.per_category;
        // Spec: e1 necessary, e2 redundant.
        assert_eq!(f1[&ObligationCategory::Spec].coverage_ratio, Some(0.5));
        // Safety: two budget_exhausted.
        assert_eq!(f1[&ObligationCategory::Safety].coverage_ratio, Some(1.0));
        assert_eq!(
            f1[&ObligationCategory::Safety].assumed_reason_counts,
            [(StatusReason::BudgetExhausted, 2)].into_iter().collect()
        );
        assert!(
            f1[&ObligationCategory::Spec]
                .assumed_reason_counts
                .is_empty()
        );
        // f2's only element is Trusted: the denominator is 0, so null.
        let f2 = &r.functions[1].counts.per_category;
        for c in ObligationCategory::ALL {
            assert_eq!(f2[&c].coverage_ratio, None);
        }
        // The crate's Spec: e1 necessary, e2 redundant, e4 assumed.
        assert_eq!(
            r.target_crate.counts.per_category[&ObligationCategory::Spec].coverage_ratio,
            Some(2.0 / 3.0)
        );
    }

    #[test]
    fn obligation_and_vacuity_counts() {
        let r = build_rollups(&fixture().input()).unwrap();
        let f1 = &r.functions[0].counts;
        assert_eq!(f1.obligation_kind_counts[&ObligationKind::Postcondition], 1);
        assert_eq!(f1.obligation_kind_counts[&ObligationKind::Bounds], 1);
        assert_eq!(f1.obligation_kind_counts.len(), 9);
        assert_eq!(
            f1.per_category[&ObligationCategory::Safety].obligation_kind_counts
                [&ObligationKind::Bounds],
            1
        );
        let c = &r.target_crate.counts;
        assert_eq!(c.obligation_kind_counts[&ObligationKind::Postcondition], 2);
        assert_eq!(c.obligation_kind_counts[&ObligationKind::Unclassified], 1);
        assert_eq!(
            c.per_category[&ObligationCategory::Unclassified].obligation_kind_counts
                [&ObligationKind::Unclassified],
            1
        );
        // Category partition: per-category kind counts sum to the total.
        for counts in all_counts(&r) {
            let total: usize = counts.obligation_kind_counts.values().sum();
            let by_category: usize = counts
                .per_category
                .values()
                .flat_map(|c| c.obligation_kind_counts.values())
                .sum();
            assert_eq!(total, by_category);
        }
        assert_eq!(
            f1.vacuity_warning_counts[&VacuityKind::BodyIndependentPostcondition],
            1
        );
        let f2 = &r.functions[1].counts;
        assert_eq!(
            f2.vacuity_warning_counts[&VacuityKind::UnsatisfiablePreconditions],
            1
        );
        assert_eq!(
            f2.vacuity_warning_counts[&VacuityKind::BodyIndependentPostcondition],
            0
        );
        assert_eq!(c.vacuity_warning_counts.values().sum::<usize>(), 2);
    }

    #[test]
    fn diagnostic_kind_counts_cover_every_kind_and_sum() {
        let r = build_rollups(&fixture().input()).unwrap();
        let counts = &r.target_crate.diagnostic_kind_counts;
        assert_eq!(counts.len(), DiagnosticKind::ALL.len());
        assert_eq!(counts[&DiagnosticKind::UnmappedElement], 2);
        assert_eq!(counts[&DiagnosticKind::SpecAlias], 1);
        assert_eq!(counts[&DiagnosticKind::DiscardedSpan], 0);
        assert_eq!(counts.values().sum::<usize>(), 3);
    }

    #[test]
    fn inconsistent_inputs_are_errors() {
        let mut f = fixture();
        f.analysis.element_statuses.pop();
        assert_eq!(
            build_rollups(&f.input()),
            Err(RollupError::MissingElementStatus {
                element: eid("e4"),
                category: ObligationCategory::Unclassified,
            })
        );

        let mut f = fixture();
        f.elements
            .push(element("e9", Some("ghost"), SpanMark::Direct));
        assert_eq!(
            build_rollups(&f.input()),
            Err(RollupError::UnknownFunction(fid("ghost")))
        );

        let mut f = fixture();
        f.source.modules.remove(1);
        assert!(matches!(
            build_rollups(&f.input()),
            Err(RollupError::UnknownModule { .. })
        ));

        let mut f = fixture();
        f.functions.push(info("f9", false));
        assert_eq!(
            build_rollups(&f.input()),
            Err(RollupError::UnknownFunction(fid("f9")))
        );
    }
}
