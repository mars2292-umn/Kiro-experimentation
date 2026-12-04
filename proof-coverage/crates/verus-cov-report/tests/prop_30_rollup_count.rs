// Feature: verus-cov, Property 30: Rollup count invariant
//
// For all Rollups and categories, the six Element_Status counts sum to the
// number of Source_Elements in the Rollup's scope.
// Validates: Requirements 12.6
//
// The oracle counts the generated elements of each scope directly; it shares
// no code with `rollup.rs`.

use proptest::prelude::*;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::report::{RollupCounts, Rollups, StatusCounts};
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

fn scopes(r: &Rollups) -> Vec<(Scope, &RollupCounts)> {
    let mut v: Vec<(Scope, &RollupCounts)> = r
        .functions
        .iter()
        .map(|f| (Scope::Function(f.function.clone()), &f.counts))
        .collect();
    v.extend(
        r.modules
            .iter()
            .map(|m| (Scope::Module(m.module_path.clone()), &m.counts)),
    );
    v.push((Scope::TargetCrate, &r.target_crate.counts));
    v
}

fn six_sum(s: &StatusCounts) -> usize {
    s.necessary + s.redundant + s.assumed_necessary + s.unused + s.trusted + s.not_verified
}

fn check(c: &RollupCase) -> Result<(), TestCaseError> {
    let r = rollups(c);
    let all = scopes(&r);
    // One Rollup per function and module and one for the crate (12.1).
    prop_assert_eq!(all.len(), c.functions.len() + c.source.modules.len() + 1);
    for (scope, counts) in all {
        let in_scope = c
            .elements
            .iter()
            .filter(|e| c.in_scope(&scope, e.owning_function.as_ref()))
            .count();
        prop_assert_eq!(counts.element_count, in_scope, "{:?}", scope);
        for category in ObligationCategory::ALL {
            let group = counts
                .per_category
                .get(&category)
                .ok_or_else(|| TestCaseError::fail(format!("{scope:?}: {category:?} missing")))?;
            prop_assert_eq!(
                six_sum(&group.statuses),
                in_scope,
                "{:?} {:?}: {:?}",
                scope,
                category,
                group.statuses
            );
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn six_status_counts_sum_to_the_scope_element_count(c in rollup_case(RollupParams::default())) {
        check(&c)?;
    }

    #[test]
    fn the_invariant_holds_with_mapped_elements_of_unknown_function(
        c in rollup_case(RollupParams { mapped_unknown_owner: true, ..RollupParams::default() })
    ) {
        check(&c)?;
    }
}
