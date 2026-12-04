//! Precondition_Checks (task 11.3; Requirements 14.1 to 14.7).
//!
//! One Precondition_Check per selected function asks whether the function's
//! requires clauses, with the Prelude, the module background and the
//! parameter type constraints, are satisfiable. An unsat result means every
//! proof of the function holds vacuously, which the report states as a
//! Vacuity_Warning. The checks change no Obligation_Status or Element_Status.

use crate::check_ids;
use crate::solver_api::{LabelSet, QueryRef, SolverProvider};
use std::collections::BTreeMap;
use verus_cov_model::check::{CheckOutcomeData, CheckRecord, CheckResult};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::report::{PreconditionResult, PreconditionSatisfiability, VacuityWarning};
use verus_cov_model::source::{
    ElementKind, ExclusionSet, FunctionClass, SourceFunction, SourceModel, TraitDeclaration,
    TrustMap,
};
use verus_cov_model::span::{SourceSpan, cmp_spans_nulls_last};

/// What the Precondition_Checks need. Spans are passed in already selected
/// (Requirement 17), because span selection lives in the report crate.
pub struct PreconditionInput<'a> {
    pub source: &'a SourceModel,
    pub trust: &'a TrustMap,
    pub exclusions: &'a ExclusionSet,
    /// The number of requires clauses each function inherits from a trait
    /// method declaration outside the Target_Crate, as the Verus_Driver
    /// reports them. They are not Source_Elements; their spans are null.
    pub outside_trait_requires: &'a BTreeMap<FunctionId, usize>,
    /// The largest Normal_Verus_Run resource limit of any query of each
    /// function; absent when they ran without one (Requirement 14.2).
    pub function_rlimits: &'a BTreeMap<FunctionId, u64>,
    /// The selected Source_Span of a Source_Element (null when unmapped).
    pub element_span: &'a dyn Fn(&ElementId) -> Option<SourceSpan>,
    /// The selected Source_Span of a function (null when unmapped).
    pub function_span: &'a dyn Fn(&FunctionId) -> Option<SourceSpan>,
    /// The Solver_Seed (Requirement 19.1).
    pub seed: u32,
}

/// A function that Requirement 14.1 selects, with the spans of its requires
/// clauses in the order of Requirement 14.3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedFunction {
    pub function: FunctionId,
    pub requires_spans: Vec<Option<SourceSpan>>,
}

/// Everything the Precondition_Checks produce.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PreconditionOutcome {
    /// One per selected function, sorted by function identifier.
    pub results: Vec<PreconditionResult>,
    /// One per Precondition_Check that ran, sorted by identifier
    /// (Requirement 14.7).
    pub check_records: Vec<CheckRecord>,
    /// The unsatisfiable_preconditions warnings, sorted by function.
    pub warnings: Vec<VacuityWarning>,
    /// precondition_check_not_possible Diagnostics (Requirement 14.6), sorted.
    pub diagnostics: Vec<Diagnostic>,
}

/// The functions Requirement 14.1 selects, sorted by identifier: Function_Class
/// Verified or Contains_Assume, not excluded by the Verus_Arguments, with a
/// body for Verus to verify, and with at least one requires clause, written or
/// inherited from the trait method declaration the function implements.
///
/// A function without a body (a trait method declaration) is not selected:
/// Verus verifies no body of it, so it has no main body query.
pub fn selected_functions(input: &PreconditionInput<'_>) -> Vec<SelectedFunction> {
    let mut out: Vec<SelectedFunction> = input
        .source
        .functions
        .iter()
        .filter(|f| is_verified(input, f))
        .filter_map(|f| {
            let mut spans: Vec<Option<SourceSpan>> = requires_elements(input.source, f)
                .map(|e| (input.element_span)(e))
                .collect();
            if let Some(link) = &f.implements {
                match &link.declaration {
                    TraitDeclaration::InTargetCrate { function } => {
                        if let Some(decl) = input.source.function(function) {
                            spans.extend(
                                requires_elements(input.source, decl)
                                    .map(|e| (input.element_span)(e)),
                            );
                        }
                    }
                    TraitDeclaration::OutsideTargetCrate => {
                        let n = input
                            .outside_trait_requires
                            .get(&f.id)
                            .copied()
                            .unwrap_or(0);
                        spans.extend(std::iter::repeat_n(None, n));
                    }
                    TraitDeclaration::Unknown => {}
                }
            }
            if spans.is_empty() {
                return None;
            }
            spans.sort_by(|a, b| cmp_spans_nulls_last(a.as_ref(), b.as_ref()));
            Some(SelectedFunction {
                function: f.id.clone(),
                requires_spans: spans,
            })
        })
        .collect();
    out.sort_by(|a, b| a.function.cmp(&b.function));
    out
}

