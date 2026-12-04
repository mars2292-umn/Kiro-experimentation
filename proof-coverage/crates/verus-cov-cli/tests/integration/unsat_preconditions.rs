//! Task 25.8 on `tests/fixtures/unsat_preconditions`: one
//! unsatisfiable_preconditions warning, with the spans of every requires
//! clause and the identifier of an unsat Precondition_Check, and no
//! Obligation_Status or Element_Status changed by it (Requirements 14.1 to
//! 14.3, 14.7).
//!
//! The fixture has three functions: `contradictory`, whose two requires
//! clauses contradict each other; `consistent`, whose requires clause is
//! satisfiable; and `unconstrained`, with no requires clause. Lines are found
//! by the `// @<name>` markers of the fixture's `src/lib.rs`.

use crate::harness::{Fixture, RunOutput, require_tools};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ObligationKind};
use verus_cov_model::report::{
    CoverageReport, PreconditionSatisfiability, ResultStatus, VacuityKind, VacuityWarning,
};
use verus_cov_model::source::{ElementKind, SourceElement};
use verus_cov_model::span::SourceSpan;
use verus_cov_model::status::{ElementStatus, ObligationStatus, StatusReason};

const FIXTURE: &str = "unsat_preconditions";

/// The default run: one warning for `contradictory`, none for the two
/// controls, and the statuses the Core_Analyzer derives from the
/// Initial, Confirmation and Shrink_Checks alone.
#[test]
fn contradictory_requires_get_exactly_one_warning() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);
    let before = fixture.snapshot();

    let out = fixture.run(&tools).output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    let contradictory = f.function("contradictory");
    let consistent = f.function("consistent");
    let unconstrained = f.function("unconstrained");

    let check = f.assert_one_warning(&contradictory);
    let record = f.check(&check);
    f.assert_precondition_record(record, &contradictory);

    // One Precondition_Satisfiability per function with a requires clause
    // (14.1): unsatisfiable for `contradictory`, not for `consistent`, none
    // for `unconstrained`.
    let results: BTreeMap<FunctionId, (PreconditionSatisfiability, Option<CheckId>)> = report
        .precondition_satisfiability
        .as_ref()
        .expect("precondition_satisfiability")
        .iter()
        .map(|p| {
            (
                p.function().clone(),
                (p.satisfiability(), p.check().cloned()),
            )
        })
        .collect();
    assert_eq!(
        results.keys().cloned().collect::<BTreeSet<_>>(),
        BTreeSet::from([contradictory.clone(), consistent.clone()]),
        "Precondition_Checks run for exactly the functions with a requires clause"
    );
    assert_eq!(
        results[&contradictory],
        (
            PreconditionSatisfiability::Unsatisfiable,
            Some(check.clone())
        )
    );
    let (sat, consistent_check) = &results[&consistent];
    assert_ne!(*sat, PreconditionSatisfiability::Unsatisfiable);
    let consistent_record = f.check(consistent_check.as_ref().expect("a Check_Record"));
    f.assert_precondition_record(consistent_record, &consistent);
    assert_ne!(consistent_record.result, CheckResult::Unsat);
    assert!(
        !f.precondition_records()
            .iter()
            .any(|r| r.function.as_ref() == Some(&unconstrained)),
        "no Precondition_Check for a function without requires clauses"
    );

    // The warning changes no status (14.3).
    f.assert_statuses_rest_on_obligation_checks();
    f.assert_element_statuses_aggregate(&contradictory);
    // The two contradictory clauses carry the assertion: each is Necessary,
    // backed by the Shrink_Check of the assertion that disabled it.
    let assertion = f.only_obligation(&contradictory, ObligationKind::Assertion);
    assert_eq!(
        f.line_of(
            report
                .obligations
                .as_ref()
                .unwrap()
                .iter()
                .find(|o| o.id == assertion)
                .unwrap()
                .goal_span
                .as_ref()
        ),
        f.marker("contradictory-assert")
    );
    for marker in ["contradictory-req-low", "contradictory-req-high"] {
        let req = f.element_on(&contradictory, ElementKind::RequiresClause, marker);
        let entry = f.obligation_status(&req.id, &assertion);
        assert_eq!(entry.0, ObligationStatus::Necessary, "{marker}");
        let shrink = f.check(entry.1.as_ref().expect("a supporting check"));
        assert_eq!(shrink.kind, CheckKind::Shrink, "{marker}");
        assert_eq!(shrink.obligation.as_ref(), Some(&assertion));
        assert!(!shrink.enabled_labels.contains(&req.id), "{marker}");
        assert_eq!(
            f.element_status(&req.id, ObligationCategory::Spec),
            ElementStatus::Necessary,
            "{marker}"
        );
    }

    // Rollups count the one warning, in its function only.
    let r = report.rollups.as_ref().expect("rollups");
    assert_eq!(
        r.target_crate.counts.vacuity_warning_counts[&VacuityKind::UnsatisfiablePreconditions],
        1
    );
    for fr in &r.functions {
        let want = usize::from(fr.function == contradictory);
        assert_eq!(
            fr.counts.vacuity_warning_counts[&VacuityKind::UnsatisfiablePreconditions],
            want,
            "{}",
            fr.function
        );
    }
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
    assert!(
        out.stdout.contains("\nVacuity warnings: 1\n"),
        "{}",
        out.stdout
    );
    before.assert_unchanged(&fixture.snapshot(), &[Path::new(REPORT_OUTPUT_PATH)]);
}

