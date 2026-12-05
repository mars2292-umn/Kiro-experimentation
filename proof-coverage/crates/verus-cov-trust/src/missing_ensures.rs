//! The Missing_Ensures_Flag (task 14.6; Requirement 4).
//!
//! The flag is set on an exec function with a body, a Function_Class other
//! than External, and no ensures clause in its own declaration (4.1, 4.2,
//! 4.5):
//!
//! | the function implements                         | Flag_Reason        |
//! |-------------------------------------------------|--------------------|
//! | no trait method                                 | no_ensures         |
//! | a method declared in the Target_Crate, without  | no_ensures         |
//! | an ensures clause                               |                    |
//! | a method declared in the Target_Crate, with one | (not set)          |
//! | a method declared outside the Target_Crate      | trait_spec_unknown |
//! | a method whose declaration was not located      | trait_spec_unknown |
//!
//! What counts as an ensures clause (4.6): an ensures-clause element of the
//! declaration itself (`in_body` false: not a closure's), which includes the
//! `returns` clauses; a `default_ensures` clause counts for the default body
//! of its own declaration only, never for an implementation that overrides
//! it. The declaration "in the Target_Crate source" may be a method of an
//! `external_trait_specification` trait; the SourceModel links to it as
//! [`TraitDeclaration::InTargetCrate`].
//!
//! A link to a declaring function that the SourceModel does not have is
//! treated as a declaration not located.
//!
//! Lookups go through [`ModelIndex`], not the SourceModel's sorted-list
//! lookups, so the result does not depend on the order in which the model
//! lists its functions and elements (Property 7).

use std::collections::BTreeMap;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    DeclarationForm, ElementKind, FlagReason, FunctionClass, FunctionMode, SourceFunction,
    SourceModel, SourceModelElement, TraitDeclaration, TraitLink, TrustNote, TrustNoteKind,
};
use verus_cov_model::span::SourceSpan;

/// The functions and elements of a SourceModel by identifier, whatever the
/// order of its lists. A duplicated identifier keeps its first entry.
pub struct ModelIndex<'m> {
    functions: BTreeMap<&'m FunctionId, &'m SourceFunction>,
    elements: BTreeMap<&'m ElementId, &'m SourceModelElement>,
}

impl<'m> ModelIndex<'m> {
    pub fn new(source: &'m SourceModel) -> Self {
        let mut functions = BTreeMap::new();
        for f in &source.functions {
            functions.entry(&f.id).or_insert(f);
        }
        let mut elements = BTreeMap::new();
        for e in &source.elements {
            elements.entry(&e.id).or_insert(e);
        }
        Self {
            functions,
            elements,
        }
    }
}

/// The function's own ensures clauses: its ensures-clause elements that are
/// not in its body, `returns` and `default_ensures` clauses included.
fn own_ensures_clauses(index: &ModelIndex<'_>, f: &SourceFunction) -> usize {
    f.elements
        .iter()
        .filter_map(|e| index.elements.get(e))
        .filter(|e| e.kind == ElementKind::EnsuresClause && !e.in_body)
        .count()
}

/// Whether `f`'s own declaration has an ensures clause for its own body
/// (4.1, 4.6): `default_ensures` counts, since the body is the default one.
fn has_own_ensures(index: &ModelIndex<'_>, f: &SourceFunction) -> bool {
    f.has_returns_clause || own_ensures_clauses(index, f) > 0
}

/// Whether the trait method declaration `d` has an ensures clause for an
/// implementation that overrides it (4.1, 4.6): `default_ensures` does not
/// count.
fn declaration_has_ensures(index: &ModelIndex<'_>, d: &SourceFunction) -> bool {
    d.has_returns_clause || own_ensures_clauses(index, d) > d.default_ensures_clauses
}

/// Where the trait method declaration of `link` stands for Requirement 4.
enum Declaration<'m> {
    InTargetCrate(&'m SourceFunction),
    Outside,
    NotLocated,
}

