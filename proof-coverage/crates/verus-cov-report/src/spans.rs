//! Span selection and path normalization (task 15.1; Requirements 17.1 to
//! 17.6, 17.8, 17.9).
//!
//! The Verus_Driver and the parser report, for each construct, its own span
//! and the chain of macro invocation sites that produced it
//! ([`SpanCandidates`]). [`SpanSelector::select`] turns those candidates into
//! the Source_Span, Span_Mark and definition span that the Coverage_Report
//! records:
//!
//! 1. **macro_rules expansion (17.4).** If the chain holds a macro_rules
//!    invocation whose span is usable, the Source_Span is the outermost such
//!    invocation, marked `macro_invocation_site`. The element's own span is
//!    kept as the definition span when it is usable.
//! 2. **Direct (17.4).** Otherwise, if the element's own span is usable, it is
//!    the Source_Span, marked `direct`.
//! 3. **Innermost invocation site (17.5).** Otherwise, the first usable span
//!    in the chain, following it outward from the element, marked
//!    `macro_invocation_site`.
//! 4. **Unmapped (17.6).** Otherwise the Source_Span is null and marked
//!    `unmapped`, and a Diagnostic names the element.
//!
//! A span is *usable* when its file is a Source_File, the file can be read,
//! and every position lies inside it (Requirement 17.9). A span in a
//! Source_File that fails the read or range check is discarded with a
//! Diagnostic naming the element and the file. Spans outside the Source_Files
//! are not candidates and are not checked.
//!
//! Paths are compared and written after lexical normalization: a relative
//! path is joined to the base directory, `.` components are dropped and `..`
//! components remove the previous one, without consulting the file system,
//! so the result does not depend on symbolic links or on which files exist.
//! Written paths are relative to the Target_Crate_Root for files inside it and
//! absolute otherwise, with `/` separators (Requirement 17.2).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};
use std::sync::Arc;
use verus_cov_model::defaults::{self, TargetCrateRootRule};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::source::SpanCandidates;
use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark};

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// `path` made absolute against `base_dir` and lexically normalized, with `/`
/// separators. `None` if the result is not absolute (`base_dir` relative and
/// `path` relative) or `path` is empty.
///
/// `..` at the root stays at the root, as the operating system resolves it.
pub fn lexical_absolute(path: &Path, base_dir: &Path) -> Option<String> {
    if path.as_os_str().is_empty() {
        return None;
    }
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    };
    let mut prefix = String::new();
    let mut rooted = false;
    let mut parts: Vec<String> = Vec::new();
    for c in joined.components() {
        match c {
            Component::Prefix(p) => prefix = p.as_os_str().to_string_lossy().replace('\\', "/"),
            Component::RootDir => rooted = true,
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
        }
    }
    if !rooted {
        return None;
    }
    Some(format!("{prefix}/{}", parts.join("/")))
}

/// The path a Coverage_Report records for the normalized absolute path `abs`:
/// relative to `root` (also normalized and absolute) when `abs` lies inside
/// it, `abs` itself otherwise (Requirement 17.2).
pub fn report_path(abs: &str, root: &str) -> String {
    let root = root.trim_end_matches('/');
    match abs.strip_prefix(root) {
        Some(rest) if rest.starts_with('/') && rest.len() > 1 => rest[1..].to_owned(),
        _ => abs.to_owned(),
    }
}

/// The Target_Crate_Root for a crate whose root file is `crate_root_file`,
/// by the rule in `defaults.rs` (D-17), as the absolute, normalized path the
/// Coverage_Report records (Requirement 17.8). `None` if no absolute path can
/// be formed (`cwd` relative and the file path relative).
pub fn target_crate_root(crate_root_file: &Path, cwd: &Path) -> Option<String> {
    match defaults::TARGET_CRATE_ROOT_RULE {
        TargetCrateRootRule::CrateRootFileDirectory => {
            let file = lexical_absolute(crate_root_file, cwd)?;
            let dir = match file.rfind('/') {
                Some(i) if file[..i].ends_with(':') || i == 0 => file[..=i].to_owned(),
                Some(i) => file[..i].to_owned(),
                None => return None,
            };
            Some(dir)
        }
    }
}

