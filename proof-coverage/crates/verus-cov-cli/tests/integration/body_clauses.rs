//! `tests/fixtures/body_clauses` (Requirements 5.1, 5.2, 5.10, 21.1): the
//! requires clauses of a closure and of assert-by proofs that Verus checks in
//! a query of their own (`nonlinear_arith`, `bit_vector`) are Source_Elements
//! of their own, and the hypotheses those clauses produce are attributed to
//! them, not to the enclosing statement.
//!
//! Before this was so, such a requires clause had no Label in any query: it
//! was reported Unused with reason no_hypothesis_occurrence although the
//! proof needs it, the nonlinear query's hypothesis was credited to the
//! assert statement (which so covered its own goal), and the bit-vector
//! query's hypothesis was unattributed.
//!
//! Clauses are found by the marker comment on their source line.

use crate::dead_assert::{
    SPAN_FILE, check, element_on_line, element_status, marker_line, obligation, run, statuses_of,
};
use crate::harness::{Fixture, require_tools};
use verus_cov_model::check::{CheckKind, CheckResult};
use verus_cov_model::ids::ElementId;
use verus_cov_model::obligation::{ObligationCategory, ObligationKind};
use verus_cov_model::report::{CoverageReport, VacuityWarning};
use verus_cov_model::source::ElementKind;
use verus_cov_model::status::{ElementStatus, ObligationStatus};

/// The obligation kinds for which `e` is Necessary, each backed by a
/// Shrink_Check of that obligation that disabled its Label and did not prove
/// the goal (8.7, 10.8).
fn necessary_for(report: &CoverageReport, e: &ElementId) -> Vec<ObligationKind> {
    let mut kinds = Vec::new();
    for s in statuses_of(report, e) {
        if s.status != ObligationStatus::Necessary {
            continue;
        }
        let c = check(report, s);
        assert_eq!(c.kind, CheckKind::Shrink, "{s:?}");
        assert_eq!(c.obligation.as_ref(), Some(&s.obligation), "{s:?}");
        assert!(
            matches!(c.result, CheckResult::Sat | CheckResult::Incomplete),
            "a Necessary status backed by a {:?} Check: {s:?}",
            c.result
        );
        assert!(!c.enabled_labels.contains(e), "{s:?}");
        kinds.push(obligation(report, &s.obligation).kind);
    }
    kinds
}

/// Each marked requires clause is Necessary for the goal of the query it
/// belongs to: the nonlinear and the bit-vector assertions and the
/// bit-vector proof function's postcondition (Spec), and the overflow check
/// in the closure body (Safety). No query has an Unattributed_Hypothesis, the bit-vector
/// queries' included.
#[test]
fn body_requires_clauses_are_necessary() {
    let tools = require_tools!();
    let fixture = Fixture::copy("body_clauses");
    let report = run(&fixture, &tools);

    for (marker, kind, category) in [
        (
            "// NL_NEEDED",
            ObligationKind::Assertion,
            ObligationCategory::Spec,
        ),
        (
            "// BV_NEEDED",
            ObligationKind::Assertion,
            ObligationCategory::Spec,
        ),
        (
            "// BV_FN_NEEDED",
            ObligationKind::Postcondition,
            ObligationCategory::Spec,
        ),
        (
            "// CLOSURE_NEEDED",
            ObligationKind::ArithmeticOverflow,
            ObligationCategory::Safety,
        ),
    ] {
        let line = marker_line(&fixture, marker);
        let e = element_on_line(&report, line, ElementKind::RequiresClause);
        assert!(
            necessary_for(&report, &e).contains(&kind),
            "{marker}: {e} is not Necessary for a {kind:?} goal; its statuses: {:?}",
            statuses_of(&report, &e)
        );
        assert_eq!(
            element_status(&report, &e, category),
            ElementStatus::Necessary,
            "{marker}"
        );
    }
    for o in report.obligations.iter().flatten() {
        assert_eq!(
            o.unattributed_hypotheses, 0,
            "{} ({:?}) has unattributed hypotheses",
            o.id, o.kind
        );
    }
}

