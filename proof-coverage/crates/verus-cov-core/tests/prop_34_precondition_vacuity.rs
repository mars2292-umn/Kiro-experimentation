// Feature: verus-cov, Property 34: Precondition vacuity emits a warning exactly on unsat and changes no status
//
// For all precondition results, a Vacuity_Warning of kind
// unsatisfiable_preconditions is emitted exactly when the Precondition_Check
// returned Unsat, carrying the function, its requires-clause spans in span
// order, and the Check_Record id, and no Obligation_Status or Element_Status
// changes for any precondition result.
// Validates: Requirements 14.3, 14.4, 14.5
//
// Inputs: generated source models (`gen_source`) classified by the real
// Trust_Mapper, random exclusion sets, counts of requires clauses inherited
// from trait declarations outside the crate, per-function resource limits,
// and a `MockSolver` that scripts each precondition query with one of the six
// Check results or makes it fail to open. The oracle selects functions and
// derives every expected value from Requirement 14 and the model directly; it
// shares no code with `vacuity/precondition.rs`.
//
// "Changes no status" (14.3, 14.5) is checked at the level the API offers
// before the Core_Analyzer exists (task 9.1): the outcome is destructured
// without `..`, so a status field added to it fails to compile; the inputs are
// shared references and compare equal after the run; and no Obligation_Query
// is opened and no Initial_Check runs, so no Check that could decide a status
// happens. Whether the analyzer leaves statuses unchanged when it merges this
// outcome belongs to the analyzer's tests.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::solver_api::{QueryError, QueryRef, SolverProvider, SolverSession};
use verus_cov_core::vacuity::precondition::{
    PreconditionInput, PreconditionOutcome, run_precondition_checks,
};
use verus_cov_model::check::{CheckKind, CheckResult};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::report::{PreconditionSatisfiability, VacuityWarning};
use verus_cov_model::source::{
    ElementKind, ExclusionSet, FunctionClass, SourceFunction, SourceModel, TraitDeclaration,
    TrustMap,
};
use verus_cov_model::span::SourceSpan;
use verus_cov_testkit::gen_source::{SourceParams, source_model};
use verus_cov_testkit::mock_solver::{MockSolver, QueryKey, Scripted, SessionScript, labels};
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};

/// What the precondition query of one function does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Script {
    Returns(CheckResult),
    FailsToOpen,
}

const RESULTS: [CheckResult; 7] = [
    CheckResult::Sat,
    CheckResult::Unsat,
    CheckResult::Unknown,
    CheckResult::Incomplete,
    CheckResult::ResourceLimitExceeded,
    CheckResult::SolverError,
    CheckResult::Stopped,
];

/// Per-function choices, indexed by the function's position in the model.
#[derive(Debug, Clone)]
struct Choice {
    excluded: bool,
    outside_requires: usize,
    rlimit: Option<u64>,
    script: Script,
}

fn choice() -> impl Strategy<Value = Choice> {
    let script = prop_oneof![
        6 => prop::sample::select(RESULTS.to_vec()).prop_map(Script::Returns),
        1 => Just(Script::FailsToOpen),
    ];
    (
        prop::bool::weighted(0.2),
        prop_oneof![2 => Just(0usize), 1 => 1usize..4],
        prop::option::weighted(0.7, 1u64..2_000_000_000),
        script,
    )
        .prop_map(|(excluded, outside_requires, rlimit, script)| Choice {
            excluded,
            outside_requires,
            rlimit,
            script,
        })
}

#[derive(Debug, Clone)]
struct Case {
    model: SourceModel,
    choices: Vec<Choice>,
    /// An excluded identifier the model does not have.
    stray_exclusion: bool,
    seed: u32,
}

