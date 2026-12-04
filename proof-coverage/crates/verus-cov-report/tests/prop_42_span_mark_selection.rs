// Feature: verus-cov, Property 42: Span mark selection follows the direct / invocation-site / unmapped precedence
//
// For all Source_Elements and Goal_Elements, the chosen Source_Span and
// Span_Mark are the outermost macro_rules invocation site marked
// macro_invocation_site, with the definition span kept, when the element
// comes from a macro_rules expansion; otherwise the direct span when one lies
// in a Source_File, else the innermost macro invocation site in a
// Source_File marked macro_invocation_site, else null marked unmapped with a
// Diagnostic.
// Validates: Requirements 17.4, 17.5, 17.6
//
// Every generated candidate span is of a known class: usable (in a
// Source_File, inside the file), outside the Source_Files, or discarded (in
// a Source_File but unreadable or out of range, Requirement 17.9). The
// oracle picks the expected candidate from those classes alone. Files hold
// ASCII text and the input unit counts Unicode scalar values, so a usable
// span is written with its own lines and columns, under its path relative to
// the Target_Crate_Root; the oracle shares no code with `spans.rs`.

#![cfg(unix)]

use proptest::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::source::{MacroInvocation, SpanCandidates};
use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark};
use verus_cov_report::spans::{SpanSelector, Subject};

const ROOT: &str = "/work/crate";
/// Lines per Source_File, and characters per line.
const LINES: u32 = 6;
const WIDTH: u32 = 20;

/// Readable Source_Files, by the path a candidate may name them with, and
/// the relative path the report writes.
const SOURCE: [(&str, &str); 4] = [
    ("src/a.rs", "src/a.rs"),
    ("/work/crate/src/b.rs", "src/b.rs"),
    ("./src/c/../a.rs", "src/a.rs"),
    ("src/m/d.rs", "src/m/d.rs"),
];
/// A Source_File the reader cannot read.
const UNREADABLE: &str = "src/gone.rs";
/// Readable files that are not Source_Files.
const NOT_SOURCE: [&str; 2] = ["src/generated.rs", "/home/dep/lib.rs"];

fn file_text() -> String {
    let line: String = "x".repeat(WIDTH as usize);
    vec![line; LINES as usize].join("\n")
}

fn reader(abs: &str) -> Option<String> {
    let readable = [
        "/work/crate/src/a.rs",
        "/work/crate/src/b.rs",
        "/work/crate/src/m/d.rs",
        "/work/crate/src/generated.rs",
        "/home/dep/lib.rs",
    ];
    readable.contains(&abs).then(file_text)
}

fn selector() -> SpanSelector<impl verus_cov_report::spans::SourceReader> {
    SpanSelector::new(
        ROOT,
        Path::new(ROOT),
        ["src/a.rs", "src/b.rs", "src/m/d.rs", UNREADABLE],
        ColumnUnit::UnicodeScalarValues,
        reader,
    )
}