// ---------------------------------------------------------------------------
// Reading source text
// ---------------------------------------------------------------------------

/// Where span selection gets the text of a file, so that tests need no real
/// files. Paths are normalized absolute paths ([`lexical_absolute`]).
pub trait SourceReader {
    /// The text of the file, or `None` if it cannot be read as UTF-8 text.
    fn read(&self, abs_path: &str) -> Option<String>;
}

/// Reads files from the file system.
#[derive(Debug, Clone, Copy, Default)]
pub struct FsReader;

impl SourceReader for FsReader {
    fn read(&self, abs_path: &str) -> Option<String> {
        std::fs::read_to_string(abs_path).ok()
    }
}

impl<F: Fn(&str) -> Option<String>> SourceReader for F {
    fn read(&self, abs_path: &str) -> Option<String> {
        self(abs_path)
    }
}

// ---------------------------------------------------------------------------
// Selection
// ---------------------------------------------------------------------------

/// What a span belongs to, for the Diagnostics of Requirements 17.6 and 17.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject<'a> {
    /// A Source_Element, by identifier.
    Element(&'a str),
    /// The Goal_Element of a Proof_Obligation, by obligation identifier.
    Goal(&'a str),
    /// The Goal_Element of a Failed_Obligation, by the position in which
    /// Verus reported it.
    FailedGoal(u32),
    /// A function, by identifier (Requirement 16.14).
    Function(&'a str),
    /// A Trusted_Item, by qualified name.
    TrustedItem(&'a str),
}

impl Subject<'_> {
    /// Whether an unmapped result records the Diagnostic of Requirement 17.6,
    /// which covers Source_Elements and Goal_Elements only.
    pub fn reports_unmapped(self) -> bool {
        matches!(
            self,
            Subject::Element(_) | Subject::Goal(_) | Subject::FailedGoal(_)
        )
    }

    fn describe(self) -> String {
        match self {
            Subject::Element(id) => format!("Source_Element {id}"),
            Subject::Goal(id) => format!("the Goal_Element of Proof_Obligation {id}"),
            Subject::FailedGoal(n) => format!("the Goal_Element of Failed_Obligation {n}"),
            Subject::Function(id) => format!("function {id}"),
            Subject::TrustedItem(p) => format!("Trusted_Item {p}"),
        }
    }
}

/// The span information a Coverage_Report records for one element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedSpan {
    /// Null exactly when `mark` is `Unmapped`.
    pub span: Option<SourceSpan>,
    pub mark: SpanMark,
    /// The element's span inside a macro_rules definition, when the element
    /// comes from a macro_rules expansion and that span is usable
    /// (Requirements 17.4, 16.14); null otherwise.
    pub definition_span: Option<SourceSpan>,
}

impl SelectedSpan {
    pub const UNMAPPED: SelectedSpan = SelectedSpan {
        span: None,
        mark: SpanMark::Unmapped,
        definition_span: None,
    };
}

/// Why a span in a Source_File was discarded (Requirement 17.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardReason {
    Unreadable,
    LinePastEnd,
    ColumnPastEnd,
    /// The column falls inside a character that is wider than one unit in
    /// the input column unit.
    ColumnInsideCharacter,
}

impl DiscardReason {
    fn text(self) -> &'static str {
        match self {
            DiscardReason::Unreadable => "the file cannot be read",
            DiscardReason::LinePastEnd => "a line number is past the end of the file",
            DiscardReason::ColumnPastEnd => "a column is past the end of its line",
            DiscardReason::ColumnInsideCharacter => "a column falls inside a character",
        }
    }
}

