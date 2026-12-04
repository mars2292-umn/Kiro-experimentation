// Feature: verus-cov, Property 33: Trusted_Base source-line counting and aggregation
//
// For all function bodies, the counted source lines equal the inclusive span
// from the opening-brace line to the closing-brace line (blank and comment
// lines included), each line counted at most once per scope, with zero for a
// body with no Target_Crate span or no body; and for every Trusted_Base count
// the Target_Crate value equals the sum over modules.
// Validates: Requirements 13.5, 13.7
//
// The oracle collects (file, line) pairs per scope from the generated bodies;
// it shares no code with `trusted_base.rs`. The aggregation covers the counts
// of Requirement 13.2, which Requirement 13.7 names; line counts are per
// scope, each line once, so the crate's are checked against the oracle rather
// than against a sum.

use proptest::prelude::*;
use std::collections::BTreeSet;
use verus_cov_model::report::{TrustedBaseCounts, TrustedBaseLineCounts, TrustedBaseSection};
use verus_cov_model::source::FunctionClass;
use verus_cov_report::trusted_base::{TrustedBaseInput, build_trusted_base};
use verus_cov_testkit::gen_rollup::{TrustedBaseCase, trusted_base_case};

fn section(c: &TrustedBaseCase) -> TrustedBaseSection {
    build_trusted_base(&TrustedBaseInput {
        source: &c.source,
        trust: &c.trust,
        functions: &c.functions,
        elements: &c.elements,
        items: &c.items,
        analysis: c.analysis.as_ref(),
    })
    .expect("a generated case is consistent")
}

/// The line counts of the functions selected by `in_scope`.
fn oracle_lines(c: &TrustedBaseCase, in_scope: impl Fn(&str) -> bool) -> TrustedBaseLineCounts {
    let mut external_body = BTreeSet::new();
    let mut external = BTreeSet::new();
    let mut bodies_without_span = 0;
    for f in c
        .source
        .functions
        .iter()
        .filter(|f| in_scope(&f.module_path))
    {
        let set = match c.trust.functions[&f.id].class {
            FunctionClass::ExternalBody => &mut external_body,
            FunctionClass::External => &mut external,
            FunctionClass::Verified | FunctionClass::ContainsAssume => continue,
        };
        if !f.has_body {
            continue;
        }
        match &f.body_span {
            Some(s) if c.source.source_files.contains(s.file()) => {
                let mut line = s.start_line();
                loop {
                    set.insert((s.file().to_owned(), line));
                    if line == s.end_line() {
                        break;
                    }
                    line += 1;
                }
            }
            _ => bodies_without_span += 1,
        }
    }
    TrustedBaseLineCounts {
        external_body_lines: external_body.len(),
        external_lines: external.len(),
        bodies_without_span,
    }
}

/// Every count of Requirement 13.2, as a list.
fn fields(c: &TrustedBaseCounts) -> [usize; 9] {
    [
        c.external_body_functions,
        c.external_functions,
        c.contains_assume_functions,
        c.unsupported_feature_functions,
        c.trusted_base_functions,
        c.assume_statements,
        c.admit_statements,
        c.trusted_elements,
        c.trusted_items,
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn body_lines_are_counted_once_per_scope(c in trusted_base_case()) {
        let t = section(&c);
        prop_assert_eq!(&t.crate_line_counts, &oracle_lines(&c, |_| true));
        // Every module is listed, including those with nothing in it (13.2).
        let listed: Vec<&str> = t.modules.iter().map(|m| m.module_path.as_str()).collect();
        let want: Vec<&str> = c.source.modules.iter().map(|m| m.path.as_str()).collect();
        prop_assert_eq!(listed, want);
        for m in &t.modules {
            prop_assert_eq!(
                &m.line_counts,
                &oracle_lines(&c, |p| p == m.module_path),
                "{}", m.module_path
            );
        }
    }

    #[test]
    fn crate_counts_are_the_sums_over_modules(c in trusted_base_case()) {
        let t = section(&c);
        let mut sum = [0usize; 9];
        for m in &t.modules {
            for (s, v) in sum.iter_mut().zip(fields(&m.counts)) {
                *s += v;
            }
        }
        prop_assert_eq!(fields(&t.crate_counts), sum);
        // The function and element counts against the generated input.
        let class_count = |class| {
            c.trust.functions.values().filter(|f| f.class == class).count()
        };
        prop_assert_eq!(t.crate_counts.external_body_functions, class_count(FunctionClass::ExternalBody));
        prop_assert_eq!(t.crate_counts.external_functions, class_count(FunctionClass::External));
        prop_assert_eq!(
            t.crate_counts.trusted_base_functions,
            c.trust.functions.values().filter(|f| !f.trusted_base_reasons.is_empty()).count()
        );
        prop_assert_eq!(
            t.crate_counts.trusted_elements,
            c.elements.iter().filter(|e| e.trust == verus_cov_model::source::TrustClass::Trusted).count()
        );
        prop_assert_eq!(t.crate_counts.trusted_items, c.trust.trusted_items.len());
    }
}