// ---------------------------------------------------------------------------
// Candidates
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Class {
    /// Usable; the report writes it under this relative path.
    Usable(&'static str),
    NotSource,
    /// Discarded; the Diagnostic names the file by this path.
    Discarded(&'static str),
}

#[derive(Debug, Clone)]
struct Cand {
    span: SourceSpan,
    class: Class,
}

/// Positions inside a file: start not after end.
fn inside() -> impl Strategy<Value = (u32, u32, u32, u32)> {
    (1..=LINES, 1..=LINES, 1..=WIDTH + 1, 1..=WIDTH + 1).prop_map(|(l1, l2, c1, c2)| {
        let (l1, l2) = (l1.min(l2), l1.max(l2));
        let (c1, c2) = if l1 == l2 {
            (c1.min(c2), c1.max(c2))
        } else {
            (c1, c2)
        };
        (l1, c1, l2, c2)
    })
}

fn cand() -> impl Strategy<Value = Cand> {
    let usable = (0..SOURCE.len(), inside()).prop_map(|(i, (l1, c1, l2, c2))| Cand {
        span: SourceSpan::new(SOURCE[i].0, l1, c1, l2, c2).unwrap(),
        class: Class::Usable(SOURCE[i].1),
    });
    let not_source = (0..NOT_SOURCE.len(), inside()).prop_map(|(i, (l1, c1, l2, c2))| Cand {
        span: SourceSpan::new(NOT_SOURCE[i], l1, c1, l2, c2).unwrap(),
        class: Class::NotSource,
    });
    let unreadable = inside().prop_map(|(l1, c1, l2, c2)| Cand {
        span: SourceSpan::new(UNREADABLE, l1, c1, l2, c2).unwrap(),
        class: Class::Discarded(UNREADABLE),
    });
    // The end line past the last line of the file.
    let line_past =
        (0..SOURCE.len(), 1..=LINES, LINES + 1..LINES + 4).prop_map(|(i, l1, l2)| Cand {
            span: SourceSpan::new(SOURCE[i].0, l1, 1, l2, 1).unwrap(),
            class: Class::Discarded(SOURCE[i].1),
        });
    // A column more than one past the end of its line.
    let col_past = (0..SOURCE.len(), 1..=LINES, WIDTH + 2..WIDTH + 6).prop_map(|(i, l, c)| Cand {
        span: SourceSpan::new(SOURCE[i].0, l, 1, l, c).unwrap(),
        class: Class::Discarded(SOURCE[i].1),
    });
    prop_oneof![
        4 => usable,
        2 => not_source,
        1 => unreadable,
        1 => line_past,
        1 => col_past,
    ]
}

#[derive(Debug, Clone)]
struct Inv {
    rules: bool,
    span: Option<Cand>,
}

fn inv() -> impl Strategy<Value = Inv> {
    (any::<bool>(), prop::option::weighted(0.8, cand()))
        .prop_map(|(rules, span)| Inv { rules, span })
}

#[derive(Debug, Clone, Copy)]
enum Subj {
    Element,
    Goal,
    FailedGoal,
    Function,
    TrustedItem,
}

fn subj() -> impl Strategy<Value = Subj> {
    prop::sample::select(vec![
        Subj::Element,
        Subj::Element,
        Subj::Goal,
        Subj::FailedGoal,
        Subj::Function,
        Subj::TrustedItem,
    ])
}

// ---------------------------------------------------------------------------
// Oracle
// ---------------------------------------------------------------------------

/// The span the report writes for a usable candidate.
fn written(c: &Cand) -> Option<SourceSpan> {
    match c.class {
        Class::Usable(rel) => Some(
            SourceSpan::new(
                rel,
                c.span.start_line(),
                c.span.start_col(),
                c.span.end_line(),
                c.span.end_col(),
            )
            .unwrap(),
        ),
        _ => None,
    }
}

/// (span, mark, definition span) by the precedence of 17.4 to 17.6. The
/// chain runs from the innermost invocation outward.
fn expected(
    own: &Option<Cand>,
    chain: &[Inv],
) -> (Option<SourceSpan>, SpanMark, Option<SourceSpan>) {
    let own_written = own.as_ref().and_then(written);
    let outermost_rules = chain
        .iter()
        .rev()
        .filter(|i| i.rules)
        .find_map(|i| i.span.as_ref().and_then(written));
    if let Some(site) = outermost_rules {
        return (Some(site), SpanMark::MacroInvocationSite, own_written);
    }
    if let Some(direct) = own_written {
        return (Some(direct), SpanMark::Direct, None);
    }
    if let Some(site) = chain.iter().find_map(|i| i.span.as_ref().and_then(written)) {
        return (Some(site), SpanMark::MacroInvocationSite, None);
    }
    (None, SpanMark::Unmapped, None)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn span_mark_follows_the_precedence(
        own in prop::option::weighted(0.7, cand()),
        chain in prop::collection::vec(inv(), 0..5),
        subject in subj(),
        n in 0u32..1000,
    ) {
        let id = format!("x{n}");
        let s = match subject {
            Subj::Element => Subject::Element(&id),
            Subj::Goal => Subject::Goal(&id),
            Subj::FailedGoal => Subject::FailedGoal(n),
            Subj::Function => Subject::Function(&id),
            Subj::TrustedItem => Subject::TrustedItem(&id),
        };
        let candidates = SpanCandidates {
            span: own.as_ref().map(|c| c.span.clone()),
            invocation_chain: chain
                .iter()
                .enumerate()
                .map(|(k, i)| MacroInvocation {
                    macro_name: format!("m{k}"),
                    is_macro_rules: i.rules,
                    span: i.span.as_ref().map(|c| c.span.clone()),
                })
                .collect(),
        };
        let mut sel = selector();
        let got = sel.select(s, &candidates);
        let (span, mark, def) = expected(&own, &chain);
        prop_assert_eq!(&got.span, &span);
        prop_assert_eq!(got.mark, mark);
        prop_assert_eq!(&got.definition_span, &def);

        // The Diagnostics: one unmapped_element naming the subject exactly
        // when an element or goal is unmapped (17.6), and discarded_span
        // ones only for discarded candidates, each naming the subject and
        // the discarded file (17.9).
        let name = match subject {
            Subj::FailedGoal => n.to_string(),
            _ => id.clone(),
        };
        let reports = matches!(subject, Subj::Element | Subj::Goal | Subj::FailedGoal);
        let unmapped: Vec<_> = sel
            .diagnostics()
            .iter()
            .filter(|d| d.kind() == DiagnosticKind::UnmappedElement)
            .collect();
        let want_unmapped = usize::from(reports && mark == SpanMark::Unmapped);
        prop_assert_eq!(unmapped.len(), want_unmapped);
        for d in &unmapped {
            prop_assert!(d.message().contains(&name), "{}", d.message());
        }
        let discarded_files: Vec<&str> = own
            .iter()
            .chain(chain.iter().filter_map(|i| i.span.as_ref()))
            .filter_map(|c| match c.class {
                Class::Discarded(rel) => Some(rel),
                _ => None,
            })
            .collect();
        for d in sel.diagnostics() {
            match d.kind() {
                DiagnosticKind::UnmappedElement => {}
                DiagnosticKind::DiscardedSpan => {
                    prop_assert!(d.message().contains(&name), "{}", d.message());
                    let file_named = discarded_files.iter().any(|f| d.message().contains(f));
                    prop_assert!(file_named, "{} names no discarded file", d.message());
                }
                other => prop_assert!(false, "unexpected Diagnostic kind {:?}", other),
            }
        }
        // No Diagnostic is recorded twice.
        let mut seen = BTreeMap::new();
        for d in sel.diagnostics() {
            *seen.entry(d.message().to_owned()).or_insert(0) += 1;
        }
        prop_assert!(seen.values().all(|&k| k == 1), "{:?}", seen);
    }
}