/// With the Shrinking_Pass disabled the Precondition_Check still runs and
/// gives the same warning (14.2); only the statuses of the core change, to
/// shrinking_disabled.
#[test]
fn the_warning_does_not_depend_on_the_shrinking_pass() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);

    let out = fixture
        .run(&tools)
        .options(["--verus-cov-shrinking=disabled"])
        .output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    let contradictory = f.function("contradictory");
    let check = f.assert_one_warning(&contradictory);
    f.assert_precondition_record(f.check(&check), &contradictory);
    f.assert_statuses_rest_on_obligation_checks();
    f.assert_element_statuses_aggregate(&contradictory);
    let assertion = f.only_obligation(&contradictory, ObligationKind::Assertion);
    for marker in ["contradictory-req-low", "contradictory-req-high"] {
        let req = f.element_on(&contradictory, ElementKind::RequiresClause, marker);
        let shrinking_disabled = ObligationStatus::Assumed {
            reason: StatusReason::ShrinkingDisabled,
        };
        assert_eq!(
            f.obligation_status(&req.id, &assertion).0,
            shrinking_disabled
        );
    }
    assert!(
        report
            .check_records
            .as_ref()
            .unwrap()
            .iter()
            .all(|r| r.kind != CheckKind::Shrink),
        "no Shrink_Check with the Shrinking_Pass disabled"
    );
}

/// With a Time_Budget too small for the Shrinking_Pass the Precondition_Check
/// still runs under its own limit and gives the warning (14.2).
#[test]
fn the_warning_does_not_depend_on_the_time_budget() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);

    let out: RunOutput = fixture
        .run(&tools)
        .options(["--verus-cov-time-budget=0.001s"])
        .output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    let contradictory = f.function("contradictory");
    let check = f.assert_one_warning(&contradictory);
    f.assert_precondition_record(f.check(&check), &contradictory);
    f.assert_statuses_rest_on_obligation_checks();
    f.assert_element_statuses_aggregate(&contradictory);
    eprintln!(
        "time budget exhausted: {}",
        report.run_metadata.time_budget_exhausted
    );
}

/// What the tests read from one report and its fixture copy. Shared with
/// `body_independent`; it belongs in the harness.
pub(crate) struct Facts<'a> {
    pub(crate) report: &'a CoverageReport,
    markers: BTreeMap<String, u32>,
    /// The fixture's `src/lib.rs`, as an absolute path.
    lib: std::path::PathBuf,
}

impl<'a> Facts<'a> {
    pub(crate) fn new(fixture: &Fixture, report: &'a CoverageReport) -> Self {
        assert_eq!(report.result_status, ResultStatus::Verified);
        let text = std::fs::read_to_string(fixture.join("src/lib.rs")).expect("the fixture");
        Facts {
            report,
            markers: markers(&text),
            lib: std::fs::canonicalize(fixture.join("src/lib.rs")).expect("the fixture"),
        }
    }

