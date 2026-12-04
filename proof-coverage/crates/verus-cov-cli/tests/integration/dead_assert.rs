//! Task 25.2 on `tests/fixtures/dead_assert` (Requirements 8.5, 8.7, 10.2,
//! 21.1): a proof statement the proofs need is Necessary, and an assert they
//! do not need is Redundant or Unused, backed by an unsat Check_Record that
//! has its Label disabled.
//!
//! Elements are found by the marker comment on their source line (`//
//! NEEDED`, `// DEAD`), not by their identifiers.

use crate::harness::{Fixture, Tools, require_tools};
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::ids::{ElementId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ObligationKind, ProofObligation};
use verus_cov_model::report::{CoverageReport, ResultStatus};
use verus_cov_model::source::ElementKind;
use verus_cov_model::status::{ElementStatus, ObligationStatus, ObligationStatusEntry};

/// The fixture's crate root file, and its name as the report's spans give it
/// (paths are relative to the Target_Crate_Root, the directory of that file).
pub(crate) const ROOT_FILE: &str = "src/lib.rs";
pub(crate) const SPAN_FILE: &str = "lib.rs";

/// The 1-based lines of `ROOT_FILE` in the fixture that end with `marker`.
fn marker_lines(fixture: &Fixture, marker: &str) -> Vec<u32> {
    let text = std::fs::read_to_string(fixture.join(ROOT_FILE)).expect("the fixture source");
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.trim_end().ends_with(marker))
        .map(|(i, _)| u32::try_from(i + 1).expect("a short file"))
        .collect()
}

/// The one line marked with `marker`.
pub(crate) fn marker_line(fixture: &Fixture, marker: &str) -> u32 {
    match marker_lines(fixture, marker).as_slice() {
        [line] => *line,
        other => panic!("expected one `{marker}` line, found {other:?}"),
    }
}

/// The one Source_Element of `kind` whose span lies on `line`.
pub(crate) fn element_on_line(report: &CoverageReport, line: u32, kind: ElementKind) -> ElementId {
    let found: Vec<&ElementId> = report
        .source_elements
        .iter()
        .filter(|e| e.kind == kind)
        .filter(|e| {
            e.span.as_ref().is_some_and(|s| {
                s.file() == SPAN_FILE && s.start_line() == line && s.end_line() == line
            })
        })
        .map(|e| &e.id)
        .collect();
    match found.as_slice() {
        [id] => (*id).clone(),
        other => panic!("expected one {kind:?} element on line {line}, found {other:?}"),
    }
}

pub(crate) fn check<'r>(
    report: &'r CoverageReport,
    entry: &ObligationStatusEntry,
) -> &'r CheckRecord {
    let id = entry
        .supporting_check
        .as_ref()
        .unwrap_or_else(|| panic!("no supporting Check_Record: {entry:?}"));
    report
        .check_records
        .iter()
        .flatten()
        .find(|c| &c.id == id)
        .unwrap_or_else(|| panic!("the supporting Check_Record {id} is not in the report"))
}

pub(crate) fn statuses_of<'r>(
    report: &'r CoverageReport,
    e: &ElementId,
) -> Vec<&'r ObligationStatusEntry> {
    report
        .obligation_statuses
        .iter()
        .flatten()
        .filter(|s| &s.element == e)
        .collect()
}

pub(crate) fn obligation<'r>(report: &'r CoverageReport, id: &ObligationId) -> &'r ProofObligation {
    report
        .obligations
        .iter()
        .flatten()
        .find(|o| &o.id == id)
        .unwrap_or_else(|| panic!("no obligation {id}"))
}

pub(crate) fn element_status(
    report: &CoverageReport,
    e: &ElementId,
    c: ObligationCategory,
) -> ElementStatus {
    let found: Vec<ElementStatus> = report
        .element_statuses
        .iter()
        .flatten()
        .filter(|s| &s.element == e && s.category == c)
        .map(|s| s.status)
        .collect();
    match found.as_slice() {
        [s] => *s,
        other => panic!("expected one {c:?} Element_Status of {e}, found {other:?}"),
    }
}

/// A run with the Default_Settings: Success and a verified report.
pub(crate) fn run(fixture: &Fixture, tools: &Tools) -> CoverageReport {
    let out = fixture.run(tools).output();
    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    assert_eq!(report.result_status, ResultStatus::Verified);
    report
}

