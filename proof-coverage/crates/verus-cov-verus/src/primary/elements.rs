//! Mapping the patched Verus's VIR elements and functions to the
//! SourceModel's (task 22.4) by their spans.
//!
//! Both sides anchor an element at the same place: the outermost
//! `macro_rules!` invocation site when the element comes from one
//! (Requirement 17.4, D-17), otherwise its own span. A VIR element maps to
//! the innermost SourceModel element of the same function and a compatible
//! kind whose anchor contains the start of the VIR anchor. Several elements
//! from one macro_rules invocation share its anchor; among those, the one
//! whose own span (inside the macro definition) contains the start of the
//! VIR element's own span is chosen, and the first of them when none does.
//! An element from another crate's macro whose span and macro_rules call
//! sites are all outside the crate (a `calc!` statement) is placed at its
//! call site in the crate instead (Requirement 17.5). VIR's `let`
//! spans cover only the pattern (Spike 1, OQ-6), which lies inside the
//! statement, so the rule finds the statement. Elements that map to the
//! same SourceModel element (a `proof!` wrapper and the statement it wraps)
//! share its Label. A block's tail whose VIR span is the whole block starts
//! inside no statement; it maps to the last outermost statement within that
//! span, the tail expression. A VIR element with no counterpart is unmapped: its
//! Label is dropped from the queries, so its Hypotheses are unattributed,
//! except those of a function a standard-library `#[derive]` produced (the
//! `clone` of `#[derive(Clone)]`, whose ensures Verus synthesizes): Verus
//! synthesizes that function, so its assertions are Prelude by Requirement
//! 5.10 (`ElementMapping::prelude`). So are the elements of a const's value,
//! its definition: a const's only elements are its ensures clauses.

use super::paths::abs_span;
use crate::obligations::PathResolver;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::sidecar::{ElementsFile, Expansion, VerusSpan, VirElement, VirElementKind};
use verus_cov_model::source::{
    DeclarationForm, ElementKind, SourceModel, SourceModelElement, SpanCandidates,
};
use verus_cov_model::span::SourceSpan;

/// The VIR-to-SourceModel correspondence of one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementMapping {
    /// Each mapped patch Label and its SourceModel element.
    pub by_label: BTreeMap<String, ElementId>,
    /// Patch Labels with no SourceModel element.
    pub unmapped: BTreeSet<String>,
    /// The unmapped Labels whose assertions are Prelude by Requirement 5.10:
    /// the elements a standard-library `#[derive]` produced (parts of a
    /// function Verus synthesizes) and every element of a const's value
    /// (its definition).
    pub prelude: BTreeSet<String>,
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

