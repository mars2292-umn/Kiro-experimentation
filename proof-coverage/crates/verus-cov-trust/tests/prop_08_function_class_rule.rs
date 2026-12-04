// Feature: verus-cov, Property 8: Function_Class matches the syntactic rule
//
// For all functions, the assigned Function_Class is External when marked
// external, else External_Body when marked external_body, else
// Contains_Assume when an assume/admit occurs at the counted nesting depths,
// else Verified.
//
// The oracle below restates Requirement 3.3 to 3.6 and 3.15 directly from
// the SourceModel, as predicates over the function and the functions whose
// bodies contain it. The SourceModel already records the assume and admit
// sites at the counted nesting depths of 3.5 (task 14.1's syntax walk), so
// "contains an assume" is "has an assume site".
// Validates: Requirements 3.3, 3.4, 3.5, 3.6

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::ids::FunctionId;
use verus_cov_model::source::{
    AttributeOrigin, DeclarationForm, ExclusionSet, FunctionClass, SourceAttribute, SourceFunction,
    SourceModel,
};
use verus_cov_testkit::gen_source::any_source_model;
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};

/// The attributes by which Verus opts a function into verification, as the
/// Verus_Cov documentation lists them (Requirement 3.3; Spike 7, from
/// `external.rs`): `verify`, `external_body`, `external_fn_specification`,
/// `external_type_specification`, `external_trait_specification`, the mode
/// attributes, and `verus_macro`.
const OPT_IN: [&str; 9] = [
    "verify",
    "external_body",
    "external_fn_specification",
    "external_type_specification",
    "external_trait_specification",
    "spec",
    "proof",
    "exec",
    "verus_macro",
];

/// The `verifier::` name of an attribute, ignoring any arguments.
fn name(a: &SourceAttribute) -> &str {
    let n = a.path.strip_prefix("verifier::").unwrap_or("");
    n.split('(').next().unwrap_or(n)
}

/// Whether `f` carries an attribute named `n` itself (`Function`) or through
/// an enclosing module, impl block or trait whose marking Verus applies to it
/// (`Module`, `Impl`, `Trait`). An attribute on a statement marks no function.
fn carries(f: &SourceFunction, n: &str) -> bool {
    f.attributes
        .iter()
        .any(|a| a.origin != AttributeOrigin::Statement && name(a) == n)
}

fn carries_own(f: &SourceFunction, n: &str) -> bool {
    f.attributes
        .iter()
        .any(|a| a.origin == AttributeOrigin::Function && name(a) == n)
}

struct Oracle<'a> {
    by_id: BTreeMap<&'a FunctionId, &'a SourceFunction>,
}

impl<'a> Oracle<'a> {
    fn new(m: &'a SourceModel) -> Self {
        Self {
            by_id: m.functions.iter().map(|f| (&f.id, f)).collect(),
        }
    }

    /// The function whose body contains `f`; a parent the model lacks is no
    /// parent.
    fn parent(&self, f: &SourceFunction) -> Option<&'a SourceFunction> {
        f.parent_function
            .as_ref()
            .and_then(|p| self.by_id.get(p).copied())
    }

    /// Marked external, on itself or an enclosing item, or nested in a
    /// function so marked or in an External_Body function (3.3). Verus
    /// ignores every item nested in an item it ignores, so the marking
    /// reaches the whole nest.
    fn marked_external(&self, f: &SourceFunction) -> bool {
        carries(f, "external")
            || self.parent(f).is_some_and(|p| {
                self.marked_external(p) || self.class(p) == FunctionClass::ExternalBody
            })
    }

    /// Opted in to verification: written inside the Verus syntax macro,
    /// carrying an opt-in attribute (on itself or an enclosing item), or
    /// nested in a function that Verus verifies, whose nested items Verus
    /// verifies too.
    fn opted_in(&self, f: &SourceFunction) -> bool {
        f.in_verus_macro
            || OPT_IN.iter().any(|n| carries(f, n))
            || self.parent(f).is_some_and(|p| {
                matches!(
                    self.class(p),
                    FunctionClass::Verified | FunctionClass::ContainsAssume
                )
            })
    }

    /// Marked external_body (3.4): the attribute on the function itself, or
    /// a declaration form Verus treats as external_body (axiom fn,
    /// assume_specification, external_fn_specification, a method of an
    /// external_trait_specification trait), or that trait marking.
    fn marked_external_body(&self, f: &SourceFunction) -> bool {
        f.form != DeclarationForm::FnItem
            || carries_own(f, "external_body")
            || carries_own(f, "external_fn_specification")
            || f.attributes.iter().any(|a| {
                a.origin == AttributeOrigin::Trait
                    && matches!(
                        name(a),
                        "external_trait_specification" | "external_trait_extension"
                    )
            })
    }

    /// An assume or admit in the body (3.5), or an attribute by which Verus
    /// assumes termination or allows undeclared external calls (3.15).
    fn assumes(&self, f: &SourceFunction) -> bool {
        !f.assume_sites.is_empty() || carries(f, "assume_termination") || carries(f, "assume")
    }

    fn class(&self, f: &SourceFunction) -> FunctionClass {
        if self.marked_external(f) || !self.opted_in(f) {
            FunctionClass::External
        } else if self.marked_external_body(f) {
            FunctionClass::ExternalBody
        } else if self.assumes(f) {
            FunctionClass::ContainsAssume
        } else {
            FunctionClass::Verified
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn function_class_matches_the_rule(m in any_source_model()) {
        let t = SyntaxTrustMapper.classify(&m, &ExclusionSet::new());
        let oracle = Oracle::new(&m);
        prop_assert_eq!(t.functions.len(), m.functions.len());
        for f in &m.functions {
            let got = t.functions.get(&f.id).map(|x| x.class);
            prop_assert_eq!(got, Some(oracle.class(f)), "function {:?}: {:#?}", f.id, f);
        }
    }
}

/// The generator reaches every class and every branch of the rule that it
/// can produce, so the property above is not met vacuously.
#[test]
fn generated_models_reach_every_class() {
    let mut runner = TestRunner::deterministic();
    let strategy = any_source_model();
    let mut seen: BTreeSet<FunctionClass> = BTreeSet::new();
    let mut nested_in_external_body = false;
    let mut outside_macro_external = false;
    for _ in 0..256 {
        let m = strategy.new_tree(&mut runner).unwrap().current();
        let t = SyntaxTrustMapper.classify(&m, &ExclusionSet::new());
        for f in &m.functions {
            let class = t.functions[&f.id].class;
            seen.insert(class);
            if let Some(p) = &f.parent_function
                && t.functions[p].class == FunctionClass::ExternalBody
            {
                nested_in_external_body = true;
            }
            if !f.in_verus_macro && class == FunctionClass::External && !carries(f, "external") {
                outside_macro_external = true;
            }
        }
    }
    assert_eq!(seen.len(), 4, "classes seen: {seen:?}");
    assert!(nested_in_external_body);
    assert!(outside_macro_external);
}
