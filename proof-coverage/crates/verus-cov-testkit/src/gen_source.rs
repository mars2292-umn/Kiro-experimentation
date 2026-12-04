//! G-source: random, internally consistent `SourceModel` values (task 5.4;
//! design, Testing Strategy).
//!
//! A model has modules, functions of every mode and declaration form, Verus
//! attributes (known and unknown, on the function or inherited from a
//! module, impl or trait, and on statements), assume and admit sites found by
//! the syntax walk or the Verus front end, uninspected constructs, trait
//! linkage (declared in the crate, outside it, or not located), clause and
//! statement elements, elements whose enclosing function is unknown, and span
//! candidates that are null, outside the Source_Files, or produced by macro
//! expansions (macro_rules and other macros).
//!
//! [`source_model_is_consistent`] states the invariants every generated model
//! meets; the tests below check it.

use proptest::prelude::*;
use proptest::sample::Index;
use std::collections::BTreeSet;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    AssumeKind, AssumeSite, AttributeOrigin, DeclarationForm, ElementKind, FunctionMode,
    MacroInvocation, SiteSource, SourceAttribute, SourceFunction, SourceModel, SourceModelElement,
    SourceModule, SourceTrustedItem, SpanCandidates, TraitDeclaration, TraitLink, TrustedItemKind,
    UninspectedConstruct,
};
use verus_cov_model::span::SourceSpan;

/// Files outside the Target_Crate that spans may name (absolute, as Verus
/// reports them for vstd and the standard library).
pub const OUTSIDE_FILES: [&str; 2] = [
    "/opt/verus/vstd/seq.rs",
    "/opt/rust/library/core/src/ops.rs",
];

/// Verus attributes on the Trust_Mapper's known list (a sample of
/// `spikes/07-source-model/known_attributes.txt`).
pub const KNOWN_ATTRIBUTES: [&str; 9] = [
    "verifier::external_body",
    "verifier::external",
    "verifier::opaque",
    "verifier::spinoff_prover",
    "verifier::rlimit",
    "verifier::when_used_as_spec",
    "verifier::assume_termination",
    "verifier::truncate",
    "verifier::loop_isolation",
];

/// Verus-looking attributes that are not on the known list.
pub const UNKNOWN_ATTRIBUTES: [&str; 3] = [
    "verifier::new_thing",
    "verifier::experimental_trust",
    "verus::mystery",
];

/// Macro names used in invocation chains, with whether each is macro_rules.
pub const MACROS: [(&str, bool); 5] = [
    ("my_assume", true),
    ("wrap", true),
    ("verus", false),
    ("calc", false),
    ("derive_thing", false),
];

/// Sizes of a generated model.
#[derive(Debug, Clone, Copy)]
pub struct SourceParams {
    /// Submodules besides `crate` (at most this many).
    pub max_submodules: usize,
    /// Functions (at least 1, at most this many).
    pub max_functions: usize,
    /// Elements per function (at most this many).
    pub max_elements_per_function: usize,
    /// Elements whose enclosing function is unknown (at most this many).
    pub max_unowned_elements: usize,
}

impl Default for SourceParams {
    fn default() -> Self {
        Self {
            max_submodules: 3,
            max_functions: 8,
            max_elements_per_function: 6,
            max_unowned_elements: 2,
        }
    }
}

// ---------------------------------------------------------------------------
// Spans
// ---------------------------------------------------------------------------

/// The random parts of a span; [`SpanSeed::build`] places it in a file.
#[derive(Debug, Clone, Copy)]
pub struct SpanSeed {
    file: Index,
    line: u32,
    col: u32,
    extra_lines: u32,
    extra_cols: u32,
}

impl SpanSeed {
    /// A well-formed span in one of `files` (start not after end).
    pub fn build(self, files: &[String]) -> SourceSpan {
        let file = &files[self.file.index(files.len())];
        let (end_line, end_col) = if self.extra_lines == 0 {
            (self.line, self.col + self.extra_cols)
        } else {
            (self.line + self.extra_lines, 1 + self.extra_cols)
        };
        SourceSpan::new(file.clone(), self.line, self.col, end_line, end_col)
            .expect("seed spans are well formed")
    }
}

