// Feature: verus-cov, Property 10: Missing_Ensures_Flag follows the ensures/trait rule
//
// For all functions, the Missing_Ensures_Flag is set exactly on non-External
// exec functions with a body and no own or locatable-trait ensures clause
// (reason no_ensures, or trait_spec_unknown when the trait declaration is
// outside or unlocatable), and never on spec, proof, External, bodiless-trait,
// or ensures-bearing functions.
//
// The oracle below restates Requirement 4.1, 4.2, 4.5 and 4.6 from the
// SourceModel; it shares no code with `missing_ensures.rs`. It counts a
// function's own ensures clauses through the elements' owning function (the
// implementation goes through the function's element list), and only those in
// the declaration: an ensures clause of a closure, loop or assert-by proof in
// the body is not the function's (`in_body`). A returns clause counts as an
// ensures clause; a default_ensures clause counts for the default body that
// declares it but not for an implementation that overrides it (4.6). The
// Function_Class comes from the real Trust_Mapper: Property 8 tests it.
//
// The generator links implementations only to declarations it built, so the
// strategy here retargets some in-crate links to a function that is not in
// the model, which the Trust_Mapper cannot locate (4.2). The second property
// checks the Requirement 4.4 note on the same models.
// Validates: Requirements 4.1, 4.2, 4.5

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::ids::FunctionId;
use verus_cov_model::source::{
    ElementKind, ExclusionSet, FlagReason, FunctionClass, FunctionMode, SourceFunction,
    SourceModel, TraitDeclaration, TraitLink, TrustMap, TrustNoteKind,
};
use verus_cov_model::span::SourceSpan;
use verus_cov_testkit::gen_source::any_source_model;
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};

/// What the strategy does to one generated function, on top of the generator.
#[derive(Debug, Clone)]
struct Reshape {
    /// 0: make it a trait method declaration; 1: make it an exec function
    /// with a body that implements a trait method declaration in the model;
    /// 2: the same, leaving its mode and body; 3: make it an exec function
    /// with a body whose trait method declaration is a function not in the
    /// model; otherwise leave it.
    role: u8,
    /// For a declaration: 0, all its ensures clauses are default_ensures
    /// clauses; 1, it has a returns clause; otherwise leave it.
    shape: u8,
    pick: prop::sample::Index,
}

/// Generated models, reshaped so that implementations meet each kind of
/// trait method declaration often. The generator links an implementation to
/// a declaration in the crate only now and then, and to a declaration whose
/// clauses are all default_ensures clauses or that has a returns clause
/// rarely; it never links to a function that is not in the model, which the
/// Trust_Mapper cannot locate (4.2). Most generated functions are spec or
/// proof functions, so most reshaped implementations are made exec functions
/// with a body. The reshaped model keeps the generator's invariants, except
/// that a link can name a missing function.
fn model() -> impl Strategy<Value = SourceModel> {
    let reshape = (0u8..8, 0u8..4, any::<prop::sample::Index>())
        .prop_map(|(role, shape, pick)| Reshape { role, shape, pick });
    (any_source_model(), prop::collection::vec(reshape, 32)).prop_map(|(mut m, reshapes)| {
        let mut declared: BTreeMap<FunctionId, usize> = BTreeMap::new();
        for e in &m.elements {
            if e.kind == ElementKind::EnsuresClause
                && !e.in_body
                && let Some(owner) = &e.function
            {
                *declared.entry(owner.clone()).or_insert(0) += 1;
            }
        }
        let at = |k: usize| &reshapes[k % reshapes.len()];
        for (k, f) in m.functions.iter_mut().enumerate() {
            if at(k).role == 0 {
                f.is_trait_method_declaration = true;
            }
            if f.is_trait_method_declaration {
                match at(k).shape {
                    0 => f.default_ensures_clauses = declared.get(&f.id).copied().unwrap_or(0),
                    1 => f.has_returns_clause = true,
                    _ => {}
                }
            }
        }
        let declarations: Vec<FunctionId> = m
            .functions
            .iter()
            .filter(|f| f.is_trait_method_declaration)
            .map(|f| f.id.clone())
            .collect();
        for (k, f) in m.functions.iter_mut().enumerate() {
            let r = at(k);
            let others: Vec<&FunctionId> = declarations.iter().filter(|d| **d != f.id).collect();
            if matches!(r.role, 1 | 2) && !others.is_empty() {
                f.implements = Some(TraitLink {
                    trait_path: "crate::Tr".into(),
                    method: format!("m{k}"),
                    declaration: TraitDeclaration::InTargetCrate {
                        function: others[r.pick.index(others.len())].clone(),
                    },
                });
            }
            if r.role == 3 {
                f.implements = Some(TraitLink {
                    trait_path: "crate::Gone".into(),
                    method: format!("m{k}"),
                    declaration: TraitDeclaration::InTargetCrate {
                        function: FunctionId::new(format!("gone{k}")),
                    },
                });
            }
            if matches!(r.role, 1 | 3) && f.implements.is_some() {
                f.mode = FunctionMode::Exec;
                f.has_body = true;
            }
        }
        m
    })
}

