//! `tests/fixtures/review_regressions`: one construct per defect of the code
//! review of 2026-12-04, each checked end to end through the patched Verus
//! and Z3.
//!
//! - `contradictory_nl`: the Precondition_Check uses the function's main
//!   query, not the spun-off query of its nonlinear assert-by, which holds
//!   the assert-by's requires instead of the function's (Requirement 14.1).
//! - `macro_two`: each statement of one macro_rules expansion keeps its own
//!   Label (Requirement 5.2); before, both were credited to the first.
//! - `array_index`: a named assertion in the query (the Verus prelude's
//!   `prelude_axiom_array_index`) is not taken for a Label of the unsat core
//!   (Requirement 7.1); before, the Initial_Check became solver_error. AIR's
//!   axiom for the array literal is Prelude (Requirement 5.10), so the query
//!   has no Unattributed_Hypothesis and a Label of another function's
//!   ensures in the module context is Unused there, not Assumed_Necessary.
//! - `assume_in_calc`: an assume in a `calc!` step is an assume site
//!   (Requirement 3.5); before, the function was reported verified. The
//!   `calc!` statement, whose VIR span lies in vstd, keeps its Label through
//!   its call site in the crate (Requirement 17.5).
//! - No obligation of the fixture has an Unattributed_Hypothesis: the array
//!   axiom is Prelude, the `calc!` statement maps, and the implicit
//!   `requires true` of an assert-by without requires is not an element.
//!
//! Lines are found by the `// @<name>` marker at the end of the line.

use crate::dead_assert::{
    SPAN_FILE, element_on_line, element_status, marker_line, run, statuses_of,
};
use crate::harness::{Fixture, require_tools};
use verus_cov_model::check::CheckResult;
use verus_cov_model::obligation::{ObligationCategory, ObligationKind};
use verus_cov_model::report::{CoverageReport, VacuityWarning};
use verus_cov_model::source::{ElementKind, FunctionClass};
use verus_cov_model::status::{ElementStatus, ObligationStatus};

const FIXTURE: &str = "review_regressions";

fn owned_by<'r>(
    report: &'r CoverageReport,
    function: &str,
) -> Vec<&'r verus_cov_model::obligation::ProofObligation> {
    report
        .obligations
        .iter()
        .flatten()
        .filter(|o| o.owning_function.as_ref().map(|f| f.as_str()) == Some(function))
        .collect()
}

#[test]
fn review_regressions() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);
    let report = run(&fixture, &tools);

    for o in report.obligations.iter().flatten() {
        assert_eq!(o.unattributed_hypotheses, 0, "{}", o.id);
    }

    // The spun-off nonlinear query does not stand in for the main query.
    let warned: Vec<&str> = report
        .vacuity_warnings
        .iter()
        .flatten()
        .filter_map(|w| match w {
            VacuityWarning::UnsatisfiablePreconditions { function, .. } => Some(function.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(warned, ["crate::contradictory_nl"]);

    // The statement that is needed is the second of the expansion.
    let call = marker_line(&fixture, "// @macro-call");
    let statements: Vec<_> = report
        .source_elements
        .iter()
        .filter(|e| e.owning_function.as_ref().map(|f| f.as_str()) == Some("crate::macro_two"))
        .filter(|e| e.kind == ElementKind::ProofStatement)
        .filter(|e| {
            e.span
                .as_ref()
                .is_some_and(|s| s.file() == SPAN_FILE && s.start_line() == call)
        })
        .map(|e| e.id.clone())
        .collect();
    let [assert_statement, lemma_call] = statements.as_slice() else {
        panic!("expected the two statements of `two!()`: {statements:?}");
    };
    let post = owned_by(&report, "crate::macro_two")
        .into_iter()
        .find(|o| o.kind == ObligationKind::Postcondition)
        .expect("the postcondition of macro_two");
    let core = post.final_core.as_ref().expect("a Final_Core");
    assert!(core.contains(lemma_call), "{core:?}");
    assert!(!core.contains(assert_statement), "{core:?}");
    assert_eq!(
        element_status(&report, lemma_call, ObligationCategory::Spec),
        ElementStatus::Necessary
    );
    assert!(
        !statuses_of(&report, assert_statement).is_empty(),
        "the assert has a Label of its own"
    );

    // The array assertion's Initial_Check is unsat with a core of Labels.
    let line = marker_line(&fixture, "// @array-assert");
    let goals: Vec<_> = owned_by(&report, "crate::array_index")
        .into_iter()
        .filter(|o| o.goal_span.as_ref().is_some_and(|s| s.start_line() == line))
        .collect();
    assert!(!goals.is_empty(), "no goal on line {line}");
    for o in &goals {
        assert_eq!(o.initial_check, Some(CheckResult::Unsat), "{}", o.id);
        assert!(o.initial_core.is_some(), "{}", o.id);
        assert_eq!(o.unattributed_hypotheses, 0, "{}", o.id);
    }
    let macro_ensures = report
        .source_elements
        .iter()
        .find(|e| {
            e.owning_function.as_ref().map(|f| f.as_str()) == Some("crate::macro_two")
                && e.kind == ElementKind::EnsuresClause
        })
        .expect("the ensures clause of macro_two");
    let in_array_index: Vec<_> = report
        .obligation_statuses
        .iter()
        .flatten()
        .filter(|s| s.element == macro_ensures.id && goals.iter().any(|o| o.id == s.obligation))
        .map(|s| s.status)
        .collect();
    assert!(
        !in_array_index.is_empty(),
        "its Label is in the module context"
    );
    assert!(
        in_array_index
            .iter()
            .all(|s| *s == ObligationStatus::Unused),
        "{in_array_index:?}"
    );
    assert_eq!(
        report
            .instrumentation_divergences
            .as_deref()
            .map(<[_]>::len),
        Some(0),
        "{:?}",
        report.instrumentation_divergences
    );

    // The assume in the calc! step makes the function contain an assume,
    // and its site is the calc! statement.
    let f = report
        .functions
        .iter()
        .find(|f| f.id.as_str() == "crate::assume_in_calc")
        .expect("assume_in_calc");
    assert_eq!(f.class, FunctionClass::ContainsAssume);
    let calc = element_on_line(
        &report,
        marker_line(&fixture, "// @calc"),
        ElementKind::ProofStatement,
    );
    assert_eq!(
        element_status(&report, &calc, ObligationCategory::Spec),
        ElementStatus::Trusted
    );
}