pub fn span_seed() -> impl Strategy<Value = SpanSeed> {
    (any::<Index>(), 1u32..200, 1u32..80, 0u32..4, 0u32..40).prop_map(
        |(file, line, col, extra_lines, extra_cols)| SpanSeed {
            file,
            line,
            col,
            extra_lines,
            extra_cols,
        },
    )
}

/// A well-formed span in one of `files`.
pub fn source_span(files: Vec<String>) -> impl Strategy<Value = SourceSpan> {
    span_seed().prop_map(move |s| s.build(&files))
}

/// A span that is null about a quarter of the time.
pub fn optional_span(files: Vec<String>) -> impl Strategy<Value = Option<SourceSpan>> {
    prop_oneof![1 => Just(None), 3 => source_span(files).prop_map(Some)]
}

/// The random parts of a `SpanCandidates`.
#[derive(Debug, Clone)]
pub struct CandidatesSeed {
    span: Option<SpanSeed>,
    chain: Vec<(Index, Option<SpanSeed>)>,
}

impl CandidatesSeed {
    pub fn build(&self, files: &[String]) -> SpanCandidates {
        SpanCandidates {
            span: self.span.map(|s| s.build(files)),
            invocation_chain: self
                .chain
                .iter()
                .map(|(m, s)| {
                    let (name, rules) = MACROS[m.index(MACROS.len())];
                    MacroInvocation {
                        macro_name: name.to_owned(),
                        is_macro_rules: rules,
                        span: s.map(|s| s.build(files)),
                    }
                })
                .collect(),
        }
    }
}

/// Span candidates: no span, a direct span, or a macro expansion chain of up
/// to three invocations, each with or without a span.
pub fn candidates_seed() -> impl Strategy<Value = CandidatesSeed> {
    (
        prop::option::weighted(0.8, span_seed()),
        prop_oneof![
            2 => Just(vec![]),
            1 => prop::collection::vec((any::<Index>(), prop::option::weighted(0.8, span_seed())), 1..=3),
        ],
    )
        .prop_map(|(span, chain)| CandidatesSeed { span, chain })
}

// ---------------------------------------------------------------------------
// Seeds
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct AttrSeed {
    known: bool,
    name: Index,
    old_form: bool,
    origin: AttributeOrigin,
    span: Option<SpanSeed>,
}

fn attr_seed() -> impl Strategy<Value = AttrSeed> {
    (
        prop::bool::weighted(0.8),
        any::<Index>(),
        any::<bool>(),
        prop::sample::select(vec![
            AttributeOrigin::Function,
            AttributeOrigin::Function,
            AttributeOrigin::Module,
            AttributeOrigin::Impl,
            AttributeOrigin::Trait,
            AttributeOrigin::Statement,
        ]),
        prop::option::weighted(0.8, span_seed()),
    )
        .prop_map(|(known, name, old_form, origin, span)| AttrSeed {
            known,
            name,
            old_form,
            origin,
            span,
        })
}

#[derive(Debug, Clone)]
struct AssumeSeed {
    kind: AssumeKind,
    source: SiteSource,
    element: Option<Index>,
    span: CandidatesSeed,
}

fn assume_seed() -> impl Strategy<Value = AssumeSeed> {
    (
        prop::sample::select(vec![AssumeKind::Assume, AssumeKind::Admit]),
        prop::sample::select(vec![SiteSource::Syntax, SiteSource::FrontEnd]),
        prop::option::weighted(0.7, any::<Index>()),
        candidates_seed(),
    )
        .prop_map(|(kind, source, element, span)| AssumeSeed {
            kind,
            source,
            element,
            span,
        })
}

