//! SourceModel extraction on the fixture crate `tests/data/source_model`
//! (task 22.4), which verifies with the pinned Verus. The last test runs
//! that Verus for the dep-info when `VERUS` names it, and is skipped
//! otherwise.

use std::path::{Path, PathBuf};
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    AssumeKind, DeclarationForm, ElementKind, FunctionMode, SourceFunction, SourceModel,
    SourceModelElement, TraitDeclaration, TrustedItemKind,
};
use verus_cov_testkit::gen_source::source_model_is_consistent;
use verus_cov_verus::source_model::{
    ExtractConfig, Extraction, FsReader, extract, normalize_path, parse_dep_info,
};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/source_model")
}

fn run() -> Extraction {
    extract(&ExtractConfig::new(fixture().join("src/lib.rs")), &FsReader)
}

fn function<'m>(m: &'m SourceModel, id: &str) -> &'m SourceFunction {
    m.function(&FunctionId::new(id))
        .unwrap_or_else(|| panic!("no function {id}"))
}

fn elements<'m>(m: &'m SourceModel, f: &SourceFunction) -> Vec<&'m SourceModelElement> {
    f.elements.iter().map(|e| m.element(e).unwrap()).collect()
}

fn kinds(m: &SourceModel, id: &str) -> Vec<ElementKind> {
    elements(m, function(m, id))
        .iter()
        .map(|e| e.kind)
        .collect()
}

fn line(e: &SourceModelElement) -> u32 {
    e.span.span.as_ref().unwrap().start_line()
}

#[test]
fn every_function_is_found_with_no_notes() {
    let x = run();
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    source_model_is_consistent(&x.model).unwrap();
    let ids: Vec<&str> = x.model.functions.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "crate::<Square as Clone>::clone",
            "crate::<Square as Shape>::area",
            "crate::Shape::area",
            "crate::a::in_a",
            "crate::assume_specification[plain]",
            "crate::b::inner::deep",
            "crate::count",
            "crate::expanded",
            "crate::helper",
            "crate::included",
            "crate::lemma_admit",
            "crate::plain",
            "crate::triangle",
            "crate::trusted",
            "crate::with_nested",
            "crate::with_nested::inner",
        ]
    );
    let modules: Vec<(&str, bool)> = x
        .model
        .modules
        .iter()
        .map(|m| (m.path.as_str(), m.file.is_some()))
        .collect();
    assert_eq!(
        modules,
        [
            ("crate", true),
            ("crate::a", true),
            ("crate::b", true),
            ("crate::b::inner", false),
        ]
    );
    let files: Vec<&str> = x
        .model
        .source_files
        .iter()
        .map(|f| f.rsplit("source_model/").next().unwrap())
        .collect();
    assert_eq!(
        files,
        ["src/a.rs", "src/b/mod.rs", "src/inc.rs", "src/lib.rs"]
    );
}

#[test]
fn clauses_statements_and_both_decreases_clauses() {
    let x = run();
    let m = &x.model;
    use ElementKind::*;
    assert_eq!(
        kinds(m, "crate::count"),
        [
            RequiresClause,
            RequiresClause,
            EnsuresClause,
            ExecStatement,       // let mut i
            ExecStatement,       // the while loop, which owns its condition
            LoopInvariantClause, // i <= n
            LoopInvariantClause, // n < 100
            DecreasesClause,     // the loop's
            ExecStatement,       // i = i + 1
            ProofStatement,      // assume(i == n), inside the proof block
            ExecStatement,       // the tail i
        ]
    );
    let count = elements(m, function(m, "crate::count"));
    assert!(count[7].in_body);
    assert_eq!(line(count[7]), 47);
    let triangle = elements(m, function(m, "crate::triangle"));
    assert_eq!(triangle[0].kind, DecreasesClause);
    assert!(!triangle[0].in_body, "the function's own decreases clause");
    assert!(triangle[1..].iter().all(|e| e.kind == ProofStatement));
    assert!(
        m.elements
            .iter()
            .all(|e| !e.in_body
                || matches!(e.kind, RequiresClause | EnsuresClause | DecreasesClause))
    );
}

#[test]
fn assume_and_admit_sites_name_their_statements() {
    let x = run();
    let m = &x.model;
    let count = function(m, "crate::count");
    assert_eq!(count.assume_sites.len(), 1);
    assert_eq!(count.assume_sites[0].kind, AssumeKind::Assume);
    assert_eq!(
        count.assume_sites[0].element,
        Some(ElementId::new("crate::count@0009.proof"))
    );
    let admit = function(m, "crate::lemma_admit");
    assert_eq!(admit.mode, FunctionMode::Proof);
    assert_eq!(admit.assume_sites[0].kind, AssumeKind::Admit);
    let with = function(m, "crate::with_nested");
    assert!(with.assume_sites.is_empty());
    assert!(m.functions.iter().all(|f| f.uninspected.is_empty()));
}