fn case() -> impl Strategy<Value = Case> {
    (
        source_model(SourceParams {
            max_functions: 10,
            ..SourceParams::default()
        }),
        prop::collection::vec(choice(), 10),
        any::<bool>(),
        any::<u32>(),
    )
        .prop_map(|(model, choices, stray_exclusion, seed)| Case {
            model,
            choices,
            stray_exclusion,
            seed,
        })
}

/// The run's inputs, built from a case.
struct Inputs {
    model: SourceModel,
    exclusions: ExclusionSet,
    trust: TrustMap,
    outside: BTreeMap<FunctionId, usize>,
    rlimits: BTreeMap<FunctionId, u64>,
    scripts: BTreeMap<FunctionId, Script>,
    element_spans: BTreeMap<ElementId, Option<SourceSpan>>,
    function_spans: BTreeMap<FunctionId, Option<SourceSpan>>,
    seed: u32,
}

fn inputs(c: &Case) -> Inputs {
    let m = &c.model;
    let choice = |i: usize| &c.choices[i % c.choices.len()];
    let mut exclusions: ExclusionSet = m
        .functions
        .iter()
        .enumerate()
        .filter(|(i, _)| choice(*i).excluded)
        .map(|(_, f)| f.id.clone())
        .collect();
    if c.stray_exclusion {
        exclusions.insert(FunctionId::new("crate::not_in_the_model"));
    }
    let trust = SyntaxTrustMapper.classify(m, &exclusions);
    let per_fn = |pick: &dyn Fn(&Choice) -> Option<u64>| -> BTreeMap<FunctionId, u64> {
        m.functions
            .iter()
            .enumerate()
            .filter_map(|(i, f)| pick(choice(i)).map(|v| (f.id.clone(), v)))
            .collect()
    };
    Inputs {
        exclusions,
        trust,
        outside: per_fn(&|c| (c.outside_requires > 0).then_some(c.outside_requires as u64))
            .into_iter()
            .map(|(f, n)| (f, n as usize))
            .collect(),
        rlimits: per_fn(&|c| c.rlimit),
        scripts: m
            .functions
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id.clone(), choice(i).script))
            .collect(),
        element_spans: m
            .elements
            .iter()
            .map(|e| (e.id.clone(), e.span.span.clone()))
            .collect(),
        function_spans: m
            .functions
            .iter()
            .map(|f| (f.id.clone(), f.span.span.clone()))
            .collect(),
        seed: c.seed,
        model: m.clone(),
    }
}

// ---------------------------------------------------------------------------
// Oracle (Requirement 14, from the model)
// ---------------------------------------------------------------------------

/// A function's own requires clauses: written in its declaration, so not a
/// closure's or an assert-by proof's (`in_body`).
fn own_requires<'m>(m: &'m SourceModel, f: &'m SourceFunction) -> Vec<&'m ElementId> {
    let kinds: BTreeMap<&ElementId, (ElementKind, bool)> = m
        .elements
        .iter()
        .map(|e| (&e.id, (e.kind, e.in_body)))
        .collect();
    f.elements
        .iter()
        .filter(|e| kinds.get(e) == Some(&(ElementKind::RequiresClause, false)))
        .collect()
}

/// The span order of Requirement 14.3 (file path by byte value, start line,
/// start column; then the end, for a total order), null spans last.
fn span_key(s: &Option<SourceSpan>) -> (bool, Vec<u8>, u32, u32, u32, u32) {
    match s {
        Some(s) => (
            false,
            s.file().as_bytes().to_vec(),
            s.start_line(),
            s.start_col(),
            s.end_line(),
            s.end_col(),
        ),
        None => (true, vec![], 0, 0, 0, 0),
    }
}