#[derive(Debug, Clone)]
struct FnSeed {
    module: Index,
    mode: FunctionMode,
    form: DeclarationForm,
    in_verus_macro: bool,
    attrs: Vec<AttrSeed>,
    has_body: bool,
    body_span: Option<SpanSeed>,
    span: CandidatesSeed,
    parent: Option<Index>,
    trait_decl: bool,
    /// 0: declared in the crate, 1: outside it, 2: not located.
    implements: Option<(u8, Index)>,
    returns: bool,
    default_ensures: bool,
    elements: Vec<((ElementKind, bool), CandidatesSeed)>,
    assumes: Vec<AssumeSeed>,
    uninspected: Vec<(bool, Option<SpanSeed>)>,
}

/// An element kind, and for a requires, ensures or decreases clause whether
/// it belongs to a construct in the body (a loop, a closure, an assert-by
/// proof). Such a clause in a function without a body is built as the
/// function's own.
fn element_kind() -> impl Strategy<Value = (ElementKind, bool)> {
    prop::sample::select(vec![
        (ElementKind::ExecStatement, false),
        (ElementKind::ExecStatement, false),
        (ElementKind::ProofStatement, false),
        (ElementKind::RequiresClause, false),
        (ElementKind::RequiresClause, true),
        (ElementKind::EnsuresClause, false),
        (ElementKind::EnsuresClause, true),
        (ElementKind::LoopInvariantClause, false),
        (ElementKind::DecreasesClause, false),
        (ElementKind::DecreasesClause, true),
    ])
}

fn fn_seed(max_elements: usize) -> impl Strategy<Value = FnSeed> {
    let shape = (
        any::<Index>(),
        prop::sample::select(vec![
            FunctionMode::Spec,
            FunctionMode::Proof,
            FunctionMode::Exec,
        ]),
        prop::sample::select(vec![
            DeclarationForm::FnItem,
            DeclarationForm::FnItem,
            DeclarationForm::FnItem,
            DeclarationForm::AxiomFn,
            DeclarationForm::AssumeSpecification,
            DeclarationForm::ExternalFnSpecification,
            DeclarationForm::ExternalTraitSpecificationMethod,
        ]),
        prop::bool::weighted(0.85),
        prop::collection::vec(attr_seed(), 0..3),
        prop::bool::weighted(0.85),
        prop::option::weighted(0.8, span_seed()),
        candidates_seed(),
    );
    let links = (
        prop::option::weighted(0.2, any::<Index>()),
        prop::bool::weighted(0.15),
        prop::option::weighted(0.3, (0u8..3, any::<Index>())),
        prop::bool::weighted(0.1),
        prop::bool::weighted(0.1),
    );
    let body = (
        prop::collection::vec((element_kind(), candidates_seed()), 0..=max_elements),
        prop::collection::vec(assume_seed(), 0..3),
        prop::collection::vec(
            (any::<bool>(), prop::option::weighted(0.8, span_seed())),
            0..2,
        ),
    );
    (shape, links, body).prop_map(
        |(
            (module, mode, form, in_verus_macro, attrs, has_body, body_span, span),
            (parent, trait_decl, implements, returns, default_ensures),
            (elements, assumes, uninspected),
        )| FnSeed {
            module,
            mode,
            form,
            in_verus_macro,
            attrs,
            has_body,
            body_span,
            span,
            parent,
            trait_decl,
            implements,
            returns,
            default_ensures,
            elements,
            assumes,
            uninspected,
        },
    )
}

#[derive(Debug, Clone)]
struct ModelSeed {
    submodules: Vec<Option<Index>>,
    functions: Vec<FnSeed>,
    unowned: Vec<((ElementKind, bool), CandidatesSeed)>,
    items: Vec<(TrustedItemKind, Index, CandidatesSeed)>,
}

// ---------------------------------------------------------------------------
// The strategy
// ---------------------------------------------------------------------------

