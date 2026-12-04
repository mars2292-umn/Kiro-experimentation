//! Verus's spans in the SourceModel's form.

use crate::source_model::normalize_path;
use std::path::Path;
use verus_cov_model::sidecar::VerusSpan;
use verus_cov_model::source::SpanCandidates;
use verus_cov_model::span::SourceSpan;

/// A Verus span with its file made absolute against Verus's working
/// directory and lexically normalized, written with `/` separators, as the
/// SourceModel writes paths (task 22.4).
pub(crate) fn abs_span(s: &VerusSpan, working_dir: &Path) -> Option<SourceSpan> {
    let file = normalize_path(Path::new(&s.file), working_dir)
        .to_string_lossy()
        .replace('\\', "/");
    SourceSpan::new(file, s.start_line, s.start_col, s.end_line, s.end_col).ok()
}

/// The span candidates of a Verus span text; empty when it has no location.
pub(crate) fn candidates(text: Option<&str>, working_dir: &Path) -> SpanCandidates {
    SpanCandidates {
        span: text
            .and_then(VerusSpan::parse)
            .and_then(|s| abs_span(&s, working_dir)),
        invocation_chain: Vec::new(),
    }
}
