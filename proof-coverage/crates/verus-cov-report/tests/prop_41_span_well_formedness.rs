// Feature: verus-cov, Property 41: Span well-formedness and path normalization
//
// For all emitted Source_Spans, lines and columns are 1-based with the start
// not after the end in line-then-column order, and the file path is relative
// to the Target_Crate_Root for files inside it and absolute otherwise, using
// `/` separators with no `.` or `..` components.
// Validates: Requirements 17.1, 17.2
//
// The oracle below normalizes paths on strings, component by component, and
// converts columns by walking characters; it shares no code with `spans.rs`.
// Paths are Unix paths: the generators write `/` separators and the oracle
// splits on `/` only.

#![cfg(unix)]

use proptest::prelude::*;
use std::collections::BTreeMap;
use std::path::Path;
use verus_cov_model::source::{MacroInvocation, SpanCandidates};
use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark};
use verus_cov_report::spans::{
    SpanSelector, Subject, lexical_absolute, report_path, target_crate_root,
};

// ---------------------------------------------------------------------------
// Oracle
// ---------------------------------------------------------------------------

/// The components of a normalized absolute path (`/` is the empty list).
fn components(abs: &str) -> Vec<&str> {
    abs.split('/').filter(|c| !c.is_empty()).collect()
}

/// `path` joined to `base` when relative, then resolved component by
/// component: empty and `.` components vanish, `..` drops the previous one
/// (nothing at the root). `None` for an empty path or a relative result.
fn oracle_absolute(path: &str, base: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    // An empty base adds nothing, as `Path::join` on an empty path does.
    let joined = if path.starts_with('/') || base.is_empty() {
        path.to_owned()
    } else {
        format!("{base}/{path}")
    };
    if !joined.starts_with('/') {
        return None;
    }
    let mut stack: Vec<&str> = Vec::new();
    for c in joined.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            name => stack.push(name),
        }
    }
    Some(format!("/{}", stack.join("/")))
}

/// Whether the normalized absolute path `abs` lies strictly inside `root`.
fn strictly_inside(abs: &str, root: &str) -> bool {
    let (a, r) = (components(abs), components(root));
    a.len() > r.len() && a[..r.len()] == r[..]
}

/// The recorded path: the components below the root, or the absolute path.
fn oracle_report(abs: &str, root: &str) -> String {
    if strictly_inside(abs, root) {
        components(abs)[components(root).len()..].join("/")
    } else {
        abs.to_owned()
    }
}

/// The directory of the normalized crate root file.
fn oracle_root(file: &str, cwd: &str) -> Option<String> {
    let abs = oracle_absolute(file, cwd)?;
    let mut c = components(&abs);
    c.pop();
    Some(format!("/{}", c.join("/")))
}

/// Requirement 17.2's form: `/`-separated, no empty, `.` or `..` component,
/// and absolute exactly when the file it names is not inside the root.
fn well_formed_path(p: &str, root: &str) -> Result<(), String> {
    let body = p.strip_prefix('/').unwrap_or(p);
    if p != "/" {
        for c in body.split('/') {
            if c.is_empty() || c == "." || c == ".." {
                return Err(format!("{p:?} has the component {c:?}"));
            }
        }
    }
    if p.contains('\\') {
        return Err(format!("{p:?} has a backslash"));
    }
    // The file a relative path names is the path joined to the root.
    let file = if p.starts_with('/') {
        p.to_owned()
    } else {
        format!("{root}/{p}")
    };
    let inside = strictly_inside(&file, root);
    if p.starts_with('/') == inside {
        return Err(format!(
            "{p:?} is {} although it is {} the root {root:?}",
            if p.starts_with('/') {
                "absolute"
            } else {
                "relative"
            },
            if inside { "inside" } else { "outside" },
        ));
    }
    Ok(())
}