/// Whether an expansion chain holds a standard-library `#[derive]` (a derive
/// defined in `core`), as the elements and goals of the `clone` Verus
/// synthesizes for `#[derive(Clone)]` do.
pub(super) fn from_std_derive(chain: &[Expansion]) -> bool {
    chain.iter().any(|x| {
        x.kind.starts_with("Macro(Derive,")
            && x.def_site
                .as_deref()
                .is_some_and(|d| d.contains("/library/core/"))
    })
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

/// The call site in the crate of an element from a macro expansion: the
/// outermost invocation's call site, as rustc's `source_callsite` gives it.
fn callsite_anchor(e: &VirElement, working_dir: &Path) -> Option<SourceSpan> {
    if !e.from_expansion {
        return None;
    }
    abs_span(
        &VerusSpan::parse(e.source_callsite.as_deref()?)?,
        working_dir,
    )
}

fn contains_start(outer: &SourceSpan, inner: &SourceSpan) -> bool {
    outer.file() == inner.file()
        && (outer.start_line(), outer.start_col()) <= (inner.start_line(), inner.start_col())
        && (inner.start_line(), inner.start_col()) < (outer.end_line(), outer.end_col())
}

/// Whether `inner` lies within `outer`.
fn within(inner: &SourceSpan, outer: &SourceSpan) -> bool {
    inner.file() == outer.file()
        && (outer.start_line(), outer.start_col()) <= (inner.start_line(), inner.start_col())
        && (inner.end_line(), inner.end_col()) <= (outer.end_line(), outer.end_col())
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
        let is_const = function
            .as_ref()
            .and_then(|id| model.function(id))
            .is_some_and(|m| m.form == DeclarationForm::ConstItem);
        for e in &f.elements {
            // A const's value is its definition (Requirement 5.10); only its
            // ensures clauses are elements.
            if is_const && e.kind != VirElementKind::Ensures {
                out.prelude.insert(e.label.clone());
                out.unmapped.insert(e.label.clone());
                continue;
            }
            let map_at = |anchor: SourceSpan| {
                let around: Vec<(&SourceModelElement, &SourceSpan)> = model
                    .elements
                    .iter()
                    .filter(|m| function.is_none() || m.function == function)
                    .filter(|m| compatible(e.kind, m.kind))
                    .filter_map(|m| model_anchor(&m.span).map(|s| (m, s)))
                    .filter(|(_, s)| contains_start(s, &anchor))
                    .collect();
                let innermost = around.iter().map(|(_, s)| extent(s)).min()?;
                let tied: Vec<&SourceModelElement> = around
                    .into_iter()
                    .filter(|(_, s)| extent(s) == innermost)
                    .map(|(m, _)| m)
                    .collect();
                let own = e
                    .span
                    .as_deref()
                    .and_then(VerusSpan::parse)
                    .and_then(|s| abs_span(&s, working_dir));
                let by_own = own.and_then(|own| {
                    tied.iter()
                        .filter_map(|m| m.span.span.as_ref().map(|s| (*m, s)))
                        .filter(|(_, s)| contains_start(s, &own))
                        .min_by_key(|(_, s)| extent(s))
                        .map(|(m, _)| m)
                });
                by_own.or(tied.first().copied()).map(|m| m.id.clone())
            };
            // An element whose own span lies outside the crate (in another
            // crate's macro) is placed at its call site in the crate
            // (Requirement 17.5).
            // A block's tail that Verus spans as the whole block (a body
            // that is one expression, such as a call with a closure
            // argument) starts at the `{`, inside no statement: it is the
            // last outermost statement within that span.
            let tail_within = |anchor: SourceSpan| {
                if e.kind != VirElementKind::Tail {
                    return None;
                }
                let inside: Vec<(&SourceModelElement, &SourceSpan)> = model
                    .elements
                    .iter()
                    .filter(|m| function.is_none() || m.function == function)
                    .filter(|m| compatible(e.kind, m.kind))
                    .filter_map(|m| model_anchor(&m.span).map(|s| (m, s)))
                    .filter(|(_, s)| within(s, &anchor))
                    .collect();
                inside
                    .iter()
                    .filter(|(_, s)| !inside.iter().any(|(_, o)| o != s && within(s, o)))
                    .max_by_key(|(_, s)| (s.end_line(), s.end_col()))
                    .map(|(m, _)| m.id.clone())
            };
            let found = vir_anchor(e, working_dir)
                .and_then(map_at)
                .or_else(|| callsite_anchor(e, working_dir).and_then(map_at))
                .or_else(|| vir_anchor(e, working_dir).and_then(tail_within));
            match found {
                Some(id) => {
                    out.by_label.insert(e.label.clone(), id);
                }
                None => {
                    if from_std_derive(&e.expansion_chain) {
                        out.prelude.insert(e.label.clone());
                    }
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

    /// Two statements from one macro_rules invocation share its anchor (the
    /// call site); each VIR statement maps to the SourceModel statement whose
    /// span in the macro definition holds its own, not both to the first.
    #[test]
    fn statements_of_one_macro_call_map_by_their_definition_spans() {
        use verus_cov_model::sidecar::{Expansion, FunctionElements, SIDECAR_VERSION, VirElement};
        use verus_cov_model::source::MacroInvocation;
        let span = |l1, c1, l2, c2| SourceSpan::new("/w/lib.rs", l1, c1, l2, c2).unwrap();
        // `macro_rules! two { () => { proof! { assert(1int < 2); lemma_f(); } } }`
        // on line 3, invoked as `two!();` on line 7.
        let statement = |id: &str, own: SourceSpan| SourceModelElement {
            id: ElementId::new(id),
            kind: ElementKind::ProofStatement,
            function: None,
            span: SpanCandidates {
                span: Some(own),
                invocation_chain: vec![MacroInvocation {
                    macro_name: "two".into(),
                    is_macro_rules: true,
                    span: Some(span(7, 5, 7, 11)),
                }],
            },
            in_body: false,
        };
        let model = SourceModel {
            elements: vec![
                statement("crate::uses@0001.proof", span(3, 18, 3, 34)),
                statement("crate::uses@0002.proof", span(3, 36, 3, 45)),
            ],
            ..SourceModel::default()
        };
        let vir = |id: u64, own: &str| VirElement {
            vir_id: id,
            label: format!("cov%v{id}"),
            kind: VirElementKind::StmtExpr,
            depth: 1,
            span: Some(own.into()),
            source_callsite: Some("lib.rs:7:5: 7:11".into()),
            from_expansion: true,
            expansion_chain: vec![Expansion {
                kind: "Macro(Bang, \"two\")".into(),
                macro_name: Some("two".into()),
                is_macro_rules: true,
                call_site: Some("lib.rs:7:5: 7:11".into()),
                def_site: Some("lib.rs:2:1: 4:2".into()),
            }],
        };
        let elements = ElementsFile {
            version: SIDECAR_VERSION,
            crate_name: "lib".into(),
            working_dir: "/w".into(),
            functions: vec![FunctionElements {
                function: "lib::uses".into(),
                span: None,
                elements: vec![
                    vir(1, "lib.rs:3:18: 3:34 (#5)"),
                    vir(2, "lib.rs:3:36: 3:45 (#5)"),
                    // The `proof!` block around both: its own span holds
                    // neither statement's start, so it keeps the first.
                    vir(3, "lib.rs:3:9: 3:47 (#5)"),
                ],
                outside_trait_requires: None,
            }],
            tracked_crates: vec![],
            external: vec![],
        };
        let mapping = map_elements(&elements, &model);
        let mapped = |l: &str| mapping.by_label.get(l).map(|e| e.as_str());
        assert_eq!(mapped("cov%v1"), Some("crate::uses@0001.proof"));
        assert_eq!(mapped("cov%v2"), Some("crate::uses@0002.proof"));
        assert_eq!(mapped("cov%v3"), Some("crate::uses@0001.proof"));
        assert!(mapping.unmapped.is_empty());
    }

    /// A statement from another crate's macro (`calc!`, which the chain
    /// does not mark macro_rules) whose own span is in that crate maps to
    /// the statement at its call site in the crate.
    #[test]
    fn an_element_spanned_outside_the_crate_maps_at_its_call_site() {
        use verus_cov_model::sidecar::{Expansion, FunctionElements, SIDECAR_VERSION, VirElement};
        let calc = SourceModelElement {
            id: ElementId::new("crate::f@0001.proof"),
            kind: ElementKind::ProofStatement,
            function: None,
            span: SpanCandidates {
                span: Some(SourceSpan::new("/w/src/lib.rs", 62, 5, 62, 44).unwrap()),
                invocation_chain: vec![],
            },
            in_body: false,
        };
        let model = SourceModel {
            elements: vec![calc],
            ..SourceModel::default()
        };
        let vir = |id: u64, from_expansion: bool| VirElement {
            vir_id: id,
            label: format!("cov%v{id}"),
            kind: VirElementKind::StmtExpr,
            depth: 0,
            span: Some("vstd/calc_macro.rs:52:9: 52:57".into()),
            source_callsite: Some("src/lib.rs:62:5: 62:44".into()),
            from_expansion,
            expansion_chain: vec![Expansion {
                kind: "Macro(Bang, \"calc\")".into(),
                macro_name: Some("calc".into()),
                is_macro_rules: false,
                call_site: Some("src/lib.rs:62:5: 62:44".into()),
                def_site: Some("vstd/calc_macro.rs:50:1: 50:18".into()),
            }],
        };
        let elements = ElementsFile {
            version: SIDECAR_VERSION,
            crate_name: "lib".into(),
            working_dir: "/w".into(),
            functions: vec![FunctionElements {
                function: "lib::f".into(),
                span: None,
                elements: vec![vir(1, true), vir(2, false)],
                outside_trait_requires: None,
            }],
            tracked_crates: vec![],
            external: vec![],
        };
        let mapping = map_elements(&elements, &model);
        assert_eq!(
            mapping.by_label.get("cov%v1").map(|e| e.as_str()),
            Some("crate::f@0001.proof")
        );
        // Not from an expansion: its span is its own, and nothing holds it.
        assert_eq!(mapping.unmapped, BTreeSet::from(["cov%v2".to_owned()]));
        assert!(mapping.prelude.is_empty());
    }

    /// A body that is one expression, `{ with(cell, |s| { a; b }) }`, whose
    /// tail Verus spans as the whole block: the tail maps to the call, the
    /// last outermost statement within the block, not to a statement of the
    /// closure. Another kind of element with that span stays unmapped.
    #[test]
    fn a_tail_spanned_as_its_block_maps_to_the_tail_expression() {
        use verus_cov_model::sidecar::{FunctionElements, SIDECAR_VERSION};
        let statement = |id: &str, l1, c1, l2, c2| SourceModelElement {
            id: ElementId::new(id),
            kind: ElementKind::ExecStatement,
            function: None,
            span: SpanCandidates {
                span: Some(SourceSpan::new("/w/src/lib.rs", l1, c1, l2, c2).unwrap()),
                invocation_chain: vec![],
            },
            in_body: false,
        };
        let model = SourceModel {
            elements: vec![
                statement("crate::f@0001.exec", 2, 9, 5, 11),
                statement("crate::f@0002.exec", 3, 13, 3, 15),
                statement("crate::f@0003.exec", 4, 13, 4, 15),
            ],
            ..SourceModel::default()
        };
        let vir = |id: u64, kind| VirElement {
            vir_id: id,
            label: format!("cov%v{id}"),
            kind,
            depth: 0,
            span: Some("src/lib.rs:1:5: 6:6".into()),
            source_callsite: Some("src/lib.rs:1:5: 6:6".into()),
            from_expansion: false,
            expansion_chain: vec![],
        };
        let elements = ElementsFile {
            version: SIDECAR_VERSION,
            crate_name: "lib".into(),
            working_dir: "/w".into(),
            functions: vec![FunctionElements {
                function: "lib::f".into(),
                span: None,
                elements: vec![
                    vir(1, VirElementKind::Tail),
                    vir(2, VirElementKind::StmtExpr),
                ],
                outside_trait_requires: None,
            }],
            tracked_crates: vec![],
            external: vec![],
        };
        let mapping = map_elements(&elements, &model);
        assert_eq!(
            mapping.by_label.get("cov%v1").map(|e| e.as_str()),
            Some("crate::f@0001.exec")
        );
        assert_eq!(mapping.unmapped, BTreeSet::from(["cov%v2".to_owned()]));
    }

    /// The `clone` Verus synthesizes for `#[derive(Clone)]` has no
    /// SourceModel element; its Labels are unmapped and marked derived. A
    /// derive defined outside `core` is not marked.
    #[test]
    fn std_derive_elements_are_marked_derived() {
        use verus_cov_model::sidecar::{FunctionElements, SIDECAR_VERSION};
        let derive = |id: u64, def_site: &str| VirElement {
            vir_id: id,
            label: format!("cov%v{id}"),
            kind: VirElementKind::Ensures,
            depth: 0,
            span: Some("src/lib.rs:3:10: 3:15".into()),
            source_callsite: Some("src/lib.rs:3:10: 3:15".into()),
            from_expansion: true,
            expansion_chain: vec![Expansion {
                kind: "Macro(Derive, \"Clone\")".into(),
                macro_name: Some("Clone".into()),
                is_macro_rules: false,
                call_site: Some("src/lib.rs:3:10: 3:15".into()),
                def_site: Some(def_site.into()),
            }],
        };
        let elements = ElementsFile {
            version: SIDECAR_VERSION,
            crate_name: "lib".into(),
            working_dir: "/w".into(),
            functions: vec![FunctionElements {
                function: "lib::S::clone".into(),
                span: None,
                elements: vec![
                    derive(1, "/rustc/0000/library/core/src/clone.rs:289:1: 289:16"),
                    derive(2, "/x/my_derive/src/lib.rs:1:1: 1:10"),
                ],
                outside_trait_requires: None,
            }],
            tracked_crates: vec![],
            external: vec![],
        };
        let mapping = map_elements(&elements, &SourceModel::default());
        assert_eq!(
            mapping.unmapped,
            BTreeSet::from(["cov%v1".to_owned(), "cov%v2".to_owned()])
        );
        assert_eq!(mapping.prelude, BTreeSet::from(["cov%v1".to_owned()]));
    }
}
