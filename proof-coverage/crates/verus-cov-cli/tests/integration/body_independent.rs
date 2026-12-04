//! Task 25.9 on `tests/fixtures/body_independent`: one prelude_only and one
//! requires_only body_independent_postcondition warning, with the contents
//! Requirement 15.4 lists (Requirements 15.1 to 15.4).
//!
//! The fixture has three functions: `prelude_only`, whose postcondition
//! holds whatever the body does; `requires_only`, whose postcondition
//! follows from its requires clause; and `uses_body`, whose postcondition
//! needs the body. Lines are found by the `// @<name>` markers of the
//! fixture's `src/lib.rs`; the report helpers are `unsat_preconditions`'s.

use crate::harness::{Fixture, require_tools};
use crate::unsat_preconditions::{Facts, span_text};
use std::collections::BTreeSet;
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::check::{CheckKind, CheckResult};
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::obligation::{ObligationKind, ProofObligation};
use verus_cov_model::report::{
    BodyIndependenceDetail, RequiresClauseRef, VacuityKind, VacuityWarning,
};
use verus_cov_model::source::ElementKind;

const FIXTURE: &str = "body_independent";

/// The default run: the two warnings, nothing for `uses_body`, and no
/// Diagnostic saying a body-independence check was not possible.
#[test]
fn prelude_only_and_requires_only_postconditions_are_warned() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);
    let before = fixture.snapshot();

    let out = fixture.run(&tools).output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    assert_two_warnings(&f, &fixture, None);

    f.assert_statuses_rest_on_obligation_checks();
    for name in ["prelude_only", "requires_only", "uses_body"] {
        f.assert_element_statuses_aggregate(&f.function(name));
    }
    let r = report.rollups.as_ref().expect("rollups");
    assert_eq!(
        r.target_crate.counts.vacuity_warning_counts[&VacuityKind::BodyIndependentPostcondition],
        2
    );
    for fr in &r.functions {
        let want = usize::from(fr.rust_path != "crate::uses_body");
        assert_eq!(
            fr.counts.vacuity_warning_counts[&VacuityKind::BodyIndependentPostcondition],
            want,
            "{}",
            fr.function
        );
    }
    assert!(
        out.stdout.contains("\nVacuity warnings: 2\n"),
        "{}",
        out.stdout
    );
    before.assert_unchanged(&fixture.snapshot(), &[Path::new(REPORT_OUTPUT_PATH)]);
}

/// With the Shrinking_Pass disabled the Final_Core is the Initial_Core
/// (15.1): the same two warnings, each backed by its Confirmation_Check.
#[test]
fn the_warnings_hold_with_shrinking_disabled() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);

    let out = fixture
        .run(&tools)
        .options(["--verus-cov-shrinking=disabled"])
        .output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    assert_two_warnings(&f, &fixture, Some(CheckKind::Confirmation));
    f.assert_statuses_rest_on_obligation_checks();
}

/// With a Time_Budget too small for the Shrinking_Pass the Final_Core is the
/// Working_Core when the pass stopped (15.1): the same two warnings.
#[test]
fn the_warnings_hold_when_the_time_budget_stops_the_pass() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);

    let out = fixture
        .run(&tools)
        .options(["--verus-cov-time-budget=0.001s"])
        .output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    assert_two_warnings(&f, &fixture, None);
    f.assert_statuses_rest_on_obligation_checks();
    eprintln!(
        "time budget exhausted: {}",
        report.run_metadata.time_budget_exhausted
    );
}