/// The lines of one file: the text split at each line feed (Requirement
/// 17.1), so a file of n line feeds has n + 1 lines.
type Lines = Arc<Vec<String>>;

/// Selects Source_Spans for one run, collecting the Diagnostics it records.
pub struct SpanSelector<R> {
    root: String,
    base_dir: std::path::PathBuf,
    source_files: BTreeSet<String>,
    input_unit: ColumnUnit,
    output_unit: ColumnUnit,
    reader: R,
    cache: BTreeMap<String, Option<Lines>>,
    diagnostics: Vec<Diagnostic>,
}

impl<R: SourceReader> SpanSelector<R> {
    /// A selector for a run.
    ///
    /// - `target_crate_root`: the normalized absolute root
    ///   ([`target_crate_root`]).
    /// - `base_dir`: the directory against which relative candidate paths and
    ///   Source_File paths are resolved (the directory Verus ran in).
    /// - `source_files`: the Source_Files, as the SourceModel lists them.
    /// - `input_unit`: the unit of the candidate columns. The output unit is
    ///   [`defaults::COLUMN_UNIT`].
    pub fn new<'a>(
        target_crate_root: &str,
        base_dir: &Path,
        source_files: impl IntoIterator<Item = &'a str>,
        input_unit: ColumnUnit,
        reader: R,
    ) -> Self {
        let source_files = source_files
            .into_iter()
            .filter_map(|f| lexical_absolute(Path::new(f), base_dir))
            .collect();
        Self {
            root: target_crate_root.to_owned(),
            base_dir: base_dir.to_path_buf(),
            source_files,
            input_unit,
            output_unit: defaults::COLUMN_UNIT,
            reader,
            cache: BTreeMap::new(),
            diagnostics: Vec::new(),
        }
    }

    /// The Source_Span, Span_Mark and definition span of one construct
    /// (module documentation), recording any Diagnostic.
    pub fn select(&mut self, subject: Subject<'_>, candidates: &SpanCandidates) -> SelectedSpan {
        let own = candidates
            .span
            .as_ref()
            .and_then(|s| self.usable(subject, s));

        // 17.4: the outermost macro_rules invocation with a usable span. The
        // chain runs from the innermost invocation outward, so it is read
        // backward and stops at the first usable site: an inner site is not
        // a candidate then, and is not checked or reported as discarded.
        let outermost_rules = candidates
            .invocation_chain
            .iter()
            .rev()
            .filter(|inv| inv.is_macro_rules)
            .find_map(|inv| inv.span.as_ref().and_then(|s| self.usable(subject, s)));
        if let Some(site) = outermost_rules {
            return SelectedSpan {
                span: Some(site),
                mark: SpanMark::MacroInvocationSite,
                definition_span: own,
            };
        }

        if let Some(own) = own {
            return SelectedSpan {
                span: Some(own),
                mark: SpanMark::Direct,
                definition_span: None,
            };
        }

        // 17.5: the innermost usable invocation site. Spans already checked
        // above are checked again here; the second check records no second
        // Diagnostic (see `usable`).
        for inv in &candidates.invocation_chain {
            if let Some(s) = inv.span.as_ref().and_then(|s| self.usable(subject, s)) {
                return SelectedSpan {
                    span: Some(s),
                    mark: SpanMark::MacroInvocationSite,
                    definition_span: None,
                };
            }
        }

        if subject.reports_unmapped() {
            self.push(
                DiagnosticKind::UnmappedElement,
                format!(
                    "{} has no span and no macro invocation site in a source file of the \
                     Target_Crate",
                    subject.describe()
                ),
            );
        }
        SelectedSpan::UNMAPPED
    }

    /// The Diagnostics recorded so far, in the order they were recorded.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The Diagnostics recorded, consuming the selector.
    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// The span as the report writes it, if it is usable (module
    /// documentation). A span in a Source_File that fails the checks records
    /// a `discarded_span` Diagnostic, once per subject and span.
    fn usable(&mut self, subject: Subject<'_>, span: &SourceSpan) -> Option<SourceSpan> {
        let abs = lexical_absolute(Path::new(span.file()), &self.base_dir)?;
        if !self.source_files.contains(&abs) {
            return None;
        }
        match self.convert(&abs, span) {
            Ok(s) => Some(s),
            Err(reason) => {
                let message = format!(
                    "the span of {} in {} was discarded: {}",
                    subject.describe(),
                    report_path(&abs, &self.root),
                    reason.text()
                );
                if !self.diagnostics.iter().any(|d| d.message() == message) {
                    self.push(DiagnosticKind::DiscardedSpan, message);
                }
                None
            }
        }
    }

    /// Check `span` against the text of `abs` and convert it to the report's
    /// path form and column unit.
    fn convert(&mut self, abs: &str, span: &SourceSpan) -> Result<SourceSpan, DiscardReason> {
        let lines = self.lines(abs).ok_or(DiscardReason::Unreadable)?;
        let col = |line: u32, col: u32| -> Result<u32, DiscardReason> {
            let text = lines
                .get(line as usize - 1)
                .ok_or(DiscardReason::LinePastEnd)?;
            let byte = byte_offset(text, col, self.input_unit)?;
            Ok(self
                .output_unit
                .column_at(text, byte)
                .expect("byte_offset returns a character boundary"))
        };
        let start_col = col(span.start_line(), span.start_col())?;
        let end_col = col(span.end_line(), span.end_col())?;
        Ok(SourceSpan::new(
            report_path(abs, &self.root),
            span.start_line(),
            start_col,
            span.end_line(),
            end_col,
        )
        .expect("a converted well-formed span stays well formed"))
    }

    fn lines(&mut self, abs: &str) -> Option<Lines> {
        if let Some(cached) = self.cache.get(abs) {
            return cached.clone();
        }
        let lines = self
            .reader
            .read(abs)
            .map(|t| Arc::new(t.split('\n').map(str::to_owned).collect::<Vec<_>>()));
        self.cache.insert(abs.to_owned(), lines.clone());
        lines
    }

    fn push(&mut self, kind: DiagnosticKind, message: String) {
        self.diagnostics
            .push(Diagnostic::new(kind, message, None).expect("message is not empty"));
    }
}

