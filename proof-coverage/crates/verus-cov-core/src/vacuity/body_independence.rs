//! The body-independence check (task 11.1; Requirements 15.1 to 15.8).
//!
//! A postcondition whose Final_Core holds no Label but those of the owning
//! function's requires clauses is proved without any part of the function
//! body: the ensures clause says nothing about what the code does. The check
//! is a pure function of the Final_Core and the Obligation_Query's
//! labelability; it runs no solver Check and changes no status.
//!
//! A function that Verus checks in bit-vector mode is exempt (Requirement
//! 15.8): Verus proves its ensures clauses from its requires clauses alone
//! and never uses its body, so the warning would hold of every such
//! function and say nothing. So is a const: its value is its definition,
//! which is Prelude (Requirement 5.10), so it has no body elements.

use crate::driver_api::HypothesisMap;
use std::collections::BTreeSet;
use std::fmt;
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationKind, ProofObligation};
use verus_cov_model::report::{BodyIndependenceDetail, RequiresClauseRef, VacuityWarning};
use verus_cov_model::source::{
    DeclarationForm, ElementKind, SourceFunction, SourceModel, TraitDeclaration,
};
use verus_cov_model::span::SourceSpan;

/// What the check needs besides the obligations. Spans are passed in already
/// selected (Requirement 17), because span selection lives in the report
/// crate.
pub struct BodyIndependenceInput<'a> {
    pub source: &'a SourceModel,
    /// The selected Source_Span of a Source_Element (null when unmapped).
    pub element_span: &'a dyn Fn(&ElementId) -> Option<SourceSpan>,
}

/// One Proof_Obligation, with its query's labelability and the Check behind
/// its Final_Core. Obligations of a kind other than postcondition are
/// ignored.
pub struct Postcondition<'a> {
    pub obligation: &'a ProofObligation,
    /// The attribution of the Obligation_Query's Hypotheses: its unlabelable
    /// Source_Elements and its Unattributed_Hypothesis count.
    pub hypotheses: &'a HypothesisMap,
    /// The Confirmation_Check or Shrink_Check that returned unsat with
    /// exactly the Final_Core enabled (`ShrinkOutcome::final_core_check`).
    /// Required when the Final_Core is defined.
    pub final_core_check: Option<&'a CheckId>,
}

/// Everything the check produces.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BodyIndependenceOutcome {
    /// The body_independent_postcondition warnings, sorted by obligation.
    pub warnings: Vec<VacuityWarning>,
    /// body_independence_check_not_possible Diagnostics (Requirements 15.5,
    /// 15.6), sorted.
    pub diagnostics: Vec<Diagnostic>,
}

/// A violated invariant of the input: an internal error (Requirement 1.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyIndependenceError {
    /// The Final_Core is defined, but no Check that returned unsat with
    /// exactly the Final_Core enabled was given (Requirement 15.4).
    MissingFinalCoreCheck { obligation: ObligationId },
}

impl fmt::Display for BodyIndependenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BodyIndependenceError::MissingFinalCoreCheck { obligation } => write!(
                f,
                "internal error: {} has a Final_Core but no Check that returned unsat \
                 with exactly that Final_Core enabled",
                obligation.as_str()
            ),
        }
    }
}

impl std::error::Error for BodyIndependenceError {}