#[test]
fn macro_rules_elements_carry_the_definition_span_and_the_invocation() {
    let x = run();
    let m = &x.model;
    let expanded = function(m, "crate::expanded");
    let els = elements(m, expanded);
    // `bump!()` at line 80 expands to the two statements written at lines
    // 9 and 10 of its definition; the invocation is not an element.
    assert_eq!(els.len(), 6);
    for e in &els[3..5] {
        let chain = &e.span.invocation_chain;
        assert_eq!(chain[0].macro_name, "bump");
        assert!(chain[0].is_macro_rules);
        assert_eq!(chain[0].span.as_ref().unwrap().start_line(), 80);
        assert_eq!(chain[1].macro_name, "verus");
        assert!(!chain[1].is_macro_rules);
    }
    assert_eq!((line(els[3]), line(els[4])), (9, 10));
    let site = &expanded.assume_sites[0];
    assert_eq!(site.element.as_ref(), Some(&els[4].id));
    assert_eq!(site.span.invocation_chain[0].macro_name, "bump");

    // An item macro: `make_helper!()` produces a verus! block with a function.
    let helper = function(m, "crate::helper");
    let chain = &helper.span.invocation_chain;
    assert_eq!(chain[0].macro_name, "verus");
    assert_eq!(chain[1].macro_name, "make_helper");
    assert!(chain[1].is_macro_rules);
    assert_eq!(chain[1].span.as_ref().unwrap().start_line(), 121);
    assert_eq!(helper.span.span.as_ref().unwrap().start_line(), 18);
}

#[test]
fn nested_functions_traits_and_trusted_declarations() {
    let x = run();
    let m = &x.model;
    let inner = function(m, "crate::with_nested::inner");
    assert_eq!(
        inner.parent_function,
        Some(FunctionId::new("crate::with_nested"))
    );
    let decl = function(m, "crate::Shape::area");
    assert!(decl.is_trait_method_declaration);
    assert!(!decl.has_body);
    let area = function(m, "crate::<Square as Shape>::area");
    assert_eq!(
        area.implements.as_ref().unwrap().declaration,
        TraitDeclaration::InTargetCrate {
            function: FunctionId::new("crate::Shape::area")
        }
    );
    let clone = function(m, "crate::<Square as Clone>::clone");
    assert_eq!(
        clone.implements.as_ref().unwrap().declaration,
        TraitDeclaration::OutsideTargetCrate
    );
    let trusted = function(m, "crate::trusted");
    assert!(
        trusted
            .attributes
            .iter()
            .any(|a| a.path == "verifier::external_body" && a.text == "#[verifier::external_body]")
    );
    let spec = function(m, "crate::assume_specification[plain]");
    assert_eq!(spec.form, DeclarationForm::AssumeSpecification);
    assert!(!spec.has_body);
    let plain = function(m, "crate::plain");
    assert!(!plain.in_verus_macro);
    assert!(function(m, "crate::count").in_verus_macro);
    assert!(!function(m, "crate::included").in_verus_macro);
    assert_eq!(m.trusted_items.len(), 1);
    assert_eq!(m.trusted_items[0].rust_path, "crate::Opaque");
    assert_eq!(m.trusted_items[0].kind, TrustedItemKind::Datatype);
}

#[test]
fn identifiers_and_order_are_deterministic() {
    assert_eq!(run(), run());
}

/// Runs the pinned Verus on the fixture for its dep-info, when `VERUS`
/// names it: the fixture verifies, and the dep-info's Source_Files are the
/// files the walk read.
#[test]
fn dep_info_from_verus_matches_the_walk() {
    let Some(verus) = std::env::var_os("VERUS").map(PathBuf::from) else {
        eprintln!("skipped: VERUS is not set");
        return;
    };
    if !verus.exists() {
        eprintln!("skipped: {} does not exist", verus.display());
        return;
    }
    let out = std::env::temp_dir().join(format!("verus-cov-dep-info-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let status = std::process::Command::new(&verus)
        .current_dir(fixture())
        .args([
            "src/lib.rs",
            "--crate-type=lib",
            "--emit=dep-info",
            "--out-dir",
        ])
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let text = std::fs::read_to_string(out.join("lib.d")).unwrap();
    std::fs::remove_dir_all(&out).ok();
    let files = parse_dep_info(&text, &fixture());
    let walked = run().model.source_files;
    let listed: std::collections::BTreeSet<String> = files
        .iter()
        .map(|f| {
            normalize_path(f, Path::new("/"))
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(listed, walked);
    let mut config = ExtractConfig::new(fixture().join("src/lib.rs"));
    config.dep_info_files = Some(files);
    let x = extract(&config, &FsReader);
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    assert_eq!(x.model.source_files, walked);
}