fn declaration<'m>(index: &ModelIndex<'m>, link: &TraitLink) -> Declaration<'m> {
    match &link.declaration {
        TraitDeclaration::InTargetCrate { function } => index
            .functions
            .get(function)
            .map_or(Declaration::NotLocated, |d| Declaration::InTargetCrate(d)),
        TraitDeclaration::OutsideTargetCrate => Declaration::Outside,
        TraitDeclaration::Unknown => Declaration::NotLocated,
    }
}

/// The Flag_Reason of `f`, or `None` when the flag is unset (Requirement 4).
pub fn missing_ensures(
    index: &ModelIndex<'_>,
    f: &SourceFunction,
    class: FunctionClass,
) -> Option<FlagReason> {
    // 4.5: spec and proof functions, External functions, and functions
    // without a body (a trait method declaration without a default body
    // among them) are never flagged; nor is a `const` item, which is a
    // value, not a function a caller needs an ensures clause of.
    if f.mode != FunctionMode::Exec
        || class == FunctionClass::External
        || !f.has_body
        || f.form == DeclarationForm::ConstItem
    {
        return None;
    }
    if has_own_ensures(index, f) {
        return None;
    }
    let Some(link) = &f.implements else {
        return Some(FlagReason::NoEnsures);
    };
    match declaration(index, link) {
        Declaration::InTargetCrate(d) if declaration_has_ensures(index, d) => None,
        Declaration::InTargetCrate(_) => Some(FlagReason::NoEnsures),
        Declaration::Outside | Declaration::NotLocated => Some(FlagReason::TraitSpecUnknown),
    }
}

/// The Requirement 4.4 note: for an exec function without an ensures clause
/// that implements a trait method whose declaration was not located and is
/// not known to be outside the Target_Crate, with the trait path as written
/// in the implementation and the function's span.
///
/// 4.4 names no Function_Class and no body, so the note is recorded for
/// every such exec function, External ones included.
pub fn trait_not_located_note(index: &ModelIndex<'_>, f: &SourceFunction) -> Option<TrustNote> {
    if f.mode != FunctionMode::Exec || has_own_ensures(index, f) {
        return None;
    }
    let link = f.implements.as_ref()?;
    if !matches!(declaration(index, link), Declaration::NotLocated) {
        return None;
    }
    Some(TrustNote {
        kind: TrustNoteKind::TraitDeclarationNotLocated,
        function: f.id.clone(),
        message: format!(
            "function `{}` implements `{}::{}`, whose declaration could not be located in the \
             Target_Crate source; whether it has an ensures clause is unknown",
            f.rust_path, link.trait_path, link.method
        ),
        span: function_span(f),
    })
}