fn is_verified(input: &PreconditionInput<'_>, f: &SourceFunction) -> bool {
    let class = input.trust.functions.get(&f.id).map(|t| t.class);
    matches!(
        class,
        Some(FunctionClass::Verified | FunctionClass::ContainsAssume)
    ) && !input.exclusions.contains(&f.id)
        && f.has_body
}

fn requires_elements<'m>(
    source: &'m SourceModel,
    f: &'m SourceFunction,
) -> impl Iterator<Item = &'m ElementId> {
    f.elements.iter().filter(move |e| {
        source
            .element(e)
            // The function's own requires clauses, not those of a closure or
            // an assert-by proof in its body.
            .is_some_and(|el| el.kind == ElementKind::RequiresClause && !el.in_body)
    })
}

/// Run one Precondition_Check per selected function (Requirements 14.1 to
/// 14.7). The checks run whether or not the Time_Budget is exhausted, under
/// each function's largest Normal_Verus_Run resource limit, with no Label.
pub fn run_precondition_checks(
    input: &PreconditionInput<'_>,
    solver: &mut dyn SolverProvider,
) -> PreconditionOutcome {
    let mut out = PreconditionOutcome::default();
    for selected in selected_functions(input) {
        let f = &selected.function;
        let not_possible = |reason: &str| {
            Diagnostic::new(
                DiagnosticKind::PreconditionCheckNotPossible,
                format!(
                    "the precondition check of {} was not possible: {reason}",
                    rust_path(input.source, f)
                ),
                (input.function_span)(f),
            )
            .expect("non-empty message")
        };
        let mut session = match solver.open(QueryRef::Precondition(f)) {
            Ok(s) => s,
            Err(e) => {
                // Requirement 14.6.
                out.diagnostics.push(not_possible(&e.to_string()));
                out.results
                    .push(result(f, PreconditionSatisfiability::NotChecked, None));
                continue;
            }
        };
        let rlimit = input.function_rlimits.get(f).copied();
        let outcome = session.check_with_labels(&LabelSet::new(), rlimit, input.seed);
        let id = check_ids::precondition(f);
        out.check_records.push(CheckRecord::for_precondition(
            id.clone(),
            f.clone(),
            CheckOutcomeData {
                enabled_labels: vec![],
                result: outcome.result,
                resource_limit: rlimit,
                resources_consumed: outcome.resources_consumed,
                duration_ms: u64::try_from(outcome.duration.as_millis()).unwrap_or(u64::MAX),
            },
        ));
        let satisfiability = match outcome.result {
            CheckResult::Unsat => {
                // Requirement 14.3.
                out.warnings
                    .push(VacuityWarning::UnsatisfiablePreconditions {
                        function: f.clone(),
                        requires_spans: selected.requires_spans.clone(),
                        check: id.clone(),
                    });
                PreconditionSatisfiability::Unsatisfiable
            }
            CheckResult::Sat => PreconditionSatisfiability::Satisfiable,
            r @ (CheckResult::Unknown
            | CheckResult::Incomplete
            | CheckResult::ResourceLimitExceeded
            | CheckResult::SolverError) => {
                PreconditionSatisfiability::unknown(r).expect("an unknown-type result")
            }
            CheckResult::Stopped => {
                // Only an interrupt of the whole run stops this Check (it is
                // outside the Time_Budget). No Z3 result is known, so the
                // function is reported as not checked; the Check_Record stays.
                out.diagnostics.push(not_possible(
                    "the check was stopped before Z3 returned a result",
                ));
                out.results
                    .push(result(f, PreconditionSatisfiability::NotChecked, None));
                continue;
            }
        };
        out.results.push(result(f, satisfiability, Some(id)));
    }
    out.results.sort_by(|a, b| a.function().cmp(b.function()));
    out.check_records.sort_by(|a, b| a.id.cmp(&b.id));
    out.diagnostics.sort();
    out
}

