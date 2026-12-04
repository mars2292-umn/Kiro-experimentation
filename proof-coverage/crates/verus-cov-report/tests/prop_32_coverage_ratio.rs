// Feature: verus-cov, Property 32: Coverage_Ratio is Covered over Covered-plus-Not_Covered, null when the denominator is zero
//
// For all Rollups and categories, the Coverage_Ratio equals the
// Necessary-plus-Assumed_Necessary count divided by the Necessary,
// Assumed_Necessary, Redundant, and Unused count, and is null exactly when
// that denominator is zero.
// Validates: Requirements 12.3, 12.4
//
// The oracle counts the generated Element_Statuses of each scope itself and
// divides; it shares no code with `rollup.rs` or `StatusCounts`.

use proptest::prelude::*;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::report::{RollupCounts, Rollups};
use verus_cov_model::status::ElementStatus;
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn coverage_ratio_is_covered_over_covered_plus_not_covered(
        c in rollup_case(RollupParams { max_elements: 8, ..RollupParams::default() })
    ) {
        let r = rollups(&c);
        let mut scopes: Vec<(Scope, &RollupCounts)> = r
            .functions
            .iter()
            .map(|f| (Scope::Function(f.function.clone()), &f.counts))
            .collect();
        scopes.extend(r.modules.iter().map(|m| (Scope::Module(m.module_path.clone()), &m.counts)));
        scopes.push((Scope::TargetCrate, &r.target_crate.counts));
        for (scope, counts) in scopes {
            for category in ObligationCategory::ALL {
                let (mut covered, mut not_covered) = (0u32, 0u32);
                for e in c
                    .elements
                    .iter()
                    .filter(|e| c.in_scope(&scope, e.owning_function.as_ref()))
                {
                    match c.status(&e.id, category) {
                        ElementStatus::Necessary | ElementStatus::Assumed { .. } => covered += 1,
                        ElementStatus::Redundant | ElementStatus::Unused { .. } => not_covered += 1,
                        ElementStatus::Trusted | ElementStatus::NotVerified { .. } => {}
                    }
                }
                let got = counts.per_category[&category].coverage_ratio;
                let denominator = covered + not_covered;
                if denominator == 0 {
                    prop_assert_eq!(got, None, "{:?} {:?}", scope, category);
                } else {
                    let want = f64::from(covered) / f64::from(denominator);
                    prop_assert_eq!(got, Some(want), "{:?} {:?}", scope, category);
                    prop_assert!((0.0..=1.0).contains(&want));
                }
            }
        }
    }
}
