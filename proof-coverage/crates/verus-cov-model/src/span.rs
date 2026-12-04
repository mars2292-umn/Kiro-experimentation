//! Source_Span, Span_Mark, the column unit, and the span order
//! (Requirements 2.6, 8.2, 17.1, 17.3).
//!
//! Selecting a span for an element and normalizing its path (Requirements
//! 17.2, 17.4 to 17.6, 17.9) is the job of `verus-cov-report::spans`; this
//! module only holds the value and its order.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;

/// A source location: file path, start line and column, end line and column.
///
/// Lines and columns count from 1. The start is the first character of the
/// spanned text and the end is the position immediately after its last
/// character (exclusive end, D-17). The start is never after the end in
/// line-then-column order (Requirement 17.1). The constructor and the
/// deserializer both enforce these rules, so every `SourceSpan` value is
/// well formed.
///
/// The derived order compares the file path by byte value, then start line,
/// start column, end line and end column, which is the order of Requirements
/// 2.6 and 8.2.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "RawSpan")]
pub struct SourceSpan {
    file: String,
    start_line: u32,
    start_col: u32,
    end_line: u32,
    end_col: u32,
}

/// Why a span was rejected by [`SourceSpan::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpanError {
    EmptyPath,
    ZeroLineOrColumn,
    StartAfterEnd,
}

impl fmt::Display for SpanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SpanError::EmptyPath => "span file path is empty",
            SpanError::ZeroLineOrColumn => "span lines and columns count from 1",
            SpanError::StartAfterEnd => "span start is after its end",
        })
    }
}

impl std::error::Error for SpanError {}

impl SourceSpan {
    /// Builds a span, checking the rules of Requirement 17.1.
    pub fn new(
        file: impl Into<String>,
        start_line: u32,
        start_col: u32,
        end_line: u32,
        end_col: u32,
    ) -> Result<Self, SpanError> {
        let file = file.into();
        if file.is_empty() {
            return Err(SpanError::EmptyPath);
        }
        if start_line == 0 || start_col == 0 || end_line == 0 || end_col == 0 {
            return Err(SpanError::ZeroLineOrColumn);
        }
        if (start_line, start_col) > (end_line, end_col) {
            return Err(SpanError::StartAfterEnd);
        }
        Ok(Self {
            file,
            start_line,
            start_col,
            end_line,
            end_col,
        })
    }

    pub fn file(&self) -> &str {
        &self.file
    }
    pub fn start_line(&self) -> u32 {
        self.start_line
    }
    pub fn start_col(&self) -> u32 {
        self.start_col
    }
    pub fn end_line(&self) -> u32 {
        self.end_line
    }
    pub fn end_col(&self) -> u32 {
        self.end_col
    }
}

/// The unchecked JSON shape of a span, validated on the way in.
#[derive(Deserialize)]
struct RawSpan {
    file: String,
    start_line: u32,
    start_col: u32,
    end_line: u32,
    end_col: u32,
}

impl TryFrom<RawSpan> for SourceSpan {
    type Error = SpanError;
    fn try_from(r: RawSpan) -> Result<Self, SpanError> {
        SourceSpan::new(r.file, r.start_line, r.start_col, r.end_line, r.end_col)
    }
}

/// How the Source_Span of an element was obtained (Requirements 17.4 to 17.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanMark {
    /// The element's own span lies in a Source_File.
    Direct,
    /// The span of a macro invocation site in a Source_File: the outermost
    /// macro_rules invocation for an element from a macro_rules expansion
    /// (Requirement 17.4), otherwise the innermost invocation site
    /// (Requirement 17.5).
    MacroInvocationSite,
    /// No span; the Source_Span is null.
    Unmapped,
}

/// The unit in which every column of a Coverage_Report is counted
/// (Requirement 17.3). Which one is the default is D-5 (`defaults.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnUnit {
    Utf8Bytes,
    Utf16CodeUnits,
    UnicodeScalarValues,
}

impl ColumnUnit {
    /// The number of column units that `c` occupies. A tab is one unit in
    /// every column unit (Requirement 17.3).
    pub fn width(self, c: char) -> u32 {
        // The casts cannot truncate: len_utf8 is at most 4, len_utf16 at most 2.
        match self {
            ColumnUnit::Utf8Bytes => c.len_utf8() as u32,
            ColumnUnit::Utf16CodeUnits => c.len_utf16() as u32,
            ColumnUnit::UnicodeScalarValues => 1,
        }
    }

    /// The 1-based column, in this unit, of the character that starts at
    /// byte offset `byte_offset` of `line` (or of the position after the
    /// line's last character when `byte_offset == line.len()`).
    ///
    /// Returns `None` if `byte_offset` is past the end of `line` or not on a
    /// character boundary.
    pub fn column_at(self, line: &str, byte_offset: usize) -> Option<u32> {
        if !line.is_char_boundary(byte_offset) {
            return None;
        }
        Some(
            1 + line[..byte_offset]
                .chars()
                .map(|c| self.width(c))
                .sum::<u32>(),
        )
    }
}