/// The second requires clause of the nonlinear query and of the bit-vector
/// proof function is not needed: each occurs in its query, and wherever it
/// occurs it is Redundant or Unused, backed by an unsat Check of the same
/// obligation with its Label disabled (21.1).
#[test]
fn unneeded_requires_clauses_are_not_covered() {
    let tools = require_tools!();
    let fixture = Fixture::copy("body_clauses");
    let report = run(&fixture, &tools);
    for marker in ["// NL_DEAD", "// BV_FN_DEAD"] {
        let line = marker_line(&fixture, marker);
        let dead = element_on_line(&report, line, ElementKind::RequiresClause);

        let statuses = statuses_of(&report, &dead);
        assert!(
            !statuses.is_empty(),
            "{marker}: the clause occurs in no query: it has no Label"
        );
        for s in statuses {
            let c = check(&report, s);
            assert_eq!(c.obligation.as_ref(), Some(&s.obligation), "{s:?}");
            assert_eq!(c.result, CheckResult::Unsat, "21.1: {s:?} backed by {c:?}");
            assert!(!c.enabled_labels.contains(&dead), "21.1: {s:?}");
            assert!(
                matches!(
                    s.status,
                    ObligationStatus::Unused | ObligationStatus::Redundant
                ),
                "{marker}: {s:?}"
            );
        }
        let status = element_status(&report, &dead, ObligationCategory::Spec);
        assert!(
            matches!(
                status,
                ElementStatus::Redundant | ElementStatus::Unused { reason: None }
            ),
            "{marker}: {status:?}"
        );
    }
}

/// The assert-by statement does not cover the goal of its own nonlinear
/// query: that goal's Final_Core holds the needed requires clause and not the
/// statement.
#[test]
fn the_nonlinear_assert_does_not_cover_its_own_goal() {
    let tools = require_tools!();
    let fixture = Fixture::copy("body_clauses");
    let report = run(&fixture, &tools);
    let line = marker_line(&fixture, "// NL_ASSERT");
    let needed = element_on_line(
        &report,
        marker_line(&fixture, "// NL_NEEDED"),
        ElementKind::RequiresClause,
    );
    let statement: Vec<&ElementId> = report
        .source_elements
        .iter()
        .filter(|e| e.kind == ElementKind::ProofStatement)
        .filter(|e| {
            e.span
                .as_ref()
                .is_some_and(|s| s.file() == SPAN_FILE && s.start_line() == line)
        })
        .map(|e| &e.id)
        .collect();
    let [statement] = statement.as_slice() else {
        panic!("expected one proof statement starting on line {line}, found {statement:?}");
    };
    let own: Vec<_> = report
        .obligations
        .iter()
        .flatten()
        .filter(|o| o.kind == ObligationKind::Assertion)
        .filter(|o| o.goal_span.as_ref().is_some_and(|s| s.start_line() == line))
        .collect();
    assert!(!own.is_empty(), "no assertion goal on line {line}");
    for o in own {
        let core = o.final_core.as_ref().expect("a defined Final_Core");
        assert!(!core.contains(statement), "{}: {core:?}", o.id);
        assert!(core.contains(&needed), "{}: {core:?}", o.id);
    }
}

/// A proof function checked `by (bit_vector)`: Verus gives its goal the
/// same note as a `bit_vector` assert-by's, but its goal is its ensures
/// clause, so it is a postcondition (Requirement 6.10); the assert-by's goal
/// in `bv_mask` stays an assertion. The function's body is not used, so its
/// postcondition gets no body-independence warning and no Diagnostic
/// (Requirement 15.8), although its Final_Core holds only its requires
/// clause.
#[test]
fn a_bit_vector_function_has_postconditions_and_no_body_warning() {
    let tools = require_tools!();
    let fixture = Fixture::copy("body_clauses");
    let report = run(&fixture, &tools);
    let owned_by = |f: &str| {
        report
            .obligations
            .iter()
            .flatten()
            .filter(|o| o.owning_function.as_ref().map(|x| x.as_str()) == Some(f))
            .collect::<Vec<_>>()
    };

    let lemma = owned_by("crate::bv_lemma");
    assert!(!lemma.is_empty(), "bv_lemma has no obligation");
    let needed = element_on_line(
        &report,
        marker_line(&fixture, "// BV_FN_NEEDED"),
        ElementKind::RequiresClause,
    );
    for o in &lemma {
        assert_eq!(o.kind, ObligationKind::Postcondition, "{}", o.id);
        assert_eq!(
            o.final_core.as_deref(),
            Some(&[needed.clone()][..]),
            "{}",
            o.id
        );
    }
    let bv_line = marker_line(&fixture, "// BV_ASSERT");
    let assert_by: Vec<_> = owned_by("crate::bv_mask")
        .into_iter()
        .filter(|o| {
            o.goal_span
                .as_ref()
                .is_some_and(|s| s.start_line() == bv_line)
        })
        .collect();
    assert!(
        !assert_by.is_empty(),
        "no goal on line {bv_line} of bv_mask"
    );
    for o in assert_by {
        assert_eq!(o.kind, ObligationKind::Assertion, "{}", o.id);
    }

    for w in report.vacuity_warnings.iter().flatten() {
        if let VacuityWarning::BodyIndependentPostcondition { function, .. } = w {
            assert_ne!(
                function.as_ref().map(|f| f.as_str()),
                Some("crate::bv_lemma"),
                "{w:?}"
            );
        }
    }
    for d in &report.diagnostics {
        assert!(!d.message().contains("bv_lemma"), "{d:?}");
    }
}
