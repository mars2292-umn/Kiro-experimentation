// Feature: verus-cov, Property 35: Body-independence warning matches its predicate
//
// For all postcondition obligations with a defined Final_Core, a
// body_independent_postcondition warning is emitted exactly when the
// Final_Core contains no Label other than owner requires-clause Labels and
// the query has no Unattributed_Hypothesis and no unlabelable element other
// than an owner requires clause; the detail is prelude_only when the
// Final_Core is empty and no owner requires clause is unlabelable, and
// requires_only otherwise. A postcondition of a function checked in
// bit-vector mode gets neither a warning nor a Diagnostic.
// Validates: Requirements 15.1, 15.2, 15.3, 15.8
//
// The oracle reads Requirement 15 directly and shares no code with
// `vacuity/body_independence.rs`. It finds the owner's requires clauses by
// scanning the elements' enclosing function (not the function's element
// list): the function's own clauses outside its body, and those of the trait
// method declaration it implements when that declaration is in the
// Target_Crate (15.7). It also checks the warning's contents (15.4) and the
// Diagnostics of 15.5 and 15.6.
//
// The generator lives in this file. It builds models with implementing
// functions, in-crate trait declarations, links to missing or outside
// declarations, body (closure or assert-by) requires clauses and requires
// clauses with no enclosing function, then obligations whose Final_Core and
// unlabelable elements are drawn mostly from a loose pool of requires
// clauses (body ones included), so every outcome is reached often.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::driver_api::HypothesisMap;
use verus_cov_core::vacuity::body_independence::{
    BodyIndependenceError, BodyIndependenceInput, BodyIndependenceOutcome, Postcondition,
    check_body_independence,
};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationKind, ProofObligation};
use verus_cov_model::report::{BodyIndependenceDetail, RequiresClauseRef, VacuityWarning};
use verus_cov_model::source::{
    DeclarationForm, ElementKind, FunctionMode, SourceFunction, SourceModel, SourceModelElement,
    SpanCandidates, TraitDeclaration, TraitLink,
};
use verus_cov_model::span::{SourceSpan, SpanMark};

// ---------------------------------------------------------------- generator

#[derive(Debug, Clone)]
struct FnParams {
    requires: usize,
    body_requires: usize,
    ensures: usize,
    statements: usize,
    /// 0..=3 none, 4..=5 an in-crate declaration, 6 a missing in-crate
    /// declaration, 7 outside the crate, 8 unknown.
    link: u8,
    /// Checked in bit-vector mode (15.8).
    bit_vector: bool,
}

#[derive(Debug, Clone)]
struct ObParams {
    kind: u8,
    owner: u8,
    mode: u8,
    core_mask: u64,
    unlabelable_mask: u64,
    other_mask: u64,
    unattributed: u8,
    drop_check: u8,
}

#[derive(Debug, Clone)]
struct Ob {
    obligation: ProofObligation,
    hypotheses: HypothesisMap,
    check: Option<CheckId>,
}

#[derive(Debug, Clone)]
struct Case {
    model: SourceModel,
    spans: BTreeMap<ElementId, SourceSpan>,
    obs: Vec<Ob>,
}

fn span(line: u32) -> SourceSpan {
    SourceSpan::new("src/lib.rs", line, 1, line, 9).unwrap()
}

fn function(id: &str, elements: Vec<ElementId>) -> SourceFunction {
    SourceFunction {
        bit_vector: false,
        literal_true_ensures: false,
        id: FunctionId::new(id),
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
        elements,
        assume_sites: vec![],
        uninspected: vec![],
    }
}

/// Elements of one function: (suffix, kind, in_body, count).
fn add_elements(
    elements: &mut Vec<SourceModelElement>,
    owner: Option<&str>,
    prefix: &str,
    groups: &[(&str, ElementKind, bool, usize)],
) -> Vec<ElementId> {
    let mut ids = Vec::new();
    for (suffix, kind, in_body, n) in groups {
        for k in 0..*n {
            let id = ElementId::new(format!("{prefix}.{suffix}{k}"));
            elements.push(SourceModelElement {
                id: id.clone(),
                kind: *kind,
                function: owner.map(FunctionId::new),
                span: SpanCandidates::default(),
                in_body: *in_body,
            });
            ids.push(id);
        }
    }
    ids
}

