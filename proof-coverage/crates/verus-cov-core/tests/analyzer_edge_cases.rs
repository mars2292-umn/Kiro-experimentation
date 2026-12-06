// Core_Analyzer edge cases (task 12.2; Requirements 8.6, 8.13, 9.6, 11.7,
// 11.9, and the cases the analyzer's own decisions add).
//
// Each test runs `CoreAnalyzer::analyze` on a scripted solver and checks the
// whole observable outcome against the requirement text: the Checks the
// solver saw (enabled Labels, Resource_Limit, seed), the Check_Records, the
// obligation fields (Initial_Core, Final_Core, ...), the Obligation_Statuses
// with their supporting Check_Records, the Element_Statuses, the
// Vacuity_Warnings, the Diagnostics and `time_budget_exhausted`.
//
// The run: functions `f` (requires clause `r`, statements `a` `b` `c` `d`,
// an in-body requires clause `z` of a closure), `g` (statement `x`), `h`
// (statement `y`), all Verified, every element Checked. Spans fix the
// Shrinking_Pass order of Requirement 8.2: `r` (line 5), `b` (10), `a`
// (20), `c` (30), then `d` and every other element (null spans, by
// identifier).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use verus_cov_core::analyzer::{
    Analysis, AnalyzerError, AnalyzerInput, AnalyzerSettings, CoreAnalyzer, SpanAccess,
};
use verus_cov_core::budget::{SimulatedClock, SystemClock, TimeBudget};
use verus_cov_core::check_ids;
use verus_cov_core::driver_api::{HypothesisMap, QueryAccess, RawObligation, UnsupportedConstruct};
use verus_cov_core::obligations::PickedSpan;
use verus_cov_core::solver_api::{
    CheckOutcome, InterruptHandle, Label, LabelSet, QueryError, QueryRef, SmtQuery, SolverProvider,
    SolverSession,
};
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::defaults::{check_limit, initial_check_limit};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ObligationKind, ProofObligation};
use verus_cov_model::report::{
    BodyIndependenceDetail, PreconditionSatisfiability, RequiresClauseRef, VacuityWarning,
};
use verus_cov_model::source::{
    DeclarationForm, ElementKind, ElementTrust, ExclusionSet, FunctionClass, FunctionMode,
    FunctionTrust, SourceFunction, SourceModel, SourceModelElement, SpanCandidates,
    TraitDeclaration, TraitLink, TrustClass, TrustMap,
};
use verus_cov_model::span::SourceSpan;
use verus_cov_model::status::{ElementStatus, ObligationStatus, StatusReason};

const SEED: u32 = 4242;
/// The Initial_Check's resource consumption: the Baseline_Cost.
const BASELINE: u64 = 20_000;
/// The Normal_Verus_Run limit of every obligation's query.
const NORMAL: u64 = 1_000;

// -- the scripted solver ----------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    query: String,
    initial: bool,
    enabled: LabelSet,
    rlimit: Option<u64>,
    seed: u32,
}

#[derive(Debug, Clone)]
struct Answer {
    result: CheckResult,
    core: Option<LabelSet>,
    duration: Duration,
}

fn answer(result: CheckResult) -> Answer {
    Answer {
        result,
        core: None,
        duration: Duration::ZERO,
    }
}

/// `(initial, enabled) -> answer`.
type Script = Rc<dyn Fn(bool, &LabelSet) -> Answer>;

/// Unsat exactly when every Label of `needed` is enabled. The Initial_Check
/// returns `core`; other unsat Checks return `other_core` (a core that may
/// omit enabled Labels, which Requirement 8.6 says to ignore).
fn needs(needed: &[&str], core: &[&str], other_core: Option<&[&str]>) -> Script {
    let needed = labels(needed);
    let core = labels(core);
    let other = other_core.map(labels);
    Rc::new(move |initial, enabled| {
        if needed.is_subset(enabled) {
            Answer {
                result: CheckResult::Unsat,
                core: if initial {
                    Some(core.clone())
                } else {
                    other.clone()
                },
                duration: Duration::ZERO,
            }
        } else {
            answer(CheckResult::Sat)
        }
    })
}

/// The Initial_Check is unsat with `core`; every other Check returns `rest`.
fn initial_unsat_then(core: &[&str], rest: CheckResult) -> Script {
    let core = labels(core);
    Rc::new(move |initial, _| {
        if initial {
            Answer {
                result: CheckResult::Unsat,
                core: Some(core.clone()),
                duration: Duration::ZERO,
            }
        } else {
            answer(rest)
        }
    })
}

#[derive(Default)]
struct Solver {
    scripts: BTreeMap<String, (LabelSet, Script)>,
    fail_open: BTreeSet<String>,
    calls: Rc<RefCell<Vec<Call>>>,
    opened: Rc<RefCell<Vec<String>>>,
    clock: Option<SimulatedClock>,
}

fn key(q: QueryRef<'_>) -> String {
    match q {
        QueryRef::Obligation(o) => o.as_str().to_owned(),
        QueryRef::Precondition(f) => format!("pre:{}", f.as_str()),
        QueryRef::ExternalUse(o) => format!("ext:{}", o.as_str()),
    }
}

impl Solver {
    fn script(&mut self, query: &str, all: &[&str], s: Script) -> &mut Self {
        self.scripts.insert(query.to_owned(), (labels(all), s));
        self
    }
    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }
    fn calls_for(&self, q: &str) -> Vec<Call> {
        self.calls().into_iter().filter(|c| c.query == q).collect()
    }
    fn opened(&self) -> Vec<String> {
        self.opened.borrow().clone()
    }
}

impl SolverProvider for Solver {
    fn open(&mut self, q: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
        let k = key(q);
        self.opened.borrow_mut().push(k.clone());
        if self.fail_open.contains(&k) {
            return Err(QueryError::SolverStart {
                reason: "no solver".into(),
            });
        }
        let (all, script) = self
            .scripts
            .get(&k)
            .cloned()
            .unwrap_or_else(|| (LabelSet::new(), Rc::new(|_, _| answer(CheckResult::Sat))));
        Ok(Box::new(Session {
            key: k,
            all,
            script,
            calls: Rc::clone(&self.calls),
            clock: self.clock.clone(),
            stop: Arc::new(AtomicBool::new(false)),
        }))
    }
}

struct Session {
    key: String,
    all: LabelSet,
    script: Script,
    calls: Rc<RefCell<Vec<Call>>>,
    clock: Option<SimulatedClock>,
    stop: Arc<AtomicBool>,
}

impl Session {
    fn run(
        &mut self,
        initial: bool,
        enabled: LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        self.calls.borrow_mut().push(Call {
            query: self.key.clone(),
            initial,
            enabled: enabled.clone(),
            rlimit,
            seed,
        });
        let a = (self.script)(initial, &enabled);
        let stopped = |duration| CheckOutcome {
            result: CheckResult::Stopped,
            core: None,
            resources_consumed: 0,
            duration,
        };
        if self.stop.swap(false, Ordering::SeqCst) {
            return stopped(Duration::ZERO);
        }
        let duration = match &self.clock {
            Some(c) => {
                let moved = c.advance_until(a.duration, || self.stop.load(Ordering::SeqCst));
                if self.stop.swap(false, Ordering::SeqCst) && moved < a.duration {
                    return stopped(moved);
                }
                moved
            }
            None => a.duration,
        };
        // A Check that hits its limit consumes exactly the limit.
        let resources = match (a.result, rlimit) {
            (CheckResult::ResourceLimitExceeded, Some(l)) => l,
            _ if initial => BASELINE,
            _ => 7,
        };
        CheckOutcome {
            result: a.result,
            core: a.core,
            resources_consumed: resources,
            duration,
        }
    }
}

impl SolverSession for Session {
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
        let all = self.all.clone();
        self.run(true, all, rlimit, seed)
    }
    fn check_with_labels(
        &mut self,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome {
        self.run(false, enabled.clone(), rlimit, seed)
    }
    fn interrupt_handle(&self) -> InterruptHandle {
        let stop = Arc::clone(&self.stop);
        InterruptHandle::with_action(move || stop.store(true, Ordering::SeqCst))
    }
}

// -- the run's data ---------------------------------------------------------

#[derive(Default)]
struct Access(BTreeMap<ObligationId, Result<HypothesisMap, QueryError>>);

impl QueryAccess for Access {
    fn hypotheses(&self, o: &ObligationId) -> Result<HypothesisMap, QueryError> {
        self.0
            .get(o)
            .cloned()
            .unwrap_or(Err(QueryError::Unavailable {
                reason: "unknown".into(),
            }))
    }
    fn query(&self, _: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
        Err(QueryError::Unavailable {
            reason: "not used".into(),
        })
    }
}