fn result(
    f: &FunctionId,
    s: PreconditionSatisfiability,
    check: Option<verus_cov_model::ids::CheckId>,
) -> PreconditionResult {
    PreconditionResult::new(f.clone(), s, check).expect("check present exactly when checked")
}

fn rust_path(source: &SourceModel, f: &FunctionId) -> String {
    source
        .function(f)
        .map_or_else(|| f.as_str().to_owned(), |sf| sf.rust_path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver_api::{CheckOutcome, InterruptHandle, QueryError, SolverSession};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;
    use verus_cov_model::source::{
        DeclarationForm, FunctionMode, FunctionTrust, SourceModelElement, SpanCandidates, TraitLink,
    };

    #[derive(Debug, Clone, PartialEq)]
    struct Call {
        function: FunctionId,
        rlimit: Option<u64>,
        seed: u32,
        labels: usize,
    }

    /// A scripted provider: each function's query either fails to open or
    /// returns a result.
    struct Fake {
        script: BTreeMap<FunctionId, Result<CheckResult, String>>,
        calls: Rc<RefCell<Vec<Call>>>,
        opened: Vec<FunctionId>,
    }

    struct FakeSession {
        function: FunctionId,
        result: CheckResult,
        calls: Rc<RefCell<Vec<Call>>>,
    }

    impl SolverSession for FakeSession {
        fn initial_check(&mut self, _: Option<u64>, _: u32) -> CheckOutcome {
            panic!("a Precondition_Check never asks for a core")
        }
        fn check_with_labels(
            &mut self,
            enabled: &LabelSet,
            rlimit: Option<u64>,
            seed: u32,
        ) -> CheckOutcome {
            self.calls.borrow_mut().push(Call {
                function: self.function.clone(),
                rlimit,
                seed,
                labels: enabled.len(),
            });
            CheckOutcome {
                result: self.result,
                core: None,
                resources_consumed: 42,
                duration: Duration::from_millis(3),
            }
        }
        fn interrupt_handle(&self) -> InterruptHandle {
            InterruptHandle::new()
        }
    }

    impl SolverProvider for Fake {
        fn open(&mut self, q: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
            let QueryRef::Precondition(f) = q else {
                panic!("only precondition queries expected")
            };
            self.opened.push(f.clone());
            match self.script.get(f).cloned().expect("scripted") {
                Ok(result) => Ok(Box::new(FakeSession {
                    function: f.clone(),
                    result,
                    calls: Rc::clone(&self.calls),
                })),
                Err(reason) => Err(QueryError::Unavailable { reason }),
            }
        }
    }

    fn fid(s: &str) -> FunctionId {
        FunctionId::new(s)
    }

    fn eid(s: &str) -> ElementId {
        ElementId::new(s)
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

    fn trust(classes: &[(&str, FunctionClass)]) -> TrustMap {
        TrustMap {
            functions: classes
                .iter()
                .map(|(f, c)| {
                    (
                        fid(f),
                        FunctionTrust {
                            class: *c,
                            missing_ensures: None,
                            trusted_base_reasons: vec![],
                            assuming_attributes: vec![],
                        },
                    )
                })
                .collect(),
            ..Default::default()
        }
    }

    /// Functions:
    /// - `a`: Verified, two written requires (spans 7 and 3) and an ensures.
    /// - `b`: Contains_Assume, no requires of its own, implements `t::m`
    ///   declared in the crate with one requires (span 1).
    /// - `c`: Verified, implements a trait outside the crate with two
    ///   requires clauses (null spans).
    /// - `d`: External_Body with a requires: not selected.
    /// - `e`: Verified with a requires but excluded: not selected.
    /// - `f`: Verified, no requires: not selected.
    /// - `t_m`: the trait method declaration, no body: not selected.
    /// - `g`: Verified with a requires, unmapped span.
    fn model() -> (SourceModel, TrustMap) {
        let mut b = function("b", &[]);
        b.implements = Some(TraitLink {
            trait_path: "T".into(),
            method: "m".into(),
            declaration: TraitDeclaration::InTargetCrate {
                function: fid("t_m"),
            },
        });
        let mut c = function("c", &[]);
        c.implements = Some(TraitLink {
            trait_path: "core::ops::Add".into(),
            method: "add".into(),
            declaration: TraitDeclaration::OutsideTargetCrate,
        });
        let mut t_m = function("t_m", &["tr"]);
        t_m.has_body = false;
        t_m.is_trait_method_declaration = true;
        let mut m = SourceModel {
            functions: vec![
                function("a", &["a1", "a2", "a3"]),
                b,
                c,
                function("d", &["d1"]),
                function("e", &["e1"]),
                function("f", &["f1", "f2"]),
                function("g", &["g1"]),
                t_m,
            ],
            elements: vec![
                element("a1", ElementKind::RequiresClause, "a"),
                element("a2", ElementKind::RequiresClause, "a"),
                element("a3", ElementKind::EnsuresClause, "a"),
                element("d1", ElementKind::RequiresClause, "d"),
                element("e1", ElementKind::RequiresClause, "e"),
                element("f1", ElementKind::ExecStatement, "f"),
                // A closure's requires clause: `f` still has none of its own.
                SourceModelElement {
                    in_body: true,
                    ..element("f2", ElementKind::RequiresClause, "f")
                },
                element("g1", ElementKind::RequiresClause, "g"),
                element("tr", ElementKind::RequiresClause, "t_m"),
            ],
            ..Default::default()
        };
        m.normalize();
        use FunctionClass::*;
        let t = trust(&[
            ("a", Verified),
            ("b", ContainsAssume),
            ("c", Verified),
            ("d", ExternalBody),
            ("e", Verified),
            ("f", Verified),
            ("g", Verified),
            ("t_m", Verified),
        ]);
        (m, t)
    }

    fn element_span(e: &ElementId) -> Option<SourceSpan> {
        match e.as_str() {
            "a1" => Some(span(7)),
            "a2" => Some(span(3)),
            "tr" => Some(span(1)),
            _ => None,
        }
    }

    fn function_span(f: &FunctionId) -> Option<SourceSpan> {
        (f.as_str() == "a").then(|| span(2))
    }

    fn run(
        script: &[(&str, Result<CheckResult, &str>)],
    ) -> (PreconditionOutcome, Vec<Call>, Vec<FunctionId>) {
        let (m, t) = model();
        let exclusions: ExclusionSet = [fid("e")].into_iter().collect();
        let outside = [(fid("c"), 2)].into_iter().collect();
        let rlimits = [(fid("a"), 30_000_000)].into_iter().collect();
        let input = PreconditionInput {
            source: &m,
            trust: &t,
            exclusions: &exclusions,
            outside_trait_requires: &outside,
            function_rlimits: &rlimits,
            element_span: &element_span,
            function_span: &function_span,
            seed: 17,
        };
        let calls = Rc::new(RefCell::new(vec![]));
        let mut fake = Fake {
            script: script
                .iter()
                .map(|(f, r)| (fid(f), r.map_err(str::to_owned)))
                .collect(),
            calls: Rc::clone(&calls),
            opened: vec![],
        };
        let out = run_precondition_checks(&input, &mut fake);
        let calls = calls.borrow().clone();
        (out, calls, fake.opened)
    }

    #[test]
    fn selection_follows_requirement_14_1() {
        let (m, t) = model();
        let exclusions: ExclusionSet = [fid("e")].into_iter().collect();
        let outside = [(fid("c"), 2)].into_iter().collect();
        let rlimits = BTreeMap::new();
        let input = PreconditionInput {
            source: &m,
            trust: &t,
            exclusions: &exclusions,
            outside_trait_requires: &outside,
            function_rlimits: &rlimits,
            element_span: &element_span,
            function_span: &function_span,
            seed: 0,
        };
        let sel = selected_functions(&input);
        let ids: Vec<&str> = sel.iter().map(|s| s.function.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "g"]);
        // Written requires in span order (ensures not included).
        assert_eq!(sel[0].requires_spans, [Some(span(3)), Some(span(7))]);
        // Inherited from the in-crate declaration.
        assert_eq!(sel[1].requires_spans, [Some(span(1))]);
        // Inherited from outside the crate: null spans.
        assert_eq!(sel[2].requires_spans, [None, None]);
        assert_eq!(sel[3].requires_spans, [None]);
    }

    #[test]
    fn results_warnings_and_records_follow_the_check_results() {
        let (out, calls, opened) = run(&[
            ("a", Ok(CheckResult::Unsat)),
            ("b", Ok(CheckResult::Sat)),
            ("c", Ok(CheckResult::ResourceLimitExceeded)),
            ("g", Err("no main body query")),
        ]);
        assert_eq!(opened, [fid("a"), fid("b"), fid("c"), fid("g")]);

        // One Check per opened query, no Label, the function's limit, the seed.
        assert_eq!(
            calls,
            [
                Call {
                    function: fid("a"),
                    rlimit: Some(30_000_000),
                    seed: 17,
                    labels: 0
                },
                Call {
                    function: fid("b"),
                    rlimit: None,
                    seed: 17,
                    labels: 0
                },
                Call {
                    function: fid("c"),
                    rlimit: None,
                    seed: 17,
                    labels: 0
                },
            ]
        );

        let sat: Vec<(&str, PreconditionSatisfiability, Option<&str>)> = out
            .results
            .iter()
            .map(|r| {
                (
                    r.function().as_str(),
                    r.satisfiability(),
                    r.check().map(|c| c.as_str()),
                )
            })
            .collect();
        assert_eq!(
            sat,
            [
                (
                    "a",
                    PreconditionSatisfiability::Unsatisfiable,
                    Some("check:precondition:a")
                ),
                (
                    "b",
                    PreconditionSatisfiability::Satisfiable,
                    Some("check:precondition:b")
                ),
                (
                    "c",
                    PreconditionSatisfiability::unknown(CheckResult::ResourceLimitExceeded)
                        .unwrap(),
                    Some("check:precondition:c")
                ),
                ("g", PreconditionSatisfiability::NotChecked, None),
            ]
        );

        // Exactly one warning, for the unsat function, with its requires spans.
        assert_eq!(
            out.warnings,
            [VacuityWarning::UnsatisfiablePreconditions {
                function: fid("a"),
                requires_spans: vec![Some(span(3)), Some(span(7))],
                check: check_ids::precondition(&fid("a")),
            }]
        );

        // Check_Records name the function, carry the limit and consumption.
        assert_eq!(out.check_records.len(), 3);
        for r in &out.check_records {
            assert!(r.subject_is_consistent());
            assert!(r.obligation.is_none());
            assert!(r.enabled_labels.is_empty());
            assert_eq!(r.resources_consumed, 42);
            assert_eq!(r.duration_ms, 3);
        }
        assert_eq!(out.check_records[0].resource_limit, Some(30_000_000));

        // The query that could not be built gives one Diagnostic.
        assert_eq!(out.diagnostics.len(), 1);
        let d = &out.diagnostics[0];
        assert_eq!(d.kind(), DiagnosticKind::PreconditionCheckNotPossible);
        assert!(d.message().contains("crate::g") && d.message().contains("no main body query"));
        assert_eq!(d.span(), None);
    }

    #[test]
    fn every_unknown_type_result_is_unknown_with_that_reason() {
        for r in [
            CheckResult::Unknown,
            CheckResult::ResourceLimitExceeded,
            CheckResult::SolverError,
        ] {
            let (out, _, _) = run(&[("a", Ok(r)), ("b", Ok(r)), ("c", Ok(r)), ("g", Ok(r))]);
            assert!(out.warnings.is_empty());
            assert!(out.diagnostics.is_empty());
            for res in &out.results {
                assert_eq!(
                    res.satisfiability(),
                    PreconditionSatisfiability::Unknown { reason: r }
                );
            }
        }
    }

    #[test]
    fn a_stopped_check_is_not_checked_with_a_diagnostic_and_keeps_its_record() {
        let (out, _, _) = run(&[
            ("a", Ok(CheckResult::Stopped)),
            ("b", Ok(CheckResult::Sat)),
            ("c", Ok(CheckResult::Sat)),
            ("g", Ok(CheckResult::Sat)),
        ]);
        assert_eq!(
            out.results[0].satisfiability(),
            PreconditionSatisfiability::NotChecked
        );
        assert_eq!(out.results[0].check(), None);
        assert_eq!(out.check_records.len(), 4);
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].span(), Some(&span(2)));
        assert!(out.warnings.is_empty());
    }
}