fn subset(pool: &[ElementId], mask: u64) -> Vec<ElementId> {
    pool.iter()
        .enumerate()
        .filter(|(i, _)| mask >> (i % 64) & 1 == 1)
        .map(|(_, e)| e.clone())
        .collect()
}

const KINDS: [ObligationKind; 4] = [
    ObligationKind::Assertion,
    ObligationKind::LoopInvariant,
    ObligationKind::CalleePrecondition,
    ObligationKind::Bounds,
];

fn build(
    fns: Vec<FnParams>,
    decls: Vec<(usize, usize)>,
    free: usize,
    span_mask: u64,
    obs: Vec<ObParams>,
) -> Case {
    let mut elements = Vec::new();
    let mut functions = Vec::new();
    for (i, (req, ens)) in decls.iter().enumerate() {
        let id = format!("d{i}");
        let els = add_elements(
            &mut elements,
            Some(&id),
            &id,
            &[
                ("r", ElementKind::RequiresClause, false, *req),
                ("e", ElementKind::EnsuresClause, false, *ens),
            ],
        );
        let mut f = function(&id, els);
        f.has_body = false;
        f.is_trait_method_declaration = true;
        functions.push(f);
    }
    for (i, p) in fns.iter().enumerate() {
        let id = format!("f{i}");
        let els = add_elements(
            &mut elements,
            Some(&id),
            &id,
            &[
                ("r", ElementKind::RequiresClause, false, p.requires),
                ("cr", ElementKind::RequiresClause, true, p.body_requires),
                ("e", ElementKind::EnsuresClause, false, p.ensures),
                ("s", ElementKind::ExecStatement, false, p.statements),
            ],
        );
        let mut f = function(&id, els);
        f.bit_vector = p.bit_vector;
        let declaration = match p.link {
            4 | 5 if !decls.is_empty() => Some(TraitDeclaration::InTargetCrate {
                function: FunctionId::new(format!("d{}", p.link as usize % decls.len())),
            }),
            6 => Some(TraitDeclaration::InTargetCrate {
                function: FunctionId::new("d_missing"),
            }),
            7 => Some(TraitDeclaration::OutsideTargetCrate),
            8 => Some(TraitDeclaration::Unknown),
            _ => None,
        };
        f.implements = declaration.map(|declaration| TraitLink {
            trait_path: "Tr".into(),
            method: "m".into(),
            declaration,
        });
        functions.push(f);
    }
    // Requires clauses with no enclosing function.
    add_elements(
        &mut elements,
        None,
        "free",
        &[("r", ElementKind::RequiresClause, false, free)],
    );
    let spans: BTreeMap<ElementId, SourceSpan> = elements
        .iter()
        .enumerate()
        .filter(|(i, _)| span_mask >> (i % 64) & 1 == 1)
        .map(|(i, e)| (e.id.clone(), span(i as u32 + 1)))
        .collect();
    let mut model = SourceModel {
        functions,
        elements,
        ..Default::default()
    };
    model.normalize();

    let all: Vec<ElementId> = model.elements.iter().map(|e| e.id.clone()).collect();
    let owners: Vec<Option<FunctionId>> = model
        .functions
        .iter()
        .map(|f| Some(f.id.clone()))
        .chain([None, Some(FunctionId::new("f_missing"))])
        .collect();
    let obs = obs
        .into_iter()
        .enumerate()
        .map(|(i, p)| {
            let owner = owners[p.owner as usize % owners.len()].clone();
            // A loose pool: every requires clause enclosed by the owner or by
            // the declaration it names, body ones included.
            let decl = owner
                .as_ref()
                .and_then(|o| model.function(o))
                .and_then(|f| f.implements.as_ref())
                .and_then(|l| match &l.declaration {
                    TraitDeclaration::InTargetCrate { function } => Some(function.clone()),
                    _ => None,
                });
            let pool: Vec<ElementId> = model
                .elements
                .iter()
                .filter(|e| {
                    e.kind == ElementKind::RequiresClause
                        && e.function.is_some()
                        && (e.function == owner || e.function == decl)
                })
                .map(|e| e.id.clone())
                .collect();
            let kind = if p.kind < 200 {
                ObligationKind::Postcondition
            } else {
                KINDS[p.kind as usize % KINDS.len()]
            };
            let mut unattributed = 0;
            let mut unlabelable = Vec::new();
            let core = match p.mode % 10 {
                // Undefined Final_Core.
                0 | 1 => None,
                // Owner requires only (as far as the loose pool goes).
                2..=4 => {
                    unlabelable = subset(&pool, p.unlabelable_mask & p.other_mask);
                    Some(subset(&pool, p.core_mask))
                }
                // Empty core.
                5 => {
                    if p.other_mask & 1 == 1 {
                        unlabelable = subset(&pool, p.unlabelable_mask);
                    }
                    Some(vec![])
                }
                // Mixed with any element.
                6 | 7 => {
                    let mut c = subset(&pool, p.core_mask);
                    c.extend(subset(&all, p.other_mask & p.unlabelable_mask));
                    Some(c)
                }
                // Blocked by Unattributed_Hypotheses or foreign unlabelable
                // elements.
                _ => {
                    unattributed = usize::from(p.unattributed % 3);
                    unlabelable = subset(&all, p.unlabelable_mask & p.other_mask);
                    if p.unattributed & 4 == 4 {
                        unlabelable.push(ElementId::new("ghost.x"));
                    }
                    Some(subset(&pool, p.core_mask))
                }
            };
            let core = core.map(|c| {
                c.into_iter()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect::<Vec<_>>()
            });
            let id = ObligationId::new(format!("ob{}", (b'A' + i as u8) as char));
            let mut obligation = ProofObligation::new(
                id,
                kind,
                owner,
                Some(span(100 + i as u32)),
                SpanMark::Direct,
            );
            let check = match &core {
                Some(_) if p.drop_check % 40 == 0 => None,
                Some(_) => Some(CheckId::new(format!("chk{i}"))),
                None => None,
            };
            obligation.final_core = core;
            obligation.unattributed_hypotheses = unattributed;
            Ob {
                obligation,
                hypotheses: HypothesisMap {
                    labels: BTreeMap::new(),
                    unlabelable: unlabelable
                        .into_iter()
                        .map(|e| (e, "construct".to_string()))
                        .collect(),
                    unattributed_hypotheses: unattributed,
                },
                check,
            }
        })
        .collect();
    Case { model, spans, obs }
}

