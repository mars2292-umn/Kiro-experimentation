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
//! | External_Body             | any other                        | Not_Verified (3.9)              |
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

/// Whether `element` is a Body_Element of its function: inside the body,
/// which includes the clauses of loops, closures and assert-by proofs, and
/// not one of the function's own requires, ensures or decreases clauses.
///
/// Statements and loop invariants are always in the body; a requires,
/// ensures or decreases clause is exactly when the syntax walk recorded it
/// as belonging to a construct in the body.
pub fn is_body_element(element: &SourceModelElement) -> bool {
    match element.kind {
        ElementKind::ExecStatement | ElementKind::ProofStatement => true,
        ElementKind::LoopInvariantClause => true,
        ElementKind::RequiresClause | ElementKind::EnsuresClause | ElementKind::DecreasesClause => {
            element.in_body
        }
    }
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
            // The function's own specification is trusted (3.13).
            ElementKind::RequiresClause | ElementKind::EnsuresClause if !element.in_body => {
                class(TrustClass::Trusted)
            }
            // The body, closure and assert-by clauses included, and the
            // function's own decreases clause: Verus checks neither (3.9).
            _ => class(TrustClass::NotVerified),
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
        AssumeKind, AssumeSite, AttributeOrigin, DeclarationForm, FunctionMode, SiteSource,
        SourceAttribute, SpanCandidates,
    };
    use verus_cov_model::span::SourceSpan;

    fn span(l1: u32, c1: u32, l2: u32, c2: u32) -> SourceSpan {
        SourceSpan::new("src/lib.rs", l1, c1, l2, c2).unwrap()
    }

    fn func(id: &str) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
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
            default_ensures_clauses: 0,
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
            in_body: false,
        }
    }

    /// A model of `functions` with one element of each kind per function,
    /// plus an assume statement `<f>_assume` in each: `<f>_dec` is the
    /// function's own decreases clause and `<f>_loopdec` a loop's.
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
                let mut e = el(&format!("{id}_{name}"), kind, &id, Some(at));
                e.in_body = name == "loopdec";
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
    fn rules_3_9_and_3_13_external_body_specs_trusted_and_the_rest_not_verified() {
        let want = expect(&[
            ("req", T, false),
            ("ens", T, false),
            ("dec", N, false),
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
            in_body: false,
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
    fn decreases_clause_placement_is_the_recorded_one() {
        // The span is not consulted: a loop's clause written before the body
        // (say, by a macro) is still a Body_Element, and the function's own
        // clause is not one whatever its span.
        let dec = |in_body, at| {
            let mut d = el("d", ElementKind::DecreasesClause, "f", at);
            d.in_body = in_body;
            d
        };
        for at in [None, Some(span(1, 1, 1, 4)), Some(span(12, 3, 12, 9))] {
            assert!(is_body_element(&dec(true, at.clone())));
            assert!(!is_body_element(&dec(false, at)));
        }
        let mut inv = el("i", ElementKind::LoopInvariantClause, "f", None);
        assert!(is_body_element(&inv));
        inv.kind = ElementKind::RequiresClause;
        assert!(!is_body_element(&inv));
        // A closure's or assert-by proof's clause is in the body.
        inv.in_body = true;
        assert!(is_body_element(&inv));
        inv.kind = ElementKind::EnsuresClause;
        assert!(is_body_element(&inv));
    }

    #[test]
    fn external_body_closure_clauses_are_not_verified() {
        let mut m = model(vec![marked(func("b"), "verifier::external_body")]);
        for (name, kind) in [
            ("creq", ElementKind::RequiresClause),
            ("cens", ElementKind::EnsuresClause),
        ] {
            let mut e = el(&format!("b_{name}"), kind, "b", Some(span(16, 1, 16, 9)));
            e.in_body = true;
            m.functions[0].elements.push(e.id.clone());
            m.elements.push(e);
        }
        m.normalize();
        let t = run(&m, &[]);
        assert_eq!(t[&ElementId::new("b_creq")].class, TrustClass::NotVerified);
        assert_eq!(t[&ElementId::new("b_cens")].class, TrustClass::NotVerified);
        assert_eq!(t[&ElementId::new("b_req")].class, TrustClass::Trusted);
    }
}