    pub(crate) fn marker(&self, name: &str) -> u32 {
        *self
            .markers
            .get(name)
            .unwrap_or_else(|| panic!("no marker @{name}"))
    }

    /// The function `crate::<name>`.
    pub(crate) fn function(&self, name: &str) -> FunctionId {
        let path = format!("crate::{name}");
        let found: Vec<&FunctionId> = self
            .report
            .functions
            .iter()
            .filter(|f| f.rust_path == path)
            .map(|f| &f.id)
            .collect();
        assert_eq!(found.len(), 1, "functions named {path}");
        found[0].clone()
    }

    /// The line a span starts on, after checking it names the fixture file.
    pub(crate) fn line_of(&self, span: Option<&SourceSpan>) -> u32 {
        let span = span.expect("a span");
        let file = Path::new(&self.report.target_crate_root).join(span.file());
        assert_eq!(
            std::fs::canonicalize(&file).expect("the span's file"),
            self.lib,
            "the span names src/lib.rs"
        );
        span.start_line()
    }

    /// The one element of `function` of `kind` that starts on the marker's
    /// line.
    pub(crate) fn element_on(
        &self,
        function: &FunctionId,
        kind: ElementKind,
        marker: &str,
    ) -> &SourceElement {
        let line = self.marker(marker);
        let found: Vec<&SourceElement> = self
            .report
            .source_elements
            .iter()
            .filter(|e| {
                e.owning_function.as_ref() == Some(function)
                    && e.kind == kind
                    && e.span.as_ref().map(SourceSpan::start_line) == Some(line)
            })
            .collect();
        assert_eq!(found.len(), 1, "{kind:?} elements at @{marker}");
        self.line_of(found[0].span.as_ref());
        found[0]
    }

    fn requires_clauses(&self, function: &FunctionId) -> Vec<&SourceElement> {
        self.report
            .source_elements
            .iter()
            .filter(|e| {
                e.owning_function.as_ref() == Some(function)
                    && e.kind == ElementKind::RequiresClause
            })
            .collect()
    }

    pub(crate) fn check(&self, id: &CheckId) -> &CheckRecord {
        let found: Vec<&CheckRecord> = self
            .report
            .check_records
            .as_ref()
            .expect("check_records")
            .iter()
            .filter(|r| &r.id == id)
            .collect();
        assert_eq!(found.len(), 1, "Check_Records with id {id}");
        found[0]
    }

    fn precondition_records(&self) -> Vec<&CheckRecord> {
        self.report
            .check_records
            .as_ref()
            .expect("check_records")
            .iter()
            .filter(|r| r.kind == CheckKind::Precondition)
            .collect()
    }

    /// The one obligation of `function` of `kind`.
    pub(crate) fn only_obligation(
        &self,
        function: &FunctionId,
        kind: ObligationKind,
    ) -> ObligationId {
        let found: Vec<&ObligationId> = self
            .report
            .obligations
            .as_ref()
            .expect("obligations")
            .iter()
            .filter(|o| o.owning_function.as_ref() == Some(function) && o.kind == kind)
            .map(|o| &o.id)
            .collect();
        assert_eq!(found.len(), 1, "{kind:?} obligations of {function}");
        found[0].clone()
    }

    pub(crate) fn obligation_status(
        &self,
        element: &ElementId,
        obligation: &ObligationId,
    ) -> (ObligationStatus, Option<CheckId>) {
        let found: Vec<_> = self
            .report
            .obligation_statuses
            .as_ref()
            .expect("obligation_statuses")
            .iter()
            .filter(|s| &s.element == element && &s.obligation == obligation)
            .collect();
        assert_eq!(found.len(), 1, "statuses of {element} for {obligation}");
        (found[0].status, found[0].supporting_check.clone())
    }

    pub(crate) fn element_status(
        &self,
        element: &ElementId,
        category: ObligationCategory,
    ) -> ElementStatus {
        let found: Vec<_> = self
            .report
            .element_statuses
            .as_ref()
            .expect("element_statuses")
            .iter()
            .filter(|s| &s.element == element && s.category == category)
            .collect();
        assert_eq!(
            found.len(),
            1,
            "Element_Statuses of {element} in {category:?}"
        );
        found[0].status
    }

