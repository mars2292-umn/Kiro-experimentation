// Feature: verus-cov, Property 9: Every Source_Element gets exactly one Trust_Class
//
// For all source models, each Source_Element has exactly one Trust_Class,
// equal to Not_Verified for External functions, External_Body bodies and
// decreases clauses, and excluded functions (with excluded_by_arguments where
// applicable), Trusted for assume/admit in Contains_Assume functions and
// External_Body spec clauses, and Checked otherwise.
// Validates: Requirements 3.8, 3.9, 3.10, 3.11, 3.13
//
// The oracle below restates the criteria from the requirements; it shares no
// code with `trust_class.rs`. It takes each function's Function_Class from
// the TrustMap (Property 8 checks those) and reads everything else from the
// SourceModel. A Body_Element is a statement, a loop invariant clause, or a
// clause marked `in_body` (glossary Body_Element).

use proptest::prelude::*;
use std::collections::BTreeSet;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    ElementKind, ElementTrust, ExclusionSet, FunctionClass, SourceModel, SourceModelElement,
    TrustClass, TrustMap,
};
use verus_cov_testkit::gen_source::any_source_model;
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};

/// Whether the element lies in its function's body.
fn in_body(e: &SourceModelElement) -> bool {
    use ElementKind::*;
    match e.kind {
        ExecStatement | ProofStatement | LoopInvariantClause => true,
        RequiresClause | EnsuresClause | DecreasesClause => e.in_body,
    }
}

/// A specification clause of the function declaration itself (3.13).
fn declaration_spec_clause(e: &SourceModelElement) -> bool {
    matches!(
        e.kind,
        ElementKind::RequiresClause | ElementKind::EnsuresClause
    ) && !e.in_body
}

/// The expected Trust_Class of `e`, and whether excluded_by_arguments is set.
fn expected(
    m: &SourceModel,
    t: &TrustMap,
    ex: &ExclusionSet,
    e: &SourceModelElement,
) -> (TrustClass, bool) {
    // 3.10: an element whose function is unknown, or not in the model, meets
    // no other criterion.
    let Some(owner) = e
        .function
        .as_ref()
        .and_then(|f| m.functions.iter().find(|x| &x.id == f))
    else {
        return (TrustClass::Checked, false);
    };
    let class = t.functions[&owner.id].class;
    let excluded = ex.contains(&owner.id);
    let is_assume = owner
        .assume_sites
        .iter()
        .any(|s| s.element.as_ref() == Some(&e.id));
    match class {
        // 3.9: every Source_Element of an External function, excluded or not.
        FunctionClass::External => (TrustClass::NotVerified, false),
        // 3.13: the declaration's requires and ensures clauses.
        FunctionClass::ExternalBody if declaration_spec_clause(e) => (TrustClass::Trusted, false),
        // 3.9: the body and every decreases clause, assume statements included.
        FunctionClass::ExternalBody => {
            assert!(in_body(e) || e.kind == ElementKind::DecreasesClause);
            (TrustClass::NotVerified, false)
        }
        // 3.11: excluded Verified and Contains_Assume functions.
        FunctionClass::Verified | FunctionClass::ContainsAssume if excluded => {
            (TrustClass::NotVerified, true)
        }
        // 3.8: assume and admit statements of a Contains_Assume function.
        FunctionClass::ContainsAssume if is_assume => (TrustClass::Trusted, false),
        // 3.10.
        FunctionClass::Verified | FunctionClass::ContainsAssume => (TrustClass::Checked, false),
    }
}

fn exclusions(m: &SourceModel, pick: &[bool], extra: bool) -> ExclusionSet {
    let mut ex: ExclusionSet = m
        .functions
        .iter()
        .zip(pick)
        .filter(|(_, p)| **p)
        .map(|(f, _)| f.id.clone())
        .collect();
    if extra {
        ex.insert(FunctionId::new("not_in_the_model"));
    }
    ex
}

fn case() -> impl Strategy<Value = (SourceModel, Vec<bool>, bool)> {
    any_source_model().prop_flat_map(|m| {
        let n = m.functions.len();
        (
            Just(m),
            prop::collection::vec(prop::bool::weighted(0.3), n),
            any::<bool>(),
        )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn every_element_gets_exactly_the_class_the_criteria_give((m, pick, extra) in case()) {
        let ex = exclusions(&m, &pick, extra);
        let t = SyntaxTrustMapper.classify(&m, &ex);

        // Exactly one Trust_Class per Source_Element, and none for anything
        // else.
        let ids: BTreeSet<&ElementId> = m.elements.iter().map(|e| &e.id).collect();
        let keys: BTreeSet<&ElementId> = t.elements.keys().collect();
        prop_assert_eq!(&keys, &ids);

        for e in &m.elements {
            let (class, excluded_by_arguments) = expected(&m, &t, &ex, e);
            let got = t.elements[&e.id];
            prop_assert_eq!(
                got,
                ElementTrust { class, excluded_by_arguments },
                "{:?} ({:?}, in_body {}) of {:?}",
                e.id, e.kind, e.in_body, e.function
            );
        }
    }
}

/// The generator reaches every row of the rule: without this the property
/// could pass on models that never exercise a criterion.
#[test]
fn the_generated_models_reach_every_criterion() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    let mut rows: BTreeSet<&'static str> = BTreeSet::new();
    for _ in 0..512 {
        let (m, pick, extra) = strategy.new_tree(&mut runner).unwrap().current();
        let ex = exclusions(&m, &pick, extra);
        let t = SyntaxTrustMapper.classify(&m, &ex);
        for e in &m.elements {
            let class = e
                .function
                .as_ref()
                .and_then(|f| t.functions.get(f))
                .map(|f| f.class);
            let excluded = e.function.as_ref().is_some_and(|f| ex.contains(f));
            let is_assume = m.functions.iter().any(|f| {
                Some(&f.id) == e.function.as_ref()
                    && f.assume_sites
                        .iter()
                        .any(|s| s.element.as_ref() == Some(&e.id))
            });
            let row = match class {
                None => "unknown function",
                Some(FunctionClass::External) => "External",
                Some(FunctionClass::ExternalBody) if declaration_spec_clause(e) => {
                    "External_Body spec clause"
                }
                Some(FunctionClass::ExternalBody) if e.kind == ElementKind::DecreasesClause => {
                    if e.in_body {
                        "External_Body loop decreases"
                    } else {
                        "External_Body own decreases"
                    }
                }
                Some(FunctionClass::ExternalBody) if e.in_body => "External_Body body clause",
                Some(FunctionClass::ExternalBody) => "External_Body body",
                Some(FunctionClass::Verified | FunctionClass::ContainsAssume) if excluded => {
                    "excluded"
                }
                Some(FunctionClass::ContainsAssume) if is_assume => "assume statement",
                Some(_) => "checked",
            };
            rows.insert(row);
        }
    }
    for row in [
        "unknown function",
        "External",
        "External_Body spec clause",
        "External_Body own decreases",
        "External_Body loop decreases",
        "External_Body body clause",
        "External_Body body",
        "excluded",
        "assume statement",
        "checked",
    ] {
        assert!(rows.contains(row), "never generated: {row}");
    }
}