fn fn_params() -> impl Strategy<Value = FnParams> {
    (
        0usize..=3,
        0usize..=2,
        0usize..=2,
        0usize..=2,
        0u8..=8,
        0u8..4,
    )
        .prop_map(
            |(requires, body_requires, ensures, statements, link, bv)| FnParams {
                requires,
                body_requires,
                ensures,
                statements,
                link,
                bit_vector: bv == 0,
            },
        )
}

fn ob_params() -> impl Strategy<Value = ObParams> {
    (
        any::<u8>(),
        any::<u8>(),
        any::<u8>(),
        any::<u64>(),
        any::<u64>(),
        any::<u64>(),
        any::<u8>(),
        any::<u8>(),
    )
        .prop_map(
            |(
                kind,
                owner,
                mode,
                core_mask,
                unlabelable_mask,
                other_mask,
                unattributed,
                drop_check,
            )| {
                ObParams {
                    kind,
                    owner,
                    mode,
                    core_mask,
                    unlabelable_mask,
                    other_mask,
                    unattributed,
                    drop_check,
                }
            },
        )
}

fn case() -> impl Strategy<Value = Case> {
    (
        prop::collection::vec(fn_params(), 1..=4),
        prop::collection::vec((0usize..=2, 0usize..=1), 0..=2),
        0usize..=2,
        any::<u64>(),
        prop::collection::vec(ob_params(), 1..=5),
    )
        .prop_map(|(fns, decls, free, mask, obs)| build(fns, decls, free, mask, obs))
}