    /// Exactly one Vacuity_Warning in the report: unsatisfiable_preconditions
    /// for `function`, with the spans of all its requires clauses in order.
    /// Returns the Check_Record it cites.
    fn assert_one_warning(&self, function: &FunctionId) -> CheckId {
        let warnings = self
            .report
            .vacuity_warnings
            .as_ref()
            .expect("vacuity_warnings");
        assert_eq!(warnings.len(), 1, "{warnings:#?}");
        let VacuityWarning::UnsatisfiablePreconditions {
            function: warned,
            requires_spans,
            check,
        } = &warnings[0]
        else {
            panic!("not unsatisfiable_preconditions: {:#?}", warnings[0]);
        };
        assert_eq!(warned, function);
        // Every requires clause, ordered by file, start line, start column.
        let mut want: Vec<Option<SourceSpan>> = self
            .requires_clauses(function)
            .iter()
            .map(|e| e.span.clone())
            .collect();
        want.sort_by_key(|s| {
            s.as_ref()
                .map(|s| (0, s.file().to_owned(), s.start_line(), s.start_col()))
                .unwrap_or((1, String::new(), 0, 0))
        });
        assert_eq!(requires_spans, &want);
        let lines: Vec<u32> = requires_spans
            .iter()
            .map(|s| self.line_of(s.as_ref()))
            .collect();
        assert_eq!(
            lines,
            [
                self.marker("contradictory-req-low"),
                self.marker("contradictory-req-high")
            ]
        );
        // Each span covers the clause's text.
        let text = std::fs::read_to_string(&self.lib).expect("the fixture");
        let clauses: Vec<String> = requires_spans
            .iter()
            .map(|s| span_text(&text, s.as_ref().unwrap()))
            .collect();
        assert_eq!(clauses, ["x > 10", "x < 5"]);
        check.clone()
    }

    /// A Precondition_Check record of `function` (14.1, 14.2, 14.7): no
    /// Proof_Obligation, no Label enabled, unsat for the warning, and the
    /// largest Normal_Verus_Run limit of the function's queries.
    pub(crate) fn assert_precondition_record(&self, record: &CheckRecord, function: &FunctionId) {
        assert_eq!(record.kind, CheckKind::Precondition);
        assert_eq!(record.function.as_ref(), Some(function));
        assert_eq!(record.obligation, None);
        assert!(record.enabled_labels.is_empty(), "{record:#?}");
        let is_warned = self
            .report
            .vacuity_warnings
            .as_ref()
            .unwrap()
            .iter()
            .any(|w| matches!(w, VacuityWarning::UnsatisfiablePreconditions { check, .. } if check == &record.id));
        if is_warned {
            assert_eq!(record.result, CheckResult::Unsat);
        }
        // An Initial_Check runs under max(2L, L + 100,000) for a
        // Normal_Verus_Run limit L (7.2), so L is recovered from it.
        let normal: Option<u64> = self
            .report
            .check_records
            .as_ref()
            .unwrap()
            .iter()
            .filter(|r| r.kind == CheckKind::Initial)
            .filter(|r| {
                let o = r.obligation.as_ref().unwrap();
                self.report
                    .obligations
                    .as_ref()
                    .unwrap()
                    .iter()
                    .any(|ob| &ob.id == o && ob.owning_function.as_ref() == Some(function))
            })
            .filter_map(|r| r.resource_limit.map(normal_limit))
            .max();
        assert!(
            normal.is_some(),
            "the function's Initial_Checks have limits"
        );
        assert_eq!(record.resource_limit, normal);
    }