/// Inspect every postcondition obligation's Final_Core (Requirements 15.1 to
/// 15.8). Each postcondition gets at most one warning or one Diagnostic:
///
/// - owned by a function checked in bit-vector mode: nothing (15.8);
/// - no Final_Core: a Diagnostic (15.6);
/// - an Unattributed_Hypothesis, or an unlabelable Source_Element other than
///   an owner requires clause, in the query: a Diagnostic (15.5), whatever
///   the Final_Core holds;
/// - otherwise, a Final_Core of owner requires-clause Labels only: a warning
///   (15.1), prelude_only or requires_only (15.2, 15.3);
/// - otherwise nothing.
pub fn check_body_independence(
    input: &BodyIndependenceInput<'_>,
    postconditions: &[Postcondition<'_>],
) -> Result<BodyIndependenceOutcome, BodyIndependenceError> {
    let mut out = BodyIndependenceOutcome::default();
    for p in postconditions {
        let ob = p.obligation;
        if ob.kind != ObligationKind::Postcondition {
            continue;
        }
        // Requirement 15.8: the body of a bit-vector function is not used,
        // and the value of a const is its definition, which is Prelude
        // (Requirement 5.10): neither has body elements to find in a core.
        if ob
            .owning_function
            .as_ref()
            .and_then(|f| input.source.function(f))
            .is_some_and(|f| f.bit_vector || f.form == DeclarationForm::ConstItem)
        {
            continue;
        }
        let not_possible = |reason: String| {
            Diagnostic::new(
                DiagnosticKind::BodyIndependenceCheckNotPossible,
                format!(
                    "the body-independence check of {} was not possible: {reason}",
                    ob.id.as_str()
                ),
                ob.goal_span.clone(),
            )
            .expect("non-empty message")
        };
        let Some(core) = &ob.final_core else {
            // Requirement 15.6.
            out.diagnostics
                .push(not_possible("the Final_Core is undefined".into()));
            continue;
        };
        let check =
            p.final_core_check
                .ok_or_else(|| BodyIndependenceError::MissingFinalCoreCheck {
                    obligation: ob.id.clone(),
                })?;
        let owner_requires = owner_requires(input.source, ob.owning_function.as_ref());
        let unattributed = p.hypotheses.unattributed_hypotheses;
        let blocking: Vec<&ElementId> = p
            .hypotheses
            .unlabelable
            .keys()
            .filter(|e| !owner_requires.contains(e))
            .collect();
        if unattributed > 0 || !blocking.is_empty() {
            // Requirement 15.5.
            out.diagnostics
                .push(not_possible(blocker_reason(unattributed, &blocking)));
            continue;
        }
        if !core.iter().all(|e| owner_requires.contains(e)) {
            continue;
        }
        // Requirement 15.4: the requires clauses in the Final_Core and those
        // unlabelable in the query.
        let named: BTreeSet<&ElementId> = core
            .iter()
            .chain(
                p.hypotheses
                    .unlabelable
                    .keys()
                    .filter(|e| owner_requires.contains(e)),
            )
            .collect();
        let detail = if named.is_empty() {
            BodyIndependenceDetail::PreludeOnly
        } else {
            BodyIndependenceDetail::RequiresOnly
        };
        out.warnings
            .push(VacuityWarning::BodyIndependentPostcondition {
                obligation: ob.id.clone(),
                function: ob.owning_function.clone(),
                goal_span: ob.goal_span.clone(),
                detail,
                requires_clauses: named
                    .into_iter()
                    .map(|e| RequiresClauseRef {
                        element: e.clone(),
                        span: (input.element_span)(e),
                    })
                    .collect(),
                check: check.clone(),
            });
    }
    out.warnings
        .sort_by(|a, b| obligation_of(a).cmp(&obligation_of(b)));
    out.diagnostics.sort();
    Ok(out)
}

/// The requires clauses of the owning function (Requirement 15.7): those
/// written in its declaration, not a closure's or an assert-by proof's in
/// its body, and those of the trait method declaration it implements when
/// that declaration is in the Target_Crate. Requires clauses inherited from
/// a declaration outside the Target_Crate are not Source_Elements, so they
/// can be neither a Final_Core member nor unlabelable. Empty when the owner
/// is unknown.
fn owner_requires<'m>(
    source: &'m SourceModel,
    owner: Option<&FunctionId>,
) -> BTreeSet<&'m ElementId> {
    let Some(f) = owner.and_then(|id| source.function(id)) else {
        return BTreeSet::new();
    };
    let mut out: BTreeSet<&ElementId> = requires_elements(source, f).collect();
    if let Some(link) = &f.implements
        && let TraitDeclaration::InTargetCrate { function } = &link.declaration
        && let Some(decl) = source.function(function)
    {
        out.extend(requires_elements(source, decl));
    }
    out
}