/// The 1-based Unicode-scalar column of the 1-based column `col` counted in
/// `unit`, if it starts a character or is just past the end of the line.
fn oracle_column(line: &str, col: u32, unit: ColumnUnit) -> Option<u32> {
    let width = |c: char| -> u32 {
        match unit {
            ColumnUnit::Utf8Bytes => c.len_utf8() as u32,
            ColumnUnit::Utf16CodeUnits => c.len_utf16() as u32,
            ColumnUnit::UnicodeScalarValues => 1,
        }
    };
    let mut at = 1u32;
    for (i, c) in line.chars().enumerate() {
        if at == col {
            return Some(i as u32 + 1);
        }
        at += width(c);
    }
    (at == col).then(|| line.chars().count() as u32 + 1)
}

/// The span as the report should write it, if it lies in a Source_File and
/// every position is in range.
fn oracle_convert(
    span: &SourceSpan,
    base: &str,
    root: &str,
    files: &BTreeMap<String, String>,
    unit: ColumnUnit,
) -> Option<SourceSpan> {
    let abs = oracle_absolute(span.file(), base)?;
    let text = files.get(&abs)?;
    let lines: Vec<&str> = text.split('\n').collect();
    let pos =
        |l: u32, c: u32| -> Option<u32> { oracle_column(lines.get(l as usize - 1)?, c, unit) };
    let c1 = pos(span.start_line(), span.start_col())?;
    let c2 = pos(span.end_line(), span.end_col())?;
    SourceSpan::new(
        oracle_report(&abs, root),
        span.start_line(),
        c1,
        span.end_line(),
        c2,
    )
    .ok()
}

// ---------------------------------------------------------------------------
// Generators
// ---------------------------------------------------------------------------

/// Few names, so that generated paths often meet; some not ASCII.
const NAMES: &[&str] = &["src", "été", "数据", "a b", "...", "x", "ü.rs", "lib.rs"];

fn component() -> impl Strategy<Value = String> {
    prop_oneof![
        2 => Just(".".to_owned()),
        2 => Just("..".to_owned()),
        8 => prop::sample::select(NAMES).prop_map(str::to_owned),
    ]
}

/// One to three slashes.
fn separator() -> impl Strategy<Value = String> {
    (1usize..=3).prop_map(|n| "/".repeat(n))
}

/// A path written with `.`, `..`, repeated and trailing separators.
fn raw_path(absolute: impl Strategy<Value = bool>) -> impl Strategy<Value = String> {
    (
        absolute,
        prop::collection::vec((component(), separator()), 0..6),
        any::<bool>(),
    )
        .prop_map(|(abs, parts, trailing)| {
            let mut p = if abs { "/".to_owned() } else { String::new() };
            let n = parts.len();
            for (i, (c, sep)) in parts.into_iter().enumerate() {
                p.push_str(&c);
                if i + 1 < n || trailing {
                    p.push_str(&sep);
                }
            }
            p
        })
}

fn any_raw_path() -> impl Strategy<Value = String> {
    raw_path(any::<bool>())
}

fn absolute_raw_path() -> impl Strategy<Value = String> {
    raw_path(Just(true))
}

/// A file path: a raw directory, a separator, a file name.
fn file_path() -> impl Strategy<Value = String> {
    (
        any_raw_path(),
        separator(),
        prop::sample::select(&["lib.rs", "m.rs", "ü.rs"][..]),
    )
        .prop_map(|(dir, sep, name)| {
            if dir.is_empty() {
                name.to_owned()
            } else {
                format!("{dir}{sep}{name}")
            }
        })
}