    /// Every Obligation_Status rests on a Check of its own obligation, and
    /// no Precondition_Check supports any status (14.3).
    pub(crate) fn assert_statuses_rest_on_obligation_checks(&self) {
        for s in self.report.obligation_statuses.as_ref().unwrap() {
            let Some(id) = &s.supporting_check else {
                continue;
            };
            let r = self.check(id);
            assert_ne!(r.kind, CheckKind::Precondition, "{s:?}");
            assert_eq!(r.obligation.as_ref(), Some(&s.obligation), "{s:?}");
            match s.status {
                ObligationStatus::Necessary => {
                    assert_eq!(r.kind, CheckKind::Shrink);
                    assert!(matches!(
                        r.result,
                        CheckResult::Sat | CheckResult::Incomplete
                    ));
                    assert!(!r.enabled_labels.contains(&s.element));
                }
                ObligationStatus::Redundant | ObligationStatus::Unused => {
                    assert_eq!(r.result, CheckResult::Unsat, "{s:?}");
                    assert!(!r.enabled_labels.contains(&s.element), "{s:?}");
                }
                ObligationStatus::Assumed { .. } => {}
            }
        }
    }

    /// The Element_Statuses of the elements of `function` are the ones their
    /// Obligation_Statuses give (11.2, 11.3) in a run with no override: the
    /// first of Necessary, Assumed_Necessary, Redundant, Unused, and Unused
    /// with no_hypothesis_occurrence for an element with none.
    pub(crate) fn assert_element_statuses_aggregate(&self, function: &FunctionId) {
        assert!(
            self.report
                .obligations
                .as_ref()
                .unwrap()
                .iter()
                .all(|o| o.unattributed_hypotheses == 0
                    && o.initial_check == Some(CheckResult::Unsat)),
            "the run has no override of 11.4 or 11.11"
        );
        let category_of: BTreeMap<&ObligationId, ObligationCategory> = self
            .report
            .obligations
            .as_ref()
            .unwrap()
            .iter()
            .map(|o| (&o.id, o.category))
            .collect();
        for e in self
            .report
            .source_elements
            .iter()
            .filter(|e| e.owning_function.as_ref() == Some(function))
        {
            for category in ObligationCategory::ALL {
                let own: Vec<ObligationStatus> = self
                    .report
                    .obligation_statuses
                    .as_ref()
                    .unwrap()
                    .iter()
                    .filter(|s| s.element == e.id && category_of[&s.obligation] == category)
                    .map(|s| s.status)
                    .collect();
                let reasons: BTreeSet<StatusReason> = own
                    .iter()
                    .filter_map(|s| match s {
                        ObligationStatus::Assumed { reason } => Some(*reason),
                        _ => None,
                    })
                    .collect();
                // The fixture's runs give at most one reason per element and
                // category, so the reason precedence of 11.8 is not needed.
                assert!(reasons.len() <= 1, "{}: {reasons:?}", e.id);
                let want = if own.contains(&ObligationStatus::Necessary) {
                    ElementStatus::Necessary
                } else if let Some(reason) = reasons.first() {
                    ElementStatus::Assumed { reason: *reason }
                } else if own.contains(&ObligationStatus::Redundant) {
                    ElementStatus::Redundant
                } else if own.contains(&ObligationStatus::Unused) {
                    ElementStatus::Unused { reason: None }
                } else {
                    ElementStatus::Unused {
                        reason: Some(StatusReason::NoHypothesisOccurrence),
                    }
                };
                assert_eq!(
                    self.element_status(&e.id, category),
                    want,
                    "{} in {category:?}",
                    e.id
                );
            }
        }
    }
}

/// The Normal_Verus_Run limit L of an Initial_Check limit max(2L, L +
/// 100,000) (Requirement 7.2).
fn normal_limit(initial: u64) -> u64 {
    if initial >= 200_000 {
        initial / 2
    } else {
        initial - 100_000
    }
}

/// `// @<name>` markers: name to 1-based line.
fn markers(text: &str) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        if let Some((_, name)) = line.split_once("// @") {
            let line_no = u32::try_from(i + 1).expect("a short file");
            assert!(
                out.insert(name.trim().to_owned(), line_no).is_none(),
                "marker @{name} twice"
            );
        }
    }
    out
}

/// The text a one-line span covers, columns counted in Unicode scalar
/// values from 1, end exclusive.
pub(crate) fn span_text(text: &str, span: &SourceSpan) -> String {
    assert_eq!(span.start_line(), span.end_line(), "a one-line span");
    let line = text
        .lines()
        .nth(span.start_line() as usize - 1)
        .expect("the span's line");
    line.chars()
        .skip(span.start_col() as usize - 1)
        .take((span.end_col() - span.start_col()) as usize)
        .collect()
}
