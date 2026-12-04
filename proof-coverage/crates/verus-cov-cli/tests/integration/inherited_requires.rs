//! Requires clauses inherited from a trait method declared outside the
//! Target_Crate (Requirements 14.1, 14.3, 15.7), on
//! `tests/fixtures/inherited_requires`: two implementations of vstd's
//! `ResourceAlgebra`, whose `valid_op` inherits `Self::op(a, b).valid()` from
//! the declaration in vstd. `Never::valid` is always false, so that clause is
//! unsatisfiable; `Always::valid` is always true. Neither `valid_op` has a
//! requires clause of its own, so the inherited clause is all their
//! Precondition_Checks test, and it is not a Source_Element: the warning
//! lists it with a null span.

use crate::harness::{Fixture, require_tools};
use crate::unsat_preconditions::Facts;
use std::collections::BTreeMap;
use std::path::Path;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::check::CheckResult;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::ids::{CheckId, FunctionId};
use verus_cov_model::report::{PreconditionSatisfiability, VacuityWarning};
use verus_cov_model::source::ElementKind;

const FIXTURE: &str = "inherited_requires";

#[test]
fn an_unsatisfiable_inherited_requires_clause_gets_a_warning() {
    let tools = require_tools!();
    let fixture = Fixture::copy(FIXTURE);
    let before = fixture.snapshot();

    let out = fixture.run(&tools).output();

    out.assert_exit(ExitStatus::Success);
    let report = out.report();
    let f = Facts::new(&fixture, &report);
    let never = f.function("<Never as ResourceAlgebra>::valid_op");
    let always = f.function("<Always as ResourceAlgebra>::valid_op");
    for function in [&never, &always] {
        assert!(
            !report.source_elements.iter().any(|e| {
                e.owning_function.as_ref() == Some(function)
                    && e.kind == ElementKind::RequiresClause
            }),
            "{function} has no requires clause of its own"
        );
    }

    // One unsatisfiable_preconditions warning, for `Never::valid_op`, with
    // the inherited clause's null span (14.3, 15.7).
    let warned: Vec<(&FunctionId, &Vec<_>, &CheckId)> = report
        .vacuity_warnings
        .as_ref()
        .expect("vacuity_warnings")
        .iter()
        .filter_map(|w| match w {
            VacuityWarning::UnsatisfiablePreconditions {
                function,
                requires_spans,
                check,
            } => Some((function, requires_spans, check)),
            _ => None,
        })
        .collect();
    assert_eq!(warned.len(), 1, "{warned:#?}");
    let (function, requires_spans, check) = warned[0];
    assert_eq!(function, &never);
    assert_eq!(requires_spans, &vec![None]);
    let record = f.check(check);
    f.assert_precondition_record(record, &never);
    assert_eq!(record.result, CheckResult::Unsat);

    // A Precondition_Check for exactly the two functions with requires
    // clauses, inherited ones included (14.1): unsatisfiable for `Never`,
    // not for `Always`.
    let results: BTreeMap<&FunctionId, (PreconditionSatisfiability, Option<&CheckId>)> = report
        .precondition_satisfiability
        .as_ref()
        .expect("precondition_satisfiability")
        .iter()
        .map(|p| (p.function(), (p.satisfiability(), p.check())))
        .collect();
    assert_eq!(
        results.keys().copied().collect::<Vec<_>>(),
        {
            let mut v = vec![&always, &never];
            v.sort();
            v
        },
        "{results:#?}"
    );
    assert_eq!(
        results[&never],
        (PreconditionSatisfiability::Unsatisfiable, Some(check))
    );
    let (sat, always_check) = results[&always];
    assert_ne!(sat, PreconditionSatisfiability::Unsatisfiable);
    let always_record = f.check(always_check.expect("a Check_Record"));
    f.assert_precondition_record(always_record, &always);
    assert_ne!(always_record.result, CheckResult::Unsat);

    before.assert_unchanged(&fixture.snapshot(), &[Path::new(REPORT_OUTPUT_PATH)]);
}
