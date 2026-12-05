//! Unit tests on small sources held in memory. Each Verus source here
//! verifies with the pinned Verus, except those that say otherwise.

use super::*;
use std::collections::BTreeMap;
use verus_cov_model::ids::FunctionId;
use verus_cov_model::source::{
    AssumeKind, AttributeOrigin, DeclarationForm, ElementKind, FunctionMode, SourceFunction,
    TraitDeclaration, TrustedItemKind,
};

/// A crate whose files are held in memory, rooted at `/c/src/lib.rs`.
struct Mem(BTreeMap<PathBuf, String>);

impl SourceReader for Mem {
    fn read(&self, path: &Path) -> Option<String> {
        self.0.get(path).cloned()
    }
}

fn mem(files: &[(&str, &str)]) -> Mem {
    Mem(files
        .iter()
        .map(|(p, t)| (PathBuf::from(format!("/c/{p}")), (*t).to_owned()))
        .collect())
}

fn extract_with(files: &[(&str, &str)], cfgs: &[&str]) -> Extraction {
    let mut config = ExtractConfig::new("/c/src/lib.rs");
    config.cfgs = cfgs.iter().map(|c| c.to_string()).collect();
    extract(&config, &mem(files))
}

fn lib(text: &str) -> Extraction {
    extract_with(&[("src/lib.rs", text)], &[])
}

fn verus(body: &str) -> Extraction {
    lib(&format!("use vstd::prelude::*;\nverus! {{\n{body}\n}}\n"))
}

fn f<'m>(x: &'m Extraction, id: &str) -> &'m SourceFunction {
    x.model
        .function(&FunctionId::new(id))
        .unwrap_or_else(|| panic!("no {id} in {:?}", ids(x)))
}

fn ids(x: &Extraction) -> Vec<&str> {
    x.model.functions.iter().map(|f| f.id.as_str()).collect()
}

/// The kinds of a function's elements with the first line of each.
fn shape(x: &Extraction, id: &str) -> Vec<(ElementKind, u32)> {
    f(x, id)
        .elements
        .iter()
        .map(|e| {
            let el = x.model.element(e).unwrap();
            (el.kind, el.span.span.as_ref().unwrap().start_line())
        })
        .collect()
}

use ElementKind::{
    DecreasesClause as Dec, EnsuresClause as Ens, ExecStatement as Exec,
    LoopInvariantClause as Inv, ProofStatement as Proof, RequiresClause as Req,
};

#[test]
fn statements_follow_the_source_element_rules() {
    // Line numbers: the body starts on line 3.
    let x = verus(
        "fn f(a: u8) -> (r: u8)
    requires a < 10, a > 1 && a < 9,
    ensures r == a,
{
    let b = a;
    {
        let c = b;
    }
    if b > 3 {
        let d = b;
    } else {
        let e = b;
    }
    match b {
        0 => { let g = b; }
        _ => {}
    }
    let h = { let i = b; i };
    b
}",
    );
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    assert_eq!(
        shape(&x, "crate::f"),
        [
            (Req, 4), // a < 10
            (Req, 4), // a > 1 && a < 9 is one clause
            (Ens, 5),
            (Exec, 7),  // let b
            (Exec, 9),  // let c: a bare block is not an element
            (Exec, 11), // the if, owning its condition
            (Exec, 12), // let d
            (Exec, 14), // let e
            (Exec, 16), // the match
            (Exec, 17), // let g
            (Exec, 20), // let h
            (Exec, 20), // let i, in the block of the initializer
            (Exec, 20), // i, that block's tail
            (Exec, 21), // the tail b
        ]
    );
}

#[test]
fn ghost_code_is_proof_statements() {
    let x = verus(
        "fn f(a: u8) {
    let ghost g = a;
    let tracked t = 1int;
    proof {
        let p = 1int;
        assert(p == 1);
    }
    assert(a == a) by {
        let q = 1int;
    }
    assert(a == a);
    let z = a;
}
proof fn lemma() {
    let w = 1int;
}
spec fn s(x: int) -> int { x + 1 }",
    );
    assert_eq!(
        shape(&x, "crate::f"),
        [
            (Proof, 4), // let ghost
            (Proof, 5), // let tracked
            (Proof, 7), // inside the proof block
            (Proof, 8),
            (Proof, 10), // assert .. by is a proof statement
            (Proof, 11), // and so is what its by block holds
            (Proof, 13),
            (Exec, 14),
        ]
    );
    assert_eq!(shape(&x, "crate::lemma"), [(Proof, 17)]);
    assert_eq!(f(&x, "crate::s").mode, FunctionMode::Spec);
    assert_eq!(shape(&x, "crate::s"), [(Proof, 19)]);
}