/// Compares two optional spans with null spans last (Requirements 2.6, 8.2).
pub fn cmp_spans_nulls_last(a: Option<&SourceSpan>, b: Option<&SourceSpan>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// A sort key for an optional span with null spans last, then a tie-break.
///
/// Requirement 8.2 (Shrinking_Pass label order) uses the Source_Element
/// identifier as the tie-break; Requirement 2.6 (Failed_Obligation order)
/// uses the position in which Verus reported the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanKey<'a, T> {
    pub span: Option<&'a SourceSpan>,
    pub tie: T,
}

impl<T: Ord> PartialOrd for SpanKey<'_, T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: Ord> Ord for SpanKey<'_, T> {
    fn cmp(&self, other: &Self) -> Ordering {
        cmp_spans_nulls_last(self.span, other.span).then_with(|| self.tie.cmp(&other.tie))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(file: &str, sl: u32, sc: u32, el: u32, ec: u32) -> SourceSpan {
        SourceSpan::new(file, sl, sc, el, ec).unwrap()
    }

    #[test]
    fn construction_enforces_requirement_17_1() {
        assert_eq!(SourceSpan::new("", 1, 1, 1, 1), Err(SpanError::EmptyPath));
        assert_eq!(
            SourceSpan::new("a.rs", 0, 1, 1, 1),
            Err(SpanError::ZeroLineOrColumn)
        );
        assert_eq!(
            SourceSpan::new("a.rs", 1, 1, 1, 0),
            Err(SpanError::ZeroLineOrColumn)
        );
        assert_eq!(
            SourceSpan::new("a.rs", 2, 1, 1, 9),
            Err(SpanError::StartAfterEnd)
        );
        assert_eq!(
            SourceSpan::new("a.rs", 1, 5, 1, 4),
            Err(SpanError::StartAfterEnd)
        );
        // An empty span (start equals end) is allowed.
        assert!(SourceSpan::new("a.rs", 3, 4, 3, 4).is_ok());
    }

    #[test]
    fn deserialization_enforces_requirement_17_1() {
        let bad = r#"{"file":"a.rs","start_line":2,"start_col":1,"end_line":1,"end_col":1}"#;
        assert!(serde_json::from_str::<SourceSpan>(bad).is_err());
        let good = r#"{"file":"a.rs","start_line":1,"start_col":1,"end_line":1,"end_col":2}"#;
        assert_eq!(
            serde_json::from_str::<SourceSpan>(good).unwrap(),
            s("a.rs", 1, 1, 1, 2)
        );
    }

    #[test]
    fn order_is_path_bytes_then_positions() {
        // "B.rs" < "a.rs" by byte value.
        assert!(s("B.rs", 9, 9, 9, 9) < s("a.rs", 1, 1, 1, 1));
        assert!(s("a.rs", 1, 9, 9, 9) < s("a.rs", 2, 1, 2, 1));
        assert!(s("a.rs", 2, 1, 2, 1) < s("a.rs", 2, 2, 2, 2));
        assert!(s("a.rs", 2, 2, 2, 2) < s("a.rs", 2, 2, 3, 1));
        assert!(s("a.rs", 2, 2, 3, 1) < s("a.rs", 2, 2, 3, 2));
    }

    #[test]
    fn null_spans_sort_last_then_by_tie_break() {
        let a = s("a.rs", 5, 1, 5, 2);
        let z = s("z.rs", 1, 1, 1, 2);
        let mut keys = [
            SpanKey {
                span: None,
                tie: "e2",
            },
            SpanKey {
                span: Some(&z),
                tie: "e0",
            },
            SpanKey {
                span: None,
                tie: "e1",
            },
            SpanKey {
                span: Some(&a),
                tie: "e9",
            },
            SpanKey {
                span: Some(&a),
                tie: "e3",
            },
        ];
        keys.sort();
        let ties: Vec<_> = keys.iter().map(|k| k.tie).collect();
        assert_eq!(ties, ["e3", "e9", "e0", "e1", "e2"]);
    }

    #[test]
    fn column_units() {
        // "é" is 2 UTF-8 bytes, 1 UTF-16 unit, 1 scalar; "𝑥" is 4, 2, 1; tab is 1 everywhere.
        let line = "\té𝑥=";
        let eq = line.find('=').unwrap();
        assert_eq!(ColumnUnit::Utf8Bytes.column_at(line, eq), Some(8));
        assert_eq!(ColumnUnit::Utf16CodeUnits.column_at(line, eq), Some(5));
        assert_eq!(ColumnUnit::UnicodeScalarValues.column_at(line, eq), Some(4));
        assert_eq!(ColumnUnit::Utf8Bytes.column_at(line, line.len()), Some(9));
        assert_eq!(ColumnUnit::Utf8Bytes.column_at(line, 2), None); // inside "é"
        assert_eq!(ColumnUnit::Utf8Bytes.column_at(line, 99), None);
    }

    #[test]
    fn enums_serialize_snake_case() {
        assert_eq!(
            serde_json::to_string(&SpanMark::MacroInvocationSite).unwrap(),
            "\"macro_invocation_site\""
        );
        assert_eq!(
            serde_json::to_string(&ColumnUnit::Utf16CodeUnits).unwrap(),
            "\"utf16_code_units\""
        );
    }
}
