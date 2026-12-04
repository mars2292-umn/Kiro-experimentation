//! The Trust_Class of each Source_Element (task 14.4; Requirements 3.8 to
//! 3.11 and 3.13).
//!
//! The rules, from the Function_Class of the element's Enclosing_Function
//! and whether the Verus_Arguments exclude that function:
//!
//! | Function_Class            | element                          | Trust_Class                     |
//! |---------------------------|----------------------------------|---------------------------------|
//! | External                  | any                              | Not_Verified (3.9)              |
//! | External_Body             | requires or ensures clause       | Trusted (3.13)                  |
//! | External_Body             | Body_Element                     | Not_Verified (3.9)              |
//! | External_Body             | its own decreases clause         | Checked (3.10)                  |
//! | Verified, excluded        | any                              | Not_Verified, excluded (3.11)   |
//! | Contains_Assume, excluded | any                              | Not_Verified, excluded (3.11)   |
//! | Contains_Assume           | an assume or admit statement     | Trusted (3.8)                   |
//! | any other                 | any other                        | Checked (3.10)                  |
//!
//! An element whose Enclosing_Function is unknown, or names a function the
//! SourceModel does not have, is Checked (3.10): no other criterion applies
//! to it.
//!
//! The exclusion never changes a Function_Class (3.11), and it marks only
//! Verified and Contains_Assume functions: the elements of an excluded
//! External or External_Body function keep the classes of 3.9 and 3.13.

use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    ElementKind, ElementTrust, ExclusionSet, FunctionClass, FunctionTrust, SourceFunction,
    SourceModel, SourceModelElement, TrustClass,
};
use verus_cov_model::span::SourceSpan;

/// Whether `element`, an element of `function`, is a Body_Element: inside
/// the body, which includes loop invariant and loop decreases clauses, and
/// not one of the function's own requires, ensures or decreases clauses.
///
/// Statements and loop invariants are always in the body, and requires and
/// ensures clauses never are. The SourceModel does not say whether a
/// decreases clause belongs to the function or to a loop, so it is read from
/// the spans: a decreases clause of a function with no body is the
/// function's own; one with a span (or a macro invocation site) inside the
/// body span is a loop's; one with spans all outside the body span is the
/// function's own. When either side has no span the clause counts as a
/// Body_Element, which for an External_Body function gives Not_Verified
/// rather than claim a Check that may not happen.
pub fn is_body_element(element: &SourceModelElement, function: &SourceFunction) -> bool {
    match element.kind {
        ElementKind::ExecStatement | ElementKind::ProofStatement => true,
        ElementKind::LoopInvariantClause => true,
        ElementKind::RequiresClause | ElementKind::EnsuresClause => false,
        ElementKind::DecreasesClause => {
            if !function.has_body {
                return false;
            }
            let Some(body) = &function.body_span else {
                return true;
            };
            let mut spans = element.span.span.iter().chain(
                element
                    .span
                    .invocation_chain
                    .iter()
                    .filter_map(|m| m.span.as_ref()),
            );
            let mut any = false;
            let inside = spans.any(|s| {
                any = true;
                encloses(body, s)
            });
            inside || !any
        }
    }
}

/// Whether `inner` lies within `outer`, in the same file.
fn encloses(outer: &SourceSpan, inner: &SourceSpan) -> bool {
    outer.file() == inner.file()
        && (outer.start_line(), outer.start_col()) <= (inner.start_line(), inner.start_col())
        && (inner.end_line(), inner.end_col()) <= (outer.end_line(), outer.end_col())
}

/// The Enclosing_Function of an element as the Trust_Class rules see it.
#[derive(Debug, Clone, Copy)]
pub struct Owner<'a> {
    pub function: &'a SourceFunction,
    pub class: FunctionClass,
    /// Whether the Verus_Arguments exclude the function from the run.
    pub excluded: bool,
}

/// The ids of the assume and admit statements of `f` (Requirement 3.8).
/// Sites with no element have no Source_Element to classify.
pub fn assume_statements(f: &SourceFunction) -> BTreeSet<&ElementId> {
    f.assume_sites
        .iter()
        .filter_map(|s| s.element.as_ref())
        .collect()
}

