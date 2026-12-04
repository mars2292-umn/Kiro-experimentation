// Feature: verus-cov, Property 14: Category partition invariant
//
// For all Rollup scopes, the counts of Proof_Obligations in the Spec, Safety,
// and Unclassified groups sum to the number of Proof_Obligations whose owning
// function is in that scope.
// Validates: Requirements 6.6, 6.9
//
// The oracle assigns categories from its own table of the nine kinds; it
// shares no code with `rollup.rs` or `category_of`.

use proptest::prelude::*;
use verus_cov_model::obligation::{ObligationCategory, ObligationKind};
use verus_cov_model::report::{RollupCounts, Rollups};
use verus_cov_report::rollup::{RollupInput, build_rollups};
use verus_cov_testkit::gen_rollup::{RollupCase, RollupParams, Scope, rollup_case};

fn rollups(c: &RollupCase) -> Rollups {
    build_rollups(&RollupInput {
        crate_name: &c.crate_name,
        source: &c.source,
        functions: &c.functions,
        elements: &c.elements,
        analysis: &c.analysis,
        vacuity_warnings: &c.vacuity_warnings,
        diagnostics: &[],
    })
    .expect("a generated case is consistent")
}

/// Requirements 6.3 to 6.5, written out.
fn category(kind: ObligationKind) -> ObligationCategory {
    use ObligationKind as K;
    match kind {
        K::Postcondition | K::Assertion | K::LoopInvariant | K::CalleePrecondition => {
            ObligationCategory::Spec
        }
        K::ArithmeticOverflow | K::DivisionByZero | K::Bounds | K::Termination => {
            ObligationCategory::Safety
        }
        K::Unclassified => ObligationCategory::Unclassified,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn category_groups_partition_the_scope_obligations(c in rollup_case(RollupParams::default())) {
        let r = rollups(&c);
        let mut scopes: Vec<(Scope, &RollupCounts)> = r
            .functions
            .iter()
            .map(|f| (Scope::Function(f.function.clone()), &f.counts))
            .collect();
        scopes.extend(r.modules.iter().map(|m| (Scope::Module(m.module_path.clone()), &m.counts)));
        scopes.push((Scope::TargetCrate, &r.target_crate.counts));
        for (scope, counts) in scopes {
            let owned: Vec<ObligationKind> = c
                .analysis
                .obligations
                .iter()
                .filter(|o| c.in_scope(&scope, o.owning_function.as_ref()))
                .map(|o| o.kind)
                .collect();
            // One group per category, present even when empty (6.6).
            prop_assert_eq!(counts.per_category.len(), 3, "{:?}", scope);
            let mut groups_total = 0;
            for cat in [
                ObligationCategory::Spec,
                ObligationCategory::Safety,
                ObligationCategory::Unclassified,
            ] {
                let group = &counts.per_category[&cat].obligation_kind_counts;
                let in_group: usize = group.values().sum();
                groups_total += in_group;
                prop_assert_eq!(
                    in_group,
                    owned.iter().filter(|&&k| category(k) == cat).count(),
                    "{:?} {:?}", scope, cat
                );
                // A group lists exactly the kinds of its category.
                for (kind, n) in group {
                    prop_assert_eq!(category(*kind), cat);
                    prop_assert_eq!(*n, owned.iter().filter(|&&k| k == *kind).count());
                }
            }
            prop_assert_eq!(groups_total, owned.len(), "{:?}", scope);
        }
    }
}