/// The span of a function for a note, chosen in the order of Requirements
/// 17.4 and 17.5: the outermost macro_rules invocation site that has a span,
/// else the function's own span, else the innermost invocation site that has
/// one. The chain runs from the innermost invocation outward. The
/// Report_Writer normalizes the result.
fn function_span(f: &SourceFunction) -> Option<SourceSpan> {
    let chain = &f.span.invocation_chain;
    chain
        .iter()
        .rev()
        .filter(|m| m.is_macro_rules)
        .find_map(|m| m.span.clone())
        .or_else(|| f.span.span.clone())
        .or_else(|| chain.iter().find_map(|m| m.span.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::source::{
        DeclarationForm, SourceModelElement, SpanCandidates, TraitDeclaration,
    };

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
            body_span: None,
            span: SpanCandidates {
                span: Some(SourceSpan::new("src/lib.rs", 3, 1, 9, 2).unwrap()),
                invocation_chain: vec![],
            },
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

    /// Adds an element of `kind` to `f` in `m`.
    fn add(m: &mut SourceModel, f: &str, kind: ElementKind, in_body: bool) {
        let n = m.elements.len();
        let id = ElementId::new(format!("{f}_{n}"));
        m.elements.push(SourceModelElement {
            id: id.clone(),
            kind,
            function: Some(FunctionId::new(f)),
            span: SpanCandidates::default(),
            in_body,
        });
        m.functions
            .iter_mut()
            .find(|x| x.id.as_str() == f)
            .unwrap()
            .elements
            .push(id);
        m.normalize();
    }

    fn implements(f: &mut SourceFunction, declaration: TraitDeclaration) {
        f.implements = Some(TraitLink {
            trait_path: "crate::Tr".into(),
            method: "m".into(),
            declaration,
        });
    }

    fn in_crate(d: &str) -> TraitDeclaration {
        TraitDeclaration::InTargetCrate {
            function: FunctionId::new(d),
        }
    }

    fn model(functions: Vec<SourceFunction>) -> SourceModel {
        let mut m = SourceModel {
            functions,
            ..Default::default()
        };
        m.normalize();
        m
    }

    fn flag(m: &SourceModel, f: &str, class: FunctionClass) -> Option<FlagReason> {
        let f = m.function(&FunctionId::new(f)).unwrap();
        missing_ensures(&ModelIndex::new(m), f, class)
    }

    fn note(m: &SourceModel, f: &str) -> Option<TrustNote> {
        trait_not_located_note(
            &ModelIndex::new(m),
            m.function(&FunctionId::new(f)).unwrap(),
        )
    }

    use FunctionClass::*;

    #[test]
    fn criterion_1_no_ensures_without_a_trait_or_with_an_unspecified_declaration() {
        let mut m = model(vec![func("f")]);
        for class in [Verified, ContainsAssume, ExternalBody] {
            assert_eq!(
                flag(&m, "f", class),
                Some(FlagReason::NoEnsures),
                "{class:?}"
            );
        }
        // A requires clause is not an ensures clause.
        add(&mut m, "f", ElementKind::RequiresClause, false);
        assert_eq!(flag(&m, "f", Verified), Some(FlagReason::NoEnsures));
        // A `const` item is a value, never flagged.
        let mut k = model(vec![func("k")]);
        k.functions[0].form = DeclarationForm::ConstItem;
        assert_eq!(flag(&k, "k", Verified), None);

        // Implementing a declaration in the crate that has none.
        let mut decl = func("decl");
        decl.has_body = false;
        decl.is_trait_method_declaration = true;
        let mut imp = func("imp");
        implements(&mut imp, in_crate("decl"));
        let m = model(vec![decl, imp]);
        assert_eq!(flag(&m, "imp", Verified), Some(FlagReason::NoEnsures));
        assert_eq!(note(&m, "imp"), None);
    }

    #[test]
    fn criterion_2_trait_spec_unknown_outside_or_not_located() {
        for declaration in [
            TraitDeclaration::OutsideTargetCrate,
            TraitDeclaration::Unknown,
            // A link to a function the model does not have.
            in_crate("gone"),
        ] {
            let mut imp = func("imp");
            implements(&mut imp, declaration.clone());
            let m = model(vec![imp]);
            assert_eq!(
                flag(&m, "imp", Verified),
                Some(FlagReason::TraitSpecUnknown),
                "{declaration:?}"
            );
        }
    }

    #[test]
    fn criterion_4_note_names_the_trait_path_and_the_function_span() {
        let mut imp = func("imp");
        implements(&mut imp, TraitDeclaration::Unknown);
        let m = model(vec![imp]);
        let n = note(&m, "imp").unwrap();
        assert_eq!(n.kind, TrustNoteKind::TraitDeclarationNotLocated);
        assert_eq!(n.function, FunctionId::new("imp"));
        assert!(n.message.contains("crate::Tr::m"), "{}", n.message);
        assert_eq!(n.span, m.functions[0].span.span);

        // Outside the crate: no note (4.4 is for declarations not known to
        // be outside); with an own ensures clause: no note.
        let mut out = func("out");
        implements(&mut out, TraitDeclaration::OutsideTargetCrate);
        let mut own = func("own");
        implements(&mut own, TraitDeclaration::Unknown);
        let mut m = model(vec![out, own]);
        add(&mut m, "own", ElementKind::EnsuresClause, false);
        assert_eq!(note(&m, "out"), None);
        assert_eq!(note(&m, "own"), None);
        assert_eq!(flag(&m, "own", Verified), None);

        // A span only at a macro invocation site.
        let mut mac = func("mac");
        implements(&mut mac, TraitDeclaration::Unknown);
        mac.span = SpanCandidates {
            span: None,
            invocation_chain: vec![verus_cov_model::source::MacroInvocation {
                macro_name: "m".into(),
                is_macro_rules: true,
                span: Some(SourceSpan::new("src/lib.rs", 20, 1, 20, 9).unwrap()),
            }],
        };
        let m = model(vec![mac]);
        assert_eq!(note(&m, "mac").unwrap().span.unwrap().start_line(), 20);
    }

    #[test]
    fn criterion_5_never_flagged() {
        // Spec and proof functions.
        for mode in [FunctionMode::Spec, FunctionMode::Proof] {
            let mut f = func("f");
            f.mode = mode;
            assert_eq!(flag(&model(vec![f]), "f", Verified), None, "{mode:?}");
        }
        // External functions, even implementing an unlocated trait method;
        // the 4.4 note is still recorded.
        let mut ext = func("ext");
        implements(&mut ext, TraitDeclaration::Unknown);
        let m = model(vec![ext]);
        assert_eq!(flag(&m, "ext", External), None);
        assert!(note(&m, "ext").is_some());
        // A trait method declaration without a body.
        let mut decl = func("decl");
        decl.has_body = false;
        decl.is_trait_method_declaration = true;
        assert_eq!(flag(&model(vec![decl]), "decl", Verified), None);
        // An own ensures clause, or a declaration in the crate with one.
        let mut m = model(vec![func("f")]);
        add(&mut m, "f", ElementKind::EnsuresClause, false);
        assert_eq!(flag(&m, "f", Verified), None);
        let mut decl = func("decl");
        decl.has_body = false;
        let mut imp = func("imp");
        implements(&mut imp, in_crate("decl"));
        let mut m = model(vec![decl, imp]);
        add(&mut m, "decl", ElementKind::EnsuresClause, false);
        assert_eq!(flag(&m, "imp", Verified), None);
        // ... through an external_trait_specification method (4.6).
        m.functions[0].form = DeclarationForm::ExternalTraitSpecificationMethod;
        assert_eq!(flag(&m, "imp", Verified), None);
    }

    #[test]
    fn criterion_6_returns_counts_and_default_ensures_only_for_the_default_body() {
        // A returns clause counts, for the function and for an implementer.
        let mut f = func("f");
        f.has_returns_clause = true;
        assert_eq!(flag(&model(vec![f]), "f", Verified), None);
        let mut decl = func("decl");
        decl.has_body = false;
        decl.has_returns_clause = true;
        let mut imp = func("imp");
        implements(&mut imp, in_crate("decl"));
        assert_eq!(flag(&model(vec![decl, imp]), "imp", Verified), None);

        // A declaration whose only ensures clause is default_ensures: its
        // default body has one; an overriding implementation has none.
        let mut decl = func("decl");
        decl.is_trait_method_declaration = true;
        decl.default_ensures_clauses = 1;
        let mut imp = func("imp");
        implements(&mut imp, in_crate("decl"));
        let mut m = model(vec![decl, imp]);
        add(&mut m, "decl", ElementKind::EnsuresClause, false);
        assert_eq!(flag(&m, "decl", Verified), None, "the default body");
        assert_eq!(flag(&m, "imp", Verified), Some(FlagReason::NoEnsures));
        // With an ensures clause besides it, the implementer has one.
        add(&mut m, "decl", ElementKind::EnsuresClause, false);
        assert_eq!(flag(&m, "imp", Verified), None);
    }

    #[test]
    fn a_closures_ensures_clause_is_not_the_functions() {
        let mut m = model(vec![func("f")]);
        add(&mut m, "f", ElementKind::EnsuresClause, true);
        assert_eq!(flag(&m, "f", Verified), Some(FlagReason::NoEnsures));
        // Nor the declaration's, for an implementer.
        let mut decl = func("decl");
        decl.has_body = true;
        let mut imp = func("imp");
        implements(&mut imp, in_crate("decl"));
        let mut m = model(vec![decl, imp]);
        add(&mut m, "decl", ElementKind::EnsuresClause, true);
        assert_eq!(flag(&m, "imp", Verified), Some(FlagReason::NoEnsures));
    }
}
