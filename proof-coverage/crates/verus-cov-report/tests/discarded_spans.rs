//! Discarded spans (task 15.4; Requirement 17.9): a span in a Source_File
//! whose file cannot be read, whose line is past the end of the file, or
//! whose column is more than one past the end of its line is treated as
//! absent, and a Diagnostic names the element and the file. The boundary
//! cases, the last line and the column just past the last character, are
//! kept. Real files are read through `FsReader`.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::source::{MacroInvocation, SpanCandidates};
use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark};
use verus_cov_report::spans::{FsReader, SelectedSpan, SpanSelector, Subject};

/// A crate root in the temporary directory, removed on drop, holding
/// `src/lib.rs` (3 lines; the last is empty after the final line feed) and
/// `src/m.rs` (1 line with a two-unit character in UTF-16).
struct Crate {
    root: PathBuf,
}

impl Crate {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "verus-cov-discarded-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join("src/lib.rs"), "fn f() {\n    1\n").unwrap();
        std::fs::write(root.join("src/m.rs"), "a\u{1F600}b").unwrap();
        // Canonical, so the root matches the paths the selector builds.
        let root = root.canonicalize().unwrap();
        Self { root }
    }

    fn root(&self) -> &str {
        self.root.to_str().unwrap()
    }

    fn selector(&self, unit: ColumnUnit) -> SpanSelector<FsReader> {
        SpanSelector::new(
            self.root(),
            &self.root,
            ["src/lib.rs", "src/m.rs", "src/missing.rs"],
            unit,
            FsReader,
        )
    }
}

impl Drop for Crate {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn sp(file: &str, l1: u32, c1: u32, l2: u32, c2: u32) -> SourceSpan {
    SourceSpan::new(file, l1, c1, l2, c2).unwrap()
}

fn own(span: SourceSpan) -> SpanCandidates {
    SpanCandidates {
        span: Some(span),
        invocation_chain: vec![],
    }
}

fn with_site(span: SourceSpan, site: SourceSpan) -> SpanCandidates {
    SpanCandidates {
        span: Some(span),
        invocation_chain: vec![MacroInvocation {
            macro_name: "m".into(),
            is_macro_rules: false,
            span: Some(site),
        }],
    }
}

fn discarded(ds: &[Diagnostic]) -> Vec<&Diagnostic> {
    ds.iter()
        .filter(|d| d.kind() == DiagnosticKind::DiscardedSpan)
        .collect()
}

/// The span is discarded: the element is unmapped and one Diagnostic names
/// the element and the file.
fn assert_discarded(c: &Crate, unit: ColumnUnit, span: SourceSpan, file: &str) {
    let mut sel = c.selector(unit);
    let got = sel.select(Subject::Element("e42"), &own(span));
    assert_eq!(got, SelectedSpan::UNMAPPED);
    let ds = discarded(sel.diagnostics());
    assert_eq!(ds.len(), 1, "{:?}", sel.diagnostics());
    assert!(ds[0].message().contains("e42"), "{}", ds[0].message());
    assert!(ds[0].message().contains(file), "{}", ds[0].message());
    // The element is also unmapped (17.6).
    assert!(
        sel.diagnostics()
            .iter()
            .any(|d| d.kind() == DiagnosticKind::UnmappedElement && d.message().contains("e42"))
    );
}

#[test]
fn unreadable_file_is_discarded() {
    let c = Crate::new();
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/missing.rs", 1, 1, 1, 2),
        "src/missing.rs",
    );
}

#[test]
fn a_directory_named_as_a_source_file_is_unreadable() {
    let c = Crate::new();
    std::fs::create_dir(c.root.join("src/missing.rs")).unwrap();
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/missing.rs", 1, 1, 1, 2),
        "src/missing.rs",
    );
}

#[test]
fn line_past_end_of_file_is_discarded() {
    let c = Crate::new();
    // Two line feeds make three lines; line 4 is past the end.
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/lib.rs", 1, 1, 4, 1),
        "src/lib.rs",
    );
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/lib.rs", 4, 1, 4, 1),
        "src/lib.rs",
    );
}

#[test]
fn the_empty_line_after_the_last_line_feed_is_in_range() {
    let c = Crate::new();
    let mut sel = c.selector(ColumnUnit::UnicodeScalarValues);
    let got = sel.select(Subject::Element("e1"), &own(sp("src/lib.rs", 2, 5, 3, 1)));
    assert_eq!(got.mark, SpanMark::Direct);
    assert_eq!(got.span, Some(sp("src/lib.rs", 2, 5, 3, 1)));
    assert!(sel.diagnostics().is_empty());
}

#[test]
fn column_past_end_of_line_is_discarded() {
    let c = Crate::new();
    // "fn f() {" has 8 characters: column 9 is the end, 10 is past it.
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/lib.rs", 1, 1, 1, 10),
        "src/lib.rs",
    );
    // The start column counts too.
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/lib.rs", 2, 7, 3, 1),
        "src/lib.rs",
    );
    let mut sel = c.selector(ColumnUnit::UnicodeScalarValues);
    let got = sel.select(Subject::Element("e1"), &own(sp("src/lib.rs", 1, 1, 1, 9)));
    assert_eq!(got.span, Some(sp("src/lib.rs", 1, 1, 1, 9)));
    assert!(sel.diagnostics().is_empty());
}