/// Which branch of Requirement 4 decides a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Case {
    NotExec,
    External,
    NoBody,
    OwnEnsuresClause,
    ReturnsClause,
    /// Not flagged although it has an ensures clause in its body only.
    BodyEnsuresOnly,
    NoTrait,
    DeclarationWithEnsures,
    DeclarationWithReturns,
    DeclarationWithoutEnsures,
    /// The declaration's only ensures clauses are default_ensures clauses.
    DeclarationWithDefaultEnsuresOnly,
    DeclarationOutside,
    DeclarationUnknown,
    DeclarationMissing,
}

struct Oracle<'m> {
    functions: BTreeMap<&'m FunctionId, &'m SourceFunction>,
    /// Ensures clauses in each function's declaration.
    declared_ensures: BTreeMap<&'m FunctionId, usize>,
    /// Ensures clauses of constructs in each function's body.
    body_ensures: BTreeMap<&'m FunctionId, usize>,
}

impl<'m> Oracle<'m> {
    fn new(m: &'m SourceModel) -> Self {
        let mut declared_ensures = BTreeMap::new();
        let mut body_ensures = BTreeMap::new();
        for e in &m.elements {
            if e.kind != ElementKind::EnsuresClause {
                continue;
            }
            if let Some(owner) = &e.function {
                let count = if e.in_body {
                    &mut body_ensures
                } else {
                    &mut declared_ensures
                };
                *count.entry(owner).or_insert(0) += 1;
            }
        }
        Oracle {
            functions: m.functions.iter().map(|f| (&f.id, f)).collect(),
            declared_ensures,
            body_ensures,
        }
    }

    fn declared(&self, f: &SourceFunction) -> usize {
        self.declared_ensures.get(&f.id).copied().unwrap_or(0)
    }

    /// The expected flag (4.1, 4.2, 4.5, 4.6) and the branch that decides it.
    fn expect(&self, f: &SourceFunction, class: FunctionClass) -> (Option<FlagReason>, Case) {
        if f.mode != FunctionMode::Exec {
            return (None, Case::NotExec);
        }
        if class == FunctionClass::External {
            return (None, Case::External);
        }
        if !f.has_body {
            return (None, Case::NoBody);
        }
        // A function's own clauses, default_ensures ones included (4.6: they
        // count for the default body that declares them).
        if self.declared(f) > 0 {
            return (None, Case::OwnEnsuresClause);
        }
        if f.has_returns_clause {
            return (None, Case::ReturnsClause);
        }
        let Some(link) = &f.implements else {
            let case = if self.body_ensures.get(&f.id).copied().unwrap_or(0) > 0 {
                Case::BodyEnsuresOnly
            } else {
                Case::NoTrait
            };
            return (Some(FlagReason::NoEnsures), case);
        };
        match &link.declaration {
            TraitDeclaration::InTargetCrate { function } => match self.functions.get(function) {
                Some(d) if d.has_returns_clause => (None, Case::DeclarationWithReturns),
                // An overriding implementation does not inherit the
                // declaration's default_ensures clauses (4.6).
                Some(d) if self.declared(d) > d.default_ensures_clauses => {
                    (None, Case::DeclarationWithEnsures)
                }
                Some(d) if self.declared(d) > 0 => (
                    Some(FlagReason::NoEnsures),
                    Case::DeclarationWithDefaultEnsuresOnly,
                ),
                Some(_) => (Some(FlagReason::NoEnsures), Case::DeclarationWithoutEnsures),
                None => (Some(FlagReason::TraitSpecUnknown), Case::DeclarationMissing),
            },
            TraitDeclaration::OutsideTargetCrate => {
                (Some(FlagReason::TraitSpecUnknown), Case::DeclarationOutside)
            }
            TraitDeclaration::Unknown => {
                (Some(FlagReason::TraitSpecUnknown), Case::DeclarationUnknown)
            }
        }
    }