/// The byte offset in `line` of the 1-based column `col` counted in `unit`.
/// Column `1 + width(line)` is the position after the last character.
fn byte_offset(line: &str, col: u32, unit: ColumnUnit) -> Result<usize, DiscardReason> {
    let target = col - 1;
    let mut at = 0u32;
    for (i, c) in line.char_indices() {
        if at == target {
            return Ok(i);
        }
        at += unit.width(c);
        if at > target {
            return Err(DiscardReason::ColumnInsideCharacter);
        }
    }
    if at == target {
        Ok(line.len())
    } else {
        Err(DiscardReason::ColumnPastEnd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::source::MacroInvocation;

    const ROOT: &str = "/work/crate";

    fn files() -> BTreeMap<&'static str, &'static str> {
        [
            ("/work/crate/src/lib.rs", "fn f() {\n    let x = 1;\n}\n"),
            ("/work/crate/src/m.rs", "été\tx\n"),
            ("/work/crate/src/gone.rs", ""),
        ]
        .into_iter()
        .collect()
    }

    fn selector() -> SpanSelector<impl SourceReader> {
        let text = files();
        SpanSelector::new(
            ROOT,
            Path::new("/work/crate"),
            ["src/lib.rs", "/work/crate/src/m.rs", "src/./sub/../gone.rs"],
            ColumnUnit::UnicodeScalarValues,
            move |p: &str| {
                if p.ends_with("gone.rs") {
                    None
                } else {
                    text.get(p).map(|t| t.to_string())
                }
            },
        )
    }

    fn sp(file: &str, l1: u32, c1: u32, l2: u32, c2: u32) -> SourceSpan {
        SourceSpan::new(file, l1, c1, l2, c2).unwrap()
    }

    fn inv(name: &str, rules: bool, span: Option<SourceSpan>) -> MacroInvocation {
        MacroInvocation {
            macro_name: name.into(),
            is_macro_rules: rules,
            span,
        }
    }

    fn cands(span: Option<SourceSpan>, chain: Vec<MacroInvocation>) -> SpanCandidates {
        SpanCandidates {
            span,
            invocation_chain: chain,
        }
    }

    #[test]
    fn paths_are_normalized() {
        let base = Path::new("/a/b");
        assert_eq!(
            lexical_absolute(Path::new("./c/../d/e.rs"), base).unwrap(),
            "/a/b/d/e.rs"
        );
        assert_eq!(
            lexical_absolute(Path::new("/x/./y/../z"), base).unwrap(),
            "/x/z"
        );
        assert_eq!(lexical_absolute(Path::new("/.."), base).unwrap(), "/");
        assert_eq!(lexical_absolute(Path::new("c"), Path::new("rel")), None);
        assert_eq!(lexical_absolute(Path::new(""), base), None);
        assert_eq!(report_path("/work/crate/src/a.rs", ROOT), "src/a.rs");
        assert_eq!(report_path("/work/crate2/a.rs", ROOT), "/work/crate2/a.rs");
        assert_eq!(report_path("/work/crate", ROOT), "/work/crate");
        assert_eq!(report_path("/work/crate/a.rs", "/work/crate/"), "a.rs");
        assert_eq!(
            target_crate_root(Path::new("src/lib.rs"), Path::new("/work/crate")).unwrap(),
            "/work/crate/src"
        );
        assert_eq!(
            target_crate_root(Path::new("/main.rs"), Path::new("/")).unwrap(),
            "/"
        );
    }

    #[test]
    fn direct_span_is_relative_to_the_root() {
        let mut s = selector();
        let r = s.select(
            Subject::Element("e1"),
            &cands(Some(sp("/work/crate/src/lib.rs", 2, 5, 2, 15)), vec![]),
        );
        assert_eq!(r.mark, SpanMark::Direct);
        assert_eq!(r.span, Some(sp("src/lib.rs", 2, 5, 2, 15)));
        assert_eq!(r.definition_span, None);
        // A relative candidate path resolves against the base directory.
        let r = s.select(
            Subject::Element("e2"),
            &cands(Some(sp("src/../src/lib.rs", 1, 1, 3, 2)), vec![]),
        );
        assert_eq!(r.span, Some(sp("src/lib.rs", 1, 1, 3, 2)));
        assert!(s.diagnostics().is_empty());
    }

    #[test]
    fn outermost_macro_rules_site_wins_and_keeps_the_definition_span() {
        let mut s = selector();
        let def = sp("src/lib.rs", 2, 5, 2, 15);
        let inner = sp("src/lib.rs", 1, 1, 1, 5);
        let outer = sp("src/lib.rs", 1, 4, 3, 2);
        let r = s.select(
            Subject::Element("e1"),
            &cands(
                Some(def.clone()),
                vec![
                    inv("inner", true, Some(inner)),
                    inv("verus", false, Some(sp("src/lib.rs", 1, 1, 3, 2))),
                    inv("outer", true, Some(outer.clone())),
                    // A macro_rules invocation outside the Source_Files is not
                    // a candidate.
                    inv("std_macro", true, Some(sp("/rust/lib.rs", 1, 1, 1, 2))),
                ],
            ),
        );
        assert_eq!(r.mark, SpanMark::MacroInvocationSite);
        assert_eq!(r.span, Some(outer));
        assert_eq!(r.definition_span, Some(def));
    }

    #[test]
    fn definition_outside_the_source_files_is_null() {
        let mut s = selector();
        let site = sp("src/lib.rs", 2, 5, 2, 10);
        let r = s.select(
            Subject::Element("e1"),
            &cands(
                Some(sp("/vstd/lib.rs", 9, 1, 9, 4)),
                vec![inv("m", true, Some(site.clone()))],
            ),
        );
        assert_eq!(r.span, Some(site));
        assert_eq!(r.mark, SpanMark::MacroInvocationSite);
        assert_eq!(r.definition_span, None);
    }

    #[test]
    fn verus_macro_elements_are_direct() {
        let mut s = selector();
        let own = sp("src/lib.rs", 2, 5, 2, 15);
        let r = s.select(
            Subject::Element("e1"),
            &cands(
                Some(own.clone()),
                vec![inv("verus", false, Some(sp("src/lib.rs", 1, 1, 3, 2)))],
            ),
        );
        assert_eq!((r.mark, r.span), (SpanMark::Direct, Some(own)));
    }

    #[test]
    fn innermost_site_in_a_source_file_for_other_macros() {
        let mut s = selector();
        let inner_in_crate = sp("src/lib.rs", 2, 5, 2, 10);
        let r = s.select(
            Subject::Goal("o1"),
            &cands(
                Some(sp("/vstd/x.rs", 1, 1, 1, 2)),
                vec![
                    inv("proc", false, Some(sp("/vstd/y.rs", 1, 1, 1, 2))),
                    inv("proc2", false, Some(inner_in_crate.clone())),
                    inv("verus", false, Some(sp("src/lib.rs", 1, 1, 3, 2))),
                ],
            ),
        );
        assert_eq!(r.mark, SpanMark::MacroInvocationSite);
        assert_eq!(r.span, Some(inner_in_crate));
        assert_eq!(r.definition_span, None);
    }

    #[test]
    fn unmapped_records_a_diagnostic_for_elements_and_goals_only() {
        let mut s = selector();
        let none = cands(Some(sp("/vstd/x.rs", 1, 1, 1, 2)), vec![]);
        assert_eq!(
            s.select(Subject::Element("e7"), &none),
            SelectedSpan::UNMAPPED
        );
        assert_eq!(
            s.select(Subject::Function("f1"), &none),
            SelectedSpan::UNMAPPED
        );
        assert_eq!(
            s.select(Subject::TrustedItem("crate::T"), &none),
            SelectedSpan::UNMAPPED
        );
        assert_eq!(
            s.select(Subject::FailedGoal(3), &cands(None, vec![])),
            SelectedSpan::UNMAPPED
        );
        let d = s.into_diagnostics();
        assert_eq!(d.len(), 2);
        assert!(
            d.iter()
                .all(|d| d.kind() == DiagnosticKind::UnmappedElement && d.span().is_none())
        );
        assert!(d[0].message().contains("e7"));
        assert!(d[1].message().contains("Failed_Obligation 3"));
    }

    #[test]
    fn unreadable_file_is_discarded() {
        let mut s = selector();
        let r = s.select(
            Subject::Element("e1"),
            &cands(Some(sp("src/gone.rs", 1, 1, 1, 1)), vec![]),
        );
        assert_eq!(r, SelectedSpan::UNMAPPED);
        let d = s.into_diagnostics();
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(d[0].kind(), DiagnosticKind::DiscardedSpan);
        assert!(d[0].message().contains("e1") && d[0].message().contains("src/gone.rs"));
        assert!(d[0].message().contains("cannot be read"));
        assert_eq!(d[1].kind(), DiagnosticKind::UnmappedElement);
    }

    #[test]
    fn line_past_end_is_discarded_and_the_next_candidate_used() {
        let mut s = selector();
        let site = sp("src/lib.rs", 1, 1, 1, 3);
        // lib.rs has 3 line feeds, so 4 lines; line 5 is past the end.
        let r = s.select(
            Subject::Element("e1"),
            &cands(
                Some(sp("src/lib.rs", 4, 1, 5, 1)),
                vec![inv("p", false, Some(site.clone()))],
            ),
        );
        assert_eq!(
            (r.mark, r.span),
            (SpanMark::MacroInvocationSite, Some(site))
        );
        let d = s.diagnostics();
        assert_eq!(d.len(), 1);
        assert!(d[0].message().contains("line number is past the end"));
        // Line 4 (empty, after the last line feed) at column 1 is in range.
        let r = s.select(
            Subject::Element("e2"),
            &cands(Some(sp("src/lib.rs", 3, 2, 4, 1)), vec![]),
        );
        assert_eq!(r.mark, SpanMark::Direct);
    }

    #[test]
    fn column_past_end_is_discarded() {
        let mut s = selector();
        // Line 1 "fn f() {" has 8 characters: column 9 is the end, 10 is past.
        let ok = s.select(
            Subject::Element("e1"),
            &cands(Some(sp("src/lib.rs", 1, 1, 1, 9)), vec![]),
        );
        assert_eq!(ok.mark, SpanMark::Direct);
        let bad = s.select(
            Subject::Element("e2"),
            &cands(Some(sp("src/lib.rs", 1, 1, 1, 10)), vec![]),
        );
        assert_eq!(bad.mark, SpanMark::Unmapped);
        let d = s.into_diagnostics();
        assert!(d[0].message().contains("column is past the end"), "{d:?}");
    }

    #[test]
    fn columns_convert_to_the_report_unit_and_tab_is_one() {
        // Input in UTF-8 bytes; "été\tx": é is 2 bytes, tab 1.
        let text = files();
        let mut s = SpanSelector::new(
            ROOT,
            Path::new("/work/crate"),
            ["src/m.rs"],
            ColumnUnit::Utf8Bytes,
            move |p: &str| text.get(p).map(|t| t.to_string()),
        );
        // bytes: é(1-2) t(3) é(4-5) \t(6) x(7); end after x is byte column 8.
        let r = s.select(
            Subject::Element("e"),
            &cands(Some(sp("src/m.rs", 1, 3, 1, 8)), vec![]),
        );
        // scalar values: é t é \t x -> t is column 2, end column 6.
        assert_eq!(r.span, Some(sp("src/m.rs", 1, 2, 1, 6)));
        // Byte column 2 is inside the first é.
        let r = s.select(
            Subject::Element("f"),
            &cands(Some(sp("src/m.rs", 1, 2, 1, 3)), vec![]),
        );
        assert_eq!(r.mark, SpanMark::Unmapped);
        assert!(s.diagnostics()[0].message().contains("inside a character"));
    }

    #[test]
    fn discarded_span_diagnostic_is_recorded_once_per_subject() {
        let mut s = selector();
        let bad = sp("src/lib.rs", 9, 1, 9, 1);
        let c = cands(
            None,
            vec![
                inv("m", true, Some(bad.clone())),
                inv("n", false, Some(bad)),
            ],
        );
        s.select(Subject::Element("e1"), &c);
        s.select(Subject::Element("e1"), &c);
        let discarded = s
            .diagnostics()
            .iter()
            .filter(|d| d.kind() == DiagnosticKind::DiscardedSpan)
            .count();
        assert_eq!(discarded, 1);
    }

    #[test]
    fn fs_reader_reads_real_files() {
        let dir = std::env::temp_dir().join(format!("verus-cov-spans-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.rs");
        std::fs::write(&file, "fn a() {}\n").unwrap();
        let root = lexical_absolute(&dir, Path::new("/")).unwrap();
        let mut s = SpanSelector::new(
            &root,
            &dir,
            [file.to_str().unwrap()],
            ColumnUnit::UnicodeScalarValues,
            FsReader,
        );
        let r = s.select(
            Subject::Element("e"),
            &cands(Some(sp(file.to_str().unwrap(), 1, 1, 1, 10)), vec![]),
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r.span, Some(sp("a.rs", 1, 1, 1, 10)));
    }
}
