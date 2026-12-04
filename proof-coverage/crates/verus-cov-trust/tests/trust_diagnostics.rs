// Unit tests for the Trust_Mapper's Diagnostics (task 14.8): an unknown
// Verus attribute on a function, an enclosing module, impl block or trait,
// or a statement (Requirement 3.12); a macro invocation whose expansion
// cannot be inspected (3.14); and a trait method declaration that cannot be
// located (4.4).
//
// Each case is first built by hand as a SourceModel and classified twice,
// without and with the construct, so the test can check what the construct
// adds (the note: its kind, the function it names, the attribute text or
// construct description, and the span; the Trusted_Base reason) and that it
// changes nothing else: not the Function_Class, the Missing_Ensures_Flag, any
// Trust_Class, or any other function (3.12, 3.14). Then each case runs end to
// end, from a Verus source held in memory through the real SourceModel
// extraction of verus-cov-verus.
// Validates: Requirements 3.12, 3.14, 4.4

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    AssumeKind, AssumeSite, AttributeOrigin, DeclarationForm, ElementKind, ExclusionSet,
    FlagReason, FunctionClass, FunctionMode, MacroInvocation, SiteSource, SourceAttribute,
    SourceFunction, SourceModel, SourceModelElement, SourceModule, SpanCandidates,
    TraitDeclaration, TraitLink, TrustMap, TrustNote, TrustNoteKind, TrustedBaseReason,
    UninspectedConstruct, UnsupportedCause,
};
use verus_cov_model::span::SourceSpan;
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};
use verus_cov_verus::source_model::{ExtractConfig, Extraction, SourceReader, extract};

// ---------------------------------------------------------------------------
// Hand-built models
// ---------------------------------------------------------------------------

fn span(line: u32, start: u32, end: u32) -> SourceSpan {
    SourceSpan::new("src/lib.rs", line, start, line, end).unwrap()
}

fn id(s: &str) -> FunctionId {
    FunctionId::new(s)
}

/// An exec function with a body, a requires clause, an ensures clause in a
/// closure (so the function has no ensures clause of its own) and a
/// statement, and no attributes.
fn func(name: &str, line: u32) -> SourceFunction {
    SourceFunction {
        bit_vector: false,
        literal_true_ensures: false,
        id: id(name),
        rust_path: format!("crate::{name}"),
        module_path: "crate".into(),
        mode: FunctionMode::Exec,
        form: DeclarationForm::FnItem,
        in_verus_macro: true,
        attributes: vec![],
        has_body: true,
        body_span: Some(span(line, 10, 40)),
        span: SpanCandidates {
            span: Some(span(line, 1, 40)),
            invocation_chain: vec![],
        },
        parent_function: None,
        is_trait_method_declaration: false,
        implements: None,
        has_returns_clause: false,
        default_ensures_clauses: 0,
        elements: ["req", "closure_ens", "stmt"]
            .iter()
            .map(|e| ElementId::new(format!("{name}.{e}")))
            .collect(),
        assume_sites: vec![],
        uninspected: vec![],
    }
}

/// The model of `functions`, with their elements.
fn model(functions: Vec<SourceFunction>) -> SourceModel {
    let mut elements = Vec::new();
    for f in &functions {
        for e in &f.elements {
            let (kind, in_body) = match e.as_str().rsplit('.').next().unwrap() {
                "req" => (ElementKind::RequiresClause, false),
                "ens" => (ElementKind::EnsuresClause, false),
                "closure_ens" => (ElementKind::EnsuresClause, true),
                _ => (ElementKind::ExecStatement, false),
            };
            elements.push(SourceModelElement {
                id: e.clone(),
                kind,
                function: Some(f.id.clone()),
                span: SpanCandidates::default(),
                in_body,
            });
        }
    }
    let mut m = SourceModel {
        source_files: BTreeSet::from(["src/lib.rs".to_owned()]),
        modules: vec![SourceModule {
            path: "crate".into(),
            file: Some("src/lib.rs".into()),
        }],
        functions,
        elements,
        trusted_items: vec![],
    };
    m.normalize();
    m
}

fn classify(m: &SourceModel) -> TrustMap {
    SyntaxTrustMapper.classify(m, &ExclusionSet::new())
}

fn attr(path: &str, origin: AttributeOrigin, at: Option<SourceSpan>) -> SourceAttribute {
    SourceAttribute {
        path: path.into(),
        text: format!("#[{path}]"),
        origin,
        span: at,
    }
}