fn label(n: &str) -> Label {
    Label::new(format!("L{n}"))
}

fn labels(names: &[&str]) -> LabelSet {
    names.iter().map(|n| label(n)).collect()
}

fn e(id: &str) -> ElementId {
    ElementId::new(id)
}

fn es(ids: &[&str]) -> Vec<ElementId> {
    ids.iter().map(|i| e(i)).collect()
}

fn o(id: &str) -> ObligationId {
    ObligationId::new(id)
}

fn fid(id: &str) -> FunctionId {
    FunctionId::new(id)
}

fn span(line: u32) -> SourceSpan {
    SourceSpan::new("src/lib.rs", line, 1, line, 9).unwrap()
}

fn map(labeled: &[&str], unlabelable: &[&str], unattributed: usize) -> HypothesisMap {
    HypothesisMap {
        labels: labeled.iter().map(|n| (e(n), label(n))).collect(),
        unlabelable: unlabelable
            .iter()
            .map(|n| (e(n), "an opaque construct".to_owned()))
            .collect(),
        unattributed_hypotheses: unattributed,
    }
}

fn raw(id: &str, kind: ObligationKind, owner: &str) -> RawObligation {
    RawObligation {
        id: o(id),
        goal_note: "note".into(),
        callee: None,
        kind,
        owning_function: Some(fid(owner)),
        goal_span: SpanCandidates {
            span: Some(span(100)),
            ..SpanCandidates::default()
        },
        pointer_width: None,
        normal_rlimit: Some(NORMAL),
    }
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
        elements: elements.iter().map(|n| e(n)).collect(),
        assume_sites: vec![],
        uninspected: vec![],
    }
}

struct World {
    source: SourceModel,
    trust: TrustMap,
    exclusions: ExclusionSet,
    access: Access,
    raw: Vec<RawObligation>,
    rlimits: BTreeMap<FunctionId, u64>,
    outside: BTreeMap<FunctionId, usize>,
    constructs: Vec<UnsupportedConstruct>,
    spans: BTreeMap<ElementId, SourceSpan>,
}

/// The elements of a function: (id, kind, in_body).
type Elements<'a> = &'a [(&'a str, ElementKind, bool)];

impl World {
    fn new() -> World {
        let mut w = World {
            source: SourceModel::default(),
            trust: TrustMap::default(),
            exclusions: ExclusionSet::new(),
            access: Access::default(),
            raw: vec![],
            rlimits: BTreeMap::new(),
            outside: BTreeMap::new(),
            constructs: vec![],
            spans: [("r", 5), ("b", 10), ("a", 20), ("c", 30)]
                .into_iter()
                .map(|(n, l)| (e(n), span(l)))
                .collect(),
        };
        use ElementKind::{ExecStatement as S, RequiresClause as R};
        w.function(
            "f",
            &[
                ("a", S, false),
                ("b", S, false),
                ("c", S, false),
                ("d", S, false),
                ("r", R, false),
                ("z", R, true),
            ],
        );
        w.function("g", &[("x", S, false)]);
        w.function("h", &[("y", S, false)]);
        w
    }

    fn function(&mut self, id: &str, elements: Elements<'_>) -> &mut SourceFunction {
        let ids: Vec<&str> = elements.iter().map(|(n, _, _)| *n).collect();
        for (n, kind, in_body) in elements {
            self.source.elements.push(SourceModelElement {
                id: e(n),
                kind: *kind,
                function: Some(fid(id)),
                span: SpanCandidates::default(),
                in_body: *in_body,
            });
            self.trust.elements.insert(
                e(n),
                ElementTrust {
                    class: TrustClass::Checked,
                    excluded_by_arguments: false,
                },
            );
        }
        self.trust.functions.insert(
            fid(id),
            FunctionTrust {
                class: FunctionClass::Verified,
                missing_ensures: None,
                trusted_base_reasons: vec![],
                assuming_attributes: vec![],
            },
        );
        self.source.functions.push(function(id, &ids));
        self.source.functions.last_mut().unwrap()
    }

    fn obligation(&mut self, r: RawObligation, m: Result<HypothesisMap, QueryError>) {
        self.access.0.insert(r.id.clone(), m);
        self.raw.push(r);
    }

    fn unsupported(&mut self, function: &str, kind: &str, line: u32) {
        self.constructs.push(UnsupportedConstruct {
            function: fid(function),
            kind: kind.into(),
            span: SpanCandidates {
                span: Some(span(line)),
                ..SpanCandidates::default()
            },
        });
    }

    fn analyze(
        &self,
        settings: AnalyzerSettings,
        solver: &mut Solver,
        budget: &mut TimeBudget,
    ) -> Result<Analysis, AnalyzerError> {
        let select = |c: &SpanCandidates| PickedSpan::direct(c.span.clone());
        let element = |id: &ElementId| self.spans.get(id).cloned();
        let function = |_: &FunctionId| None;
        let input = AnalyzerInput {
            source: &self.source,
            trust: &self.trust,
            exclusions: &self.exclusions,
            obligations: &self.raw,
            query_access: &self.access,
            function_rlimits: &self.rlimits,
            outside_trait_requires: &self.outside,
            unsupported_constructs: &self.constructs,
            spans: SpanAccess {
                select: &select,
                element: &element,
                function: &function,
            },
        };
        let result = CoreAnalyzer::new(settings).analyze(&input, solver, budget);
        // Requirement 19.1: one seed for every Check of the run.
        for c in solver.calls() {
            assert_eq!(c.seed, settings.seed, "{c:?}");
        }
        result
    }

    fn run(&self, solver: &mut Solver) -> Analysis {
        self.analyze(settings(), solver, &mut big_budget()).unwrap()
    }
}

fn settings() -> AnalyzerSettings {
    AnalyzerSettings {
        seed: SEED,
        ..AnalyzerSettings::default()
    }
}

fn big_budget() -> TimeBudget {
    TimeBudget::new(Duration::from_secs(3600), Arc::new(SystemClock::new()))
}

/// The Confirmation_Check and Shrink_Check limit for the scripted Baseline_Cost.
fn derived_limit() -> Option<u64> {
    Some(check_limit(
        AnalyzerSettings::default().cost_multiplier,
        BASELINE,
    ))
}

fn initial_limit() -> Option<u64> {
    initial_check_limit(Some(NORMAL))
}

// -- reading the analysis ---------------------------------------------------

fn status(a: &Analysis, ob: &str, el: &str) -> (ObligationStatus, Option<CheckId>) {
    let found: Vec<_> = a
        .result
        .obligation_statuses
        .iter()
        .filter(|s| s.obligation == o(ob) && s.element == e(el))
        .collect();
    assert_eq!(found.len(), 1, "statuses of ({ob}, {el}): {found:?}");
    (found[0].status, found[0].supporting_check.clone())
}

fn statused(a: &Analysis, ob: &str) -> Vec<ElementId> {
    a.result
        .obligation_statuses
        .iter()
        .filter(|s| s.obligation == o(ob))
        .map(|s| s.element.clone())
        .collect()
}

fn element(a: &Analysis, el: &str, category: ObligationCategory) -> ElementStatus {
    let found: Vec<_> = a
        .result
        .element_statuses
        .iter()
        .filter(|s| s.element == e(el) && s.category == category)
        .collect();
    assert_eq!(found.len(), 1, "{el} {category:?}: {found:?}");
    found[0].status
}

fn assumed(reason: StatusReason) -> ObligationStatus {
    ObligationStatus::assumed(reason).unwrap()
}

fn el_assumed(reason: StatusReason) -> ElementStatus {
    ElementStatus::assumed(reason).unwrap()
}

const NO_OCCURRENCE: ElementStatus = ElementStatus::Unused {
    reason: Some(StatusReason::NoHypothesisOccurrence),
};

fn ob<'a>(a: &'a Analysis, id: &str) -> &'a ProofObligation {
    a.result.obligations.iter().find(|x| x.id == o(id)).unwrap()
}

fn records<'a>(a: &'a Analysis, id: &str) -> Vec<&'a CheckRecord> {
    a.result
        .check_records
        .iter()
        .filter(|r| r.obligation.as_ref() == Some(&o(id)))
        .collect()
}

fn record<'a>(a: &'a Analysis, id: &CheckId) -> &'a CheckRecord {
    a.result
        .check_records
        .iter()
        .chain(&a.precondition_checks)
        .find(|r| &r.id == id)
        .unwrap_or_else(|| panic!("no Check_Record {}", id.as_str()))
}