/// The lemma call is needed by the overflow check and the postcondition of
/// `square`: for each, the obligation status is Necessary, backed by the
/// Shrink_Check of that obligation that disabled its Label and did not
/// prove the goal (8.5, 8.7, 10.2 (g)); the Element_Status is Necessary in
/// Spec and in Safety.
///
/// Necessary, not merely Assumed_Necessary, is asserted: Z3 answers such a
/// Shrink_Check `incomplete` (Verus runs it with quantifier settings under
/// which it gives up rather than answer sat), and since 2026-12-04 an
/// incomplete Shrink_Check within its Resource_Limit shows necessity as sat
/// does (spikes/DECISIONS.md). The Resource_Limit is far above what the
/// queries of this fixture use, so the Shrink_Checks are not cut short.
#[test]
fn the_needed_lemma_call_is_necessary() {
    let tools = require_tools!();
    let fixture = Fixture::copy("dead_assert");
    let before = fixture.snapshot();
    let report = run(&fixture, &tools);
    let needed = element_on_line(
        &report,
        marker_line(&fixture, "// NEEDED"),
        ElementKind::ProofStatement,
    );

    let mut necessary_for = Vec::new();
    for s in statuses_of(&report, &needed) {
        if s.status != ObligationStatus::Necessary {
            continue;
        }
        let c = check(&report, s);
        assert_eq!(c.kind, CheckKind::Shrink, "{s:?}");
        assert_eq!(c.obligation.as_ref(), Some(&s.obligation), "{s:?}");
        assert!(
            matches!(c.result, CheckResult::Sat | CheckResult::Incomplete),
            "a Necessary status backed by a {:?} Check: {s:?}",
            c.result
        );
        assert!(
            !c.enabled_labels.contains(&needed),
            "the Shrink_Check behind {s:?} has the element's Label enabled"
        );
        necessary_for.push(obligation(&report, &s.obligation).kind);
    }
    necessary_for.sort_by_key(|k| format!("{k:?}"));
    assert_eq!(
        necessary_for,
        [
            ObligationKind::ArithmeticOverflow,
            ObligationKind::Postcondition
        ],
        "the lemma call is Necessary for exactly the overflow check and the postcondition"
    );
    for category in [ObligationCategory::Spec, ObligationCategory::Safety] {
        assert_eq!(
            element_status(&report, &needed, category),
            ElementStatus::Necessary,
            "{category:?}"
        );
    }
    before.assert_unchanged(&fixture.snapshot(), &[Path::new(REPORT_OUTPUT_PATH)]);
}

/// The assert is needed by no goal, its own included: in every
/// Proof_Obligation its Label occurs in, its status is Redundant or Unused,
/// and the supporting Check_Record is a Check of that obligation that
/// returned unsat with the assert's Label disabled (10.2, 21.1): the
/// Confirmation_Check for Unused, a Shrink_Check for Redundant. Its
/// Element_Status is therefore Redundant or Unused in Spec and in Safety.
///
/// Its own assertion obligation is included. Verus evaluates the asserted
/// expression into a temporary (`tmp = (v < 20)`) and asserts the
/// temporary; the temporary's definition is part of the goal, not a
/// Hypothesis of the assert (Requirement 5.10), so the goal follows from the
/// requires clause alone.
#[test]
fn the_dead_assert_is_not_covered() {
    let tools = require_tools!();
    let fixture = Fixture::copy("dead_assert");
    let report = run(&fixture, &tools);
    let line = marker_line(&fixture, "// DEAD");
    let dead = element_on_line(&report, line, ElementKind::ProofStatement);

    let own_goal = |o: &ProofObligation| {
        o.kind == ObligationKind::Assertion
            && o.goal_span.as_ref().is_some_and(|s| s.start_line() == line)
    };
    let mut kinds = Vec::new();
    let mut own = 0;
    for s in statuses_of(&report, &dead) {
        let o = obligation(&report, &s.obligation);
        own += usize::from(own_goal(o));
        kinds.push(o.kind);
        let c = check(&report, s);
        assert_eq!(c.obligation.as_ref(), Some(&s.obligation), "{s:?}");
        assert_eq!(c.result, CheckResult::Unsat, "21.1: {s:?} backed by {c:?}");
        assert!(
            !c.enabled_labels.contains(&dead),
            "21.1: the Check behind {s:?} has the element's Label enabled"
        );
        match s.status {
            ObligationStatus::Unused => assert_eq!(c.kind, CheckKind::Confirmation, "{s:?}"),
            ObligationStatus::Redundant => assert_eq!(c.kind, CheckKind::Shrink, "{s:?}"),
            other => panic!("the dead assert is {other:?} for {} ({:?})", o.id, o.kind),
        }
    }
    assert_eq!(
        own, 1,
        "the assert's Label occurs in its own goal's query once"
    );
    assert!(
        kinds.len() >= 3,
        "the assert's Label should occur in the queries of its own goal, the overflow \
         check and the postcondition; it occurred in {kinds:?}"
    );
    for category in [ObligationCategory::Spec, ObligationCategory::Safety] {
        assert!(
            matches!(
                element_status(&report, &dead, category),
                ElementStatus::Redundant | ElementStatus::Unused { reason: None }
            ),
            "{category:?}: {:?}",
            element_status(&report, &dead, category)
        );
    }
}
