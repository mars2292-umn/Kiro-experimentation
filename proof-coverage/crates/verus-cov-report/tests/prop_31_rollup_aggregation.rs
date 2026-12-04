// Feature: verus-cov, Property 31: Rollup aggregation invariant
//
// For all categories and Element_Statuses, the Target_Crate Rollup count
// equals the sum of the corresponding module Rollup counts plus the number of
// unmapped Source_Elements with an unknown enclosing function that have that
// status, and unmapped elements with a known enclosing function are counted in
// that function's, its module's, and the crate's Rollups.
// Validates: Requirements 12.7, 17.7, 17.10
//
// The oracle tabulates the generated Element_Statuses itself; it shares no
// code with `rollup.rs`. Elements with an unknown enclosing function are
// unmapped here (Requirement 17.6); see the note in the report of task 16.4
// for a mapped one.

use proptest::prelude::*;
use std::collections::BTreeMap;
use verus_cov_model::ids::FunctionId;
use verus_cov_model::obligation::ObligationCategory;
use verus_cov_model::report::{RollupCounts, Rollups, StatusCounts};
use verus_cov_model::span::SpanMark;
use verus_cov_model::status::{ElementStatus, StatusKind};
use verus_cov_report::rollup::{RollupInput, build_rollups};
use verus_cov_testkit::gen_rollup::{RollupCase, RollupParams, Scope, rollup_case};

const KINDS: [StatusKind; 6] = [
    StatusKind::Necessary,
    StatusKind::Redundant,
    StatusKind::AssumedNecessary,
    StatusKind::Unused,
    StatusKind::Trusted,
    StatusKind::NotVerified,
];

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

/// The reported count of one status, read field by field.
fn reported(s: &StatusCounts, k: StatusKind) -> usize {
    match k {
        StatusKind::Necessary => s.necessary,
        StatusKind::Redundant => s.redundant,
        StatusKind::AssumedNecessary => s.assumed_necessary,
        StatusKind::Unused => s.unused,
        StatusKind::Trusted => s.trusted,
        StatusKind::NotVerified => s.not_verified,
    }
}

fn kind_of(s: ElementStatus) -> StatusKind {
    match s {
        ElementStatus::Necessary => StatusKind::Necessary,
        ElementStatus::Redundant => StatusKind::Redundant,
        ElementStatus::Assumed { .. } => StatusKind::AssumedNecessary,
        ElementStatus::Unused { .. } => StatusKind::Unused,
        ElementStatus::Trusted => StatusKind::Trusted,
        ElementStatus::NotVerified { .. } => StatusKind::NotVerified,
    }
}

/// Elements selected by `keep`, per (category, status).
fn tally(
    c: &RollupCase,
    keep: impl Fn(Option<&FunctionId>, SpanMark) -> bool,
) -> BTreeMap<(ObligationCategory, StatusKind), usize> {
    let mut t = BTreeMap::new();
    for e in c
        .elements
        .iter()
        .filter(|e| keep(e.owning_function.as_ref(), e.span_mark))
    {
        for category in ObligationCategory::ALL {
            *t.entry((category, kind_of(c.status(&e.id, category))))
                .or_insert(0) += 1;
        }
    }
    t
}

fn statuses(counts: &RollupCounts, category: ObligationCategory) -> &StatusCounts {
    &counts.per_category[&category].statuses
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn crate_counts_are_module_sums_plus_the_unknown_function_term(
        c in rollup_case(RollupParams::default())
    ) {
        let r = rollups(&c);
        let correction = tally(&c, |owner, mark| owner.is_none() && mark == SpanMark::Unmapped);
        for category in ObligationCategory::ALL {
            for k in KINDS {
                let crate_count = reported(statuses(&r.target_crate.counts, category), k);
                let module_sum: usize = r
                    .modules
                    .iter()
                    .map(|m| reported(statuses(&m.counts, category), k))
                    .sum();
                let term = correction.get(&(category, k)).copied().unwrap_or(0);
                prop_assert_eq!(crate_count, module_sum + term, "{:?} {:?}", category, k);
                // The correction term is reported in the crate Rollup (17.10).
                let reported_term = r
                    .target_crate
                    .unknown_function_unmapped
                    .get(&category)
                    .map(|s| reported(s, k));
                prop_assert_eq!(reported_term, Some(term), "{:?} {:?}", category, k);
            }
        }
        // Unmapped elements with an unknown function are in no module.
        let unknown = c.elements.iter().filter(|e| e.owning_function.is_none()).count();
        let in_modules: usize = r.modules.iter().map(|m| m.counts.element_count).sum();
        prop_assert_eq!(r.target_crate.counts.element_count, in_modules + unknown);
    }

    #[test]
    fn every_scope_counts_its_elements_mapped_or_not(c in rollup_case(RollupParams::default())) {
        let r = rollups(&c);
        let mut scopes: Vec<(Scope, &RollupCounts)> = r
            .functions
            .iter()
            .map(|f| (Scope::Function(f.function.clone()), &f.counts))
            .collect();
        scopes.extend(r.modules.iter().map(|m| (Scope::Module(m.module_path.clone()), &m.counts)));
        scopes.push((Scope::TargetCrate, &r.target_crate.counts));
        for (scope, counts) in scopes {
            // Every status count of the scope, unmapped elements included (17.7).
            let want = tally(&c, |owner, _| c.in_scope(&scope, owner));
            for category in ObligationCategory::ALL {
                for k in KINDS {
                    prop_assert_eq!(
                        reported(statuses(counts, category), k),
                        want.get(&(category, k)).copied().unwrap_or(0),
                        "{:?} {:?} {:?}", scope, category, k
                    );
                }
            }
            // The unmapped count, without macro_invocation_site (12.5).
            let unmapped = c
                .elements
                .iter()
                .filter(|e| {
                    c.in_scope(&scope, e.owning_function.as_ref())
                        && e.span_mark == SpanMark::Unmapped
                })
                .count();
            prop_assert_eq!(counts.unmapped_element_count, unmapped, "{:?}", scope);
        }
    }
}