fn initial(ob: &str) -> CheckId {
    check_ids::initial(&o(ob))
}

fn confirmation(ob: &str) -> CheckId {
    check_ids::confirmation(&o(ob))
}

fn shrink(ob: &str, index: usize) -> CheckId {
    check_ids::shrink(&o(ob), index)
}

/// Checks one Check_Record's kind, enabled Labels, result and limit.
fn assert_record(
    a: &Analysis,
    id: &CheckId,
    kind: CheckKind,
    enabled: &[&str],
    result: CheckResult,
    limit: Option<u64>,
) {
    let r = record(a, id);
    assert_eq!(r.kind, kind, "{}", id.as_str());
    assert_eq!(r.enabled_labels, es(enabled), "{}", id.as_str());
    assert_eq!(r.result, result, "{}", id.as_str());
    assert_eq!(r.resource_limit, limit, "{}", id.as_str());
}

/// The (initial, enabled, rlimit) of the Checks one query saw.
fn seen(s: &Solver, q: &str) -> Vec<(bool, LabelSet, Option<u64>)> {
    s.calls_for(q)
        .into_iter()
        .map(|c| (c.initial, c.enabled, c.rlimit))
        .collect()
}

fn diagnostics_of(a: &Analysis, kind: DiagnosticKind, needle: &str) -> usize {
    a.result
        .diagnostics
        .iter()
        .filter(|d| d.kind() == kind && d.message().contains(needle))
        .count()
}

fn body_warnings(a: &Analysis) -> Vec<&VacuityWarning> {
    a.vacuity_warnings
        .iter()
        .filter(|v| matches!(v, VacuityWarning::BodyIndependentPostcondition { .. }))
        .collect()
}

// -- the tests --------------------------------------------------------------

/// Requirements 7.3, 7.4, 8.13, 10.3, 15.2: an Initial_Check that returns an
/// empty core still gets its Confirmation_Check; the Shrinking_Pass runs no
/// Shrink_Check; every labeled element is Unused, backed by the
/// Confirmation_Check; the Final_Core is defined and empty, so a postcondition
/// is warned about as prelude_only. The same holds with shrinking disabled
/// (no Initial_Core Label to mark shrinking_disabled).
#[test]
fn an_empty_initial_core_is_confirmed_and_shrinks_nothing() {
    for shrinking_enabled in [true, false] {
        let mut w = World::new();
        w.obligation(
            raw("o1", ObligationKind::Postcondition, "f"),
            Ok(map(&["a", "b"], &[], 0)),
        );
        let mut s = Solver::default();
        s.script("o1", &["a", "b"], needs(&[], &[], None));
        let a = w
            .analyze(
                AnalyzerSettings {
                    shrinking_enabled,
                    ..settings()
                },
                &mut s,
                &mut big_budget(),
            )
            .unwrap();

        assert_eq!(
            seen(&s, "o1"),
            [
                (true, labels(&["a", "b"]), initial_limit()),
                (false, labels(&[]), derived_limit()),
            ]
        );
        assert_eq!(records(&a, "o1").len(), 2);
        assert_record(
            &a,
            &initial("o1"),
            CheckKind::Initial,
            &["a", "b"],
            CheckResult::Unsat,
            initial_limit(),
        );
        assert_record(
            &a,
            &confirmation("o1"),
            CheckKind::Confirmation,
            &[],
            CheckResult::Unsat,
            derived_limit(),
        );
        assert_eq!(record(&a, &initial("o1")).resources_consumed, BASELINE);

        let x = ob(&a, "o1");
        assert_eq!(x.initial_check, Some(CheckResult::Unsat));
        assert_eq!(x.baseline_cost, Some(BASELINE));
        assert_eq!(x.initial_core, Some(vec![]));
        assert_eq!(x.confirmation_check, Some(CheckResult::Unsat));
        assert_eq!(x.final_core, Some(vec![]));

        for el in ["a", "b"] {
            assert_eq!(
                status(&a, "o1", el),
                (ObligationStatus::Unused, Some(confirmation("o1")))
            );
            assert_eq!(
                element(&a, el, ObligationCategory::Spec),
                ElementStatus::Unused { reason: None }
            );
        }
        assert_eq!(statused(&a, "o1"), es(&["a", "b"]));
        for el in ["c", "d", "r", "x", "y", "z"] {
            assert_eq!(
                element(&a, el, ObligationCategory::Spec),
                NO_OCCURRENCE,
                "{el}"
            );
        }
        for el in ["a", "x"] {
            assert_eq!(element(&a, el, ObligationCategory::Safety), NO_OCCURRENCE);
            assert_eq!(
                element(&a, el, ObligationCategory::Unclassified),
                NO_OCCURRENCE
            );
        }
        assert_eq!(a.result.element_statuses.len(), 3 * 8);

        assert_eq!(
            body_warnings(&a),
            [&VacuityWarning::BodyIndependentPostcondition {
                obligation: o("o1"),
                function: Some(fid("f")),
                goal_span: Some(span(100)),
                detail: BodyIndependenceDetail::PreludeOnly,
                requires_clauses: vec![],
                check: confirmation("o1"),
            }],
            "shrinking enabled: {shrinking_enabled}"
        );
        assert!(!a.result.time_budget_exhausted);
        assert!(a.result.divergences.is_empty());
    }
}

/// Requirements 7.3, 10.3, 10.7: an Initial_Check that returns a core smaller
/// than the enabled Labels makes the Labels outside it Unused, backed by the
/// Confirmation_Check, and only the core's Labels get Shrink_Checks.
#[test]
fn a_smaller_initial_core_leaves_the_rest_unused() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b", "c"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o1", &["a", "b", "c"], needs(&["a"], &["a"], None));
    let a = w.run(&mut s);

    assert_eq!(
        seen(&s, "o1"),
        [
            (true, labels(&["a", "b", "c"]), initial_limit()),
            (false, labels(&["a"]), derived_limit()),
            (false, labels(&[]), derived_limit()),
        ]
    );
    assert_record(
        &a,
        &shrink("o1", 0),
        CheckKind::Shrink,
        &[],
        CheckResult::Sat,
        derived_limit(),
    );
    assert_eq!(
        status(&a, "o1", "a"),
        (ObligationStatus::Necessary, Some(shrink("o1", 0)))
    );
    for el in ["b", "c"] {
        assert_eq!(
            status(&a, "o1", el),
            (ObligationStatus::Unused, Some(confirmation("o1")))
        );
    }
    let x = ob(&a, "o1");
    assert_eq!(x.initial_core, Some(es(&["a"])));
    assert_eq!(x.final_core, Some(es(&["a"])));
    assert_eq!(
        element(&a, "a", ObligationCategory::Spec),
        ElementStatus::Necessary
    );
    assert_eq!(
        element(&a, "b", ObligationCategory::Spec),
        ElementStatus::Unused { reason: None }
    );
}

/// Requirement 7.3 with the analyzer's contract check: an "unsat" Initial_Check
/// whose core names a Label that was not enabled cannot back a status. It is
/// recorded as solver_error, an Instrumentation_Divergence, and nothing more
/// runs for that obligation.
#[test]
fn an_initial_core_outside_the_enabled_labels_is_a_divergence() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o1", &["a", "b"], needs(&[], &["a", "zz"], None));
    let a = w.run(&mut s);
    assert_eq!(s.calls_for("o1").len(), 1);
    assert_record(
        &a,
        &initial("o1"),
        CheckKind::Initial,
        &["a", "b"],
        CheckResult::SolverError,
        initial_limit(),
    );
    assert_eq!(ob(&a, "o1").initial_core, None);
    assert_eq!(a.result.divergences.len(), 1);
    assert_eq!(
        a.result.divergences[0].initial_check_result,
        CheckResult::SolverError
    );
    for el in ["a", "b"] {
        assert_eq!(
            status(&a, "o1", el),
            (
                assumed(StatusReason::InstrumentationDivergence),
                Some(initial("o1"))
            )
        );
    }
}

