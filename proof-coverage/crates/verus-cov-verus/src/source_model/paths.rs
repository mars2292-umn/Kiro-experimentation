//! Paths and spans in the extraction's form.

use proc_macro2::Span;
use std::path::{Component, Path, PathBuf};
use verus_cov_model::span::SourceSpan;

/// `path` joined to `base_dir` when relative, then lexically normalized:
/// `.` components dropped, `..` removing the previous component, without
/// consulting the file system.
pub fn normalize_path(path: &Path, base_dir: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    None | Some(Component::RootDir | Component::Prefix(_))
                ) {
                    out.pop();
                }
            }
            c => out.push(c.as_os_str()),
        }
    }
    out
}

/// The path as the model writes it, with `/` separators.
pub fn path_text(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The span of `span` in `file`: lines from 1, columns as proc-macro2
/// counts them plus 1, exclusive end. `None` for a span with no location.
pub fn span_in(file: &str, span: Span) -> Option<SourceSpan> {
    let (s, e) = (span.start(), span.end());
    if s.line == 0 || e.line == 0 {
        return None;
    }
    SourceSpan::new(
        file,
        s.line as u32,
        s.column as u32 + 1,
        e.line as u32,
        e.column as u32 + 1,
    )
    .ok()
}

/// The text of `span` in `text`, or `None` when the span is not inside it.
pub fn text_at(text: &str, span: Span) -> Option<String> {
    let (s, e) = (span.start(), span.end());
    if s.line == 0 || e.line == 0 {
        return None;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let offset = |line: usize, col: usize| -> Option<usize> {
        let l = lines.get(line - 1)?;
        let before: usize = lines[..line - 1].iter().map(|l| l.len() + 1).sum();
        let within = l
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(l.len()))
            .nth(col)?;
        Some(before + within)
    };
    let (a, b) = (offset(s.line, s.column)?, offset(e.line, e.column)?);
    text.get(a..b).map(str::to_owned)
}

/// Tokens printed compactly: the spaces that `TokenStream`'s printing puts
/// around path separators, angle brackets and commas removed.
pub fn compact(tokens: &str) -> String {
    let mut s = tokens.to_owned();
    for (from, to) in [
        (" :: ", "::"),
        (":: ", "::"),
        (" ::", "::"),
        (" < ", "<"),
        ("< ", "<"),
        (" <", "<"),
        (" > ", ">"),
        (" >", ">"),
        (" , ", ", "),
        ("& ", "&"),
        ("[ ", "["),
        (" ]", "]"),
        ("( ", "("),
        (" )", ")"),
    ] {
        s = s.replace(from, to);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_is_lexical() {
        let base = Path::new("/w/c");
        assert_eq!(
            normalize_path(Path::new("src/./a/../lib.rs"), base),
            PathBuf::from("/w/c/src/lib.rs")
        );
        assert_eq!(
            normalize_path(Path::new("/../x"), base),
            PathBuf::from("/x")
        );
        assert_eq!(
            normalize_path(Path::new("../d/e.rs"), base),
            PathBuf::from("/w/d/e.rs")
        );
    }

    #[test]
    fn compact_printing() {
        assert_eq!(compact("std :: ops :: Add < u8 >"), "std::ops::Add<u8>");
        assert_eq!(compact("Vec < T , U >"), "Vec<T, U>");
    }
}