/// The functions 14.1 selects, with their requires spans in 14.3's order.
fn expected_selection(i: &Inputs) -> BTreeMap<FunctionId, Vec<Option<SourceSpan>>> {
    let m = &i.model;
    let by_id: BTreeMap<&FunctionId, &SourceFunction> =
        m.functions.iter().map(|f| (&f.id, f)).collect();
    let mut out = BTreeMap::new();
    for f in &m.functions {
        let class = i.trust.functions.get(&f.id).map(|t| t.class);
        let verified = matches!(
            class,
            Some(FunctionClass::Verified | FunctionClass::ContainsAssume)
        ) && !i.exclusions.contains(&f.id)
            && f.has_body;
        if !verified {
            continue;
        }
        let mut spans: Vec<Option<SourceSpan>> = own_requires(m, f)
            .into_iter()
            .map(|e| i.element_spans[e].clone())
            .collect();
        match f.implements.as_ref().map(|l| &l.declaration) {
            Some(TraitDeclaration::InTargetCrate { function }) => {
                if let Some(decl) = by_id.get(function) {
                    spans.extend(
                        own_requires(m, decl)
                            .into_iter()
                            .map(|e| i.element_spans[e].clone()),
                    );
                }
            }
            Some(TraitDeclaration::OutsideTargetCrate) => {
                let n = i.outside.get(&f.id).copied().unwrap_or(0);
                spans.extend((0..n).map(|_| None));
            }
            Some(TraitDeclaration::Unknown) | None => {}
        }
        if !spans.is_empty() {
            spans.sort_by_key(span_key);
            out.insert(f.id.clone(), spans);
        }
    }
    out
}

fn check_id(f: &FunctionId) -> String {
    format!("check:precondition:{}", f.as_str())
}

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

/// Records every open attempt, including the ones that fail.
struct Recording {
    inner: MockSolver,
    attempts: Vec<QueryKey>,
}

impl SolverProvider for Recording {
    fn open(&mut self, query: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
        self.attempts.push(QueryKey::of(query));
        self.inner.open(query)
    }
}

fn solver(i: &Inputs) -> Recording {
    let mut s = MockSolver::new();
    for (f, script) in &i.scripts {
        let key = QueryKey::Precondition(f.clone());
        match script {
            Script::Returns(r) => {
                // Resources 0, so no Resource_Limit turns the result into
                // resource_limit_exceeded.
                s.script(
                    key,
                    SessionScript::new(labels::<[&str; 0], &str>([]))
                        .otherwise(Scripted::new(*r).resources(0)),
                );
            }
            Script::FailsToOpen => {
                s.fail_open(
                    key,
                    QueryError::Unavailable {
                        reason: "no main body query".into(),
                    },
                );
            }
        }
    }
    Recording {
        inner: s,
        attempts: vec![],
    }
}

fn run(i: &Inputs, solver: &mut Recording) -> PreconditionOutcome {
    let element_span = |e: &ElementId| i.element_spans.get(e).cloned().flatten();
    let function_span = |f: &FunctionId| i.function_spans.get(f).cloned().flatten();
    let input = PreconditionInput {
        source: &i.model,
        trust: &i.trust,
        exclusions: &i.exclusions,
        outside_trait_requires: &i.outside,
        function_rlimits: &i.rlimits,
        element_span: &element_span,
        function_span: &function_span,
        seed: i.seed,
    };
    run_precondition_checks(&input, solver)
}