/// Requirements 8.2, 8.3, 8.5, 8.6, 8.11, 8.13: a Shrink_Check that returns
/// unsat with a core omitting other enabled Labels removes only the processed
/// Label; every other Label keeps its own Shrink_Check, one per Label, in
/// span order, and the last unsat Shrink_Check backs the Final_Core.
#[test]
fn a_smaller_shrink_core_removes_only_the_processed_label() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b", "c", "d"], &[], 0)),
    );
    let mut s = Solver::default();
    // Unsat while b is enabled; every unsat Shrink_Check claims the core {b}.
    s.script(
        "o1",
        &["a", "b", "c", "d"],
        needs(&["b"], &["a", "b", "c", "d"], Some(&["b"])),
    );
    let a = w.run(&mut s);

    // Order: b (line 10), a (20), c (30), d (null span).
    assert_eq!(
        seen(&s, "o1"),
        [
            (true, labels(&["a", "b", "c", "d"]), initial_limit()),
            (false, labels(&["a", "b", "c", "d"]), derived_limit()),
            (false, labels(&["a", "c", "d"]), derived_limit()),
            (false, labels(&["b", "c", "d"]), derived_limit()),
            (false, labels(&["b", "d"]), derived_limit()),
            (false, labels(&["b"]), derived_limit()),
        ]
    );
    assert_eq!(
        status(&a, "o1", "b"),
        (ObligationStatus::Necessary, Some(shrink("o1", 0)))
    );
    assert_eq!(
        status(&a, "o1", "a"),
        (ObligationStatus::Redundant, Some(shrink("o1", 1)))
    );
    assert_eq!(
        status(&a, "o1", "c"),
        (ObligationStatus::Redundant, Some(shrink("o1", 2)))
    );
    assert_eq!(
        status(&a, "o1", "d"),
        (ObligationStatus::Redundant, Some(shrink("o1", 3)))
    );
    assert_record(
        &a,
        &shrink("o1", 2),
        CheckKind::Shrink,
        &["b", "d"],
        CheckResult::Unsat,
        derived_limit(),
    );
    assert_record(
        &a,
        &shrink("o1", 3),
        CheckKind::Shrink,
        &["b"],
        CheckResult::Unsat,
        derived_limit(),
    );
    assert_eq!(ob(&a, "o1").final_core, Some(es(&["b"])));
    assert_eq!(records(&a, "o1").len(), 6);
    for el in ["a", "c", "d"] {
        assert_eq!(
            element(&a, el, ObligationCategory::Spec),
            ElementStatus::Redundant
        );
    }
}