/// Source text with tabs and characters of every UTF-8 and UTF-16 width.
fn text() -> impl Strategy<Value = String> {
    let ch = prop::sample::select(&['a', ' ', '\t', 'é', '数', '😀'][..]);
    prop::collection::vec(prop::collection::vec(ch, 0..6), 1..5).prop_map(|lines| {
        lines
            .into_iter()
            .map(|l| l.into_iter().collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn unit() -> impl Strategy<Value = ColumnUnit> {
    prop_oneof![
        Just(ColumnUnit::Utf8Bytes),
        Just(ColumnUnit::Utf16CodeUnits),
        Just(ColumnUnit::UnicodeScalarValues),
    ]
}

/// How the root relates to the base directory.
#[derive(Debug, Clone, Copy)]
enum RootChoice {
    Base,
    ParentOfBase,
    Elsewhere,
}

fn root_choice() -> impl Strategy<Value = RootChoice> {
    prop_oneof![
        Just(RootChoice::Base),
        Just(RootChoice::ParentOfBase),
        Just(RootChoice::Elsewhere),
    ]
}

fn pick_root(choice: RootChoice, base_abs: &str, elsewhere: &str) -> String {
    match choice {
        RootChoice::Base => base_abs.to_owned(),
        RootChoice::ParentOfBase => oracle_absolute("..", base_abs).unwrap(),
        RootChoice::Elsewhere => oracle_absolute(elsewhere, "/").unwrap(),
    }
}

/// A span seed: which file (an index past the end means a file outside the
/// Source_Files), whether to write that file's path normalized, and two
/// positions that are ordered before the span is built.
type SpanSeed = (usize, bool, (u32, u32), (u32, u32));

fn span_seed() -> impl Strategy<Value = SpanSeed> {
    (
        0usize..5,
        any::<bool>(),
        (1u32..6, 1u32..12),
        (1u32..6, 1u32..12),
    )
}

fn candidates_seed() -> impl Strategy<Value = (Option<SpanSeed>, Vec<(bool, Option<SpanSeed>)>)> {
    (
        prop::option::of(span_seed()),
        prop::collection::vec((any::<bool>(), prop::option::of(span_seed())), 0..3),
    )
}

fn build_span(seed: SpanSeed, files: &[String], base: &str) -> SourceSpan {
    let (i, normalized, a, b) = seed;
    let file = match files.get(i) {
        Some(f) if normalized => oracle_absolute(f, base).unwrap(),
        Some(f) => f.clone(),
        None => "/elsewhere/not_a_source_file.rs".to_owned(),
    };
    let (s, e) = if a <= b { (a, b) } else { (b, a) };
    SourceSpan::new(file, s.0, s.1, e.0, e.1).unwrap()
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Normalization agrees with the oracle and yields a rooted `/` path with
    /// no empty, `.` or `..` component.
    #[test]
    fn lexical_absolute_matches_the_oracle(path in any_raw_path(), base in any_raw_path()) {
        let got = lexical_absolute(Path::new(&path), Path::new(&base));
        prop_assert_eq!(&got, &oracle_absolute(&path, &base));
        if let Some(abs) = got {
            prop_assert!(abs.starts_with('/'));
            for c in abs[1..].split('/').filter(|_| abs != "/") {
                prop_assert!(!c.is_empty() && c != "." && c != "..", "{:?}", abs);
            }
            // Normalizing again changes nothing, wherever it is resolved.
            prop_assert_eq!(lexical_absolute(Path::new(&abs), Path::new("/other")), Some(abs));
        }
    }

    /// The recorded path is relative exactly for files strictly inside the
    /// root, and the relative form rejoined to the root gives the file back.
    #[test]
    fn report_path_is_relative_exactly_inside_the_root(
        path in any_raw_path(),
        base in absolute_raw_path(),
        choice in root_choice(),
        elsewhere in absolute_raw_path(),
    ) {
        let base_abs = oracle_absolute(&base, "/").unwrap();
        let root = pick_root(choice, &base_abs, &elsewhere);
        let Some(abs) = oracle_absolute(&path, &base_abs) else { return Ok(()); };
        let got = report_path(&abs, &root);
        prop_assert_eq!(&got, &oracle_report(&abs, &root));
        if let Err(e) = well_formed_path(&got, &root) {
            prop_assert!(false, "{}", e);
        }
        if !got.starts_with('/') {
            prop_assert_eq!(oracle_absolute(&got, &root), Some(abs));
        }
    }

    /// The Target_Crate_Root is the normalized directory of the crate root
    /// file, in the form of Requirement 17.2.
    #[test]
    fn target_crate_root_is_the_files_directory(file in file_path(), cwd in any_raw_path()) {
        let got = target_crate_root(Path::new(&file), Path::new(&cwd));
        prop_assert_eq!(&got, &oracle_root(&file, &cwd));
        if let Some(root) = got {
            prop_assert!(root.starts_with('/'));
            prop_assert!(well_formed_path(&root, "/nonexistent-root-for-the-form-check").is_ok());
            let file_abs = oracle_absolute(&file, &cwd).unwrap();
            prop_assert!(strictly_inside(&file_abs, &root));
            prop_assert_eq!(components(&file_abs).len(), components(&root).len() + 1);
        }
    }

    /// Every span a selection emits, as Source_Span or definition span, is
    /// 1-based, starts no later than it ends, lies inside its file, names
    /// its file in the form of Requirement 17.2, and is the conversion of
    /// one of the candidates.
    #[test]
    fn selected_spans_are_well_formed(
        base in absolute_raw_path(),
        choice in root_choice(),
        elsewhere in absolute_raw_path(),
        files in prop::collection::vec((file_path(), text()), 1..4),
        input_unit in unit(),
        seeds in prop::collection::vec(candidates_seed(), 1..6),
    ) {
        let base_abs = oracle_absolute(&base, "/").unwrap();
        let root = pick_root(choice, &base_abs, &elsewhere);
        // The base directory is passed as written, `.` and `..` included.
        let base_dir = Path::new(&base);
        let paths: Vec<String> = files.iter().map(|(p, _)| p.clone()).collect();
        let by_abs: BTreeMap<String, String> = files
            .iter()
            .map(|(p, t)| (oracle_absolute(p, &base_abs).unwrap(), t.clone()))
            .collect();
        let by_report: BTreeMap<String, String> = by_abs
            .iter()
            .map(|(a, t)| (oracle_report(a, &root), t.clone()))
            .collect();
        let reader_text = by_abs.clone();
        let mut selector = SpanSelector::new(
            &root,
            base_dir,
            paths.iter().map(String::as_str),
            input_unit,
            move |p: &str| reader_text.get(p).cloned(),
        );

        for (n, (own, chain)) in seeds.into_iter().enumerate() {
            let candidates = SpanCandidates {
                span: own.map(|s| build_span(s, &paths, &base_abs)),
                invocation_chain: chain
                    .into_iter()
                    .map(|(rules, s)| MacroInvocation {
                        macro_name: "m".into(),
                        is_macro_rules: rules,
                        span: s.map(|s| build_span(s, &paths, &base_abs)),
                    })
                    .collect(),
            };
            let expected: Vec<SourceSpan> = candidates
                .span
                .iter()
                .chain(candidates.invocation_chain.iter().filter_map(|i| i.span.as_ref()))
                .filter_map(|s| oracle_convert(s, &base_abs, &root, &by_abs, input_unit))
                .collect();

            let id = format!("e{n}");
            let got = selector.select(Subject::Element(&id), &candidates);
            prop_assert_eq!(got.span.is_none(), got.mark == SpanMark::Unmapped);
            for s in got.span.iter().chain(got.definition_span.iter()) {
                prop_assert!(s.start_line() >= 1 && s.start_col() >= 1, "{:?}", s);
                prop_assert!(
                    (s.start_line(), s.start_col()) <= (s.end_line(), s.end_col()),
                    "{:?}",
                    s
                );
                if let Err(e) = well_formed_path(s.file(), &root) {
                    prop_assert!(false, "{}", e);
                }
                let text = by_report.get(s.file());
                prop_assert!(text.is_some(), "{:?} is not a Source_File", s.file());
                let lines: Vec<&str> = text.unwrap().split('\n').collect();
                for (l, c) in [(s.start_line(), s.start_col()), (s.end_line(), s.end_col())] {
                    let line = lines.get(l as usize - 1);
                    prop_assert!(line.is_some(), "line {} past the end in {:?}", l, s);
                    prop_assert!(c <= line.unwrap().chars().count() as u32 + 1, "{:?}", s);
                }
                prop_assert!(expected.contains(s), "{:?} is no candidate's conversion", s);
            }
            // A usable candidate is never lost: the selection is unmapped
            // only when the oracle finds no usable candidate.
            prop_assert_eq!(got.mark == SpanMark::Unmapped, expected.is_empty());
        }
    }
}