/// Every property of one case; `Err` names the first violation.
fn check_case(c: &Case) -> Result<(), String> {
    let i = inputs(c);
    let (model_before, trust_before) = (i.model.clone(), i.trust.clone());
    let mut solver = solver(&i);
    let outcome = run(&i, &mut solver);
    // No field beyond these four: the outcome carries no status (14.5).
    let PreconditionOutcome {
        results,
        check_records,
        warnings,
        diagnostics,
    } = outcome;
    let selected = expected_selection(&i);

    // Exactly the selected functions are checked, once each (14.1).
    let attempted: Vec<QueryKey> = solver.attempts.clone();
    let want: Vec<QueryKey> = selected
        .keys()
        .map(|f| QueryKey::Precondition(f.clone()))
        .collect();
    if attempted != want {
        return Err(format!("opened {attempted:?}, expected {want:?}"));
    }
    // One Check per opened query: no Label, the function's limit, the seed.
    let calls = solver.inner.calls();
    let opened: Vec<&FunctionId> = selected
        .keys()
        .filter(|f| i.scripts[*f] != Script::FailsToOpen)
        .collect();
    if calls.len() != opened.len() {
        return Err(format!(
            "{} Checks for {} queries",
            calls.len(),
            opened.len()
        ));
    }
    for (call, f) in calls.iter().zip(&opened) {
        if call.query != QueryKey::Precondition((*f).clone()) {
            return Err(format!(
                "Check of {:?} where {f:?} was expected",
                call.query
            ));
        }
        if !call.enabled.is_empty() {
            return Err(format!("{f:?}: Labels enabled {:?}", call.enabled));
        }
        if call.rlimit != i.rlimits.get(*f).copied() {
            return Err(format!("{f:?}: limit {:?}", call.rlimit));
        }
        if call.seed != i.seed {
            return Err(format!("{f:?}: seed {}", call.seed));
        }
        if call.kind != verus_cov_testkit::mock_solver::CallKind::CheckWithLabels {
            return Err(format!("{f:?}: an Initial_Check ran"));
        }
    }

    // One result per selected function, sorted, with the right value.
    let got: Vec<&FunctionId> = results.iter().map(|r| r.function()).collect();
    if got != selected.keys().collect::<Vec<_>>() {
        return Err(format!("results for {got:?}"));
    }
    let mut want_warnings = vec![];
    let mut want_records = vec![];
    let mut want_diagnostic_spans = vec![];
    for r in &results {
        let f = r.function();
        let (want, checked) = match i.scripts[f] {
            Script::Returns(CheckResult::Sat) => (PreconditionSatisfiability::Satisfiable, true),
            Script::Returns(CheckResult::Unsat) => {
                want_warnings.push(VacuityWarning::UnsatisfiablePreconditions {
                    function: f.clone(),
                    requires_spans: selected[f].clone(),
                    check: verus_cov_model::ids::CheckId::new(check_id(f)),
                });
                (PreconditionSatisfiability::Unsatisfiable, true)
            }
            Script::Returns(
                reason @ (CheckResult::Unknown
                | CheckResult::Incomplete
                | CheckResult::ResourceLimitExceeded
                | CheckResult::SolverError),
            ) => (PreconditionSatisfiability::Unknown { reason }, true),
            Script::Returns(CheckResult::Stopped) => {
                want_diagnostic_spans.push(i.function_spans[f].clone());
                (PreconditionSatisfiability::NotChecked, false)
            }
            Script::FailsToOpen => {
                want_diagnostic_spans.push(i.function_spans[f].clone());
                (PreconditionSatisfiability::NotChecked, false)
            }
        };
        if r.satisfiability() != want {
            return Err(format!(
                "{f:?}: {:?}, expected {want:?}",
                r.satisfiability()
            ));
        }
        let want_check = checked.then(|| check_id(f));
        if r.check().map(|c| c.as_str().to_owned()) != want_check {
            return Err(format!("{f:?}: check {:?}", r.check()));
        }
        if let Script::Returns(result) = i.scripts[f] {
            want_records.push((check_id(f), f.clone(), result));
        }
    }

    // A warning exactly for each unsat result (14.3), none otherwise (14.4,
    // 14.5), sorted by function.
    if warnings != want_warnings {
        return Err(format!("warnings {warnings:?}, expected {want_warnings:?}"));
    }

    // One Check_Record per Check that ran, naming the function (14.7).
    want_records.sort();
    let got_records: Vec<(String, FunctionId, CheckResult)> = check_records
        .iter()
        .map(|r| {
            (
                r.id.as_str().to_owned(),
                r.function.clone().unwrap(),
                r.result,
            )
        })
        .collect();
    if got_records != want_records {
        return Err(format!(
            "records {got_records:?}, expected {want_records:?}"
        ));
    }
    for r in &check_records {
        let f = r.function.as_ref().unwrap();
        if r.kind != CheckKind::Precondition
            || r.obligation.is_some()
            || !r.enabled_labels.is_empty()
            || r.resource_limit != i.rlimits.get(f).copied()
            || r.resources_consumed != 0
        {
            return Err(format!("record {r:?}"));
        }
    }

    // A not-possible Diagnostic with the function's span for each function
    // not checked (14.6), and no other Diagnostic.
    let mut got_spans: Vec<Option<SourceSpan>> = vec![];
    for d in &diagnostics {
        if d.kind() != DiagnosticKind::PreconditionCheckNotPossible {
            return Err(format!("unexpected Diagnostic {d:?}"));
        }
        got_spans.push(d.span().cloned());
    }
    got_spans.sort_by_key(span_key);
    want_diagnostic_spans.sort_by_key(span_key);
    if got_spans != want_diagnostic_spans {
        return Err(format!(
            "Diagnostic spans {got_spans:?}, expected {want_diagnostic_spans:?}"
        ));
    }

    // The inputs are unchanged.
    if i.model != model_before || i.trust != trust_before {
        return Err("the inputs changed".into());
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_warning_exactly_on_unsat_and_no_status_changes(c in case()) {
        if let Err(e) = check_case(&c) {
            prop_assert!(false, "{}", e);
        }
    }
}

/// The generated cases reach the cases the property is about.
#[test]
fn generated_cases_cover_every_result_and_selection_rule() {
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    let mut seen = BTreeSet::new();
    for _ in 0..1500 {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        let i = inputs(&c);
        let selected = expected_selection(&i);
        for (f, spans) in &selected {
            match i.scripts[f] {
                Script::Returns(r) => {
                    seen.insert(format!("{r:?}"));
                }
                Script::FailsToOpen => {
                    seen.insert("fails to open".into());
                }
            }
            if spans.len() > 1 && i.scripts[f] == Script::Returns(CheckResult::Unsat) {
                seen.insert("unsat with several requires".into());
            }
            if spans.iter().any(Option::is_none) {
                seen.insert("a null requires span".into());
            }
            let sf = i.model.functions.iter().find(|x| &x.id == f).unwrap();
            match sf.implements.as_ref().map(|l| &l.declaration) {
                Some(TraitDeclaration::OutsideTargetCrate) if i.outside.contains_key(f) => {
                    seen.insert("requires inherited from outside".into());
                }
                Some(TraitDeclaration::InTargetCrate { .. })
                    if spans.len() > own_requires(&i.model, sf).len() =>
                {
                    seen.insert("requires inherited from the crate".into());
                }
                _ => {}
            }
            if !i.rlimits.contains_key(f) {
                seen.insert("no limit".into());
            }
        }
        for f in &i.model.functions {
            if i.exclusions.contains(&f.id) && !own_requires(&i.model, f).is_empty() {
                seen.insert("excluded with requires".into());
            }
            let in_body_requires = i.model.elements.iter().any(|e| {
                e.function.as_ref() == Some(&f.id)
                    && e.kind == ElementKind::RequiresClause
                    && e.in_body
            });
            if in_body_requires && own_requires(&i.model, f).is_empty() && f.has_body {
                seen.insert("only a closure's requires".into());
            }
        }
    }
    for want in [
        "Sat",
        "Unsat",
        "Unknown",
        "ResourceLimitExceeded",
        "SolverError",
        "Stopped",
        "fails to open",
        "unsat with several requires",
        "a null requires span",
        "requires inherited from outside",
        "requires inherited from the crate",
        "no limit",
        "excluded with requires",
        "only a closure's requires",
    ] {
        assert!(seen.contains(want), "never generated: {want}; saw {seen:?}");
    }
}