/// The four Function_Classes, each reached the plain way.
#[derive(Debug, Clone, Copy)]
enum Base {
    Verified,
    ContainsAssume,
    ExternalBody,
    External,
}

const BASES: [Base; 4] = [
    Base::Verified,
    Base::ContainsAssume,
    Base::ExternalBody,
    Base::External,
];

impl Base {
    fn class(self) -> FunctionClass {
        match self {
            Base::Verified => FunctionClass::Verified,
            Base::ContainsAssume => FunctionClass::ContainsAssume,
            Base::ExternalBody => FunctionClass::ExternalBody,
            Base::External => FunctionClass::External,
        }
    }

    fn apply(self, f: &mut SourceFunction) {
        let at = Some(span(1, 1, 20));
        match self {
            Base::Verified => {}
            Base::ContainsAssume => f.assume_sites.push(AssumeSite {
                kind: AssumeKind::Assume,
                element: Some(f.elements[2].clone()),
                source: SiteSource::Syntax,
                span: SpanCandidates {
                    span: Some(span(2, 5, 17)),
                    invocation_chain: vec![],
                },
            }),
            Base::ExternalBody => f.attributes.push(attr(
                "verifier::external_body",
                AttributeOrigin::Function,
                at,
            )),
            Base::External => {
                f.attributes
                    .push(attr("verifier::external", AttributeOrigin::Function, at))
            }
        }
    }
}