/// The report's Vacuity_Warnings are exactly a prelude_only warning for the
/// postcondition of `prelude_only` and a requires_only warning naming the
/// requires clause of `requires_only`, each with the contents of 15.4;
/// `uses_body` gets none because its Final_Core holds a body element, and no
/// Diagnostic reports a check that was not possible (15.5, 15.6).
/// `check_kind` is the kind the cited Check_Record must have, when fixed.
fn assert_two_warnings(f: &Facts<'_>, fixture: &Fixture, check_kind: Option<CheckKind>) {
    let report = f.report;
    let warnings = report.vacuity_warnings.as_ref().expect("vacuity_warnings");
    assert_eq!(warnings.len(), 2, "{warnings:#?}");
    let text = std::fs::read_to_string(fixture.join("src/lib.rs")).expect("the fixture");

    // prelude_only: an empty Final_Core and no requires clause.
    let prelude = f.function("prelude_only");
    let w = warning_for(f, &prelude);
    assert_warning(
        f,
        w,
        &prelude,
        "prelude-only-ensures",
        BodyIndependenceDetail::PreludeOnly,
        &[],
        check_kind,
    );
    assert!(
        f.report
            .source_elements
            .iter()
            .all(|e| !(e.owning_function.as_ref() == Some(&prelude)
                && e.kind == ElementKind::RequiresClause)),
        "prelude_only has no requires clause"
    );

    // requires_only: the Final_Core is its one requires clause.
    let requires_only = f.function("requires_only");
    let req = f.element_on(
        &requires_only,
        ElementKind::RequiresClause,
        "requires-only-req",
    );
    assert_eq!(span_text(&text, req.span.as_ref().unwrap()), "x > 5");
    let w = warning_for(f, &requires_only);
    assert_warning(
        f,
        w,
        &requires_only,
        "requires-only-ensures",
        BodyIndependenceDetail::RequiresOnly,
        &[RequiresClauseRef {
            element: req.id.clone(),
            span: req.span.clone(),
        }],
        check_kind,
    );

    // uses_body: its postcondition's Final_Core holds the body's statement,
    // so no warning names it.
    let uses_body = f.function("uses_body");
    let post = obligation(
        f,
        &f.only_obligation(&uses_body, ObligationKind::Postcondition),
    );
    let body: BTreeSet<&ElementId> = report
        .source_elements
        .iter()
        .filter(|e| {
            e.owning_function.as_ref() == Some(&uses_body) && e.kind == ElementKind::ExecStatement
        })
        .map(|e| &e.id)
        .collect();
    let core = post.final_core.as_ref().expect("a Final_Core");
    assert!(
        core.iter().any(|e| body.contains(e)),
        "the Final_Core of uses_body's postcondition holds a body element: {core:?}"
    );
    assert_eq!(
        f.line_of(post.goal_span.as_ref()),
        f.marker("uses-body-ensures")
    );

    // No body-independence check was blocked or impossible.
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
}

/// The one body_independent_postcondition warning of `function`.
fn warning_for<'r>(f: &'r Facts<'_>, function: &FunctionId) -> &'r VacuityWarning {
    let found: Vec<&VacuityWarning> = f
        .report
        .vacuity_warnings
        .as_ref()
        .unwrap()
        .iter()
        .filter(|w| {
            matches!(w, VacuityWarning::BodyIndependentPostcondition { function: Some(g), .. } if g == function)
        })
        .collect();
    assert_eq!(found.len(), 1, "warnings for {function}");
    found[0]
}

fn obligation<'r>(
    f: &'r Facts<'_>,
    id: &verus_cov_model::ids::ObligationId,
) -> &'r ProofObligation {
    f.report
        .obligations
        .as_ref()
        .unwrap()
        .iter()
        .find(|o| &o.id == id)
        .expect("the obligation")
}

/// A warning for the one postcondition of `function` (15.1 to 15.4): its
/// obligation, function and goal span; its detail and requires clauses; and
/// a Confirmation_Check or Shrink_Check of that obligation that returned
/// unsat with exactly the Final_Core enabled.
fn assert_warning(
    f: &Facts<'_>,
    w: &VacuityWarning,
    function: &FunctionId,
    ensures_marker: &str,
    want_detail: BodyIndependenceDetail,
    want_requires: &[RequiresClauseRef],
    check_kind: Option<CheckKind>,
) {
    let VacuityWarning::BodyIndependentPostcondition {
        obligation: ob_id,
        function: warned,
        goal_span,
        detail,
        requires_clauses,
        check,
    } = w
    else {
        panic!("not body_independent_postcondition: {w:#?}");
    };
    assert_eq!(warned.as_ref(), Some(function));
    let post = f.only_obligation(function, ObligationKind::Postcondition);
    assert_eq!(ob_id, &post, "the warning names the postcondition");
    let ob = obligation(f, ob_id);
    assert_eq!(goal_span, &ob.goal_span);
    assert_eq!(f.line_of(goal_span.as_ref()), f.marker(ensures_marker));
    assert_eq!(ob.unattributed_hypotheses, 0);
    assert_eq!(*detail, want_detail);
    assert_eq!(requires_clauses, want_requires);

    // The Final_Core is exactly the named requires clauses (15.1, 15.4).
    let core: BTreeSet<&ElementId> = ob
        .final_core
        .as_ref()
        .expect("a Final_Core")
        .iter()
        .collect();
    let named: BTreeSet<&ElementId> = want_requires.iter().map(|r| &r.element).collect();
    assert_eq!(core, named);

    let record = f.check(check);
    assert!(
        matches!(record.kind, CheckKind::Confirmation | CheckKind::Shrink),
        "{record:#?}"
    );
    if let Some(kind) = check_kind {
        assert_eq!(record.kind, kind);
    }
    assert_eq!(record.obligation.as_ref(), Some(ob_id));
    assert_eq!(record.result, CheckResult::Unsat);
    let enabled: BTreeSet<&ElementId> = record.enabled_labels.iter().collect();
    assert_eq!(
        enabled, core,
        "the cited Check enables exactly the Final_Core"
    );
}