#[test]
fn a_const_with_a_value_is_a_function() {
    let x = lib("use vstd::prelude::*;
pub const OUTSIDE: u64 = 1u64 << 3;
verus! {
pub const MASK: u64 = (1u64 << 29) | (1u64 << 22);
pub const BLOCK: u64
    ensures BLOCK > 0,
{
    let a = 1u64;
    a
}
#[verifier::external_body]
pub const TRUSTED: u64 = 7;
}
");
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    // Only the consts inside verus! that Verus checks.
    assert!(
        !ids(&x).contains(&"crate::OUTSIDE") && !ids(&x).contains(&"crate::TRUSTED"),
        "{:?}",
        ids(&x)
    );
    assert_eq!(f(&x, "crate::MASK").form, DeclarationForm::ConstItem);
    // The value is the const's definition: only ensures clauses are elements.
    assert!(shape(&x, "crate::MASK").is_empty());
    assert_eq!(shape(&x, "crate::BLOCK"), [(Ens, 6)]);
}

#[test]
fn an_associated_const_with_a_value_is_a_function() {
    let x = lib("use vstd::prelude::*;
verus! {
pub struct Flags;
impl Flags {
    pub const MASK: u64 = (1u64 << 29) | (1u64 << 22);
    #[cfg(feature = \"off\")]
    pub const OFF: u64 = 1;
    #[verifier::external_body]
    pub const TRUSTED: u64 = 7;
}
pub trait Width { const BITS: u32; }
impl Width for Flags {
    const BITS: u32 = 8u32 * 4;
}
}
");
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    assert!(
        !ids(&x).contains(&"crate::Flags::OFF") && !ids(&x).contains(&"crate::Flags::TRUSTED"),
        "{:?}",
        ids(&x)
    );
    assert_eq!(f(&x, "crate::Flags::MASK").form, DeclarationForm::ConstItem);
    assert!(shape(&x, "crate::Flags::MASK").is_empty());
    assert_eq!(
        f(&x, "crate::<Flags as Width>::BITS").form,
        DeclarationForm::ConstItem
    );
}

/// The `when` condition of a decreases clause is a requires clause: Verus
/// makes it one, and assumes it in the termination check.
#[test]
fn a_when_condition_is_a_requires_clause() {
    let x = verus(
        "spec fn f(n: nat) -> nat
    decreases n,
    when n < 100
{
    if n > 0 { f((n - 1) as nat) } else { 0 }
}",
    );
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    assert_eq!(shape(&x, "crate::f")[..2], [(Dec, 4), (Req, 5)]);
}

#[test]
fn broadcast_use_in_a_body_is_a_proof_statement() {
    let x = verus(
        "proof fn lemma(s: Set<int>) {
    broadcast use vstd::set_lib::group_set_properties;
    #[cfg(feature = \"off\")]
    broadcast use Set::lemma_map_contains;
    assert(s.len() >= 0);
}",
    );
    assert!(x.notes.is_empty(), "{:?}", x.notes);
    // The disabled one is not an element.
    assert_eq!(shape(&x, "crate::lemma"), [(Proof, 4), (Proof, 7)]);
}

#[test]
fn loops_own_their_clauses_and_mark_their_decreases() {
    let x = verus(
        "fn f(n: u32)
    requires n < 10,
{
    let mut i = 0;
    while i < n
        invariant i <= n,
        decreases n - i,
    {
        i = i + 1;
    }
    let mut j: u32 = 0;
    loop
        invariant_except_break j <= n,
        ensures j == n,
        decreases n - j,
    {
        if j == n { break; }
        j = j + 1;
    }
    for k in 0..n
        invariant n < 10,
    {
    }
}
fn rec(n: u32) -> u32
    decreases n,
{
    if n == 0 { 0 } else { rec(n - 1) }
}",
    );
    let s = shape(&x, "crate::f");
    let decreases: Vec<_> = f(&x, "crate::f")
        .elements
        .iter()
        .map(|e| x.model.element(e).unwrap())
        .filter(|e| e.kind == Dec)
        .collect();
    assert_eq!(decreases.len(), 2);
    assert!(decreases.iter().all(|e| e.in_body));
    assert_eq!(
        s,
        [
            (Req, 4),
            (Exec, 6),
            (Exec, 7), // while
            (Inv, 8),
            (Dec, 9),
            (Exec, 11),
            (Exec, 13),
            (Exec, 14), // loop
            (Inv, 15),  // invariant_except_break
            (Inv, 16),  // a loop's ensures
            (Dec, 17),
            (Exec, 19), // if
            (Exec, 19), // break
            (Exec, 20),
            (Exec, 22), // for
            (Inv, 23),
        ]
    );
    let rec = f(&x, "crate::rec");
    let own = x.model.element(&rec.elements[0]).unwrap();
    assert_eq!(own.kind, Dec);
    assert!(!own.in_body, "the function's own decreases clause");
}

#[test]
fn closure_and_assert_by_clauses_are_body_elements() {
    let x = verus(
        "fn f(n: u32)
    requires n < 10,
    ensures true,
{
    let g = |x: u32| -> (r: u32)
        requires x < 100,
        ensures r == x + 1,
    { x + 1 };
    let y = g(n);
    assert(n * n < 100) by (nonlinear_arith)
        requires n < 10,
    {}
}",
    );
    let got: Vec<(ElementKind, u32, bool)> = f(&x, "crate::f")
        .elements
        .iter()
        .map(|e| {
            let el = x.model.element(e).unwrap();
            let line = el.span.span.as_ref().unwrap().start_line();
            (el.kind, line, el.in_body)
        })
        .collect();
    assert_eq!(
        got,
        [
            (Req, 4, false), // the function's own
            (Ens, 5, false),
            (Exec, 7, false), // let g
            (Req, 8, true),   // the closure's
            (Ens, 9, true),
            (Exec, 10, false),  // the closure body's tail
            (Exec, 11, false),  // let y
            (Proof, 12, false), // assert ... by
            (Req, 13, true),    // the assert-by proof's
        ]
    );
}

#[test]
fn macros_are_expanded_recorded_or_trusted() {
    let x = lib("use vstd::prelude::*;
macro_rules! two { () => { let a = 1; let b = 2; }; }
macro_rules! arg { ($e:expr) => { $e }; }
verus! {
#[verifier::external_body]
fn f() {
    two!();
    arg!(1);
    dbg!(1);
    println!(\"hi\");
    proof! { assume(true); }
    let v = arg!(2);
}
}");
    let g = f(&x, "crate::f");
    assert_eq!(
        shape(&x, "crate::f"),
        [
            (Exec, 2),   // let a, from the definition
            (Exec, 2),   // let b
            (Exec, 8),   // arg!(1): cannot be expanded, so an element
            (Exec, 9),   // dbg!(1): not known, so an element
            (Exec, 10),  // println!: known not to assume
            (Proof, 11), // the assume in proof!
            (Exec, 12),
        ]
    );
    let uninspected: Vec<(&str, u32)> = g
        .uninspected
        .iter()
        .map(|u| {
            (
                u.description.as_str(),
                u.span.as_ref().unwrap().start_line(),
            )
        })
        .collect();
    assert_eq!(
        uninspected,
        [
            ("macro invocation arg!", 8),
            ("macro invocation dbg!", 9),
            ("macro invocation arg!", 12),
        ]
    );
    assert_eq!(g.assume_sites.len(), 1);
    let first = x.model.element(&g.elements[0]).unwrap();
    assert_eq!(first.span.invocation_chain[0].macro_name, "two");
    assert_eq!(
        first.span.invocation_chain[0]
            .span
            .as_ref()
            .unwrap()
            .start_line(),
        7
    );
}

#[test]
fn attributes_carry_their_origins() {
    let x = lib("use vstd::prelude::*;
#[verifier::external]
mod m {
    pub fn in_m() {}
}
verus! {
pub struct S;
#[verifier::external]
impl S {
    #[verifier::rlimit(20)]
    fn g(a: u64) -> u8 {
        let b = #[verifier::truncate] (a as u8);
        b
    }
}
#[verifier::external_trait_specification]
pub trait ExHasher {
    type ExternalTraitSpecificationFor: core::hash::Hasher;
    fn finish(&self) -> u64;
    fn write(&mut self, bytes: &[u8]);
}
impl core::hash::Hasher for S {
    fn finish(&self) -> u64 { 0 }
    fn write(&mut self, bytes: &[u8]) {}
}
#[verifier::external_fn_specification]
pub fn ex_spin() { core::hint::spin_loop() }
axiom fn ax(x: int) ensures x == x;
#[verifier::external_body]
const C: u8 = 1;
#[verifier::external_type_specification]
#[verifier::external_body]
pub struct ExLayout(core::alloc::Layout);
}");
    let origins = |id: &str| -> Vec<(String, AttributeOrigin)> {
        f(&x, id)
            .attributes
            .iter()
            .map(|a| (a.path.clone(), a.origin))
            .collect()
    };
    assert_eq!(
        origins("crate::m::in_m"),
        [("verifier::external".to_owned(), AttributeOrigin::Module)]
    );
    assert_eq!(
        origins("crate::S::g"),
        [
            ("verifier::rlimit".to_owned(), AttributeOrigin::Function),
            ("verifier::external".to_owned(), AttributeOrigin::Impl),
            ("verifier::truncate".to_owned(), AttributeOrigin::Statement),
        ]
    );
    let decl = f(&x, "crate::ExHasher::finish");
    assert_eq!(decl.form, DeclarationForm::ExternalTraitSpecificationMethod);
    assert_eq!(decl.attributes[0].origin, AttributeOrigin::Trait);
    assert_eq!(
        f(&x, "crate::<S as core::hash::Hasher>::finish")
            .implements
            .as_ref()
            .unwrap()
            .declaration,
        TraitDeclaration::InTargetCrate {
            function: FunctionId::new("crate::ExHasher::finish")
        }
    );
    assert_eq!(
        f(&x, "crate::ex_spin").form,
        DeclarationForm::ExternalFnSpecification
    );
    assert_eq!(f(&x, "crate::ax").form, DeclarationForm::AxiomFn);
    assert_eq!(f(&x, "crate::ax").mode, FunctionMode::Proof);
    let items: Vec<(&str, TrustedItemKind)> = x
        .model
        .trusted_items
        .iter()
        .map(|t| (t.rust_path.as_str(), t.kind))
        .collect();
    assert_eq!(
        items,
        [
            ("crate::C", TrustedItemKind::Constant),
            ("crate::ExLayout", TrustedItemKind::TypeSpecification),
        ]
    );
}

#[test]
fn verus_spec_attribute_syntax_gives_the_clauses() {
    let x = lib("use vstd::prelude::*;
#[verus_spec(r =>
    requires a < 10,
    ensures r == a,
)]
fn f(a: u8) -> u8 { a }");
    assert_eq!(shape(&x, "crate::f"), [(Req, 3), (Ens, 4), (Exec, 6)]);
    assert!(!f(&x, "crate::f").in_verus_macro);
}

/// Plain Rust module structure; `mod missing;` has no file on purpose.
#[test]
fn files_modules_cfg_and_paths() {
    let x = extract_with(
        &[
            (
                "src/lib.rs",
                "mod a;
#[path = \"other/c_impl.rs\"]
mod c;
mod missing;
#[cfg(feature_x)]
fn only_with_x() {}
#[cfg(not(feature_x))]
fn only_without_x() {}
include!(\"inc.rs\");",
            ),
            ("src/a/mod.rs", "mod b;\npub fn in_a() {}"),
            ("src/a/b.rs", "pub fn in_b() {}"),
            ("src/other/c_impl.rs", "pub fn in_c() {}"),
            ("src/inc.rs", "fn included() {}"),
        ],
        &[],
    );
    assert_eq!(
        ids(&x),
        [
            "crate::a::b::in_b",
            "crate::a::in_a",
            "crate::c::in_c",
            "crate::included",
            "crate::only_without_x",
        ]
    );
    let files: Vec<&str> = x.model.source_files.iter().map(String::as_str).collect();
    assert_eq!(
        files,
        [
            "/c/src/a/b.rs",
            "/c/src/a/mod.rs",
            "/c/src/inc.rs",
            "/c/src/lib.rs",
            "/c/src/other/c_impl.rs",
        ]
    );
    assert_eq!(x.notes.len(), 1);
    assert_eq!(x.notes[0].kind, ExtractNoteKind::UnreadableFile);
    let missing = x
        .model
        .modules
        .iter()
        .find(|m| m.path == "crate::missing")
        .unwrap();
    assert_eq!(missing.file, None);
    let x = extract_with(
        &[("src/lib.rs", "#[cfg(feature_x)]\nfn only_with_x() {}")],
        &["feature_x"],
    );
    assert_eq!(ids(&x), ["crate::only_with_x"]);
}

#[test]
fn files_verus_syn_rejects_fall_back_to_syn() {
    let x = lib("use vstd::prelude::*;
pub fn ok(a: u8) -> u8 { a }
pub fn uses_keyword() -> u8 {
    let ghost = 1;
    ghost
}");
    assert_eq!(ids(&x), ["crate::ok", "crate::uses_keyword"]);
    let kinds: Vec<ExtractNoteKind> = x.notes.iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        [
            ExtractNoteKind::ParseFallback,
            ExtractNoteKind::BodyNotExtracted
        ]
    );
    assert_eq!(shape(&x, "crate::ok"), [(Exec, 2)]);
    assert!(f(&x, "crate::uses_keyword").elements.is_empty());
}

/// Not valid Rust on purpose: the macro and the trait stand for parts of a
/// crate the walk cannot read.
#[test]
fn same_paths_get_distinct_ids_and_unknown_traits_stay_unknown() {
    let x = lib("fn outer() {
    { fn h() {} }
    { fn h() {} }
}
struct_with_invariants! { struct T {} }
impl Tr for u8 { fn m() {} }");
    assert_eq!(
        ids(&x),
        [
            "crate::<u8 as Tr>::m",
            "crate::outer",
            "crate::outer::h",
            "crate::outer::h#2",
        ]
    );
    // The unexpanded item macro might have declared `Tr`.
    assert_eq!(x.notes[0].kind, ExtractNoteKind::UnexpandedItemMacro);
    assert_eq!(
        f(&x, "crate::<u8 as Tr>::m")
            .implements
            .as_ref()
            .unwrap()
            .declaration,
        TraitDeclaration::Unknown
    );
}

#[test]
fn dep_info_is_parsed_and_becomes_the_source_file_set() {
    let text = "/o/lib.d: src/lib.rs src/a\\ b.rs \\\n  src/c.rs\n\nsrc/lib.rs:\n";
    assert_eq!(
        parse_dep_info(text, Path::new("/c")),
        [
            PathBuf::from("/c/src/lib.rs"),
            PathBuf::from("/c/src/a b.rs"),
            PathBuf::from("/c/src/c.rs"),
        ]
    );
    let mut config = ExtractConfig::new("/c/src/lib.rs");
    config.dep_info_files = Some(vec![
        PathBuf::from("/c/src/lib.rs"),
        PathBuf::from("/c/src/gone.rs"),
    ]);
    let x = extract(&config, &mem(&[("src/lib.rs", "mod a;"), ("src/a.rs", "")]));
    let kinds: Vec<ExtractNoteKind> = x.notes.iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        [
            ExtractNoteKind::UnparsedSourceFile,
            ExtractNoteKind::NotInDepInfo
        ]
    );
    let files: Vec<&str> = x.model.source_files.iter().map(String::as_str).collect();
    assert_eq!(files, ["/c/src/gone.rs", "/c/src/lib.rs"]);
    let a = x
        .model
        .modules
        .iter()
        .find(|m| m.path == "crate::a")
        .unwrap();
    assert_eq!(a.file, None, "a module file must be a Source_File");
}

/// A function checked in bit-vector mode, by the signature's `by
/// (bit_vector)` or by the attribute, is marked; a `by (nonlinear_arith)`
/// function, a function with a `bit_vector` assert-by in its body and a
/// plain function are not (Requirements 6.10, 15.8).
#[test]
fn bit_vector_mode_is_recorded() {
    let x = verus(
        "proof fn by_sig(x: u32)
    by (bit_vector)
    requires x < 16,
    ensures x & 15 == x,
{}
#[verifier::bit_vector]
proof fn by_attr(x: u32)
    requires x < 16,
    ensures x & 15 == x,
{}
proof fn nonlinear(v: u32)
    by (nonlinear_arith)
    requires v < 10,
    ensures v * v < 100,
{}
proof fn inner(x: u32)
    requires x < 16,
{
    assert(x & 15 == x) by (bit_vector) requires x < 16;
}
fn plain() {}",
    );
    for (path, expected) in [
        ("crate::by_sig", true),
        ("crate::by_attr", true),
        ("crate::nonlinear", false),
        ("crate::inner", false),
        ("crate::plain", false),
    ] {
        assert_eq!(f(&x, path).bit_vector, expected, "{path}");
    }
}

/// The arguments of known-safe macros hold user code the expansion keeps:
/// an assume or admit there is an assume site of the macro's statement, and
/// an unknown macro there is uninspected (Requirements 3.5, 3.14). That code
/// gives no elements of its own: Verus anchors it at the macro call.
#[test]
fn assumes_inside_known_safe_macro_arguments_are_sites() {
    let x = verus(
        "proof fn in_calc(x: int)
    ensures x == x,
{
    calc! { (==) x; { assume(false); } x; }
}
fn in_invariant(credit: Tracked<OpenInvariantCredit>) {
    open_atomic_invariant!(credit => &inv => inner => {
        proof { assume(false); }
        let y = 1;
    });
}
proof fn in_contradiction() {
    assert_by_contradiction!(false, { admit(); });
}
fn in_vec() {
    let v = vec![{ proof { assume(false); } 1u8 }];
}
proof fn unknown_inside() {
    calc! { (==) 1int; { my_assume!(); } 1int; }
}
proof fn clean(x: int)
    ensures x == x,
{
    calc! { (==) x; { assert(x == x); } x; }
}",
    );
    for (path, kind, statements) in [
        ("crate::in_calc", AssumeKind::Assume, 1),
        ("crate::in_invariant", AssumeKind::Assume, 1),
        ("crate::in_contradiction", AssumeKind::Admit, 1),
        ("crate::in_vec", AssumeKind::Assume, 1),
    ] {
        let g = f(&x, path);
        let kinds: Vec<AssumeKind> = g.assume_sites.iter().map(|s| s.kind).collect();
        assert_eq!(kinds, [kind], "{path}");
        assert_eq!(
            g.elements.len(),
            statements + usize::from(path == "crate::in_calc"),
            "{path}: {:?}",
            g.elements
        );
        let statement = g.elements.last().unwrap();
        assert_eq!(
            g.assume_sites[0].element.as_ref(),
            Some(statement),
            "{path}: the site belongs to the macro's statement"
        );
    }
    let g = f(&x, "crate::unknown_inside");
    assert!(g.assume_sites.is_empty());
    let uninspected: Vec<&str> = g
        .uninspected
        .iter()
        .map(|u| u.description.as_str())
        .collect();
    assert_eq!(uninspected, ["macro invocation my_assume!"]);
    let g = f(&x, "crate::clean");
    assert!(g.assume_sites.is_empty() && g.uninspected.is_empty());
    assert_eq!(g.elements.len(), 2, "{:?}", g.elements);
}

/// `#[cfg]` on an expression statement removes the statement.
#[test]
fn cfg_on_expression_statements() {
    let src = "use vstd::prelude::*;
verus! {
proof fn g(x: int) {
    #[cfg(feature_x)]
    assume(false);
    #[cfg(not(feature_x))]
    assert(x == x);
    let y = 0int;
}
}
";
    // A statement's span starts at its first attribute.
    let without = extract_with(&[("src/lib.rs", src)], &[]);
    assert_eq!(shape(&without, "crate::g"), [(Proof, 6), (Proof, 8)]);
    assert!(f(&without, "crate::g").assume_sites.is_empty());
    let with = extract_with(&[("src/lib.rs", src)], &["feature_x"]);
    assert_eq!(shape(&with, "crate::g"), [(Proof, 4), (Proof, 8)]);
    assert_eq!(f(&with, "crate::g").assume_sites.len(), 1);
}

/// A trait path whose generic arguments are paths resolves to the trait,
/// not to the last segment of an argument.
#[test]
fn trait_paths_with_path_arguments_resolve() {
    let x = lib("use vstd::prelude::*;
verus! {
pub mod n { pub struct B; }
pub mod m {
    pub trait Tr<T> { fn go(&self); }
}
pub struct S;
impl crate::m::Tr<crate::n::B> for S {
    fn go(&self) {}
}
}
// Outside verus!: Verus does not support `dyn Fn`.
impl m::Tr<Box<dyn Fn(n::B) -> n::B>> for n::B {
    fn go(&self) {}
}
");
    for id in [
        "crate::<S as crate::m::Tr<crate::n::B>>::go",
        "crate::<n::B as m::Tr<Box<dyn Fn (n::B) -> n::B>>>::go",
    ] {
        assert_eq!(
            f(&x, id).implements.as_ref().unwrap().declaration,
            TraitDeclaration::InTargetCrate {
                function: FunctionId::new("crate::m::Tr::go")
            },
            "{id}"
        );
    }
}

/// A file read item by item with upstream `syn` keeps its own, its modules'
/// and its impls' Verus attributes, and a trait impl's methods get the
/// `<T as Tr>` path.
#[test]
fn files_syn_fallback_keeps_enclosing_attributes() {
    let x = lib("#![verifier::loop_isolation(false)]
use vstd::prelude::*;
#[verifier::external]
pub mod m {
    pub fn kw() -> u8 {
        let ghost = 1;
        ghost
    }
}
pub struct S;
#[verifier::external]
impl Clone for S {
    fn clone(&self) -> S {
        let ghost = S;
        ghost
    }
}");
    assert_eq!(x.notes[0].kind, ExtractNoteKind::ParseFallback);
    let paths = |id: &str| -> Vec<(String, AttributeOrigin)> {
        f(&x, id)
            .attributes
            .iter()
            .map(|a| (a.path.clone(), a.origin))
            .collect()
    };
    // Enclosing attributes come outermost first, as on the verus_syn path.
    let file = (
        "verifier::loop_isolation".to_owned(),
        AttributeOrigin::Module,
    );
    assert_eq!(
        paths("crate::m::kw"),
        [
            file.clone(),
            ("verifier::external".to_owned(), AttributeOrigin::Module)
        ]
    );
    assert_eq!(
        paths("crate::<S as Clone>::clone"),
        [
            file,
            ("verifier::external".to_owned(), AttributeOrigin::Impl)
        ]
    );
}

/// `#[path = "p"]` on an inline module names the directory of its file
/// modules, relative to the file's directory at the top level.
#[test]
fn files_path_on_an_inline_module_names_its_directory() {
    let x = extract_with(
        &[
            ("src/lib.rs", "mod a;"),
            (
                "src/a.rs",
                "#[path = \"p\"]
mod inl {
    mod deep;
}",
            ),
            ("src/p/deep.rs", "pub fn in_deep() {}"),
            ("src/a/inl/deep.rs", "pub fn wrong() {}"),
        ],
        &[],
    );
    assert_eq!(ids(&x), ["crate::a::inl::deep::in_deep"]);
}

/// An impl inside a function body adds its own attributes to its methods;
/// the attributes of the impl the enclosing function is in do not reach
/// them. Not checked with Verus: the two impls' attributes only need to
/// differ.
#[test]
fn nested_impls_keep_their_attributes() {
    let x = verus(
        "#[verifier::loop_isolation(false)]
pub mod m {
    pub struct S;
    #[verifier::external]
    impl S {
        pub fn outer() {
            struct T;
            #[verifier::verify]
            impl T {
                fn inner() {}
            }
            fn plain() {}
        }
    }
}",
    );
    let paths = |id: &str| -> Vec<(String, AttributeOrigin)> {
        f(&x, id)
            .attributes
            .iter()
            .map(|a| (a.path.clone(), a.origin))
            .collect()
    };
    let module = (
        "verifier::loop_isolation".to_owned(),
        AttributeOrigin::Module,
    );
    assert_eq!(
        paths("crate::m::S::outer"),
        [
            module.clone(),
            ("verifier::external".to_owned(), AttributeOrigin::Impl)
        ]
    );
    assert_eq!(
        paths("crate::m::S::outer::T::inner"),
        [
            module.clone(),
            ("verifier::verify".to_owned(), AttributeOrigin::Impl)
        ]
    );
    assert_eq!(paths("crate::m::S::outer::plain"), [module]);
}

/// A literal `true` ensures clause, which Verus leaves out of `ens%`, is
/// recorded on the function.
#[test]
fn literal_true_ensures_clauses_are_recorded() {
    let x = verus(
        "proof fn t(x: int) ensures true, x == x {}
proof fn p(x: int) ensures (true) {}
proof fn n(x: int) ensures x == x, true || false {}",
    );
    assert!(f(&x, "crate::t").literal_true_ensures);
    assert!(f(&x, "crate::p").literal_true_ensures);
    assert!(!f(&x, "crate::n").literal_true_ensures);
}