/// What classifying `after` adds to classifying `before`, for the function
/// `f`: the notes and the Trusted_Base reasons. Asserts that nothing else
/// changes: `f`'s Function_Class, flag and assuming attributes, every other
/// function, every Trust_Class and the Trusted_Items.
fn added(
    before: &TrustMap,
    after: &TrustMap,
    f: &FunctionId,
) -> (Vec<TrustNote>, Vec<TrustedBaseReason>) {
    let (b, a) = (&before.functions[f], &after.functions[f]);
    assert_eq!(a.class, b.class, "{f}: Function_Class changed");
    assert_eq!(a.missing_ensures, b.missing_ensures, "{f}: flag changed");
    assert_eq!(a.assuming_attributes, b.assuming_attributes, "{f}");
    let others = |t: &TrustMap| {
        t.functions
            .iter()
            .filter(|(g, _)| *g != f)
            .map(|(g, x)| (g.clone(), x.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(others(after), others(before), "another function changed");
    assert_eq!(after.elements, before.elements, "a Trust_Class changed");
    assert_eq!(after.trusted_items, before.trusted_items);
    assert!(
        a.trusted_base_reasons.starts_with(&b.trusted_base_reasons),
        "{f}: reasons {:?} do not extend {:?}",
        a.trusted_base_reasons,
        b.trusted_base_reasons
    );
    let mut notes = after.notes.clone();
    for n in &before.notes {
        let k = notes
            .iter()
            .position(|m| m == n)
            .unwrap_or_else(|| panic!("note lost: {n:?}"));
        notes.remove(k);
    }
    (
        notes,
        a.trusted_base_reasons[b.trusted_base_reasons.len()..].to_vec(),
    )
}

fn check_unknown_attribute_note(note: &TrustNote, f: &SourceFunction, a: &SourceAttribute) {
    assert_eq!(note.kind, TrustNoteKind::UnsupportedFeature, "{note:?}");
    assert_eq!(note.function, f.id, "{note:?}");
    assert!(note.message.contains(&f.rust_path), "{note:?}");
    assert!(note.message.contains(&a.text), "{note:?}");
    assert_eq!(note.span, a.span, "{note:?}");
}

fn unknown_attribute_reason(a: &SourceAttribute) -> TrustedBaseReason {
    TrustedBaseReason::UnsupportedFeature {
        cause: UnsupportedCause::UnknownAttribute {
            attribute_text: a.text.clone(),
            span: a.span.clone(),
        },
    }
}

// ---------------------------------------------------------------------------
// Requirement 3.12: unknown attributes
// ---------------------------------------------------------------------------

#[test]
fn unknown_attribute_on_function_module_impl_trait_and_statement() {
    let origins = [
        AttributeOrigin::Function,
        AttributeOrigin::Module,
        AttributeOrigin::Impl,
        AttributeOrigin::Trait,
        AttributeOrigin::Statement,
    ];
    for base in BASES {
        for origin in origins {
            let mut f = func("f", 3);
            base.apply(&mut f);
            // A second function, untouched, must stay as it is.
            let before = classify(&model(vec![f.clone(), func("g", 9)]));
            assert_eq!(before.functions[&f.id].class, base.class());
            let a = attr("verifier::new_thing", origin, Some(span(2, 1, 23)));
            f.attributes.push(a.clone());
            let after = classify(&model(vec![f.clone(), func("g", 9)]));
            let (notes, reasons) = added(&before, &after, &f.id);
            assert_eq!(notes.len(), 1, "{base:?} {origin:?}: {notes:?}");
            check_unknown_attribute_note(&notes[0], &f, &a);
            assert_eq!(
                reasons,
                [unknown_attribute_reason(&a)],
                "{base:?} {origin:?}"
            );
        }
    }
}

#[test]
fn unknown_attribute_in_the_old_form_and_without_a_span() {
    let mut f = func("f", 3);
    let before = classify(&model(vec![f.clone()]));
    let old_form = SourceAttribute {
        path: "verifier::new_thing".into(),
        text: "#[verifier(new_thing)]".into(),
        origin: AttributeOrigin::Function,
        span: Some(span(2, 1, 23)),
    };
    // A cause without a Source_Span gives a note without one.
    let no_span = attr("verus::mystery", AttributeOrigin::Statement, None);
    f.attributes = vec![old_form.clone(), no_span.clone()];
    let after = classify(&model(vec![f.clone()]));
    let (notes, reasons) = added(&before, &after, &f.id);
    assert_eq!(notes.len(), 2, "{notes:?}");
    check_unknown_attribute_note(&notes[0], &f, &old_form);
    check_unknown_attribute_note(&notes[1], &f, &no_span);
    assert_eq!(
        reasons,
        [
            unknown_attribute_reason(&old_form),
            unknown_attribute_reason(&no_span)
        ]
    );
}

#[test]
fn a_module_attribute_notes_each_function_of_the_module_once() {
    let a = attr(
        "verifier::new_thing",
        AttributeOrigin::Module,
        Some(span(1, 1, 23)),
    );
    let fs: Vec<SourceFunction> = [("f", 3), ("g", 9)]
        .iter()
        .map(|(n, l)| {
            let mut f = func(n, *l);
            f.attributes.push(a.clone());
            f
        })
        .collect();
    let t = classify(&model(fs.clone()));
    for f in &fs {
        let notes: Vec<&TrustNote> = t.notes.iter().filter(|n| n.function == f.id).collect();
        assert_eq!(notes.len(), 1, "{notes:?}");
        check_unknown_attribute_note(notes[0], f, &a);
        assert_eq!(
            t.functions[&f.id].trusted_base_reasons,
            [unknown_attribute_reason(&a)]
        );
    }
}

/// The negative control: known attributes at every origin add nothing.
#[test]
fn known_attributes_add_no_note() {
    let mut f = func("f", 3);
    let before = classify(&model(vec![f.clone()]));
    f.attributes = vec![
        SourceAttribute {
            path: "verifier::rlimit".into(),
            text: "#[verifier::rlimit(20)]".into(),
            origin: AttributeOrigin::Function,
            span: Some(span(2, 1, 24)),
        },
        attr(
            "verifier::truncate",
            AttributeOrigin::Statement,
            Some(span(4, 9, 30)),
        ),
        attr("verifier::loop_isolation", AttributeOrigin::Module, None),
    ];
    let after = classify(&model(vec![f.clone()]));
    let (notes, reasons) = added(&before, &after, &f.id);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(reasons.is_empty(), "{reasons:?}");
}

// ---------------------------------------------------------------------------
// Requirement 3.14: constructs that cannot be inspected
// ---------------------------------------------------------------------------

fn opaque(covered: bool, at: Option<SourceSpan>) -> UninspectedConstruct {
    UninspectedConstruct {
        description: "macro invocation opaque!".into(),
        span: at,
        covered_by_front_end: covered,
    }
}

#[test]
fn uninspectable_macro_invocation() {
    for base in BASES {
        for at in [Some(span(5, 9, 19)), None] {
            let mut f = func("f", 3);
            base.apply(&mut f);
            let before = classify(&model(vec![f.clone(), func("g", 9)]));
            let c = opaque(false, at.clone());
            f.uninspected.push(c.clone());
            let after = classify(&model(vec![f.clone(), func("g", 9)]));
            // The class is unchanged: it is assigned from the statements that
            // could be inspected.
            let (notes, reasons) = added(&before, &after, &f.id);
            match base {
                Base::Verified | Base::ContainsAssume => {
                    assert_eq!(notes.len(), 1, "{base:?}: {notes:?}");
                    let n = &notes[0];
                    assert_eq!(n.kind, TrustNoteKind::UnsupportedFeature, "{n:?}");
                    assert_eq!(n.function, f.id);
                    assert!(n.message.contains(&f.rust_path), "{n:?}");
                    assert!(n.message.contains(&c.description), "{n:?}");
                    assert_eq!(n.span, at, "{n:?}");
                    assert_eq!(
                        reasons,
                        [TrustedBaseReason::UnsupportedFeature {
                            cause: UnsupportedCause::UninspectedConstruct {
                                description: c.description.clone(),
                                span: at.clone(),
                            },
                        }]
                    );
                }
                // 3.14 covers functions marked neither external nor
                // external_body: Verus checks no body of these.
                Base::ExternalBody | Base::External => {
                    assert!(notes.is_empty(), "{base:?}: {notes:?}");
                    assert!(reasons.is_empty(), "{base:?}: {reasons:?}");
                }
            }
        }
    }
}

#[test]
fn a_construct_the_front_end_covers_counts_as_inspected() {
    let mut f = func("f", 3);
    let before = classify(&model(vec![f.clone()]));
    f.uninspected.push(opaque(true, Some(span(5, 9, 19))));
    let after = classify(&model(vec![f.clone()]));
    let (notes, reasons) = added(&before, &after, &f.id);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(reasons.is_empty(), "{reasons:?}");
}

// ---------------------------------------------------------------------------
// Requirement 4.4: trait declarations that cannot be located
// ---------------------------------------------------------------------------

fn implementing(name: &str, declaration: TraitDeclaration) -> SourceFunction {
    let mut f = func(name, 3);
    f.rust_path = format!("crate::<S as other::Tr>::{name}");
    f.implements = Some(TraitLink {
        trait_path: "other::Tr".into(),
        method: name.into(),
        declaration,
    });
    f
}

fn not_located_notes<'t>(t: &'t TrustMap, f: &FunctionId) -> Vec<&'t TrustNote> {
    t.notes
        .iter()
        .filter(|n| n.kind == TrustNoteKind::TraitDeclarationNotLocated && &n.function == f)
        .collect()
}

#[test]
fn unlocatable_trait_declaration() {
    let unknown = implementing("m", TraitDeclaration::Unknown);
    let missing = implementing(
        "k",
        TraitDeclaration::InTargetCrate {
            function: id("not_in_the_model"),
        },
    );
    for f in [unknown, missing] {
        let t = classify(&model(vec![f.clone()]));
        let notes = not_located_notes(&t, &f.id);
        assert_eq!(notes.len(), 1, "{:?}", t.notes);
        let n = notes[0];
        assert!(n.message.contains("other::Tr"), "{n:?}");
        assert!(n.message.contains(&f.rust_path), "{n:?}");
        assert_eq!(n.span, f.span.span, "{n:?}");
        let ft = &t.functions[&f.id];
        assert_eq!(ft.missing_ensures, Some(FlagReason::TraitSpecUnknown));
        // The note adds nothing to the Trusted_Base.
        assert_eq!(ft.class, FunctionClass::Verified);
        assert!(ft.trusted_base_reasons.is_empty(), "{ft:?}");
        assert_eq!(t.notes.len(), 1, "{:?}", t.notes);
    }
}

#[test]
fn the_not_located_note_has_the_invocation_site_without_a_function_span() {
    let mut f = implementing("m", TraitDeclaration::Unknown);
    let site = span(1, 1, 80);
    f.span = SpanCandidates {
        span: None,
        invocation_chain: vec![MacroInvocation {
            macro_name: "verus".into(),
            is_macro_rules: false,
            span: Some(site.clone()),
        }],
    };
    let t = classify(&model(vec![f.clone()]));
    let notes = not_located_notes(&t, &f.id);
    assert_eq!(notes.len(), 1, "{:?}", t.notes);
    assert_eq!(notes[0].span, Some(site));
}

#[test]
fn no_not_located_note_when_the_declaration_is_known_or_not_needed() {
    // Declared outside the crate: known, so no note (the flag is still set).
    let outside = implementing("a", TraitDeclaration::OutsideTargetCrate);
    // An own ensures clause: whether the declaration has one does not matter.
    let mut with_ensures = implementing("b", TraitDeclaration::Unknown);
    with_ensures.elements.push(ElementId::new("b.ens"));
    let mut with_returns = implementing("c", TraitDeclaration::Unknown);
    with_returns.has_returns_clause = true;
    // Not an exec function.
    let mut proof = implementing("d", TraitDeclaration::Unknown);
    proof.mode = FunctionMode::Proof;
    // Located in the crate.
    let mut declaration = func("decl", 12);
    declaration.is_trait_method_declaration = true;
    declaration.has_body = false;
    let located = implementing(
        "e",
        TraitDeclaration::InTargetCrate {
            function: id("decl"),
        },
    );
    let fs = vec![
        outside,
        with_ensures,
        with_returns,
        proof,
        declaration,
        located,
    ];
    let t = classify(&model(fs));
    assert!(
        t.notes
            .iter()
            .all(|n| n.kind != TrustNoteKind::TraitDeclarationNotLocated),
        "{:?}",
        t.notes
    );
    assert_eq!(
        t.functions[&id("a")].missing_ensures,
        Some(FlagReason::TraitSpecUnknown)
    );
}

#[test]
fn an_external_function_gets_the_not_located_note_too() {
    // 4.4 names no Function_Class: the note is recorded for an External
    // function, although 4.5 leaves its flag unset.
    let mut f = implementing("m", TraitDeclaration::Unknown);
    Base::External.apply(&mut f);
    let t = classify(&model(vec![f.clone()]));
    assert_eq!(not_located_notes(&t, &f.id).len(), 1, "{:?}", t.notes);
    assert_eq!(t.functions[&f.id].missing_ensures, None);
}

// ---------------------------------------------------------------------------
// End to end, through the SourceModel extraction
// ---------------------------------------------------------------------------

/// A crate held in memory, rooted at `/c/src/lib.rs`.
struct Mem(BTreeMap<PathBuf, String>);

impl SourceReader for Mem {
    fn read(&self, path: &Path) -> Option<String> {
        self.0.get(path).cloned()
    }
}

fn lib(text: &str) -> Extraction {
    let files = Mem(BTreeMap::from([(
        PathBuf::from("/c/src/lib.rs"),
        text.to_owned(),
    )]));
    extract(&ExtractConfig::new("/c/src/lib.rs"), &files)
}

/// The SourceModel of a crate whose `verus!` block holds `body`.
fn verus(body: &str) -> SourceModel {
    let x = lib(&format!("use vstd::prelude::*;\nverus! {{\n{body}\n}}\n"));
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    x.model
}

/// Extracts and classifies `with` and `without`, which differ only by the
/// construct under test in the function `f`, and returns what the construct
/// adds, with the function as extracted.
fn added_end_to_end(
    with: &str,
    without: &str,
    f: &str,
) -> (Vec<TrustNote>, Vec<TrustedBaseReason>, SourceFunction) {
    let (m_with, m_without) = (verus(with), verus(without));
    let f = id(f);
    let function = m_with
        .function(&f)
        .unwrap_or_else(|| panic!("no {f} in {:?}", m_with.functions))
        .clone();
    let (notes, reasons) = added(&classify(&m_without), &classify(&m_with), &f);
    (notes, reasons, function)
}

fn check_unknown_attribute_end_to_end(with: &str, without: &str, f: &str, origin: AttributeOrigin) {
    let (notes, reasons, function) = added_end_to_end(with, without, f);
    let a = function
        .attributes
        .iter()
        .find(|a| a.path == "verifier::new_thing")
        .unwrap_or_else(|| panic!("no attribute on {f}: {:?}", function.attributes));
    assert_eq!(a.origin, origin);
    assert_eq!(a.text, "#[verifier::new_thing]");
    assert!(a.span.is_some(), "{a:?}");
    assert_eq!(notes.len(), 1, "{notes:?}");
    check_unknown_attribute_note(&notes[0], &function, a);
    assert_eq!(reasons, [unknown_attribute_reason(a)]);
}

#[test]
fn end_to_end_unknown_attribute_on_a_function() {
    check_unknown_attribute_end_to_end(
        "fn f(a: u8) requires a < 9, { let b = a; }\n#[verifier::new_thing]\nfn g() {}",
        "fn f(a: u8) requires a < 9, { let b = a; }\nfn g() {}",
        "crate::g",
        AttributeOrigin::Function,
    );
}

#[test]
fn end_to_end_unknown_attribute_on_a_module() {
    check_unknown_attribute_end_to_end(
        "#[verifier::new_thing]\nmod m {\n    fn g(a: u8) ensures a == a, { let b = a; }\n}",
        "mod m {\n    fn g(a: u8) ensures a == a, { let b = a; }\n}",
        "crate::m::g",
        AttributeOrigin::Module,
    );
}

#[test]
fn end_to_end_unknown_attribute_on_an_impl() {
    check_unknown_attribute_end_to_end(
        "pub struct S;\n#[verifier::new_thing]\nimpl S {\n    fn g() { let b = 1u8; }\n}",
        "pub struct S;\nimpl S {\n    fn g() { let b = 1u8; }\n}",
        "crate::S::g",
        AttributeOrigin::Impl,
    );
}

#[test]
fn end_to_end_unknown_attribute_on_a_statement() {
    check_unknown_attribute_end_to_end(
        "fn g(a: u64) -> u8 {\n    let b = #[verifier::new_thing] (a as u8);\n    b\n}",
        "fn g(a: u64) -> u8 {\n    let b = (a as u8);\n    b\n}",
        "crate::g",
        AttributeOrigin::Statement,
    );
}

#[test]
fn end_to_end_uninspectable_macro_invocation() {
    // `opaque!` is defined outside the crate, so its expansion cannot be
    // read; `dbg!` is not on the list of macros known not to assume.
    let (notes, reasons, function) = added_end_to_end(
        "fn g() {\n    let a = 1u8;\n    dbg!(a);\n}",
        "fn g() {\n    let a = 1u8;\n    a;\n}",
        "crate::g",
    );
    assert_eq!(function.uninspected.len(), 1, "{:?}", function.uninspected);
    let c = &function.uninspected[0];
    assert_eq!(c.description, "macro invocation dbg!");
    let at = c.span.clone().expect("the invocation has a span");
    assert_eq!(at.start_line(), 5);
    assert_eq!(notes.len(), 1, "{notes:?}");
    let n = &notes[0];
    assert_eq!(n.kind, TrustNoteKind::UnsupportedFeature);
    assert_eq!(n.function, function.id);
    assert!(n.message.contains(&function.rust_path), "{n:?}");
    assert!(n.message.contains("macro invocation dbg!"), "{n:?}");
    assert_eq!(n.span, Some(at.clone()));
    assert_eq!(
        reasons,
        [TrustedBaseReason::UnsupportedFeature {
            cause: UnsupportedCause::UninspectedConstruct {
                description: c.description.clone(),
                span: Some(at),
            },
        }]
    );
}

#[test]
fn end_to_end_unlocatable_trait_declaration() {
    // The unexpanded item macro might declare `Tr`, so the walk cannot tell
    // where it is declared.
    let x = lib("use vstd::prelude::*;
declare_tr! {}
verus! {
impl Tr for u8 {
    fn m() {}
}
}
");
    let f = x
        .model
        .function(&id("crate::<u8 as Tr>::m"))
        .unwrap_or_else(|| panic!("{:?}", x.model.functions))
        .clone();
    assert_eq!(
        f.implements.as_ref().unwrap().declaration,
        TraitDeclaration::Unknown
    );
    let t = classify(&x.model);
    let notes = not_located_notes(&t, &f.id);
    assert_eq!(notes.len(), 1, "{:?}", t.notes);
    let n = notes[0];
    // The trait path as written in the implementation.
    assert!(n.message.contains("`Tr::m`"), "{n:?}");
    assert!(n.message.contains(&f.rust_path), "{n:?}");
    assert_eq!(n.span, f.span.span);
    assert_eq!(n.span.as_ref().unwrap().start_line(), 5);
    let ft = &t.functions[&f.id];
    assert_eq!(ft.missing_ensures, Some(FlagReason::TraitSpecUnknown));
    assert!(ft.trusted_base_reasons.is_empty(), "{ft:?}");
}