    /// Whether Requirement 4.4 asks for a note on `f`: an exec function
    /// without an ensures clause whose trait declaration is neither located
    /// nor known to be outside the crate.
    fn wants_note(&self, f: &SourceFunction) -> bool {
        let Some(link) = &f.implements else {
            return false;
        };
        let not_located = match &link.declaration {
            TraitDeclaration::InTargetCrate { function } => !self.functions.contains_key(function),
            TraitDeclaration::OutsideTargetCrate => false,
            TraitDeclaration::Unknown => true,
        };
        f.mode == FunctionMode::Exec
            && self.declared(f) == 0
            && !f.has_returns_clause
            && not_located
    }
}

fn classify(m: &SourceModel) -> TrustMap {
    SyntaxTrustMapper.classify(m, &ExclusionSet::new())
}

/// The span a note on `f` carries (Requirements 17.4, 17.5): the last
/// macro_rules invocation with a span in the chain, which runs innermost
/// first; else the function's own span; else the first invocation with a
/// span; else none.
fn function_spans(f: &SourceFunction) -> Vec<Option<SourceSpan>> {
    let chain = &f.span.invocation_chain;
    let mut rules = None;
    for m in chain {
        if m.is_macro_rules && m.span.is_some() {
            rules = m.span.clone();
        }
    }
    let first_site = chain
        .iter()
        .find(|m| m.span.is_some())
        .and_then(|m| m.span.clone());
    vec![rules.or_else(|| f.span.span.clone()).or(first_site)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn missing_ensures_flag_follows_the_rule(m in model()) {
        let oracle = Oracle::new(&m);
        let t = classify(&m);
        for f in &m.functions {
            let got = &t.functions[&f.id];
            let (want, case) = oracle.expect(f, got.class);
            prop_assert_eq!(got.missing_ensures, want, "{} ({:?}): {:?}", f.id, case, f);
        }
    }

    #[test]
    fn unlocated_trait_declarations_are_noted(m in model()) {
        let oracle = Oracle::new(&m);
        let t = classify(&m);
        let mut noted: BTreeMap<&FunctionId, usize> = BTreeMap::new();
        for n in t
            .notes
            .iter()
            .filter(|n| n.kind == TrustNoteKind::TraitDeclarationNotLocated)
        {
            *noted.entry(&n.function).or_insert(0) += 1;
            let f = oracle.functions[&n.function];
            prop_assert!(oracle.wants_note(f), "unexpected note {:?}", n);
            let link = f.implements.as_ref().unwrap();
            prop_assert!(n.message.contains(&link.trait_path), "{:?}", n);
            prop_assert!(n.message.contains(&f.rust_path), "{:?}", n);
            prop_assert!(function_spans(f).contains(&n.span), "{:?} for {:?}", n, f.span);
        }
        for f in &m.functions {
            let want = usize::from(oracle.wants_note(f));
            prop_assert_eq!(noted.get(&f.id).copied().unwrap_or(0), want, "{}", f.id);
        }
    }
}

/// The models reach every branch of the rule, so the properties above are not
/// met vacuously.
#[test]
fn generated_models_reach_every_branch() {
    let mut runner = TestRunner::deterministic();
    let strategy = model();
    let mut seen: BTreeSet<Case> = BTreeSet::new();
    let mut external_noted = false;
    for _ in 0..512 {
        let m = strategy.new_tree(&mut runner).unwrap().current();
        let oracle = Oracle::new(&m);
        let t = classify(&m);
        for f in &m.functions {
            let class = t.functions[&f.id].class;
            seen.insert(oracle.expect(f, class).1);
            external_noted |= class == FunctionClass::External && oracle.wants_note(f);
        }
    }
    let all = [
        Case::NotExec,
        Case::External,
        Case::NoBody,
        Case::OwnEnsuresClause,
        Case::ReturnsClause,
        Case::BodyEnsuresOnly,
        Case::NoTrait,
        Case::DeclarationWithEnsures,
        Case::DeclarationWithReturns,
        Case::DeclarationWithoutEnsures,
        Case::DeclarationWithDefaultEnsuresOnly,
        Case::DeclarationOutside,
        Case::DeclarationUnknown,
        Case::DeclarationMissing,
    ];
    let missing: Vec<&Case> = all.iter().filter(|c| !seen.contains(c)).collect();
    assert!(missing.is_empty(), "branches never reached: {missing:?}");
    assert!(
        external_noted,
        "no External function with an unlocated declaration"
    );
}