// ------------------------------------------------------------------- oracle

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Expect {
    /// Not a postcondition, or one of a function checked in bit-vector mode
    /// (15.8): neither a warning nor a Diagnostic.
    Skip,
    /// 15.6.
    Undefined,
    /// 15.5: the Unattributed_Hypothesis count and the blocking elements.
    Blocked {
        unattributed: usize,
        elements: BTreeSet<ElementId>,
    },
    /// 15.1 to 15.4.
    Warn {
        detail: BodyIndependenceDetail,
        named: BTreeSet<ElementId>,
    },
    /// The Final_Core holds another Label.
    Nothing,
}

/// The requires clauses of the owning function (15.7): its own clauses (not
/// a closure's or assert-by's in its body) and those of the in-crate trait
/// method declaration it implements.
fn owner_requires(m: &SourceModel, owner: Option<&FunctionId>) -> BTreeSet<ElementId> {
    let Some(owner) = owner else {
        return BTreeSet::new();
    };
    let mut sources = vec![owner.clone()];
    if let Some(f) = m.functions.iter().find(|f| &f.id == owner)
        && let Some(link) = &f.implements
        && let TraitDeclaration::InTargetCrate { function } = &link.declaration
    {
        sources.push(function.clone());
    }
    m.elements
        .iter()
        .filter(|e| {
            e.kind == ElementKind::RequiresClause
                && !e.in_body
                && e.function.as_ref().is_some_and(|f| sources.contains(f))
        })
        .map(|e| e.id.clone())
        .collect()
}

/// Whether the obligation's owner is checked in bit-vector mode (15.8).
fn exempt(m: &SourceModel, o: &ProofObligation) -> bool {
    m.functions
        .iter()
        .any(|f| Some(&f.id) == o.owning_function.as_ref() && f.bit_vector)
}

fn expect(m: &SourceModel, ob: &Ob) -> Expect {
    let o = &ob.obligation;
    if o.kind != ObligationKind::Postcondition || exempt(m, o) {
        return Expect::Skip;
    }
    let Some(core) = &o.final_core else {
        return Expect::Undefined;
    };
    let requires = owner_requires(m, o.owning_function.as_ref());
    let unlabelable: BTreeSet<ElementId> = ob.hypotheses.unlabelable.keys().cloned().collect();
    let blocking: BTreeSet<ElementId> = unlabelable.difference(&requires).cloned().collect();
    let unattributed = ob.hypotheses.unattributed_hypotheses;
    if unattributed > 0 || !blocking.is_empty() {
        return Expect::Blocked {
            unattributed,
            elements: blocking,
        };
    }
    if !core.iter().all(|e| requires.contains(e)) {
        return Expect::Nothing;
    }
    let unlabelable_requires: BTreeSet<ElementId> =
        unlabelable.intersection(&requires).cloned().collect();
    let detail = if core.is_empty() && unlabelable_requires.is_empty() {
        BodyIndependenceDetail::PreludeOnly
    } else {
        BodyIndependenceDetail::RequiresOnly
    };
    let named = core.iter().cloned().chain(unlabelable_requires).collect();
    Expect::Warn { detail, named }
}

fn run(c: &Case) -> Result<BodyIndependenceOutcome, BodyIndependenceError> {
    let lookup = |e: &ElementId| c.spans.get(e).cloned();
    let input = BodyIndependenceInput {
        source: &c.model,
        element_span: &lookup,
    };
    let ps: Vec<Postcondition<'_>> = c
        .obs
        .iter()
        .map(|o| Postcondition {
            obligation: &o.obligation,
            hypotheses: &o.hypotheses,
            final_core_check: o.check.as_ref(),
        })
        .collect();
    check_body_independence(&input, &ps)
}

/// Postconditions with a Final_Core but no Check behind it: the input is
/// inconsistent and the check must refuse it. An exempt postcondition is
/// not inspected, so it is not refused.
fn missing_checks(c: &Case) -> BTreeSet<ObligationId> {
    c.obs
        .iter()
        .filter(|o| {
            o.obligation.kind == ObligationKind::Postcondition
                && !exempt(&c.model, &o.obligation)
                && o.obligation.final_core.is_some()
                && o.check.is_none()
        })
        .map(|o| o.obligation.id.clone())
        .collect()
}

