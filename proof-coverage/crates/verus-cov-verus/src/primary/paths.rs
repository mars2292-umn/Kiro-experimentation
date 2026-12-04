//! Verus's spans in the SourceModel's form.

use crate::source_model::normalize_path;
use std::path::Path;
use verus_cov_model::sidecar::{Expansion, VerusSpan};
use verus_cov_model::source::{MacroInvocation, SpanCandidates};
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

/// The span candidates of a Verus span text and the expansions that produced
/// it (innermost first, as the sidecar records them); empty when it has no
/// location. The invocation chain keeps the macro expansions only, each at
/// its call site, in the same order; other expansion kinds (desugarings)
/// are not macro invocations (Requirements 17.4, 17.5). The report's span
/// selection decides which candidate is reported.
pub(crate) fn candidates(
    text: Option<&str>,
    chain: &[Expansion],
    working_dir: &Path,
) -> SpanCandidates {
    let span = |t: &str| VerusSpan::parse(t).and_then(|s| abs_span(&s, working_dir));
    SpanCandidates {
        span: text.and_then(span),
        invocation_chain: chain
            .iter()
            .filter_map(|x| {
                Some(MacroInvocation {
                    macro_name: x.macro_name.clone()?,
                    is_macro_rules: x.is_macro_rules,
                    span: x.call_site.as_deref().and_then(span),
                })
            })
            .collect(),
    }
}