/// Consistent `SourceModel` values of the given sizes.
pub fn source_model(params: SourceParams) -> impl Strategy<Value = SourceModel> {
    (
        // Each submodule optionally nests under an earlier one.
        prop::collection::vec(
            prop::option::weighted(0.3, any::<Index>()),
            0..=params.max_submodules,
        ),
        prop::collection::vec(
            fn_seed(params.max_elements_per_function),
            1..=params.max_functions.max(1),
        ),
        prop::collection::vec(
            (element_kind(), candidates_seed()),
            0..=params.max_unowned_elements,
        ),
        prop::collection::vec(
            (
                prop::sample::select(vec![
                    TrustedItemKind::Constant,
                    TrustedItemKind::Datatype,
                    TrustedItemKind::TypeSpecification,
                ]),
                any::<Index>(),
                candidates_seed(),
            ),
            0..3,
        ),
    )
        .prop_map(|(submodules, functions, unowned, items)| {
            build(ModelSeed {
                submodules,
                functions,
                unowned,
                items,
            })
        })
}

/// A model with the default sizes.
pub fn any_source_model() -> impl Strategy<Value = SourceModel> {
    source_model(SourceParams::default())
}

fn build(seed: ModelSeed) -> SourceModel {
    // Modules and their files.
    let mut modules = vec![SourceModule {
        path: "crate".into(),
        file: Some("src/lib.rs".into()),
    }];
    for (i, parent) in seed.submodules.iter().enumerate() {
        let parent_path = match parent {
            Some(p) => modules[p.index(modules.len())].path.clone(),
            None => "crate".into(),
        };
        let name = format!("m{i}");
        // Every other submodule is inline in its parent's file.
        let file = (i % 2 == 0).then(|| format!("src/{name}.rs"));
        modules.push(SourceModule {
            path: format!("{parent_path}::{name}"),
            file,
        });
    }
    let source_files: BTreeSet<String> = modules.iter().filter_map(|m| m.file.clone()).collect();
    let mut span_files: Vec<String> = source_files.iter().cloned().collect();
    span_files.extend(OUTSIDE_FILES.iter().map(|s| s.to_string()));

    let mut functions: Vec<SourceFunction> = Vec::new();
    let mut elements: Vec<SourceModelElement> = Vec::new();
    let mut next_element = 0usize;
    let mut new_element = |kind, in_body, function: Option<FunctionId>, span: SpanCandidates| {
        let id = ElementId::new(format!("e{next_element}"));
        next_element += 1;
        elements.push(SourceModelElement {
            id: id.clone(),
            kind,
            function,
            span,
            in_body,
        });
        id
    };

    for (i, f) in seed.functions.iter().enumerate() {
        let id = FunctionId::new(format!("f{i}"));
        // A nested function item lives in its parent's module.
        let parent = (i > 0).then_some(f.parent).flatten().map(|p| p.index(i));
        let module_path = match parent {
            Some(p) => functions[p].module_path.clone(),
            None => modules[f.module.index(modules.len())].path.clone(),
        };
        let attributes = f
            .attrs
            .iter()
            .map(|a| {
                let path = if a.known {
                    KNOWN_ATTRIBUTES[a.name.index(KNOWN_ATTRIBUTES.len())]
                } else {
                    UNKNOWN_ATTRIBUTES[a.name.index(UNKNOWN_ATTRIBUTES.len())]
                };
                let text = match (a.old_form, path.strip_prefix("verifier::")) {
                    (true, Some(name)) => format!("#[verifier({name})]"),
                    _ => format!("#[{path}]"),
                };
                SourceAttribute {
                    path: path.to_owned(),
                    text,
                    origin: a.origin,
                    span: a.span.map(|s| s.build(&span_files)),
                }
            })
            .collect();
        let implements = f.implements.map(|(where_, pick)| {
            let declarations: Vec<&SourceFunction> = functions
                .iter()
                .filter(|g| g.is_trait_method_declaration)
                .collect();
            let declaration = match where_ {
                0 if !declarations.is_empty() => TraitDeclaration::InTargetCrate {
                    function: declarations[pick.index(declarations.len())].id.clone(),
                },
                0 | 1 => TraitDeclaration::OutsideTargetCrate,
                _ => TraitDeclaration::Unknown,
            };
            let trait_path = match &declaration {
                TraitDeclaration::InTargetCrate { .. } => "crate::Tr",
                TraitDeclaration::OutsideTargetCrate => "vstd::view::View",
                TraitDeclaration::Unknown => "other_crate::Tr",
            };
            TraitLink {
                trait_path: trait_path.to_owned(),
                method: format!("m{i}"),
                declaration,
            }
        });
        let own_ensures = f
            .elements
            .iter()
            .filter(|((kind, in_body), _)| {
                *kind == ElementKind::EnsuresClause && !(*in_body && f.has_body)
            })
            .count();
        let own: Vec<(ElementId, ElementKind)> = f
            .elements
            .iter()
            .map(|((kind, in_body), span)| {
                let in_body = *in_body && f.has_body;
                (
                    new_element(*kind, in_body, Some(id.clone()), span.build(&span_files)),
                    *kind,
                )
            })
            .collect();
        let statements: Vec<&ElementId> = own
            .iter()
            .filter(|(_, k)| !k.is_clause())
            .map(|(e, _)| e)
            .collect();
        let assume_sites = f
            .assumes
            .iter()
            .map(|a| AssumeSite {
                kind: a.kind,
                element: a
                    .element
                    .filter(|_| !statements.is_empty())
                    .map(|ix| statements[ix.index(statements.len())].clone()),
                source: a.source,
                span: a.span.build(&span_files),
            })
            .collect();
        let uninspected = f
            .uninspected
            .iter()
            .enumerate()
            .map(|(k, (covered, span))| UninspectedConstruct {
                description: format!("macro invocation opaque_{k}!"),
                span: span.map(|s| s.build(&span_files)),
                covered_by_front_end: *covered,
            })
            .collect();
        functions.push(SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: id.clone(),
            rust_path: format!("{module_path}::f{i}"),
            module_path,
            mode: f.mode,
            form: f.form,
            in_verus_macro: f.in_verus_macro,
            attributes,
            has_body: f.has_body,
            body_span: f
                .body_span
                .filter(|_| f.has_body)
                .map(|s| s.build(&span_files)),
            span: f.span.build(&span_files),
            parent_function: parent.map(|p| functions[p].id.clone()),
            is_trait_method_declaration: f.trait_decl,
            implements,
            has_returns_clause: f.returns,
            // Some of the declaration's own ensures clauses, or all of one.
            default_ensures_clauses: if f.default_ensures {
                own_ensures.div_ceil(2)
            } else {
                0
            },
            elements: own.into_iter().map(|(e, _)| e).collect(),
            assume_sites,
            uninspected,
        });
    }
    for ((kind, in_body), span) in &seed.unowned {
        new_element(*kind, *in_body, None, span.build(&span_files));
    }
    let trusted_items = seed
        .items
        .iter()
        .enumerate()
        .map(|(k, (kind, module, span))| {
            let module_path = modules[module.index(modules.len())].path.clone();
            SourceTrustedItem {
                rust_path: format!("{module_path}::Item{k}"),
                kind: *kind,
                module_path,
                span: span.build(&span_files),
            }
        })
        .collect();

    let mut model = SourceModel {
        source_files,
        modules,
        functions,
        elements,
        trusted_items,
    };
    model.normalize();
    model
}

