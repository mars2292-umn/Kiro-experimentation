// Feature: verus-cov, Property 7: Every function gets exactly one Function_Class, independent of options and checks
//
// For all source models, the Trust_Mapper gives every function exactly one
// Function_Class. The class does not depend on any Verus_Cov_Option or on
// any Check: the mapper's only inputs are the SourceModel and the
// ExclusionSet (pinned below by the type of `TrustMapper::classify`), so no
// option value and no Check result can reach it. Within those inputs, the
// function part of the TrustMap (classes, Trusted_Base reasons, notes,
// Trusted_Items) is the same for every ExclusionSet, the same on every run,
// and the same when the functions, elements, attributes and assume sites of
// the model are listed in another order.
// Validates: Requirements 3.1, 3.2

use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::ids::FunctionId;
use verus_cov_model::source::{ExclusionSet, FunctionClass, SourceModel, TrustMap};
use verus_cov_testkit::gen_source::any_source_model;
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};

/// The mapper's whole input, as a type: a SourceModel and an ExclusionSet.
/// Adding an option or a Check result as an input would fail to compile here.
const CLASSIFY: fn(&SyntaxTrustMapper, &SourceModel, &ExclusionSet) -> TrustMap =
    <SyntaxTrustMapper as TrustMapper>::classify;

fn classify(m: &SourceModel, ex: &ExclusionSet) -> TrustMap {
    CLASSIFY(&SyntaxTrustMapper, m, ex)
}

fn classes(t: &TrustMap) -> BTreeMap<FunctionId, FunctionClass> {
    t.functions
        .iter()
        .map(|(k, v)| (k.clone(), v.class))
        .collect()
}

fn subset(m: &SourceModel, pick: &[bool], extra: bool) -> ExclusionSet {
    let mut ex: ExclusionSet = m
        .functions
        .iter()
        .zip(pick)
        .filter(|(_, p)| **p)
        .map(|(f, _)| f.id.clone())
        .collect();
    if extra {
        // A function the model does not have changes nothing either.
        ex.insert(FunctionId::new("not_in_the_model"));
    }
    ex
}

fn permute<T: Clone>(v: &[T], order: &[usize]) -> Vec<T> {
    order.iter().map(|&i| v[i].clone()).collect()
}

#[derive(Debug, Clone)]
struct Case {
    model: SourceModel,
    function_order: Vec<usize>,
    element_order: Vec<usize>,
    pick_a: Vec<bool>,
    pick_b: Vec<bool>,
    extra: bool,
}

fn case() -> impl Strategy<Value = Case> {
    any_source_model().prop_flat_map(|model| {
        let nf = model.functions.len();
        let ne = model.elements.len();
        (
            Just(model),
            Just((0..nf).collect::<Vec<_>>()).prop_shuffle(),
            Just((0..ne).collect::<Vec<_>>()).prop_shuffle(),
            prop::collection::vec(any::<bool>(), nf),
            prop::collection::vec(any::<bool>(), nf),
            any::<bool>(),
        )
            .prop_map(
                |(model, function_order, element_order, pick_a, pick_b, extra)| Case {
                    model,
                    function_order,
                    element_order,
                    pick_a,
                    pick_b,
                    extra,
                },
            )
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn function_class_is_independent_of_everything_but_the_source(c in case()) {
        let m = &c.model;
        let empty = ExclusionSet::new();
        let base = classify(m, &empty);

        // Exactly one class per function: one entry per function id, and no
        // entry for anything else.
        let ids: BTreeSet<&FunctionId> = m.functions.iter().map(|f| &f.id).collect();
        let keys: BTreeSet<&FunctionId> = base.functions.keys().collect();
        prop_assert_eq!(&keys, &ids);
        prop_assert_eq!(base.functions.len(), m.functions.len());

        // Deterministic.
        prop_assert_eq!(&classify(m, &empty), &base);

        // The same for any ExclusionSet; only the element Trust_Classes may
        // differ (Requirement 3.11).
        for ex in [subset(m, &c.pick_a, c.extra), subset(m, &c.pick_b, false)] {
            let t = classify(m, &ex);
            prop_assert_eq!(&t.functions, &base.functions);
            prop_assert_eq!(&t.notes, &base.notes);
            prop_assert_eq!(&t.trusted_items, &base.trusted_items);
            prop_assert_eq!(t.elements.len(), base.elements.len());
        }

        // The same when the model lists its functions, elements and
        // Trusted_Items in another order: the whole TrustMap is equal.
        let mut shuffled = m.clone();
        shuffled.functions = permute(&m.functions, &c.function_order);
        shuffled.elements = permute(&m.elements, &c.element_order);
        shuffled.trusted_items.reverse();
        let ex = subset(m, &c.pick_a, c.extra);
        prop_assert_eq!(&classify(&shuffled, &ex), &classify(m, &ex));

        // And when each function lists its attributes and assume sites in
        // another order: the classes are equal (the notes follow the order
        // in which the attributes are written, so they are not compared).
        let mut reordered = shuffled;
        for f in &mut reordered.functions {
            f.attributes.reverse();
            f.assume_sites.reverse();
        }
        prop_assert_eq!(classes(&classify(&reordered, &empty)), classes(&base));
    }
}