fn verify(c: &Case) -> Result<(), TestCaseError> {
    let missing = missing_checks(c);
    let out = match run(c) {
        Err(BodyIndependenceError::MissingFinalCoreCheck { obligation }) => {
            prop_assert!(
                missing.contains(&obligation),
                "error for {:?}, expected one of {:?}",
                obligation,
                missing
            );
            return Ok(());
        }
        Ok(out) => {
            prop_assert!(
                missing.is_empty(),
                "no error, but {:?} lack a Check",
                missing
            );
            out
        }
    };

    let mut expected_warnings = Vec::new();
    let mut expected_diagnostics = 0;
    for ob in &c.obs {
        let o = &ob.obligation;
        let goal = o.goal_span.as_ref();
        let diags: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.span() == goal)
            .collect();
        let warns: Vec<_> = out
            .warnings
            .iter()
            .filter(|w| {
                matches!(w, VacuityWarning::BodyIndependentPostcondition { obligation, .. }
                    if obligation == &o.id)
            })
            .collect();
        match expect(&c.model, ob) {
            Expect::Skip | Expect::Nothing => {
                prop_assert!(diags.is_empty(), "{:?}: {:?}", o.id, diags);
                prop_assert!(warns.is_empty(), "{:?}: {:?}", o.id, warns);
            }
            Expect::Undefined => {
                expected_diagnostics += 1;
                prop_assert!(warns.is_empty(), "{:?}: {:?}", o.id, warns);
                prop_assert_eq!(diags.len(), 1, "{:?}", o.id);
                let d = diags[0];
                prop_assert_eq!(d.kind(), DiagnosticKind::BodyIndependenceCheckNotPossible);
                prop_assert!(d.message().contains(o.id.as_str()), "{}", d.message());
                prop_assert!(d.message().contains("not possible"), "{}", d.message());
                prop_assert!(d.message().contains("undefined"), "{}", d.message());
            }
            Expect::Blocked {
                unattributed,
                elements,
            } => {
                expected_diagnostics += 1;
                prop_assert!(warns.is_empty(), "{:?}: {:?}", o.id, warns);
                prop_assert_eq!(diags.len(), 1, "{:?}", o.id);
                let d = diags[0];
                let msg = d.message();
                prop_assert_eq!(d.kind(), DiagnosticKind::BodyIndependenceCheckNotPossible);
                prop_assert!(msg.contains(o.id.as_str()), "{}", msg);
                prop_assert!(msg.contains("not possible"), "{}", msg);
                prop_assert_eq!(msg.contains("Unattributed"), unattributed > 0, "{}", msg);
                prop_assert_eq!(msg.contains("unlabelable"), !elements.is_empty(), "{}", msg);
                for e in &elements {
                    prop_assert!(msg.contains(e.as_str()), "{} lacks {:?}", msg, e);
                }
                // An unlabelable owner requires clause is no cause.
                for e in ob.hypotheses.unlabelable.keys() {
                    if !elements.contains(e) {
                        prop_assert!(!msg.contains(e.as_str()), "{} names {:?}", msg, e);
                    }
                }
            }
            Expect::Warn { detail, named } => {
                prop_assert!(diags.is_empty(), "{:?}: {:?}", o.id, diags);
                prop_assert_eq!(warns.len(), 1, "{:?}", o.id);
                let want = VacuityWarning::BodyIndependentPostcondition {
                    obligation: o.id.clone(),
                    function: o.owning_function.clone(),
                    goal_span: o.goal_span.clone(),
                    detail,
                    requires_clauses: named
                        .into_iter()
                        .map(|e| RequiresClauseRef {
                            span: c.spans.get(&e).cloned(),
                            element: e,
                        })
                        .collect(),
                    check: ob.check.clone().expect("a Final_Core has a Check"),
                };
                prop_assert_eq!(warns[0], &want);
                expected_warnings.push(o.id.clone());
            }
        }
    }
    // Nothing else, and the warnings in obligation order.
    prop_assert_eq!(out.diagnostics.len(), expected_diagnostics);
    let got: Vec<ObligationId> = out
        .warnings
        .iter()
        .map(|w| match w {
            VacuityWarning::BodyIndependentPostcondition { obligation, .. } => obligation.clone(),
            other => panic!("unexpected warning {other:?}"),
        })
        .collect();
    expected_warnings.sort();
    prop_assert_eq!(got, expected_warnings);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn body_independence_warning_matches_its_predicate(c in case()) {
        verify(&c)?;
    }
}