/// The Trust_Class of one element, given its Enclosing_Function if known.
pub fn element_trust(element: &SourceModelElement, owner: Option<Owner<'_>>) -> ElementTrust {
    let class = |class| ElementTrust {
        class,
        excluded_by_arguments: false,
    };
    let Some(owner) = owner else {
        return class(TrustClass::Checked);
    };
    match owner.class {
        FunctionClass::External => class(TrustClass::NotVerified),
        FunctionClass::ExternalBody => match element.kind {
            ElementKind::RequiresClause | ElementKind::EnsuresClause => class(TrustClass::Trusted),
            _ if is_body_element(element, owner.function) => class(TrustClass::NotVerified),
            _ => class(TrustClass::Checked),
        },
        FunctionClass::Verified | FunctionClass::ContainsAssume if owner.excluded => ElementTrust {
            class: TrustClass::NotVerified,
            excluded_by_arguments: true,
        },
        FunctionClass::ContainsAssume
            if assume_statements(owner.function).contains(&element.id) =>
        {
            class(TrustClass::Trusted)
        }
        FunctionClass::Verified | FunctionClass::ContainsAssume => class(TrustClass::Checked),
    }
}

/// The Trust_Class of every Source_Element of `source`, from the
/// Function_Classes already computed (`functions`) and the ExclusionSet.
pub fn map_elements(
    source: &SourceModel,
    functions: &BTreeMap<FunctionId, FunctionTrust>,
    exclusions: &ExclusionSet,
) -> BTreeMap<ElementId, ElementTrust> {
    let by_id: BTreeMap<&FunctionId, &SourceFunction> =
        source.functions.iter().map(|f| (&f.id, f)).collect();
    source
        .elements
        .iter()
        .map(|e| {
            let owner = e.function.as_ref().and_then(|id| {
                Some(Owner {
                    function: by_id.get(id)?,
                    class: functions.get(id)?.class,
                    excluded: exclusions.contains(id),
                })
            });
            (e.id.clone(), element_trust(e, owner))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mapper::{SyntaxTrustMapper, TrustMapper};
    use verus_cov_model::source::{
        AssumeKind, AssumeSite, AttributeOrigin, DeclarationForm, FunctionMode, MacroInvocation,
        SiteSource, SourceAttribute, SpanCandidates,
    };

    fn span(l1: u32, c1: u32, l2: u32, c2: u32) -> SourceSpan {
        SourceSpan::new("src/lib.rs", l1, c1, l2, c2).unwrap()
    }

    fn func(id: &str) -> SourceFunction {
        SourceFunction {
            id: FunctionId::new(id),
            rust_path: format!("crate::{id}"),
            module_path: "crate".into(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::FnItem,
            in_verus_macro: true,
            attributes: vec![],
            has_body: true,
            body_span: Some(span(10, 1, 20, 2)),
            span: SpanCandidates::default(),
            parent_function: None,
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: false,
            has_default_ensures: false,
            elements: vec![],
            assume_sites: vec![],
            uninspected: vec![],
        }
    }

    fn marked(mut f: SourceFunction, path: &str) -> SourceFunction {
        f.attributes.push(SourceAttribute {
            path: path.into(),
            text: format!("#[{path}]"),
            origin: AttributeOrigin::Function,
            span: None,
        });
        f
    }

    fn el(id: &str, kind: ElementKind, f: &str, at: Option<SourceSpan>) -> SourceModelElement {
        SourceModelElement {
            id: ElementId::new(id),
            kind,
            function: Some(FunctionId::new(f)),
            span: SpanCandidates {
                span: at,
                invocation_chain: vec![],
            },
        }
    }

    /// A model of `functions` with one element of each kind per function,
    /// plus an assume statement `<f>_assume` in each; decreases clauses are
    /// the function's own (spans before the body).
    fn model(mut functions: Vec<SourceFunction>) -> SourceModel {
        use ElementKind as K;
        let mut elements = Vec::new();
        for f in &mut functions {
            let id = f.id.as_str().to_owned();
            let own = [
                ("req", K::RequiresClause, span(5, 1, 5, 9)),
                ("ens", K::EnsuresClause, span(6, 1, 6, 9)),
                ("dec", K::DecreasesClause, span(7, 1, 7, 9)),
                ("stmt", K::ExecStatement, span(11, 1, 11, 9)),
                ("proof", K::ProofStatement, span(12, 1, 12, 9)),
                ("inv", K::LoopInvariantClause, span(13, 1, 13, 9)),
                ("loopdec", K::DecreasesClause, span(14, 1, 14, 9)),
                ("assume", K::ProofStatement, span(15, 1, 15, 9)),
            ];
            for (name, kind, at) in own {
                let e = el(&format!("{id}_{name}"), kind, &id, Some(at));
                f.elements.push(e.id.clone());
                elements.push(e);
            }
            f.assume_sites.push(AssumeSite {
                kind: AssumeKind::Assume,
                element: Some(ElementId::new(format!("{id}_assume"))),
                source: SiteSource::Syntax,
                span: SpanCandidates::default(),
            });
        }
        let mut m = SourceModel {
            functions,
            elements,
            ..Default::default()
        };
        m.normalize();
        m
    }

    fn classes(t: &BTreeMap<ElementId, ElementTrust>, f: &str) -> Vec<(String, TrustClass, bool)> {
        let prefix = format!("{f}_");
        t.iter()
            .filter_map(|(id, e)| {
                let name = id.as_str().strip_prefix(&prefix)?;
                Some((name.to_owned(), e.class, e.excluded_by_arguments))
            })
            .collect()
    }

    fn expect(rows: &[(&str, TrustClass, bool)]) -> Vec<(String, TrustClass, bool)> {
        let mut v: Vec<_> = rows
            .iter()
            .map(|(n, c, x)| (n.to_string(), *c, *x))
            .collect();
        v.sort();
        v
    }

    fn run(m: &SourceModel, excluded: &[&str]) -> BTreeMap<ElementId, ElementTrust> {
        let ex: ExclusionSet = excluded.iter().map(|f| FunctionId::new(*f)).collect();
        SyntaxTrustMapper.classify(m, &ex).elements
    }

    use TrustClass::{Checked as C, NotVerified as N, Trusted as T};

    #[test]
    fn rule_3_8_assume_statements_of_contains_assume_are_trusted() {
        let t = run(&model(vec![func("a")]), &[]);
        assert_eq!(
            classes(&t, "a"),
            expect(&[
                ("req", C, false),
                ("ens", C, false),
                ("dec", C, false),
                ("stmt", C, false),
                ("proof", C, false),
                ("inv", C, false),
                ("loopdec", C, false),
                ("assume", T, false),
            ])
        );
    }

    #[test]
    fn rule_3_9_every_element_of_an_external_function_is_not_verified() {
        let mut f = func("x");
        f.in_verus_macro = false;
        let t = run(&model(vec![f]), &[]);
        let all = classes(&t, "x");
        assert_eq!(all.len(), 8);
        assert!(all.iter().all(|(_, c, x)| *c == N && !x), "{all:?}");
        // Also when excluded: 3.11 covers only Verified and Contains_Assume.
        let mut f = func("x");
        f.in_verus_macro = false;
        let t = run(&model(vec![f]), &["x"]);
        assert!(classes(&t, "x").iter().all(|(_, c, x)| *c == N && !x));
    }

    #[test]
    fn rules_3_9_and_3_13_external_body_body_is_not_verified_and_specs_trusted() {
        let want = expect(&[
            ("req", T, false),
            ("ens", T, false),
            ("dec", C, false),
            ("stmt", N, false),
            ("proof", N, false),
            ("inv", N, false),
            ("loopdec", N, false),
            ("assume", N, false),
        ]);
        let m = model(vec![marked(func("b"), "verifier::external_body")]);
        assert_eq!(classes(&run(&m, &[]), "b"), want);
        assert_eq!(
            classes(&run(&m, &["b"]), "b"),
            want,
            "exclusion changes nothing"
        );
        // A form Verus treats as external_body is the same.
        let mut f = func("s");
        f.form = DeclarationForm::ExternalFnSpecification;
        let m = model(vec![f]);
        let got = classes(&run(&m, &[]), "s");
        assert_eq!(got.iter().filter(|r| r.1 == T).count(), 2);
    }

    #[test]
    fn rule_3_10_verified_elements_are_checked_and_unowned_ones_too() {
        let mut m = model(vec![func("v")]);
        // `model` adds an assume site; without it the function is Verified.
        m.functions[0].assume_sites.clear();
        m.elements.push(SourceModelElement {
            id: ElementId::new("loose"),
            kind: ElementKind::ExecStatement,
            function: None,
            span: SpanCandidates::default(),
        });
        m.elements
            .push(el("ghost", ElementKind::ProofStatement, "missing", None));
        let t = run(&m, &[]);
        assert!(classes(&t, "v").iter().all(|(_, c, x)| *c == C && !x));
        assert_eq!(t[&ElementId::new("loose")].class, C);
        assert_eq!(t[&ElementId::new("ghost")].class, C);
        assert_eq!(t.len(), m.elements.len(), "one Trust_Class per element");
    }

    #[test]
    fn rule_3_11_excluded_verified_and_contains_assume_are_not_verified() {
        let mut m = model(vec![func("ca"), func("v")]);
        let v = m
            .functions
            .iter_mut()
            .find(|f| f.id.as_str() == "v")
            .unwrap();
        v.assume_sites.clear();
        let map = SyntaxTrustMapper.classify(
            &m,
            &[FunctionId::new("ca"), FunctionId::new("v")]
                .into_iter()
                .collect(),
        );
        for f in ["ca", "v"] {
            let all = classes(&map.elements, f);
            assert_eq!(all.len(), 8);
            assert!(all.iter().all(|(_, c, x)| *c == N && *x), "{f}: {all:?}");
        }
        // The Function_Classes are kept.
        assert_eq!(
            map.functions[&FunctionId::new("ca")].class,
            FunctionClass::ContainsAssume
        );
        assert_eq!(
            map.functions[&FunctionId::new("v")].class,
            FunctionClass::Verified
        );
    }

    #[test]
    fn decreases_clause_placement() {
        let f = func("f");
        let dec = |at: Option<SourceSpan>, chain: Vec<Option<SourceSpan>>| SourceModelElement {
            id: ElementId::new("d"),
            kind: ElementKind::DecreasesClause,
            function: Some(FunctionId::new("f")),
            span: SpanCandidates {
                span: at,
                invocation_chain: chain
                    .into_iter()
                    .map(|s| MacroInvocation {
                        macro_name: "m".into(),
                        is_macro_rules: true,
                        span: s,
                    })
                    .collect(),
            },
        };
        assert!(is_body_element(&dec(Some(span(12, 3, 12, 9)), vec![]), &f));
        assert!(!is_body_element(&dec(Some(span(8, 3, 8, 9)), vec![]), &f));
        // A span elsewhere but an invocation site inside the body.
        let inside = Some(span(15, 1, 15, 4));
        assert!(is_body_element(
            &dec(Some(span(1, 1, 1, 4)), vec![inside]),
            &f
        ));
        // No span at all: counted as a Body_Element.
        assert!(is_body_element(&dec(None, vec![None]), &f));
        // A span in another file is not inside the body.
        let other = SourceSpan::new("src/other.rs", 12, 1, 12, 4).unwrap();
        assert!(!is_body_element(&dec(Some(other), vec![]), &f));
        // No body span: counted as a Body_Element; no body: the function's own.
        let mut g = func("f");
        g.body_span = None;
        assert!(is_body_element(&dec(Some(span(8, 3, 8, 9)), vec![]), &g));
        g.has_body = false;
        assert!(!is_body_element(&dec(None, vec![]), &g));
    }
}