/// Requirements 7.10, 8.10, 8.11, 9.3, 9.7, 14.2, 15.2: with a zero
/// Time_Budget, every obligation still runs its Initial and
/// Confirmation_Checks and no Shrink_Check starts; Initial_Core elements are
/// budget_exhausted with no supporting Check, the rest Unused; the Final_Core
/// is the Initial_Core, backed by the Confirmation_Check (so a postcondition
/// proved by its requires clause is still warned about); Precondition_Checks
/// still run.
#[test]
fn a_zero_time_budget_runs_no_shrink_check_anywhere() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b", "c"], &[], 0)),
    );
    w.obligation(
        raw("o2", ObligationKind::Postcondition, "f"),
        Ok(map(&["a", "r"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Assertion, "g"),
        Ok(map(&["x"], &[], 0)),
    );
    w.rlimits.insert(fid("f"), 5_000);
    let mut s = Solver::default();
    s.script("o1", &["a", "b", "c"], needs(&["a"], &["a", "b"], None));
    s.script("o2", &["a", "r"], needs(&["r"], &["r"], None));
    s.script("o3", &["x"], Rc::new(|_, _| answer(CheckResult::Unknown)));
    s.script("pre:f", &[], Rc::new(|_, _| answer(CheckResult::Sat)));
    let mut budget = TimeBudget::new(Duration::ZERO, Arc::new(SimulatedClock::new()));
    let a = w.analyze(settings(), &mut s, &mut budget).unwrap();

    assert_eq!(s.calls_for("o1").len(), 2);
    assert_eq!(s.calls_for("o2").len(), 2);
    assert_eq!(s.calls_for("o3").len(), 1);
    assert!(
        a.result
            .check_records
            .iter()
            .all(|r| r.kind != CheckKind::Shrink)
    );

    for (ob_, el) in [("o1", "a"), ("o1", "b"), ("o2", "r")] {
        assert_eq!(
            status(&a, ob_, el),
            (assumed(StatusReason::BudgetExhausted), None)
        );
    }
    assert_eq!(
        status(&a, "o1", "c"),
        (ObligationStatus::Unused, Some(confirmation("o1")))
    );
    assert_eq!(
        status(&a, "o2", "a"),
        (ObligationStatus::Unused, Some(confirmation("o2")))
    );
    assert_eq!(ob(&a, "o1").final_core, Some(es(&["a", "b"])));
    assert_eq!(ob(&a, "o2").final_core, Some(es(&["r"])));
    assert!(a.result.time_budget_exhausted);
    assert_eq!(a.result.budget_exhausted_status_count(), 3);

    assert_eq!(
        body_warnings(&a),
        [&VacuityWarning::BodyIndependentPostcondition {
            obligation: o("o2"),
            function: Some(fid("f")),
            goal_span: Some(span(100)),
            detail: BodyIndependenceDetail::RequiresOnly,
            requires_clauses: vec![RequiresClauseRef {
                element: e("r"),
                span: Some(span(5)),
            }],
            check: confirmation("o2"),
        }]
    );
    // The Precondition_Check of f runs anyway, under f's largest limit.
    assert_eq!(seen(&s, "pre:f"), [(false, labels(&[]), Some(5_000))]);
    assert_eq!(a.preconditions.len(), 1);

    // Element_Statuses: a has a budget_exhausted status (11.2, 11.8); o3's
    // divergence makes x Assumed_Necessary (10.2 (c)) and nothing else: c is
    // Unused in o1, d and y occur in no query.
    assert_eq!(
        element(&a, "a", ObligationCategory::Spec),
        el_assumed(StatusReason::BudgetExhausted)
    );
    assert_eq!(
        element(&a, "x", ObligationCategory::Spec),
        el_assumed(StatusReason::InstrumentationDivergence)
    );
    assert_eq!(
        element(&a, "c", ObligationCategory::Spec),
        ElementStatus::Unused { reason: None }
    );
    for el in ["d", "y"] {
        assert_eq!(
            element(&a, el, ObligationCategory::Spec),
            NO_OCCURRENCE,
            "{el}"
        );
    }
}

/// Requirements 9.1, 9.6, 8.10: with shrinking disabled no Shrink_Check runs
/// in the whole run, even with Time_Budget to spare; Initial_Core elements
/// are shrinking_disabled with no supporting Check, the rest Unused; the
/// Final_Core is the Initial_Core; the Time_Budget is never exhausted.
#[test]
fn shrinking_disabled_runs_no_shrink_check_anywhere() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b", "c"], &[], 0)),
    );
    w.obligation(
        raw("o2", ObligationKind::Bounds, "g"),
        Ok(map(&["x"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o1", &["a", "b", "c"], needs(&["a"], &["a", "b"], None));
    s.script("o2", &["x"], needs(&["x"], &["x"], None));
    let mut budget = TimeBudget::new(Duration::ZERO, Arc::new(SimulatedClock::new()));
    let a = w
        .analyze(
            AnalyzerSettings {
                shrinking_enabled: false,
                ..settings()
            },
            &mut s,
            &mut budget,
        )
        .unwrap();

    assert_eq!(s.calls_for("o1").len(), 2);
    assert_eq!(s.calls_for("o2").len(), 2);
    assert!(
        a.result
            .check_records
            .iter()
            .all(|r| r.kind != CheckKind::Shrink)
    );
    for (ob_, el) in [("o1", "a"), ("o1", "b"), ("o2", "x")] {
        assert_eq!(
            status(&a, ob_, el),
            (assumed(StatusReason::ShrinkingDisabled), None)
        );
    }
    assert_eq!(
        status(&a, "o1", "c"),
        (ObligationStatus::Unused, Some(confirmation("o1")))
    );
    assert_eq!(ob(&a, "o1").final_core, Some(es(&["a", "b"])));
    assert_eq!(ob(&a, "o2").final_core, Some(es(&["x"])));
    assert!(!a.result.time_budget_exhausted);
    assert_eq!(a.result.budget_exhausted_status_count(), 0);
    assert_eq!(
        element(&a, "a", ObligationCategory::Spec),
        el_assumed(StatusReason::ShrinkingDisabled)
    );
    assert_eq!(
        element(&a, "c", ObligationCategory::Spec),
        ElementStatus::Unused { reason: None }
    );
    assert_eq!(
        element(&a, "x", ObligationCategory::Safety),
        el_assumed(StatusReason::ShrinkingDisabled)
    );
}

/// Requirements 7.1, 10.2 (a), 10.4, 10.5, 11.7, 11.4, 11.11, 15.6: a
/// function with constructs the analyzer cannot check runs no Check and
/// opens no session; each labeled or unlabelable element of each of its
/// obligations is unsupported_feature (before unlabelable, and untouched by
/// the Unattributed_Hypothesis replacement); one Diagnostic per construct with
/// its span and kind; the other functions' obligations run as usual.
#[test]
fn an_unsupported_function_is_reported_and_the_run_goes_on() {
    let mut w = World::new();
    w.unsupported("g", "an opaque block", 40);
    w.unsupported("g", "an inline assembly block", 41);
    w.obligation(
        raw("o1", ObligationKind::Postcondition, "g"),
        Ok(map(&["x", "a"], &["b"], 1)),
    );
    w.obligation(
        raw("o2", ObligationKind::Bounds, "g"),
        Ok(map(&["x"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o3", &["a", "b"], needs(&["a"], &["a", "b"], None));
    let a = w.run(&mut s);

    // Requirement 7.1: Checks for o3 only; f's Precondition_Check besides.
    assert_eq!(s.opened(), ["o3", "pre:f"]);
    assert!(records(&a, "o1").is_empty() && records(&a, "o2").is_empty());
    assert_eq!(records(&a, "o3").len(), 4);
    for id in ["o1", "o2"] {
        let x = ob(&a, id);
        assert_eq!(x.initial_check, None);
        assert_eq!(x.initial_core, None);
        assert_eq!(x.final_core, None);
    }
    assert_eq!(ob(&a, "o1").unattributed_hypotheses, 1);

    for el in ["x", "a", "b"] {
        assert_eq!(
            status(&a, "o1", el),
            (assumed(StatusReason::UnsupportedFeature), None),
            "{el}"
        );
    }
    assert_eq!(
        status(&a, "o2", "x"),
        (assumed(StatusReason::UnsupportedFeature), None)
    );
    assert_eq!(status(&a, "o3", "a").0, ObligationStatus::Necessary);
    assert_eq!(status(&a, "o3", "b").0, ObligationStatus::Redundant);

    // One Diagnostic per construct, with its span and kind (11.7).
    for (kind, line) in [("an opaque block", 40), ("an inline assembly block", 41)] {
        let d: Vec<_> = a
            .result
            .diagnostics
            .iter()
            .filter(|d| {
                d.kind() == DiagnosticKind::UnsupportedFeature && d.message().contains(kind)
            })
            .collect();
        assert_eq!(d.len(), 1, "{kind}");
        assert_eq!(d[0].span(), Some(&span(line)));
        assert!(d[0].message().contains("g"));
    }
    // The unlabelable element is recorded with its 5.6 Diagnostic; o1's
    // Final_Core is undefined, so its body independence cannot be checked.
    assert!(a.result.is_unlabelable(&o("o1"), &e("b")));
    assert_eq!(
        diagnostics_of(&a, DiagnosticKind::UnsupportedFeature, "unlabelable"),
        1
    );
    assert_eq!(
        diagnostics_of(&a, DiagnosticKind::BodyIndependenceCheckNotPossible, "o1"),
        1
    );
    assert!(body_warnings(&a).is_empty());

    // Spec: o1 has an Unattributed_Hypothesis, so 11.4 comes before 11.11
    // for elements with no Necessary or Assumed status there.
    assert_eq!(
        element(&a, "a", ObligationCategory::Spec),
        ElementStatus::Necessary
    );
    assert_eq!(
        element(&a, "b", ObligationCategory::Spec),
        el_assumed(StatusReason::UnsupportedFeature)
    );
    assert_eq!(
        element(&a, "c", ObligationCategory::Spec),
        el_assumed(StatusReason::UnattributedHypothesis)
    );
    // Safety: only o2, subject to 11.7 and with no Unattributed_Hypothesis.
    assert_eq!(
        element(&a, "x", ObligationCategory::Safety),
        el_assumed(StatusReason::UnsupportedFeature)
    );
    assert_eq!(
        element(&a, "d", ObligationCategory::Safety),
        el_assumed(StatusReason::UnsupportedFeature)
    );
    // Unclassified has no obligation at all.
    assert_eq!(
        element(&a, "d", ObligationCategory::Unclassified),
        NO_OCCURRENCE
    );
}

/// Requirements 7.5, 7.6, 7.9, 8.8, 10.8, 10.9, 11.8, 14.4, 15.6:
/// every Check returning unknown (and likewise resource_limit_exceeded or
/// solver_error), at each stage. An Initial_Check: a divergence and nothing
/// more. A Confirmation_Check: core_not_confirmed and no Final_Core. Every
/// Shrink_Check: Assumed with that result, each backed by its own Shrink_Check,
/// the Final_Core the Initial_Core. A Precondition_Check: unknown, no warning.
#[test]
fn every_check_unknown_at_every_stage() {
    for r in [
        CheckResult::Unknown,
        CheckResult::ResourceLimitExceeded,
        CheckResult::SolverError,
    ] {
        let reason = match r {
            CheckResult::Unknown => StatusReason::Unknown,
            CheckResult::ResourceLimitExceeded => StatusReason::ResourceLimitExceeded,
            _ => StatusReason::SolverError,
        };
        let mut w = World::new();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b"], &[], 0)),
        );
        w.obligation(
            raw("o2", ObligationKind::Postcondition, "f"),
            Ok(map(&["a", "r"], &[], 0)),
        );
        w.obligation(
            raw("o3", ObligationKind::Bounds, "f"),
            Ok(map(&["c", "d"], &[], 0)),
        );
        let mut s = Solver::default();
        s.script("o1", &["a", "b"], Rc::new(move |_, _| answer(r)));
        s.script("o2", &["a", "r"], initial_unsat_then(&["a", "r"], r));
        // Unsat with both Labels enabled (Initial and Confirmation_Check),
        // `r` for every Shrink_Check.
        s.script(
            "o3",
            &["c", "d"],
            Rc::new(move |initial, enabled: &LabelSet| {
                if *enabled == labels(&["c", "d"]) {
                    Answer {
                        result: CheckResult::Unsat,
                        core: initial.then(|| labels(&["c", "d"])),
                        duration: Duration::ZERO,
                    }
                } else {
                    answer(r)
                }
            }),
        );
        s.script("pre:f", &[], Rc::new(move |_, _| answer(r)));
        let a = w.run(&mut s);

        // o1: the Initial_Check only (7.9).
        assert_eq!(s.calls_for("o1").len(), 1, "{r:?}");
        assert_record(
            &a,
            &initial("o1"),
            CheckKind::Initial,
            &["a", "b"],
            r,
            initial_limit(),
        );
        let div: Vec<_> = a
            .result
            .divergences
            .iter()
            .filter(|d| d.obligation == o("o1"))
            .collect();
        assert_eq!(div.len(), 1);
        assert_eq!(
            (div[0].initial_check_result, &div[0].initial_check),
            (r, &initial("o1"))
        );
        for el in ["a", "b"] {
            assert_eq!(
                status(&a, "o1", el),
                (
                    assumed(StatusReason::InstrumentationDivergence),
                    Some(initial("o1"))
                )
            );
        }
        assert_eq!(ob(&a, "o1").confirmation_check, None);

        // o2: the core is not confirmed, so the Fallback_Pass shrinks from
        // every Label (8.15), each Shrink_Check keeping its Label (8.8); the
        // Final_Core rests on the Initial_Check.
        assert_eq!(s.calls_for("o2").len(), 4);
        assert_record(
            &a,
            &confirmation("o2"),
            CheckKind::Confirmation,
            &["a", "r"],
            r,
            derived_limit(),
        );
        assert_record(
            &a,
            &shrink("o2", 0),
            CheckKind::Shrink,
            &["a"],
            r,
            derived_limit(),
        );
        assert_record(
            &a,
            &shrink("o2", 1),
            CheckKind::Shrink,
            &["r"],
            r,
            derived_limit(),
        );
        assert_eq!(
            status(&a, "o2", "r"),
            (assumed(reason), Some(shrink("o2", 0)))
        );
        assert_eq!(
            status(&a, "o2", "a"),
            (assumed(reason), Some(shrink("o2", 1)))
        );
        assert_eq!(ob(&a, "o2").initial_core, Some(es(&["a", "r"])));
        assert_eq!(ob(&a, "o2").final_core, Some(es(&["a", "r"])));
        assert_eq!(
            diagnostics_of(&a, DiagnosticKind::BodyIndependenceCheckNotPossible, "o2"),
            0
        );
        assert!(body_warnings(&a).is_empty());

        // o3: one Shrink_Check per Label, each kept with its result (8.8).
        assert_eq!(
            seen(&s, "o3")[2..],
            [
                (false, labels(&["d"]), derived_limit()),
                (false, labels(&["c"]), derived_limit()),
            ]
        );
        assert_eq!(
            status(&a, "o3", "c"),
            (assumed(reason), Some(shrink("o3", 0)))
        );
        assert_eq!(
            status(&a, "o3", "d"),
            (assumed(reason), Some(shrink("o3", 1)))
        );
        assert_eq!(ob(&a, "o3").final_core, Some(es(&["c", "d"])));
        assert!(!a.result.time_budget_exhausted);

        // The Precondition_Check: unknown, with no warning (14.4).
        assert_eq!(
            a.preconditions[0].satisfiability(),
            PreconditionSatisfiability::Unknown { reason: r }
        );
        assert!(a.vacuity_warnings.is_empty());

        // Element_Statuses: the divergence reason comes first (11.8); it
        // does not reach the Spec elements outside o1's query.
        assert_eq!(
            element(&a, "a", ObligationCategory::Spec),
            el_assumed(StatusReason::InstrumentationDivergence)
        );
        assert_eq!(
            element(&a, "r", ObligationCategory::Spec),
            el_assumed(reason)
        );
        assert_eq!(element(&a, "x", ObligationCategory::Spec), NO_OCCURRENCE);
        assert_eq!(
            element(&a, "c", ObligationCategory::Safety),
            el_assumed(reason)
        );
        assert_eq!(element(&a, "a", ObligationCategory::Safety), NO_OCCURRENCE);
    }
}

/// An incomplete answer (Z3 gave up without refuting the query) at each
/// stage: like unknown for the Initial_Check (a divergence, 7.6), the
/// Confirmation_Check (the Fallback_Pass follows, 8.15) and the Precondition_Check
/// (unknown with that reason, 14.4); like sat for a Shrink_Check, whose
/// element is Necessary with the Shrink_Check as support and whose Label
/// stays in the Working_Core (8.7).
#[test]
fn an_incomplete_result_at_each_stage() {
    let r = CheckResult::Incomplete;
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b"], &[], 0)),
    );
    w.obligation(
        raw("o2", ObligationKind::Postcondition, "f"),
        Ok(map(&["a", "r"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Bounds, "f"),
        Ok(map(&["c", "d"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o1", &["a", "b"], Rc::new(move |_, _| answer(r)));
    s.script("o2", &["a", "r"], initial_unsat_then(&["a", "r"], r));
    s.script(
        "o3",
        &["c", "d"],
        Rc::new(move |initial, enabled: &LabelSet| {
            if *enabled == labels(&["c", "d"]) {
                Answer {
                    result: CheckResult::Unsat,
                    core: initial.then(|| labels(&["c", "d"])),
                    duration: Duration::ZERO,
                }
            } else {
                answer(r)
            }
        }),
    );
    s.script("pre:f", &[], Rc::new(move |_, _| answer(r)));
    let a = w.run(&mut s);

    // o1: a divergence, nothing after the Initial_Check.
    assert_eq!(s.calls_for("o1").len(), 1);
    assert_record(
        &a,
        &initial("o1"),
        CheckKind::Initial,
        &["a", "b"],
        r,
        initial_limit(),
    );
    assert!(
        a.result
            .divergences
            .iter()
            .any(|d| d.obligation == o("o1") && d.initial_check_result == r)
    );
    assert_eq!(
        status(&a, "o1", "a"),
        (
            assumed(StatusReason::InstrumentationDivergence),
            Some(initial("o1"))
        )
    );

    // o2: the core is not confirmed; the Fallback_Pass's incomplete
    // Shrink_Checks keep both Labels, as Necessary (8.15, 8.7).
    assert_eq!(s.calls_for("o2").len(), 4);
    assert_eq!(
        status(&a, "o2", "r"),
        (ObligationStatus::Necessary, Some(shrink("o2", 0)))
    );
    assert_eq!(ob(&a, "o2").final_core, Some(es(&["a", "r"])));

    // o3: each Shrink_Check incomplete, so both elements are Necessary and
    // both Labels stay: the second Shrink_Check disables only `c`.
    assert_eq!(
        seen(&s, "o3")[2..],
        [
            (false, labels(&["d"]), derived_limit()),
            (false, labels(&["c"]), derived_limit()),
        ]
    );
    assert_record(
        &a,
        &shrink("o3", 0),
        CheckKind::Shrink,
        &["d"],
        r,
        derived_limit(),
    );
    assert_eq!(
        status(&a, "o3", "c"),
        (ObligationStatus::Necessary, Some(shrink("o3", 0)))
    );
    assert_eq!(
        status(&a, "o3", "d"),
        (ObligationStatus::Necessary, Some(shrink("o3", 1)))
    );
    assert_eq!(ob(&a, "o3").final_core, Some(es(&["c", "d"])));
    assert_eq!(
        element(&a, "c", ObligationCategory::Safety),
        ElementStatus::Necessary
    );

    // The Precondition_Check: unknown with reason incomplete, no warning.
    assert_eq!(
        a.preconditions[0].satisfiability(),
        PreconditionSatisfiability::Unknown { reason: r }
    );
    assert!(a.vacuity_warnings.is_empty());
}

/// Requirement 7.5 for a sat Confirmation_Check, and the scripted stopped
/// result at each stage: a stopped Initial_Check is not unsat (a divergence),
/// a stopped Confirmation_Check is core_not_confirmed, and a stopped
/// Shrink_Check counts as not completed (10.2 (h)): its element is
/// budget_exhausted, its Label stays in the Working_Core, and the pass goes
/// on to the next Label while the Time_Budget lasts (8.14).
#[test]
fn stopped_and_sat_results_at_each_stage() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a"], &[], 0)),
    );
    w.obligation(
        raw("o2", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b"], &[], 0)),
    );
    w.obligation(
        raw("o4", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b", "c"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o1", &["a"], Rc::new(|_, _| answer(CheckResult::Stopped)));
    s.script(
        "o2",
        &["a", "b"],
        initial_unsat_then(&["a", "b"], CheckResult::Stopped),
    );
    s.script(
        "o3",
        &["a", "b"],
        initial_unsat_then(&["a", "b"], CheckResult::Sat),
    );
    // o4: b (processed first) is stopped; a and c are then removed.
    s.script(
        "o4",
        &["a", "b", "c"],
        Rc::new(|initial, enabled: &LabelSet| {
            if !initial && !enabled.contains(&label("b")) {
                answer(CheckResult::Stopped)
            } else {
                Answer {
                    result: CheckResult::Unsat,
                    core: initial.then(|| labels(&["a", "b", "c"])),
                    duration: Duration::ZERO,
                }
            }
        }),
    );
    let a = w.run(&mut s);

    assert_eq!(s.calls_for("o1").len(), 1);
    assert_eq!(
        status(&a, "o1", "a"),
        (
            assumed(StatusReason::InstrumentationDivergence),
            Some(initial("o1"))
        )
    );
    assert_eq!(
        a.result.divergences[0].initial_check_result,
        CheckResult::Stopped
    );

    // o2 and o3: the core is not confirmed, so the Fallback_Pass runs
    // (8.15), `b` first; stopped Shrink_Checks leave budget_exhausted (9.3),
    // sat ones Necessary (8.7).
    for (id, want) in [
        ("o2", (assumed(StatusReason::BudgetExhausted), None)),
        ("o3", (ObligationStatus::Necessary, Some(()))),
    ] {
        assert_eq!(s.calls_for(id).len(), 4, "{id}");
        assert_eq!(ob(&a, id).final_core, Some(es(&["a", "b"])));
        for (el, index) in [("b", 0), ("a", 1)] {
            assert_eq!(
                status(&a, id, el),
                (want.0, want.1.map(|()| shrink(id, index))),
                "{id} {el}"
            );
        }
    }

    assert_eq!(
        seen(&s, "o4")[2..],
        [
            (false, labels(&["a", "c"]), derived_limit()),
            (false, labels(&["b", "c"]), derived_limit()),
            (false, labels(&["b"]), derived_limit()),
        ]
    );
    assert_record(
        &a,
        &shrink("o4", 0),
        CheckKind::Shrink,
        &["a", "c"],
        CheckResult::Stopped,
        derived_limit(),
    );
    assert_eq!(
        status(&a, "o4", "b"),
        (assumed(StatusReason::BudgetExhausted), None)
    );
    assert_eq!(
        status(&a, "o4", "a"),
        (ObligationStatus::Redundant, Some(shrink("o4", 1)))
    );
    assert_eq!(
        status(&a, "o4", "c"),
        (ObligationStatus::Redundant, Some(shrink("o4", 2)))
    );
    assert_eq!(ob(&a, "o4").final_core, Some(es(&["b"])));
    assert!(!a.result.time_budget_exhausted);
}

/// Requirements 9.2, 9.3, 9.7, 9.8, 8.9, 8.10, 8.11, 7.10: the Time_Budget
/// runs out in the middle of one obligation's Shrinking_Pass. The Shrink_Check
/// in progress is recorded stopped, the rest of that pass and every later
/// Shrink_Check never start (and leave no record), completed statuses stand,
/// and the later obligations still run their Initial and Confirmation_Checks.
#[test]
fn the_budget_runs_out_mid_pass_and_later_obligations_still_run() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b", "c", "d"], &[], 0)),
    );
    w.obligation(
        raw("o2", ObligationKind::Assertion, "g"),
        Ok(map(&["x"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Bounds, "h"),
        Ok(map(&["y"], &[], 0)),
    );
    let clock = SimulatedClock::new();
    let mut s = Solver {
        clock: Some(clock.clone()),
        ..Solver::default()
    };
    // Every Check is unsat; each Shrink_Check takes 4 s of a 10 s budget.
    let slow: Script = Rc::new(|initial, _: &LabelSet| Answer {
        result: CheckResult::Unsat,
        core: initial.then(|| labels(&["a", "b", "c", "d"])),
        duration: if initial {
            Duration::from_secs(30)
        } else {
            Duration::from_secs(4)
        },
    });
    s.script("o1", &["a", "b", "c", "d"], slow);
    s.script("o2", &["x"], needs(&["x"], &["x"], None));
    s.script("o3", &["y"], Rc::new(|_, _| answer(CheckResult::Unknown)));
    let mut budget = TimeBudget::new(Duration::from_secs(10), Arc::new(clock));
    let a = w.analyze(settings(), &mut s, &mut budget).unwrap();

    // Order b, a, c, d: b and a are removed (8 s), c is stopped at 10 s.
    assert_eq!(s.calls_for("o1").len(), 5);
    assert_eq!(
        status(&a, "o1", "b"),
        (ObligationStatus::Redundant, Some(shrink("o1", 0)))
    );
    assert_eq!(
        status(&a, "o1", "a"),
        (ObligationStatus::Redundant, Some(shrink("o1", 1)))
    );
    for el in ["c", "d"] {
        assert_eq!(
            status(&a, "o1", el),
            (assumed(StatusReason::BudgetExhausted), None)
        );
    }
    assert_record(
        &a,
        &shrink("o1", 2),
        CheckKind::Shrink,
        &["d"],
        CheckResult::Stopped,
        derived_limit(),
    );
    assert_eq!(record(&a, &shrink("o1", 2)).duration_ms, 2_000);
    assert!(
        a.result
            .check_records
            .iter()
            .all(|r| r.id != shrink("o1", 3))
    );
    assert_eq!(records(&a, "o1").len(), 5);
    // 8.10 and 8.11: the Final_Core is the Initial_Core minus b and a, and
    // the last unsat Shrink_Check enabled exactly it.
    assert_eq!(ob(&a, "o1").final_core, Some(es(&["c", "d"])));
    assert_eq!(record(&a, &shrink("o1", 1)).enabled_labels, es(&["c", "d"]));

    // o2 runs Initial and Confirmation (30 s of Initial time is not counted).
    assert_eq!(s.calls_for("o2").len(), 2);
    assert_eq!(
        status(&a, "o2", "x"),
        (assumed(StatusReason::BudgetExhausted), None)
    );
    assert_eq!(s.calls_for("o3").len(), 1);
    assert_eq!(
        status(&a, "o3", "y").0,
        assumed(StatusReason::InstrumentationDivergence)
    );

    assert!(a.result.time_budget_exhausted);
    assert_eq!(a.result.budget_exhausted_status_count(), 3);
    assert_eq!(
        element(&a, "c", ObligationCategory::Spec),
        el_assumed(StatusReason::BudgetExhausted)
    );
    assert_eq!(
        element(&a, "b", ObligationCategory::Spec),
        ElementStatus::Redundant
    );
}

/// The analyzer's decision for an obligation whose query or session cannot
/// be obtained: one solver_error Initial_Check (its enabled Labels the ones
/// known, the Initial_Check limit, nothing consumed), an
/// Instrumentation_Divergence with a Diagnostic at the goal span, and the run
/// goes on; a postcondition among them gets the 15.6 Diagnostic.
#[test]
fn an_unavailable_query_or_session_is_a_solver_error_divergence() {
    let mut w = World::new();
    let mut no_limit = raw("o1", ObligationKind::Postcondition, "f");
    no_limit.normal_rlimit = None;
    w.obligation(
        no_limit,
        Err(QueryError::Unavailable {
            reason: "missing query".into(),
        }),
    );
    w.obligation(
        raw("o2", ObligationKind::Assertion, "f"),
        Ok(map(&["a"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Assertion, "g"),
        Ok(map(&["x"], &[], 0)),
    );
    let mut s = Solver::default();
    s.fail_open.insert("o2".into());
    s.script("o3", &["x"], needs(&["x"], &["x"], None));
    let a = w.run(&mut s);

    assert_eq!(s.opened(), ["o2", "o3", "pre:f"]);
    assert_record(
        &a,
        &initial("o1"),
        CheckKind::Initial,
        &[],
        CheckResult::SolverError,
        None,
    );
    assert_record(
        &a,
        &initial("o2"),
        CheckKind::Initial,
        &["a"],
        CheckResult::SolverError,
        initial_limit(),
    );
    for id in ["o1", "o2"] {
        assert_eq!(records(&a, id).len(), 1);
        assert_eq!(record(&a, &initial(id)).resources_consumed, 0);
        assert_eq!(ob(&a, id).initial_check, Some(CheckResult::SolverError));
        let d: Vec<_> = a
            .result
            .diagnostics
            .iter()
            .filter(|d| d.message().contains("could not check") && d.message().contains(id))
            .collect();
        assert_eq!(d.len(), 1, "{id}");
        assert_eq!(d[0].span(), Some(&span(100)));
    }
    assert!(statused(&a, "o1").is_empty(), "no Hypothesis is known");
    assert_eq!(
        status(&a, "o2", "a"),
        (
            assumed(StatusReason::InstrumentationDivergence),
            Some(initial("o2"))
        )
    );
    assert_eq!(a.result.divergences.len(), 2);
    assert_eq!(
        diagnostics_of(&a, DiagnosticKind::BodyIndependenceCheckNotPossible, "o1"),
        1
    );
    // o3 runs in full.
    assert_eq!(status(&a, "o3", "x").0, ObligationStatus::Necessary);
    assert_eq!(
        element(&a, "x", ObligationCategory::Spec),
        ElementStatus::Necessary
    );
    // o1's Hypotheses are unknown, so it counts as having an
    // Unattributed_Hypothesis (11.9).
    assert_eq!(
        element(&a, "d", ObligationCategory::Spec),
        el_assumed(StatusReason::UnattributedHypothesis)
    );
}

/// Requirements 10.5, 10.9, 11.4, 15.5: an obligation with an
/// Unattributed_Hypothesis has its Redundant and Unused statuses replaced by
/// unattributed_hypothesis, backed by the Check that would have backed them;
/// Necessary statuses stay; the body-independence check is blocked.
#[test]
fn an_unattributed_hypothesis_replaces_not_covered_statuses() {
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Postcondition, "f"),
        Ok(map(&["a", "b", "c", "r"], &[], 1)),
    );
    let mut s = Solver::default();
    // Needs a and r; the core omits c. Order: r (5), b (10), a (20).
    s.script(
        "o1",
        &["a", "b", "c", "r"],
        needs(&["a", "r"], &["a", "b", "r"], None),
    );
    let a = w.run(&mut s);

    assert_eq!(
        seen(&s, "o1")[2..],
        [
            (false, labels(&["a", "b"]), derived_limit()),
            (false, labels(&["a", "r"]), derived_limit()),
            (false, labels(&["r"]), derived_limit()),
        ]
    );
    assert_eq!(
        status(&a, "o1", "r"),
        (ObligationStatus::Necessary, Some(shrink("o1", 0)))
    );
    assert_eq!(
        status(&a, "o1", "b"),
        (
            assumed(StatusReason::UnattributedHypothesis),
            Some(shrink("o1", 1))
        )
    );
    assert_eq!(
        status(&a, "o1", "a"),
        (ObligationStatus::Necessary, Some(shrink("o1", 2)))
    );
    assert_eq!(
        status(&a, "o1", "c"),
        (
            assumed(StatusReason::UnattributedHypothesis),
            Some(confirmation("o1"))
        )
    );
    let x = ob(&a, "o1");
    assert_eq!(x.unattributed_hypotheses, 1);
    assert_eq!(x.final_core, Some(es(&["a", "r"])));

    assert!(body_warnings(&a).is_empty());
    assert_eq!(
        diagnostics_of(&a, DiagnosticKind::BodyIndependenceCheckNotPossible, "o1"),
        1
    );

    assert_eq!(
        element(&a, "b", ObligationCategory::Spec),
        el_assumed(StatusReason::UnattributedHypothesis)
    );
    assert_eq!(
        element(&a, "d", ObligationCategory::Spec),
        el_assumed(StatusReason::UnattributedHypothesis)
    );
    assert_eq!(
        element(&a, "a", ObligationCategory::Spec),
        ElementStatus::Necessary
    );
    assert_eq!(element(&a, "d", ObligationCategory::Safety), NO_OCCURRENCE);
}

/// Requirement 11.9: an obligation of an 11.7 function whose Hypotheses
/// cannot be determined gets no Obligation_Status and no Check, and counts as
/// having an Unattributed_Hypothesis in its category: a Redundant or Unused
/// element there becomes unattributed_hypothesis, while other categories are
/// untouched.
#[test]
fn undetermined_hypotheses_of_an_unsupported_function() {
    let mut w = World::new();
    w.unsupported("g", "an opaque block", 40);
    for (id, kind) in [
        ("o1", ObligationKind::Assertion),
        ("o4", ObligationKind::Postcondition),
    ] {
        w.obligation(
            raw(id, kind, "g"),
            Err(QueryError::Unavailable {
                reason: "no query".into(),
            }),
        );
    }
    w.obligation(
        raw("o2", ObligationKind::Assertion, "f"),
        Ok(map(&["a", "b"], &[], 0)),
    );
    w.obligation(
        raw("o3", ObligationKind::Bounds, "f"),
        Ok(map(&["c"], &[], 0)),
    );
    let mut s = Solver::default();
    s.script("o2", &["a", "b"], needs(&["a"], &["a", "b"], None));
    s.script("o3", &["c"], needs(&[], &[], None));
    let a = w.run(&mut s);

    assert_eq!(s.opened(), ["o2", "o3", "pre:f"]);
    for id in ["o1", "o4"] {
        assert!(statused(&a, id).is_empty(), "{id}");
        assert!(records(&a, id).is_empty(), "{id}");
        assert_eq!(ob(&a, id).initial_check, None);
    }
    assert_eq!(
        diagnostics_of(&a, DiagnosticKind::UnsupportedFeature, "an opaque block"),
        1
    );
    assert_eq!(
        diagnostics_of(&a, DiagnosticKind::BodyIndependenceCheckNotPossible, "o4"),
        1
    );

    assert_eq!(status(&a, "o2", "b").0, ObligationStatus::Redundant);
    assert_eq!(
        element(&a, "a", ObligationCategory::Spec),
        ElementStatus::Necessary
    );
    for el in ["b", "d"] {
        assert_eq!(
            element(&a, el, ObligationCategory::Spec),
            el_assumed(StatusReason::UnattributedHypothesis),
            "{el}"
        );
    }
    assert_eq!(
        status(&a, "o3", "c"),
        (ObligationStatus::Unused, Some(confirmation("o3")))
    );
    assert_eq!(
        element(&a, "c", ObligationCategory::Safety),
        ElementStatus::Unused { reason: None }
    );
    assert_eq!(element(&a, "d", ObligationCategory::Safety), NO_OCCURRENCE);
}

/// Two elements with one Label in a query is an internal error, whether the
/// obligation is checked (after others ran) or subject to 11.7.
#[test]
fn a_duplicate_label_is_an_internal_error() {
    let dup = || {
        let mut m = map(&["a", "b"], &[], 0);
        m.labels.insert(e("b"), label("a"));
        m
    };
    let mut w = World::new();
    w.obligation(
        raw("o1", ObligationKind::Assertion, "f"),
        Ok(map(&["a"], &[], 0)),
    );
    w.obligation(raw("o2", ObligationKind::Assertion, "f"), Ok(dup()));
    let mut s = Solver::default();
    s.script("o1", &["a"], needs(&["a"], &["a"], None));
    let err = w
        .analyze(settings(), &mut s, &mut big_budget())
        .unwrap_err();
    assert_eq!(
        err,
        AnalyzerError::DuplicateLabel {
            obligation: o("o2")
        }
    );
    assert!(err.to_string().starts_with("internal error"));
    assert!(err.to_string().contains("o2"));
    assert!(!s.opened().contains(&"o2".to_owned()), "no session for o2");

    let mut w = World::new();
    w.unsupported("g", "an opaque block", 40);
    w.obligation(raw("o1", ObligationKind::Assertion, "g"), Ok(dup()));
    let err = w
        .analyze(settings(), &mut Solver::default(), &mut big_budget())
        .unwrap_err();
    assert_eq!(
        err,
        AnalyzerError::DuplicateLabel {
            obligation: o("o1")
        }
    );
}

/// Requirements 14.1 to 14.7: one Precondition_Check per Verified function
/// with a written or trait-inherited requires clause, none for a function
/// with none (an in-body requires clause of a closure does not count) or an
/// excluded one; each with no Label, under the function's largest limit,
/// with the run's seed, whatever the Time_Budget or shrinking setting; unsat
/// gives the warning with the requires clauses' spans, sat gives none. With
/// no obligation in the run.
#[test]
fn precondition_checks_with_empty_and_non_empty_requires() {
    let mut w = World::new();
    // k: only an in-body requires clause; m: two inherited from outside the
    // crate; n: a requires clause, but excluded.
    use ElementKind::{ExecStatement as S, RequiresClause as R};
    w.function("k", &[("w", S, false), ("kz", R, true)]);
    w.function("m", &[("v", S, false)]).implements = Some(TraitLink {
        trait_path: "core::Tr".into(),
        method: "m".into(),
        declaration: TraitDeclaration::OutsideTargetCrate,
    });
    w.outside.insert(fid("m"), 2);
    w.function("n", &[("nr", R, false)]);
    w.exclusions.insert(fid("n"));
    w.rlimits.insert(fid("f"), 5_000);
    let mut s = Solver::default();
    s.script("pre:f", &[], Rc::new(|_, _| answer(CheckResult::Unsat)));
    s.script("pre:m", &[], Rc::new(|_, _| answer(CheckResult::Sat)));
    let mut budget = TimeBudget::new(Duration::ZERO, Arc::new(SimulatedClock::new()));
    let a = w
        .analyze(
            AnalyzerSettings {
                shrinking_enabled: false,
                ..settings()
            },
            &mut s,
            &mut budget,
        )
        .unwrap();

    assert_eq!(s.opened(), ["pre:f", "pre:m"]);
    assert_eq!(seen(&s, "pre:f"), [(false, labels(&[]), Some(5_000))]);
    assert_eq!(seen(&s, "pre:m"), [(false, labels(&[]), None)]);
    assert!(a.result.check_records.is_empty());
    assert_eq!(a.precondition_checks.len(), 2);
    for (f, result, limit) in [
        ("f", CheckResult::Unsat, Some(5_000)),
        ("m", CheckResult::Sat, None),
    ] {
        let id = check_ids::precondition(&fid(f));
        assert_record(&a, &id, CheckKind::Precondition, &[], result, limit);
        let r = record(&a, &id);
        assert_eq!(
            (r.function.as_ref(), r.obligation.as_ref()),
            (Some(&fid(f)), None)
        );
    }
    let sat: Vec<_> = a
        .preconditions
        .iter()
        .map(|p| (p.function().as_str(), p.satisfiability()))
        .collect();
    assert_eq!(
        sat,
        [
            ("f", PreconditionSatisfiability::Unsatisfiable),
            ("m", PreconditionSatisfiability::Satisfiable),
        ]
    );
    assert_eq!(
        a.vacuity_warnings,
        [VacuityWarning::UnsatisfiablePreconditions {
            function: fid("f"),
            requires_spans: vec![Some(span(5))],
            check: check_ids::precondition(&fid("f")),
        }]
    );
    assert!(a.result.obligations.is_empty() && a.result.obligation_statuses.is_empty());
    assert!(!a.result.time_budget_exhausted);
}