// --------------------------------------------------------- branch coverage

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Branch {
    Skip,
    Undefined,
    BlockedUnattributed,
    BlockedUnlabelable,
    BlockedByBodyRequires,
    Nothing,
    NothingBodyRequiresInCore,
    WarnPreludeOnly,
    WarnRequiresOnly,
    WarnRequiresOnlyEmptyCore,
    WarnNamesDeclarationRequires,
    WarnUnknownOwner,
    WarnUnmappedRequires,
    MissingCheckError,
}

fn branches(c: &Case) -> Vec<Branch> {
    if !missing_checks(c).is_empty() {
        return vec![Branch::MissingCheckError];
    }
    let body_requires: BTreeSet<&ElementId> = c
        .model
        .elements
        .iter()
        .filter(|e| e.in_body)
        .map(|e| &e.id)
        .collect();
    let mut out = Vec::new();
    for ob in &c.obs {
        let o = &ob.obligation;
        match expect(&c.model, ob) {
            Expect::Skip => out.push(Branch::Skip),
            Expect::Undefined => out.push(Branch::Undefined),
            Expect::Blocked {
                unattributed,
                elements,
            } => {
                if unattributed > 0 {
                    out.push(Branch::BlockedUnattributed);
                }
                if !elements.is_empty() {
                    out.push(Branch::BlockedUnlabelable);
                }
                if elements.iter().any(|e| body_requires.contains(e)) {
                    out.push(Branch::BlockedByBodyRequires);
                }
            }
            Expect::Nothing => {
                out.push(Branch::Nothing);
                let core = o.final_core.as_ref().unwrap();
                if core.iter().any(|e| body_requires.contains(e)) {
                    out.push(Branch::NothingBodyRequiresInCore);
                }
            }
            Expect::Warn { detail, named } => {
                match detail {
                    BodyIndependenceDetail::PreludeOnly => out.push(Branch::WarnPreludeOnly),
                    BodyIndependenceDetail::RequiresOnly => out.push(Branch::WarnRequiresOnly),
                }
                if detail == BodyIndependenceDetail::RequiresOnly
                    && o.final_core.as_ref().unwrap().is_empty()
                {
                    out.push(Branch::WarnRequiresOnlyEmptyCore);
                }
                if named.iter().any(|e| e.as_str().starts_with('d')) {
                    out.push(Branch::WarnNamesDeclarationRequires);
                }
                if o.owning_function
                    .as_ref()
                    .is_none_or(|f| c.model.function(f).is_none())
                {
                    out.push(Branch::WarnUnknownOwner);
                }
                if named.iter().any(|e| !c.spans.contains_key(e)) {
                    out.push(Branch::WarnUnmappedRequires);
                }
            }
        }
    }
    out
}

#[test]
fn the_generator_reaches_every_branch() {
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &[35; 32]),
    );
    let strategy = case();
    let mut hits: BTreeMap<Branch, usize> = BTreeMap::new();
    let cases = 2000;
    for _ in 0..cases {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        for b in branches(&c) {
            *hits.entry(b).or_insert(0) += 1;
        }
    }
    eprintln!("branch hits over {cases} cases: {hits:?}");
    for b in [
        Branch::Skip,
        Branch::Undefined,
        Branch::BlockedUnattributed,
        Branch::BlockedUnlabelable,
        Branch::BlockedByBodyRequires,
        Branch::Nothing,
        Branch::NothingBodyRequiresInCore,
        Branch::WarnPreludeOnly,
        Branch::WarnRequiresOnly,
        Branch::WarnRequiresOnlyEmptyCore,
        Branch::WarnNamesDeclarationRequires,
        Branch::WarnUnknownOwner,
        Branch::WarnUnmappedRequires,
        Branch::MissingCheckError,
    ] {
        let n = hits.get(&b).copied().unwrap_or(0);
        assert!(n >= 20, "{b:?} reached only {n} times in {cases} cases");
    }
}