// ---------------------------------------------------------------------------
// Invariants
// ---------------------------------------------------------------------------

/// The invariants of a generated model, or the first one that fails:
///
/// - modules, functions, elements and Trusted_Items are sorted by key and
///   their keys are unique (`normalize` holds);
/// - every function's module exists, and every module file is a Source_File;
/// - each element is listed by at most one function, exactly the one its
///   `function` field names, and elements with no function are listed by
///   none;
/// - parent functions exist, live in the same module, and nest without
///   cycles;
/// - an in-crate trait declaration names a trait method declaration;
/// - assume sites name only statement elements of their own function;
/// - a body span exists only for a function with a body;
/// - the default_ensures clauses are among the function's own ensures
///   clauses.
/// - only a requires, ensures or decreases clause is marked as in the body,
///   and never one of a function without a body.
pub fn source_model_is_consistent(m: &SourceModel) -> Result<(), String> {
    fn sorted_unique<T, K: Ord>(
        items: &[T],
        key: impl Fn(&T) -> K,
        what: &str,
    ) -> Result<(), String> {
        if items.windows(2).all(|w| key(&w[0]) < key(&w[1])) {
            Ok(())
        } else {
            Err(format!("{what} not sorted by a unique key"))
        }
    }
    sorted_unique(&m.modules, |x| x.path.clone(), "modules")?;
    sorted_unique(&m.functions, |x| x.id.clone(), "functions")?;
    sorted_unique(&m.elements, |x| x.id.clone(), "elements")?;
    sorted_unique(&m.trusted_items, |x| x.rust_path.clone(), "trusted items")?;
    let module_paths: BTreeSet<&str> = m.modules.iter().map(|x| x.path.as_str()).collect();
    for module in &m.modules {
        if let Some(f) = &module.file
            && !m.source_files.contains(f)
        {
            return Err(format!("module file {f} is not a Source_File"));
        }
    }
    let mut listed = BTreeSet::new();
    for f in &m.functions {
        if !module_paths.contains(f.module_path.as_str()) {
            return Err(format!("{:?}: unknown module {}", f.id, f.module_path));
        }
        for e in &f.elements {
            let el = m.element(e).ok_or_else(|| format!("{e:?} missing"))?;
            if el.function.as_ref() != Some(&f.id) {
                return Err(format!(
                    "{e:?} listed by {:?} but owned by {:?}",
                    f.id, el.function
                ));
            }
            if !listed.insert(e.clone()) {
                return Err(format!("{e:?} listed twice"));
            }
        }
        if let Some(p) = &f.parent_function {
            let parent = m
                .function(p)
                .ok_or_else(|| format!("parent {p:?} missing"))?;
            if parent.module_path != f.module_path {
                return Err(format!("{:?} nested in another module's function", f.id));
            }
            // Walk up: a cycle would revisit f.
            let mut seen = BTreeSet::from([f.id.clone()]);
            let mut cur = Some(p.clone());
            while let Some(c) = cur {
                if !seen.insert(c.clone()) {
                    return Err(format!("parent cycle through {:?}", f.id));
                }
                cur = m.function(&c).and_then(|g| g.parent_function.clone());
            }
        }
        if let Some(TraitLink {
            declaration: TraitDeclaration::InTargetCrate { function },
            ..
        }) = &f.implements
        {
            let d = m.function(function).ok_or("trait declaration missing")?;
            if !d.is_trait_method_declaration {
                return Err(format!("{function:?} is not a trait method declaration"));
            }
        }
        for a in &f.assume_sites {
            if let Some(e) = &a.element {
                if !f.elements.contains(e) {
                    return Err(format!("assume site element {e:?} not in {:?}", f.id));
                }
                if m.element(e).is_some_and(|el| el.kind.is_clause()) {
                    return Err(format!("assume site element {e:?} is a clause"));
                }
            }
        }
        if f.body_span.is_some() && !f.has_body {
            return Err(format!("{:?} has a body span but no body", f.id));
        }
        let own_ensures = f
            .elements
            .iter()
            .filter_map(|e| m.element(e))
            .filter(|e| e.kind == ElementKind::EnsuresClause && !e.in_body)
            .count();
        if f.default_ensures_clauses > own_ensures {
            return Err(format!(
                "{:?} has more default_ensures clauses than ensures clauses",
                f.id
            ));
        }
    }
    for e in &m.elements {
        if e.function.is_some() != listed.contains(&e.id) {
            return Err(format!("{:?} ownership and listing disagree", e.id));
        }
        if e.in_body
            && !matches!(
                e.kind,
                ElementKind::RequiresClause
                    | ElementKind::EnsuresClause
                    | ElementKind::DecreasesClause
            )
        {
            return Err(format!("{:?} is marked in the body but cannot be", e.id));
        }
        if e.in_body
            && let Some(f) = e.function.as_ref().and_then(|f| m.function(f))
            && !f.has_body
        {
            return Err(format!(
                "{:?} is in the body of {:?}, which has no body",
                e.id, f.id
            ));
        }
    }
    for item in &m.trusted_items {
        if !module_paths.contains(item.module_path.as_str()) {
            return Err(format!("{}: unknown module", item.rust_path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(200))]

        #[test]
        fn generated_models_are_consistent(m in any_source_model()) {
            prop_assert_eq!(source_model_is_consistent(&m), Ok(()));
            let json = serde_json::to_string(&m).unwrap();
            prop_assert_eq!(serde_json::from_str::<SourceModel>(&json).unwrap(), m);
        }
    }

    /// Over many draws the generator reaches the cases the trust and span
    /// property tests depend on.
    #[test]
    fn generator_covers_the_interesting_cases() {
        let mut runner = TestRunner::deterministic();
        let strategy = any_source_model();
        let mut seen = BTreeSet::new();
        for _ in 0..300 {
            let m = strategy.new_tree(&mut runner).unwrap().current();
            for f in &m.functions {
                for a in &f.attributes {
                    seen.insert(if KNOWN_ATTRIBUTES.contains(&a.path.as_str()) {
                        "known attribute"
                    } else {
                        "unknown attribute"
                    });
                    if a.origin != AttributeOrigin::Function {
                        seen.insert("inherited or statement attribute");
                    }
                }
                for a in &f.assume_sites {
                    seen.insert(match (a.kind, a.source) {
                        (AssumeKind::Assume, SiteSource::Syntax) => "assume by syntax",
                        (AssumeKind::Admit, SiteSource::FrontEnd) => "admit by front end",
                        _ => "other assume site",
                    });
                }
                if !f.uninspected.is_empty() {
                    seen.insert("uninspected construct");
                }
                if f.parent_function.is_some() {
                    seen.insert("nested function");
                }
                match f.implements.as_ref().map(|l| &l.declaration) {
                    Some(TraitDeclaration::InTargetCrate { .. }) => seen.insert("trait in crate"),
                    Some(TraitDeclaration::OutsideTargetCrate) => seen.insert("trait outside"),
                    Some(TraitDeclaration::Unknown) => seen.insert("trait not located"),
                    None => false,
                };
                seen.insert(match f.mode {
                    FunctionMode::Spec => "spec",
                    FunctionMode::Proof => "proof",
                    FunctionMode::Exec => "exec",
                });
            }
            for e in &m.elements {
                if e.function.is_none() {
                    seen.insert("unowned element");
                }
                if e.span.span.is_none() {
                    seen.insert("null span");
                }
                if e.span.invocation_chain.iter().any(|i| i.is_macro_rules) {
                    seen.insert("macro_rules chain");
                }
                if e.span.invocation_chain.iter().any(|i| !i.is_macro_rules) {
                    seen.insert("other macro chain");
                }
                if e.span
                    .span
                    .as_ref()
                    .is_some_and(|s| s.file().starts_with('/'))
                {
                    seen.insert("span outside the crate");
                }
                if e.kind == ElementKind::DecreasesClause {
                    seen.insert(if e.in_body {
                        "loop decreases clause"
                    } else {
                        "function decreases clause"
                    });
                }
                if e.in_body && e.kind != ElementKind::DecreasesClause {
                    seen.insert("closure or assert-by clause");
                }
            }
            if m.modules.iter().any(|x| x.path.matches("::").count() >= 2) {
                seen.insert("nested module");
            }
        }
        for case in [
            "known attribute",
            "unknown attribute",
            "inherited or statement attribute",
            "assume by syntax",
            "admit by front end",
            "uninspected construct",
            "nested function",
            "trait in crate",
            "trait outside",
            "trait not located",
            "spec",
            "proof",
            "exec",
            "unowned element",
            "null span",
            "macro_rules chain",
            "other macro chain",
            "span outside the crate",
            "function decreases clause",
            "loop decreases clause",
            "closure or assert-by clause",
            "nested module",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
    }
}
