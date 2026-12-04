// Feature: verus-cov, Property 6: Failed_Obligation ordering is the specified total order with nulls last
//
// For all sets of Failed_Obligations, the Report_Writer orders them by file
// path, then start line, start column, end line, end column, placing
// null-span obligations last in their original Verus order, and the output
// is a stable permutation of the input listing each obligation exactly once
// with its message preserved.
// Validates: Requirements 2.3, 2.6
//
// The oracle sorts the input positions by a tuple it builds itself (path
// bytes, the four numbers, then the position), with null spans after every
// span; it shares no code with `failed.rs` or the span ordering of the model.

#![cfg(unix)]

use proptest::prelude::*;
use std::path::Path;
use verus_cov_model::obligation::FailedObligation;
use verus_cov_model::source::{MacroInvocation, SpanCandidates};
use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark};
use verus_cov_report::failed::{RawFailure, list_failed_obligations, sort_failed_obligations};
use verus_cov_report::spans::SpanSelector;

const ROOT: &str = "/c";
/// Source_Files, as the report writes them. `src/a.rs` and `src/a/b.rs`
/// differ at a byte where `.` sorts before `/`; `/ext/z.rs` is outside the
/// root and written absolute, so it sorts before every relative path.
const FILES: [&str; 5] = [
    "src/a.rs",
    "src/a/b.rs",
    "src/b.rs",
    "src/ä.rs",
    "/ext/z.rs",
];
const LINES: u32 = 4;
const WIDTH: u32 = 6;

fn reader(abs: &str) -> Option<String> {
    let known = FILES
        .iter()
        .any(|f| abs == *f || abs == format!("{ROOT}/{f}"));
    known.then(|| vec!["x".repeat(WIDTH as usize); LINES as usize].join("\n"))
}

/// A span in one of the files (by index), start not after end.
fn span() -> impl Strategy<Value = (usize, u32, u32, u32, u32)> {
    (
        0..FILES.len(),
        1..=LINES,
        1..=LINES,
        1..=WIDTH + 1,
        1..=WIDTH + 1,
    )
        .prop_map(|(f, l1, l2, c1, c2)| {
            let (l1, l2) = (l1.min(l2), l1.max(l2));
            let (c1, c2) = if l1 == l2 {
                (c1.min(c2), c1.max(c2))
            } else {
                (c1, c2)
            };
            (f, l1, c1, l2, c2)
        })
}

#[derive(Debug, Clone)]
struct Input {
    /// `None`: the failure has no usable span and is unmapped.
    span: Option<(usize, u32, u32, u32, u32)>,
    /// Whether the span reaches the report through a macro invocation site
    /// rather than directly.
    via_site: bool,
    message: String,
}

fn input() -> impl Strategy<Value = Input> {
    // Few distinct spans, so that equal spans are common.
    let span = prop_oneof![
        3 => span().prop_map(Some),
        1 => Just(Some((0, 1, 1, 1, 2))),
        2 => Just(None),
    ];
    (span, any::<bool>(), "\\PC{0,12}").prop_map(|(span, via_site, message)| Input {
        span,
        via_site,
        message,
    })
}

fn source_span(s: (usize, u32, u32, u32, u32)) -> SourceSpan {
    SourceSpan::new(FILES[s.0], s.1, s.2, s.3, s.4).unwrap()
}

fn raw(i: &Input) -> RawFailure {
    let s = i.span.map(source_span);
    let goal = match (s, i.via_site) {
        (None, _) => SpanCandidates {
            span: Some(SourceSpan::new("/elsewhere/dep.rs", 1, 1, 1, 1).unwrap()),
            invocation_chain: vec![],
        },
        (Some(s), false) => SpanCandidates {
            span: Some(s),
            invocation_chain: vec![],
        },
        (Some(s), true) => SpanCandidates {
            span: None,
            invocation_chain: vec![MacroInvocation {
                macro_name: "m".into(),
                is_macro_rules: false,
                span: Some(s),
            }],
        },
    };
    RawFailure {
        goal,
        message: i.message.clone(),
    }
}

/// The expected order: input positions sorted by (has no span, path bytes,
/// start line, start column, end line, end column, position).
fn oracle_order(inputs: &[Input]) -> Vec<usize> {
    type Key<'a> = (bool, &'a [u8], u32, u32, u32, u32, usize);
    let key = |k: usize| -> Key<'_> {
        match inputs[k].span {
            Some((f, l1, c1, l2, c2)) => (false, FILES[f].as_bytes(), l1, c1, l2, c2, k),
            None => (true, &[], 0, 0, 0, 0, k),
        }
    };
    let mut order: Vec<usize> = (0..inputs.len()).collect();
    order.sort_by(|&a, &b| key(a).cmp(&key(b)));
    order
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn failed_obligations_are_listed_once_in_the_specified_order(
        inputs in prop::collection::vec(input(), 0..24),
    ) {
        let raws: Vec<RawFailure> = inputs.iter().map(raw).collect();
        let mut sel = SpanSelector::new(
            ROOT,
            Path::new(ROOT),
            FILES,
            ColumnUnit::UnicodeScalarValues,
            reader,
        );
        let got = list_failed_obligations(&raws, &mut sel);

        // A permutation: each input exactly once, by its Verus order.
        prop_assert_eq!(got.len(), inputs.len());
        let mut orders: Vec<u32> = got.iter().map(|f| f.verus_order).collect();
        orders.sort_unstable();
        prop_assert_eq!(orders, (0..inputs.len() as u32).collect::<Vec<_>>());

        // The specified order.
        let want: Vec<u32> = oracle_order(&inputs).into_iter().map(|k| k as u32).collect();
        let got_order: Vec<u32> = got.iter().map(|f| f.verus_order).collect();
        prop_assert_eq!(&got_order, &want);

        for f in &got {
            let i = &inputs[f.verus_order as usize];
            // The message unchanged.
            prop_assert_eq!(&f.message, &i.message);
            // The span and mark of the failure's own Goal_Element.
            prop_assert_eq!(&f.span, &i.span.map(source_span));
            let mark = match (i.span, i.via_site) {
                (None, _) => SpanMark::Unmapped,
                (Some(_), false) => SpanMark::Direct,
                (Some(_), true) => SpanMark::MacroInvocationSite,
            };
            prop_assert_eq!(f.span_mark, mark);
        }
    }

    #[test]
    fn sorting_any_listing_gives_the_same_order(
        inputs in prop::collection::vec(input(), 0..24),
        shuffle in any::<u64>(),
    ) {
        // The listing in some other order, as a report might hold it.
        let mut list: Vec<FailedObligation> = inputs
            .iter()
            .enumerate()
            .map(|(k, i)| FailedObligation {
                span: i.span.map(source_span),
                span_mark: if i.span.is_some() { SpanMark::Direct } else { SpanMark::Unmapped },
                definition_span: None,
                message: i.message.clone(),
                verus_order: k as u32,
            })
            .collect();
        let mut state = shuffle | 1;
        for k in (1..list.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            list.swap(k, (state % (k as u64 + 1)) as usize);
        }
        sort_failed_obligations(&mut list);
        let got: Vec<usize> = list.iter().map(|f| f.verus_order as usize).collect();
        prop_assert_eq!(got, oracle_order(&inputs));
    }
}
