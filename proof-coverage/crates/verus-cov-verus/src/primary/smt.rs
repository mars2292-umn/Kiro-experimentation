//! The SMT text of the primary driver's queries: the patched Verus's Labels
//! renamed to the core Labeler's names, and the Obligation_Query and
//! Precondition_Check scripts (Spikes 4 and 6).

use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::sidecar::VIR_LABEL_PREFIX;

/// The goal-label constant prefix (Spike 4, 1.3).
pub(crate) const GOAL_LABEL_PREFIX: &str = "%%location_label%%";

/// Whether `b` can continue an SMT-LIB simple symbol.
fn symbol_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"~!@$%^&*_-+=<>.?/".contains(&b)
}

/// Each occurrence of a patch Label (`cov%v<n>` as a whole symbol) in
/// `text`, as (byte range, label).
fn label_occurrences(text: &str) -> Vec<(std::ops::Range<usize>, &str)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find(VIR_LABEL_PREFIX).map(|i| i + from) {
        let mut end = i + VIR_LABEL_PREFIX.len();
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let whole = (i == 0 || !symbol_byte(bytes[i - 1]))
            && end > i + VIR_LABEL_PREFIX.len()
            && (end == bytes.len() || !symbol_byte(bytes[end]));
        if whole {
            out.push((i..end, &text[i..end]));
        }
        from = end.max(i + 1);
    }
    out
}

/// The patch Labels a text mentions.
pub(crate) fn labels_in(text: &str) -> BTreeSet<String> {
    label_occurrences(text)
        .into_iter()
        .map(|(_, l)| l.to_owned())
        .collect()
}

/// The text with every line `(declare-const <patch label> Bool)` removed and
/// every other occurrence of a patch Label replaced: by its new name when
/// `rename` has one, by `true` otherwise (an element with no SourceModel
/// counterpart: its guard is always enabled).
pub(crate) fn rename_labels(text: &str, rename: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if let Some(sym) = t
            .strip_prefix("(declare-const ")
            .and_then(|r| r.strip_suffix(" Bool)"))
            && label_occurrences(sym)
                .first()
                .is_some_and(|(r, _)| *r == (0..sym.len()))
        {
            continue;
        }
        let mut last = 0;
        for (range, label) in label_occurrences(line) {
            out.push_str(&line[last..range.start]);
            out.push_str(rename.get(label).map_or("true", String::as_str));
            last = range.end;
        }
        out.push_str(&line[last..]);
    }
    out
}

/// Where Label declarations go: after the leading option settings, which
/// some solvers accept only before the first declaration.
fn declarations_point(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.is_empty() || t.starts_with("(set-option") || t.starts_with("(set-logic") {
            at += line.len();
        } else {
            break;
        }
    }
    at
}

/// `text` with one `(declare-const L Bool)` per Label inserted after the
/// leading option settings.
pub(crate) fn declare_labels<'a>(text: &str, labels: impl IntoIterator<Item = &'a str>) -> String {
    let at = declarations_point(text);
    let mut out = String::with_capacity(text.len() + 64);
    out.push_str(&text[..at]);
    for l in labels {
        out.push_str(&format!("(declare-const {l} Bool)\n"));
    }
    out.push_str(&text[at..]);
    out
}

/// Assertions that disable every goal label of `labels` other than `keep`
/// (Spike 4: the goal's Obligation_Query; the goal label itself stays out
/// of the assumptions, so it never enters an Unsat_Core).
pub(crate) fn disable_other_goals(labels: &[u32], keep: u32) -> String {
    labels
        .iter()
        .filter(|l| **l != keep)
        .map(|l| format!("(assert (not {GOAL_LABEL_PREFIX}{l}))\n"))
        .collect()
}

/// Assertions that enable every Label: the Precondition_Check carries no
/// Labels, so every guarded hypothesis holds (Requirement 14.1).
pub(crate) fn enable_labels<'a>(labels: impl IntoIterator<Item = &'a str>) -> String {
    labels
        .into_iter()
        .map(|l| format!("(assert {l})\n"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occurrences_are_whole_symbols() {
        let t = "(=> (and cov%v1 cov%v12) x) cov%v1a xcov%v2 (cov%v3) cov%v";
        let found: Vec<&str> = label_occurrences(t).into_iter().map(|(_, l)| l).collect();
        assert_eq!(found, ["cov%v1", "cov%v12", "cov%v3"]);
    }

    #[test]
    fn renaming_drops_declarations_and_frees_unmapped_labels() {
        let text = "(set-option :a 1)\n(declare-const cov%v1 Bool)\n(declare-const cov%v2 Bool)\n\
                    (assert (=> (and cov%v1 cov%v2) h))\n(assert (not cov%v2))\n";
        let rename: BTreeMap<String, String> = [("cov%v1".to_owned(), "cov%e".to_owned())]
            .into_iter()
            .collect();
        let out = rename_labels(text, &rename);
        assert_eq!(
            out,
            "(set-option :a 1)\n(assert (=> (and cov%e true) h))\n(assert (not true))\n"
        );
        let declared = declare_labels(&out, ["cov%e"]);
        assert_eq!(
            declared,
            "(set-option :a 1)\n(declare-const cov%e Bool)\n(assert (=> (and cov%e true) h))\n\
             (assert (not true))\n"
        );
    }

    #[test]
    fn goal_disabling_and_label_enabling() {
        assert_eq!(
            disable_other_goals(&[0, 1, 2], 1),
            "(assert (not %%location_label%%0))\n(assert (not %%location_label%%2))\n"
        );
        assert_eq!(enable_labels(["a", "b"]), "(assert a)\n(assert b)\n");
    }
}
