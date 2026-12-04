//! The Failed_Obligation list of a verification_failed report (task 17.2;
//! Requirements 2.3, 2.6).
//!
//! Each failure Verus reported becomes one entry, with the Source_Span of its
//! Goal_Element chosen by the rules of Requirement 17 (null and unmapped when
//! there is none) and Verus's error message unchanged.
//!
//! Order (the array's sort key): the Source_Span by file path, start line,
//! start column, end line, end column, with null spans last; ties broken by
//! the position in which Verus reported the failure. For null spans this is
//! the order Requirement 2.6 requires; for two failures at the same span it
//! keeps Verus's order, so the list is a stable permutation of the input and
//! no two entries share a sort key.

use crate::spans::{SourceReader, SpanSelector, Subject};
use verus_cov_model::obligation::FailedObligation;
use verus_cov_model::source::SpanCandidates;
use verus_cov_model::span::SpanKey;

/// One failure as the Verus_Driver read it from Verus's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFailure {
    /// The span candidates of the Goal_Element. For a failure Verus reports
    /// for a whole query, such as an exceeded rlimit, these are the
    /// candidates of the function whose query failed (Requirement 2.3).
    pub goal: SpanCandidates,
    /// Verus's error text, unchanged.
    pub message: String,
}

/// The Failed_Obligations for `failures`, given in the order Verus reported
/// them, sorted by [`sort_failed_obligations`]. Span selection records its
/// Diagnostics in `selector`.
pub fn list_failed_obligations<R: SourceReader>(
    failures: &[RawFailure],
    selector: &mut SpanSelector<R>,
) -> Vec<FailedObligation> {
    let mut list: Vec<FailedObligation> = failures
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let verus_order = u32::try_from(i).expect("fewer than 2^32 failures");
            let selected = selector.select(Subject::FailedGoal(verus_order), &f.goal);
            FailedObligation {
                span: selected.span,
                span_mark: selected.mark,
                definition_span: selected.definition_span,
                message: f.message.clone(),
                verus_order,
            }
        })
        .collect();
    sort_failed_obligations(&mut list);
    list
}

/// Sort Failed_Obligations by span with nulls last, then by Verus's order
/// (Requirement 2.6).
pub fn sort_failed_obligations(list: &mut [FailedObligation]) {
    list.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));
}

/// The sort key of one Failed_Obligation.
pub fn sort_key(f: &FailedObligation) -> SpanKey<'_, u32> {
    SpanKey {
        span: f.span.as_ref(),
        tie: f.verus_order,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark};

    fn selector() -> SpanSelector<impl SourceReader> {
        SpanSelector::new(
            "/c",
            Path::new("/c"),
            ["a.rs", "b.rs"],
            ColumnUnit::UnicodeScalarValues,
            |_: &str| Some("0123456789\n0123456789\n0123456789\n".to_string()),
        )
    }

    fn at(file: &str, line: u32, col: u32) -> RawFailure {
        RawFailure {
            goal: SpanCandidates {
                span: Some(SourceSpan::new(file, line, col, line, col + 1).unwrap()),
                invocation_chain: vec![],
            },
            message: format!("assertion failed at {file}:{line}:{col}"),
        }
    }

    fn nowhere(msg: &str) -> RawFailure {
        RawFailure {
            goal: SpanCandidates::default(),
            message: msg.into(),
        }
    }

    #[test]
    fn ordered_by_span_with_nulls_last_in_verus_order() {
        let mut s = selector();
        let input = vec![
            nowhere("first null"),
            at("b.rs", 1, 1),
            at("a.rs", 2, 3),
            nowhere("second null"),
            at("a.rs", 2, 1),
            at("a.rs", 1, 9),
        ];
        let out = list_failed_obligations(&input, &mut s);
        let orders: Vec<u32> = out.iter().map(|f| f.verus_order).collect();
        assert_eq!(orders, [5, 4, 2, 1, 0, 3]);
        assert_eq!(out[4].message, "first null");
        assert_eq!(out[4].span_mark, SpanMark::Unmapped);
        assert_eq!(out[4].span, None);
        assert_eq!(out[0].span_mark, SpanMark::Direct);
        // Two unmapped goals: two Diagnostics.
        assert_eq!(s.diagnostics().len(), 2);
    }

    #[test]
    fn same_span_keeps_verus_order_and_messages_unchanged() {
        let mut s = selector();
        let mut a = at("a.rs", 1, 1);
        a.message = "  postcondition not satisfied\n  with detail ".into();
        let b = at("a.rs", 1, 1);
        let out = list_failed_obligations(&[a.clone(), b.clone()], &mut s);
        assert_eq!(out[0].message, a.message);
        assert_eq!(out[1].message, b.message);
        assert_eq!((out[0].verus_order, out[1].verus_order), (0, 1));
    }

    #[test]
    fn empty_input_gives_an_empty_list() {
        let mut s = selector();
        assert!(list_failed_obligations(&[], &mut s).is_empty());
    }
}
