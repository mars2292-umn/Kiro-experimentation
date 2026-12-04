//! Mapping the patched Verus's VIR elements and functions to the
//! SourceModel's (task 22.4) by their spans.
//!
//! Both sides anchor an element at the same place: the outermost
//! `macro_rules!` invocation site when the element comes from one
//! (Requirement 17.4, D-17), otherwise its own span. A VIR element maps to
//! the innermost SourceModel element of the same function and a compatible
//! kind whose anchor contains the start of the VIR anchor. VIR's `let`
//! spans cover only the pattern (Spike 1, OQ-6), which lies inside the
//! statement, so the rule finds the statement. Elements that map to the
//! same SourceModel element (a `proof!` wrapper and the statement it wraps)
//! share its Label. A VIR element with no counterpart is unmapped: its
//! Label is dropped from the queries, so its Hypotheses are unattributed.

use super::paths::abs_span;
use crate::obligations::PathResolver;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::sidecar::{ElementsFile, VerusSpan, VirElement, VirElementKind};
use verus_cov_model::source::{ElementKind, SourceModel, SpanCandidates};
use verus_cov_model::span::SourceSpan;

/// The VIR-to-SourceModel correspondence of one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementMapping {
    /// Each mapped patch Label and its SourceModel element.
    pub by_label: BTreeMap<String, ElementId>,
    /// Patch Labels with no SourceModel element.
    pub unmapped: BTreeSet<String>,
    /// Verus's function names and the SourceModel functions they resolve to.
    pub functions: BTreeMap<String, FunctionId>,
}

fn compatible(vir: VirElementKind, sm: ElementKind) -> bool {
    use VirElementKind as V;
    match vir {
        V::Requires | V::BodyRequires => sm == ElementKind::RequiresClause,
        V::Ensures | V::EnsuresDefault | V::BodyEnsures => sm == ElementKind::EnsuresClause,
        V::Decreases | V::LoopDecreases => sm == ElementKind::DecreasesClause,
        V::Invariant => sm == ElementKind::LoopInvariantClause,
        V::StmtDecl | V::StmtExpr | V::StmtExprAssume | V::Tail => {
            matches!(sm, ElementKind::ExecStatement | ElementKind::ProofStatement)
        }
    }
}

/// The SourceModel anchor: the outermost macro_rules invocation, else the
/// element's own span.
fn model_anchor(c: &SpanCandidates) -> Option<&SourceSpan> {
    c.invocation_chain
        .iter()
        .rev()
        .find(|m| m.is_macro_rules)
        .and_then(|m| m.span.as_ref())
        .or(c.span.as_ref())
}

/// The VIR anchor, made absolute against Verus's working directory.
fn vir_anchor(e: &VirElement, working_dir: &Path) -> Option<SourceSpan> {
    let text = e
        .expansion_chain
        .iter()
        .rev()
        .find(|x| x.is_macro_rules)
        .and_then(|x| x.call_site.as_deref())
        .or(e.span.as_deref())?;
    abs_span(&VerusSpan::parse(text)?, working_dir)
}

fn contains_start(outer: &SourceSpan, inner: &SourceSpan) -> bool {
    outer.file() == inner.file()
        && (outer.start_line(), outer.start_col()) <= (inner.start_line(), inner.start_col())
        && (inner.start_line(), inner.start_col()) < (outer.end_line(), outer.end_col())
}

/// The size of a span in (lines, columns), for "innermost".
fn extent(s: &SourceSpan) -> (u32, u32) {
    (
        s.end_line() - s.start_line(),
        if s.end_line() == s.start_line() {
            s.end_col() - s.start_col()
        } else {
            s.end_col()
        },
    )
}

/// The SourceModel function a Verus function name resolves to: by path, or
/// else the innermost function whose span contains the Verus function's
/// span start (impl methods, whose Verus names carry `impl&%N`).
fn resolve_function(
    name: &str,
    span: Option<&str>,
    resolver: &PathResolver,
    model: &SourceModel,
    working_dir: &Path,
) -> Option<FunctionId> {
    if let Some(f) = resolver.resolve_path(name) {
        return Some(f);
    }
    let at = abs_span(&VerusSpan::parse(span?)?, working_dir)?;
    model
        .functions
        .iter()
        .filter(|f| f.span.span.as_ref().is_some_and(|s| contains_start(s, &at)))
        .min_by_key(|f| f.span.span.as_ref().map(extent))
        .map(|f| f.id.clone())
}

/// Maps every VIR element of `elements` to the SourceModel.
pub fn map_elements(elements: &ElementsFile, model: &SourceModel) -> ElementMapping {
    let working_dir = Path::new(&elements.working_dir);
    let resolver = PathResolver::new(model, elements.crate_name.clone());
    let mut out = ElementMapping::default();
    for f in &elements.functions {
        let function = resolve_function(
            &f.function,
            f.span.as_deref(),
            &resolver,
            model,
            working_dir,
        );
        if let Some(id) = &function {
            out.functions.insert(f.function.clone(), id.clone());
        }
        for e in &f.elements {
            let found = vir_anchor(e, working_dir).and_then(|anchor| {
                model
                    .elements
                    .iter()
                    .filter(|m| function.is_none() || m.function == function)
                    .filter(|m| compatible(e.kind, m.kind))
                    .filter_map(|m| model_anchor(&m.span).map(|s| (m, s)))
                    .filter(|(_, s)| contains_start(s, &anchor))
                    .min_by_key(|(_, s)| extent(s))
                    .map(|(m, _)| m.id.clone())
            });
            match found {
                Some(id) => {
                    out.by_label.insert(e.label.clone(), id);
                }
                None => {
                    out.unmapped.insert(e.label.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clauses of closures and assert-by proofs map to the SourceModel's
    /// requires and ensures clauses, which hold them as Body_Elements; a
    /// VIR element that mapped to nothing would lose its Label.
    #[test]
    fn body_clause_kinds_map_to_clauses() {
        assert!(compatible(
            VirElementKind::BodyRequires,
            ElementKind::RequiresClause
        ));
        assert!(compatible(
            VirElementKind::BodyEnsures,
            ElementKind::EnsuresClause
        ));
        for sm in [
            ElementKind::ExecStatement,
            ElementKind::ProofStatement,
            ElementKind::LoopInvariantClause,
            ElementKind::DecreasesClause,
        ] {
            assert!(!compatible(VirElementKind::BodyRequires, sm), "{sm:?}");
            assert!(!compatible(VirElementKind::BodyEnsures, sm), "{sm:?}");
        }
    }
}