#[test]
fn column_past_end_is_counted_in_the_input_unit() {
    let c = Crate::new();
    // "a😀b" is 4 UTF-16 code units and 3 scalar values: UTF-16 column 5 is
    // the end, which is scalar column 4 in the report.
    let mut sel = c.selector(ColumnUnit::Utf16CodeUnits);
    let got = sel.select(Subject::Element("e1"), &own(sp("src/m.rs", 1, 1, 1, 5)));
    assert_eq!(got.span, Some(sp("src/m.rs", 1, 1, 1, 4)));
    assert!(sel.diagnostics().is_empty());
    assert_discarded(
        &c,
        ColumnUnit::Utf16CodeUnits,
        sp("src/m.rs", 1, 1, 1, 6),
        "src/m.rs",
    );
    // In scalar values the same column 5 is already past the end.
    assert_discarded(
        &c,
        ColumnUnit::UnicodeScalarValues,
        sp("src/m.rs", 1, 1, 1, 5),
        "src/m.rs",
    );
}

#[test]
fn a_discarded_span_gives_way_to_the_next_candidate() {
    let c = Crate::new();
    let mut sel = c.selector(ColumnUnit::UnicodeScalarValues);
    let got = sel.select(
        Subject::Goal("o7"),
        &with_site(sp("src/lib.rs", 9, 1, 9, 2), sp("src/lib.rs", 2, 5, 2, 6)),
    );
    assert_eq!(got.mark, SpanMark::MacroInvocationSite);
    assert_eq!(got.span, Some(sp("src/lib.rs", 2, 5, 2, 6)));
    let ds = discarded(sel.diagnostics());
    assert_eq!(ds.len(), 1);
    assert!(ds[0].message().contains("o7") && ds[0].message().contains("src/lib.rs"));
    assert_eq!(sel.diagnostics().len(), 1, "no unmapped Diagnostic");
}

#[test]
fn a_discarded_definition_span_is_null_and_reported() {
    let c = Crate::new();
    let mut sel = c.selector(ColumnUnit::UnicodeScalarValues);
    let candidates = SpanCandidates {
        span: Some(sp("src/lib.rs", 1, 1, 1, 30)),
        invocation_chain: vec![MacroInvocation {
            macro_name: "rules".into(),
            is_macro_rules: true,
            span: Some(sp("src/lib.rs", 2, 5, 2, 6)),
        }],
    };
    let got = sel.select(Subject::Element("e5"), &candidates);
    assert_eq!(got.mark, SpanMark::MacroInvocationSite);
    assert_eq!(got.definition_span, None);
    let ds = discarded(sel.diagnostics());
    assert_eq!(ds.len(), 1);
    assert!(ds[0].message().contains("e5"));
}

#[test]
fn spans_outside_the_source_files_are_not_checked() {
    let c = Crate::new();
    std::fs::write(c.root.join("src/other.rs"), "x").unwrap();
    let mut sel = c.selector(ColumnUnit::UnicodeScalarValues);
    // Out of range, but not a Source_File: not a candidate, no discard.
    let got = sel.select(Subject::Element("e9"), &own(sp("src/other.rs", 5, 1, 5, 1)));
    assert_eq!(got, SelectedSpan::UNMAPPED);
    assert!(discarded(sel.diagnostics()).is_empty());
    let other = Path::new("/nonexistent/verus-cov/x.rs");
    let got = sel.select(
        Subject::Element("e10"),
        &own(sp(other.to_str().unwrap(), 1, 1, 1, 1)),
    );
    assert_eq!(got, SelectedSpan::UNMAPPED);
    assert!(discarded(sel.diagnostics()).is_empty());
}

/// Only the outermost usable macro_rules site is checked: an inner site
/// inside the macro definitions is not a candidate, so a span of it that
/// does not fit its file is not reported.
#[test]
fn inner_macro_rules_sites_are_not_checked() {
    let c = Crate::new();
    let mut sel = c.selector(ColumnUnit::UnicodeScalarValues);
    let rules = |span: SourceSpan| MacroInvocation {
        macro_name: "rules".into(),
        is_macro_rules: true,
        span: Some(span),
    };
    let candidates = SpanCandidates {
        span: Some(sp("src/lib.rs", 1, 1, 1, 3)),
        invocation_chain: vec![
            rules(sp("src/lib.rs", 1, 1, 1, 30)),
            rules(sp("src/lib.rs", 2, 5, 2, 6)),
        ],
    };
    let got = sel.select(Subject::Element("e6"), &candidates);
    assert_eq!(got.mark, SpanMark::MacroInvocationSite);
    assert_eq!(got.span, Some(sp("src/lib.rs", 2, 5, 2, 6)));
    assert!(sel.diagnostics().is_empty(), "{:?}", sel.diagnostics());
}