fn requires_elements<'m>(
    source: &'m SourceModel,
    f: &'m SourceFunction,
) -> impl Iterator<Item = &'m ElementId> {
    f.elements.iter().filter(move |e| {
        source
            .element(e)
            .is_some_and(|el| el.kind == ElementKind::RequiresClause && !el.in_body)
    })
}

/// The Requirement 15.5 cause: the Unattributed_Hypotheses, the unlabelable
/// Source_Elements (by identifier, in order), or both.
fn blocker_reason(unattributed: usize, blocking: &[&ElementId]) -> String {
    let mut causes = Vec::new();
    if unattributed > 0 {
        let noun = if unattributed == 1 {
            "Unattributed_Hypothesis"
        } else {
            "Unattributed_Hypotheses"
        };
        causes.push(format!("{unattributed} {noun}"));
    }
    if !blocking.is_empty() {
        let ids: Vec<&str> = blocking.iter().map(|e| e.as_str()).collect();
        causes.push(format!(
            "unlabelable Source_Elements other than a requires clause of the owning function ({})",
            ids.join(", ")
        ));
    }
    format!("the Obligation_Query contains {}", causes.join(" and "))
}

fn obligation_of(w: &VacuityWarning) -> Option<&ObligationId> {
    match w {
        VacuityWarning::BodyIndependentPostcondition { obligation, .. } => Some(obligation),
        VacuityWarning::UnsatisfiablePreconditions { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use verus_cov_model::source::{
        DeclarationForm, FunctionMode, SourceModelElement, SpanCandidates, TraitLink,
    };
    use verus_cov_model::span::SpanMark;

    fn fid(s: &str) -> FunctionId {
        FunctionId::new(s)
    }

    fn eid(s: &str) -> ElementId {
        ElementId::new(s)
    }

    fn cid(s: &str) -> CheckId {
        CheckId::new(s)
    }

    fn span(line: u32) -> SourceSpan {
        SourceSpan::new("src/lib.rs", line, 1, line, 9).unwrap()
    }

    fn function(id: &str, elements: &[&str]) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: fid(id),
            rust_path: format!("crate::{id}"),
            module_path: "crate".into(),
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
            elements: elements.iter().map(|e| eid(e)).collect(),
            assume_sites: vec![],
            uninspected: vec![],
        }
    }

    fn element(id: &str, kind: ElementKind, f: &str) -> SourceModelElement {
        SourceModelElement {
            id: eid(id),
            kind,
            function: Some(fid(f)),
            span: SpanCandidates::default(),
            in_body: false,
        }
    }

    /// Functions:
    /// - `f`: requires `r1`, `r2`; ensures `e1`; body statement `s1`; a
    ///   closure's requires clause `cr` (in the body).
    /// - `g`: no requires of its own; implements `t_m`, declared in the crate
    ///   with requires `tr`; body statement `gs`.
    /// - `h`: implements a trait outside the crate; body statement `hs`.
    /// - `bv`: checked in bit-vector mode; requires `br`, ensures `be`.
    fn model() -> SourceModel {
        let mut g = function("g", &["gs"]);
        g.implements = Some(TraitLink {
            trait_path: "T".into(),
            method: "m".into(),
            declaration: TraitDeclaration::InTargetCrate {
                function: fid("t_m"),
            },
        });
        let mut h = function("h", &["hs"]);
        h.implements = Some(TraitLink {
            trait_path: "core::ops::Add".into(),
            method: "add".into(),
            declaration: TraitDeclaration::OutsideTargetCrate,
        });
        let mut t_m = function("t_m", &["tr"]);
        t_m.has_body = false;
        t_m.is_trait_method_declaration = true;
        let mut bv = function("bv", &["br", "be"]);
        bv.bit_vector = true;
        let mut k = function("k", &["ke"]);
        k.form = DeclarationForm::ConstItem;
        let mut m = SourceModel {
            functions: vec![
                function("f", &["r1", "r2", "e1", "s1", "cr"]),
                g,
                h,
                t_m,
                bv,
                k,
            ],
            elements: vec![
                element("r2", ElementKind::RequiresClause, "f"),
                element("r1", ElementKind::RequiresClause, "f"),
                element("e1", ElementKind::EnsuresClause, "f"),
                element("s1", ElementKind::ExecStatement, "f"),
                SourceModelElement {
                    in_body: true,
                    ..element("cr", ElementKind::RequiresClause, "f")
                },
                element("gs", ElementKind::ExecStatement, "g"),
                element("hs", ElementKind::ExecStatement, "h"),
                element("tr", ElementKind::RequiresClause, "t_m"),
                element("br", ElementKind::RequiresClause, "bv"),
                element("be", ElementKind::EnsuresClause, "bv"),
                element("ke", ElementKind::EnsuresClause, "k"),
            ],
            ..Default::default()
        };
        m.normalize();
        m
    }

    /// Spans: `r1` on line 1, `r2` on line 2, `tr` unmapped, others line 9.
    fn element_span(e: &ElementId) -> Option<SourceSpan> {
        match e.as_str() {
            "r1" => Some(span(1)),
            "r2" => Some(span(2)),
            "tr" => None,
            _ => Some(span(9)),
        }
    }

    fn obligation(
        id: &str,
        kind: ObligationKind,
        owner: Option<&str>,
        core: Option<&[&str]>,
    ) -> ProofObligation {
        let mut ob = ProofObligation::new(
            ObligationId::new(id),
            kind,
            owner.map(fid),
            Some(span(5)),
            SpanMark::Direct,
        );
        ob.final_core = core.map(|c| c.iter().map(|e| eid(e)).collect());
        ob
    }

    fn hyps(unlabelable: &[&str], unattributed: usize) -> HypothesisMap {
        HypothesisMap {
            labels: BTreeMap::new(),
            unlabelable: unlabelable
                .iter()
                .map(|e| (eid(e), "construct".to_string()))
                .collect(),
            unattributed_hypotheses: unattributed,
        }
    }

    struct Case {
        ob: ProofObligation,
        hyps: HypothesisMap,
        check: Option<CheckId>,
    }

    fn case(owner: Option<&str>, core: Option<&[&str]>, unlabelable: &[&str], un: usize) -> Case {
        Case {
            ob: obligation("o1", ObligationKind::Postcondition, owner, core),
            hyps: hyps(unlabelable, un),
            check: core.map(|_| cid("o1.shrink.3")),
        }
    }

    fn run_cases(cases: &[Case]) -> Result<BodyIndependenceOutcome, BodyIndependenceError> {
        let source = model();
        let input = BodyIndependenceInput {
            source: &source,
            element_span: &element_span,
        };
        let ps: Vec<Postcondition<'_>> = cases
            .iter()
            .map(|c| Postcondition {
                obligation: &c.ob,
                hypotheses: &c.hyps,
                final_core_check: c.check.as_ref(),
            })
            .collect();
        check_body_independence(&input, &ps)
    }

    fn run(c: Case) -> BodyIndependenceOutcome {
        run_cases(&[c]).expect("no internal error")
    }

    fn warning(
        owner: Option<&str>,
        detail: BodyIndependenceDetail,
        clauses: &[(&str, Option<SourceSpan>)],
    ) -> VacuityWarning {
        VacuityWarning::BodyIndependentPostcondition {
            obligation: ObligationId::new("o1"),
            function: owner.map(fid),
            goal_span: Some(span(5)),
            detail,
            requires_clauses: clauses
                .iter()
                .map(|(e, s)| RequiresClauseRef {
                    element: eid(e),
                    span: s.clone(),
                })
                .collect(),
            check: cid("o1.shrink.3"),
        }
    }

    fn only_diagnostic(out: &BodyIndependenceOutcome) -> &Diagnostic {
        assert!(out.warnings.is_empty(), "{out:?}");
        assert_eq!(out.diagnostics.len(), 1, "{out:?}");
        let d = &out.diagnostics[0];
        assert_eq!(d.kind(), DiagnosticKind::BodyIndependenceCheckNotPossible);
        assert_eq!(d.span(), Some(&span(5)), "the Goal_Element's span");
        assert!(d.message().contains("o1"), "{}", d.message());
        d
    }

    #[test]
    fn other_kinds_are_ignored() {
        for kind in ObligationKind::ALL {
            if kind == ObligationKind::Postcondition {
                continue;
            }
            // Would warn, or record a Diagnostic, if it were a postcondition.
            for core in [Some(&[][..]), None] {
                let out = run(Case {
                    ob: obligation("o1", kind, Some("f"), core),
                    hyps: hyps(&["s1"], 1),
                    check: None,
                });
                assert_eq!(out, BodyIndependenceOutcome::default(), "{kind:?}");
            }
        }
    }

    #[test]
    fn empty_core_is_prelude_only() {
        let out = run(case(Some("f"), Some(&[]), &[], 0));
        assert_eq!(
            out.warnings,
            [warning(Some("f"), BodyIndependenceDetail::PreludeOnly, &[])]
        );
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn core_of_written_requires_is_requires_only_sorted_by_element() {
        let out = run(case(Some("f"), Some(&["r2", "r1"]), &[], 0));
        assert_eq!(
            out.warnings,
            [warning(
                Some("f"),
                BodyIndependenceDetail::RequiresOnly,
                &[("r1", Some(span(1))), ("r2", Some(span(2)))]
            )]
        );
        assert!(out.diagnostics.is_empty());
    }

    #[test]
    fn unlabelable_owner_requires_makes_an_empty_core_requires_only() {
        // 15.3: an unlabelable owner requires clause is named and does not
        // block the check.
        let out = run(case(Some("f"), Some(&[]), &["r2"], 0));
        assert_eq!(
            out.warnings,
            [warning(
                Some("f"),
                BodyIndependenceDetail::RequiresOnly,
                &[("r2", Some(span(2)))]
            )]
        );
        // With one in the core too, both are named.
        let out = run(case(Some("f"), Some(&["r1"]), &["r2"], 0));
        assert_eq!(
            out.warnings,
            [warning(
                Some("f"),
                BodyIndependenceDetail::RequiresOnly,
                &[("r1", Some(span(1))), ("r2", Some(span(2)))]
            )]
        );
    }

    #[test]
    fn inherited_in_crate_requires_counts_as_the_owners() {
        let out = run(case(Some("g"), Some(&["tr"]), &[], 0));
        assert_eq!(
            out.warnings,
            [warning(
                Some("g"),
                BodyIndependenceDetail::RequiresOnly,
                &[("tr", None)]
            )]
        );
        // Unlabelable, it does not block either.
        let out = run(case(Some("g"), Some(&[]), &["tr"], 0));
        assert_eq!(
            out.warnings,
            [warning(
                Some("g"),
                BodyIndependenceDetail::RequiresOnly,
                &[("tr", None)]
            )]
        );
    }

    #[test]
    fn another_functions_requires_is_another_label() {
        // `tr` belongs to `g` through its trait, not to `f`.
        let out = run(case(Some("f"), Some(&["r1", "tr"]), &[], 0));
        assert_eq!(out, BodyIndependenceOutcome::default());
        // And unlabelable in `f`'s query, it blocks the check.
        let out = run(case(Some("f"), Some(&[]), &["tr"], 0));
        assert!(only_diagnostic(&out).message().contains("tr"));
    }

    #[test]
    fn a_closures_requires_clause_is_not_the_owners() {
        let out = run(case(Some("f"), Some(&["cr"]), &[], 0));
        assert_eq!(out, BodyIndependenceOutcome::default());
        let out = run(case(Some("f"), Some(&[]), &["cr"], 0));
        assert!(only_diagnostic(&out).message().contains("cr"));
    }

    #[test]
    fn core_with_a_body_label_gives_nothing() {
        for core in [&["s1"][..], &["r1", "s1"], &["e1"]] {
            let out = run(case(Some("f"), Some(core), &[], 0));
            assert_eq!(out, BodyIndependenceOutcome::default(), "{core:?}");
        }
    }

    #[test]
    fn outside_crate_trait_owner_warns_only_on_an_empty_core() {
        // Its inherited requires clauses are not Source_Elements.
        let out = run(case(Some("h"), Some(&[]), &[], 0));
        assert_eq!(
            out.warnings,
            [warning(Some("h"), BodyIndependenceDetail::PreludeOnly, &[])]
        );
        let out = run(case(Some("h"), Some(&["hs"]), &[], 0));
        assert_eq!(out, BodyIndependenceOutcome::default());
    }

    #[test]
    fn unknown_owner_has_no_requires_clauses() {
        let out = run(case(None, Some(&[]), &[], 0));
        assert_eq!(
            out.warnings,
            [warning(None, BodyIndependenceDetail::PreludeOnly, &[])]
        );
        // Every Label is "other", so `r1` gives nothing.
        let out = run(case(None, Some(&["r1"]), &[], 0));
        assert_eq!(out, BodyIndependenceOutcome::default());
        // An owner missing from the model is treated the same way.
        let out = run(case(Some("nowhere"), Some(&["r1"]), &[], 0));
        assert_eq!(out, BodyIndependenceOutcome::default());
        let out = run(case(None, Some(&[]), &["r1"], 0));
        assert!(only_diagnostic(&out).message().contains("r1"));
    }

    #[test]
    fn undefined_core_is_a_diagnostic() {
        let out = run(case(Some("f"), None, &[], 0));
        let d = only_diagnostic(&out);
        assert!(
            d.message().contains("Final_Core is undefined"),
            "{}",
            d.message()
        );
        // Even with blockers present: 15.6, not 15.5.
        let out = run(case(Some("f"), None, &["s1"], 2));
        let d = only_diagnostic(&out);
        assert!(
            d.message().contains("Final_Core is undefined"),
            "{}",
            d.message()
        );
        assert!(!d.message().contains("s1"), "{}", d.message());
    }

    #[test]
    fn unattributed_hypothesis_blocks() {
        let out = run(case(Some("f"), Some(&[]), &[], 1));
        let d = only_diagnostic(&out);
        assert!(
            d.message().contains("1 Unattributed_Hypothesis"),
            "{}",
            d.message()
        );
        assert!(!d.message().contains("unlabelable"), "{}", d.message());
        let out = run(case(Some("f"), Some(&["r1"]), &[], 3));
        let d = only_diagnostic(&out);
        assert!(
            d.message().contains("3 Unattributed_Hypotheses"),
            "{}",
            d.message()
        );
    }

    #[test]
    fn unlabelable_non_requires_blocks_and_is_named() {
        let out = run(case(Some("f"), Some(&["r1"]), &["s1", "e1", "r2"], 0));
        let d = only_diagnostic(&out);
        // Each blocking element, in identifier order; the owner's requires
        // clause is not a cause.
        assert!(d.message().ends_with("(e1, s1)"), "{}", d.message());
        assert!(!d.message().contains("Unattributed"), "{}", d.message());
    }

    #[test]
    fn both_blockers_are_named() {
        let out = run(case(Some("f"), Some(&[]), &["s1"], 2));
        let d = only_diagnostic(&out);
        assert!(
            d.message()
                .contains("2 Unattributed_Hypotheses and unlabelable")
        );
        assert!(d.message().ends_with("(s1)"), "{}", d.message());
    }

    #[test]
    fn blockers_give_a_diagnostic_even_when_the_core_holds_body_labels() {
        // 15.5 applies to every postcondition with a defined Final_Core.
        let out = run(case(Some("f"), Some(&["s1"]), &[], 1));
        only_diagnostic(&out);
    }

    #[test]
    fn defined_core_without_its_check_is_an_internal_error() {
        let mut c = case(Some("f"), Some(&[]), &[], 0);
        c.check = None;
        let err = run_cases(&[c]).unwrap_err();
        assert_eq!(
            err,
            BodyIndependenceError::MissingFinalCoreCheck {
                obligation: ObligationId::new("o1")
            }
        );
        assert!(err.to_string().starts_with("internal error"));
        // An undefined Final_Core needs none.
        assert!(run_cases(&[case(Some("f"), None, &[], 0)]).is_ok());
    }

    #[test]
    fn outputs_are_sorted() {
        let mk = |id: &str, core: Option<&[&str]>, line: u32| {
            let mut ob = obligation(id, ObligationKind::Postcondition, Some("f"), core);
            ob.goal_span = Some(span(line));
            Case {
                ob,
                hyps: hyps(&[], 0),
                check: core.map(|_| cid(&format!("{id}.confirm"))),
            }
        };
        let out = run_cases(&[
            mk("o3", Some(&[]), 1),
            mk("o9", None, 7),
            mk("o1", Some(&["r1"]), 2),
            mk("o2", None, 3),
            mk("o0", Some(&["s1"]), 4),
        ])
        .unwrap();
        let obs: Vec<&str> = out
            .warnings
            .iter()
            .map(|w| obligation_of(w).unwrap().as_str())
            .collect();
        assert_eq!(obs, ["o1", "o3"]);
        let lines: Vec<u32> = out
            .diagnostics
            .iter()
            .map(|d| d.span().unwrap().start_line())
            .collect();
        assert_eq!(lines, [3, 7]);
        // The check of each warning is its own obligation's.
        let VacuityWarning::BodyIndependentPostcondition { check, .. } = &out.warnings[0] else {
            unreachable!()
        };
        assert_eq!(check, &cid("o1.confirm"));
    }

    /// Requirement 15.8: a postcondition of a function checked in bit-vector
    /// mode gets neither a warning nor a Diagnostic, whether its Final_Core
    /// holds only its requires clause, is empty, or is undefined, and
    /// whatever its query's attribution. The same Final_Core in an ordinary
    /// function still gives the warning.
    #[test]
    fn bit_vector_functions_are_exempt() {
        for (core, unlabelable, unattributed) in [
            (Some(&["br"][..]), &[][..], 0),
            (Some(&[][..]), &[][..], 0),
            (None, &[][..], 0),
            (Some(&["br"][..]), &["be"][..], 2),
        ] {
            let out = run(case(Some("bv"), core, unlabelable, unattributed));
            assert_eq!(out, BodyIndependenceOutcome::default(), "{core:?}");
        }
        let out = run(case(Some("f"), Some(&["r1"]), &[], 0));
        assert_eq!(out.warnings.len(), 1);
    }

    /// A const's ensures clause is exempt: its value is its definition,
    /// which is Prelude, so its Final_Core never holds a body element.
    #[test]
    fn consts_are_exempt() {
        for core in [Some(&[][..]), None] {
            let out = run(case(Some("k"), core, &[], 0));
            assert_eq!(out, BodyIndependenceOutcome::default(), "{core:?}");
        }
    }
}
