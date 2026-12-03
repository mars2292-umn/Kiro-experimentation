//! Spike 7 prototype: build the syntax-level SourceModel of a Verus crate with
//! verus_syn, without running rustc. Not production code.
//!
//! Usage:
//!   s7-parse <crate-root.rs> [--dep-info FILE.d] [--known FILE] [--cfg NAME]...
//!            [--verify-root] [--verify-module M]... [--verify-only-module M]...
//!            [--verify-function PAT] [--text]
//!
//! Prints one JSON document (or a text table with --text) describing:
//! - Source_Files found by following `mod`, `#[path]`, `include!` and `#[cfg]`
//!   syntactically, and the Source_Files listed in a rustc dep-info file;
//! - every function: mode, attributes (own and inherited), spec clauses,
//!   assume/admit sites, macro invocations it cannot see into, nested items,
//!   the Function_Class by Verus's own external/external_body rules, the
//!   Missing_Ensures_Flag, and whether the given Verus arguments exclude it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use serde_json::{json, Value};
use verus_syn as syn;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};

// ---------------------------------------------------------------------------
// Spans

#[derive(Clone, Debug)]
struct Loc {
    file: String,
    l0: usize,
    c0: usize,
    l1: usize,
    c1: usize,
}

impl Loc {
    fn of(file: &str, span: Span) -> Loc {
        let (s, e) = (span.start(), span.end());
        // proc-macro2 columns are 0-based counts of chars; Requirement 17 numbers from 1.
        Loc { file: file.to_string(), l0: s.line, c0: s.column + 1, l1: e.line, c1: e.column + 1 }
    }
    fn json(&self) -> Value {
        json!(format!("{}:{}:{}-{}:{}", self.file, self.l0, self.c0, self.l1, self.c1))
    }
}

// ---------------------------------------------------------------------------
// Attributes

/// Normalized text of a Verus-relevant attribute, or None for other attributes.
/// `#[verifier(x)]` (old style) is normalized to `verifier::x`, as the verus!
/// macro does (builtin_macros/src/syntax.rs visit_attribute_mut).
fn verus_attr(attr: &syn::Attribute) -> Option<(String, String)> {
    let segs: Vec<String> = attr.path().segments.iter().map(|s| s.ident.to_string()).collect();
    let args = match &attr.meta {
        syn::Meta::List(l) => l.tokens.to_string(),
        syn::Meta::NameValue(nv) => {
            let e = &nv.value;
            format!("= {}", quote_tokens(e))
        }
        syn::Meta::Path(_) => String::new(),
    };
    match segs.iter().map(|s| s.as_str()).collect::<Vec<_>>().as_slice() {
        ["verifier"] => {
            // old style #[verifier(name(args))]
            let inner = args.trim().to_string();
            let name: String = inner.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let rest = inner[name.len()..].trim().trim_start_matches('(').trim_end_matches(')').trim().to_string();
            Some((format!("verifier::{}", name), rest))
        }
        ["verifier", n] => Some((format!("verifier::{}", n), args)),
        ["verus", "internal"] => {
            let name: String = args.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            Some((format!("verus::internal({})", name), args))
        }
        ["verus", n] => Some((format!("verus::{}", n), args)),
        ["verus_spec"] | ["verus_verify"] | ["trigger"] | ["via_fn"] | ["auto"] | ["all_triggers"] => Some((segs[0].clone(), args)),
        _ => None,
    }
}

fn quote_tokens<T: quote::ToTokens>(t: &T) -> String {
    let mut ts = TokenStream::new();
    t.to_tokens(&mut ts);
    ts.to_string()
}

/// `#[cfg(..)]` predicate of an item, if any, evaluated against the given cfg set.
fn cfg_value(attrs: &[syn::Attribute], cfgs: &BTreeSet<String>) -> Option<(String, bool)> {
    for a in attrs {
        if a.path().is_ident("cfg") {
            if let syn::Meta::List(l) = &a.meta {
                let text = l.tokens.to_string();
                let v = eval_cfg(&l.tokens, cfgs);
                return Some((text, v));
            }
        }
    }
    None
}

fn eval_cfg(ts: &TokenStream, cfgs: &BTreeSet<String>) -> bool {
    let toks: Vec<TokenTree> = ts.clone().into_iter().collect();
    match toks.as_slice() {
        [TokenTree::Ident(i), TokenTree::Group(g)] if g.delimiter() == Delimiter::Parenthesis => {
            let parts = split_commas(g.stream());
            match i.to_string().as_str() {
                "not" => !parts.first().map(|p| eval_cfg(p, cfgs)).unwrap_or(false),
                "all" => parts.iter().all(|p| eval_cfg(p, cfgs)),
                "any" => parts.iter().any(|p| eval_cfg(p, cfgs)),
                _ => false,
            }
        }
        [TokenTree::Ident(i)] => {
            let n = i.to_string();
            n == "verus_keep_ghost" || cfgs.contains(&n)
        }
        [TokenTree::Ident(i), TokenTree::Punct(p), TokenTree::Literal(l)] if p.as_char() == '=' => {
            cfgs.contains(&format!("{}={}", i, l))
        }
        _ => false,
    }
}

fn split_commas(ts: TokenStream) -> Vec<TokenStream> {
    let mut out = vec![TokenStream::new()];
    for t in ts {
        match &t {
            TokenTree::Punct(p) if p.as_char() == ',' => out.push(TokenStream::new()),
            _ => out.last_mut().unwrap().extend(std::iter::once(t)),
        }
    }
    out.into_iter().filter(|t| !t.is_empty()).collect()
}

// ---------------------------------------------------------------------------
// Model

#[derive(Clone, Default)]
struct Ctx {
    module: Vec<String>,
    prefix: Vec<String>,
    inherited: Vec<String>,
    in_verus: bool,
    external_ctx: bool,
    opted_in: bool,
    trait_impl: Option<String>,
    in_trait: Option<String>,
    ext_trait_spec: bool,
    dir: PathBuf,          // directory for child `mod x;` files
    nested_in_fn: bool,
}

#[derive(Default, Clone)]
struct Clauses {
    requires: usize,
    recommends: usize,
    ensures: usize,
    default_ensures: usize,
    returns: usize,
    decreases: usize,
    opens_invariants: bool,
    unwind: bool,
    prover: Option<String>,
}

impl Clauses {
    fn from_spec(s: &syn::SignatureSpec) -> Clauses {
        Clauses {
            requires: s.requires.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
            recommends: s.recommends.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
            ensures: s.ensures.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
            default_ensures: s.default_ensures.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
            returns: s.returns.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
            decreases: s.decreases.as_ref().map(|r| r.decreases.exprs.exprs.len()).unwrap_or(0),
            opens_invariants: s.invariants.is_some(),
            unwind: s.unwind.is_some(),
            prover: s.prover.as_ref().map(|p| p.id.to_string()),
        }
    }
    fn json(&self) -> Value {
        json!({"requires": self.requires, "recommends": self.recommends, "ensures": self.ensures,
               "default_ensures": self.default_ensures, "returns": self.returns,
               "decreases": self.decreases, "opens_invariants": self.opens_invariants,
               "unwind": self.unwind, "prover": self.prover})
    }
}

struct FnRec {
    name: String,      // crate-relative, Verus style: [module::]*[Type::|Trait::|outer_fn::]name
    module: Vec<String>,
    kind: &'static str,
    mode: String,
    syntax: &'static str, // verus_macro | attribute_macro | plain
    loc: Loc,
    attrs: Vec<(String, String, Loc)>,
    inherited: Vec<String>,
    clauses: Clauses,
    has_body: bool,
    trait_impl: Option<String>,
    in_trait: Option<String>,
    ext_trait_spec: bool,
    class: &'static str,
    class_reason: String,
    sites: Vec<(String, Loc)>,
    opaque_macros: Vec<(String, Loc, &'static str)>,
    stmt_attrs: Vec<(String, Loc)>,
    closures: usize,
    loop_clauses: usize,
    missing_ensures: Option<&'static str>,
    excluded: Option<bool>,
    notes: Vec<String>,
}

impl FnRec {
    fn plain_external(name: String, ctx: &Ctx, loc: Loc, note: &str) -> FnRec {
        FnRec {
            name,
            module: ctx.module.clone(),
            kind: "fn",
            mode: "exec".into(),
            syntax: "plain",
            loc,
            attrs: vec![],
            inherited: ctx.inherited.clone(),
            clauses: Clauses::default(),
            has_body: true,
            trait_impl: None,
            in_trait: None,
            ext_trait_spec: false,
            class: "External",
            class_reason: "outside verus! with no opt-in attribute (Verus default: external)".into(),
            sites: vec![],
            opaque_macros: vec![],
            stmt_attrs: vec![],
            closures: 0,
            loop_clauses: 0,
            missing_ensures: None,
            excluded: None,
            notes: vec![note.to_string()],
        }
    }
}

#[derive(Default)]
struct TraitInfo {
    methods: BTreeMap<String, bool>, // method -> has ensures (or returns)
    ext_spec_for: Option<String>,    // last segment of ExternalTraitSpecificationFor bound
    loc: Option<Loc>,
    external: bool,                  // Verus ignores the declaration (and its specs)
}

struct MacroDef {
    loc: Loc,
    mentions: Vec<String>, // trust-relevant identifiers in the macro body tokens
}

#[derive(Default)]
struct Model {
    root: PathBuf,
    files_syntactic: Vec<String>,
    files_cfg_skipped: Vec<(String, String)>,
    functions: Vec<FnRec>,
    traits: BTreeMap<String, TraitInfo>,
    macro_defs: BTreeMap<String, MacroDef>,
    diags: Vec<Value>,
    other_trust_items: Vec<Value>,
    known: BTreeSet<String>,
    cfgs: BTreeSet<String>,
}

const TRUST_IDENTS: &[&str] = &["assume", "assume_", "admit", "assume_specification", "external_body", "axiom"];

// Macros whose expansion is known not to contain assume/admit: the Verus
// syntax macros handled here, and std/vstd macros (a list the implementation
// would have to maintain; this prototype keeps a short one).
const PROOF_MACROS: &[&str] = &["proof", "proof_with", "proof_decl"];
const KNOWN_SAFE_MACROS: &[&str] = &[
    "vec", "println", "print", "eprintln", "format", "panic", "assert", "assert_eq",
    "debug_assert", "unreachable", "todo", "unimplemented", "write", "writeln", "matches",
    "seq", "set", "map", "calc", "assert_seqs_equal", "assert_sets_equal", "assert_maps_equal",
    "assert_by_contradiction", "open_local_invariant", "open_atomic_invariant",
];

impl Model {
    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root).unwrap_or(p).to_string_lossy().replace('\\', "/")
    }

    fn diag(&mut self, kind: &str, msg: String, loc: Option<&Loc>) {
        self.diags.push(json!({"kind": kind, "message": msg, "span": loc.map(|l| l.json())}));
    }

    fn load_file(&mut self, path: &Path, ctx: &Ctx, as_mod_rs: bool) {
        let rel = self.rel(path);
        let content = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                self.diag("source_file_unreadable", format!("{}: {}", rel, e), None);
                return;
            }
        };
        self.files_syntactic.push(rel.clone());
        let mut ctx = ctx.clone();
        // child modules of a mod-rs file live next to it; of foo.rs in foo/
        let parent = path.parent().unwrap().to_path_buf();
        ctx.dir = if as_mod_rs {
            parent
        } else {
            parent.join(path.file_stem().unwrap())
        };
        match syn::parse_file(&content) {
            Ok(f) => self.walk_items(&f.items, &ctx, &rel),
            Err(e) => {
                // The Verus grammar rejects plain Rust that uses ghost, tracked,
                // exec or assume as identifiers. Fall back to upstream syn for the
                // file structure and re-parse each item with verus_syn.
                let l = Loc::of(&rel, e.span());
                self.diag("parse_fallback", format!("verus_syn cannot parse {} as a whole ({}); using upstream syn per item", rel, e), Some(&l));
                self.load_items_fallback(&content, &ctx, &rel);
            }
        }
    }

    fn load_items_fallback(&mut self, content: &str, ctx: &Ctx, file: &str) {
        let f = match syn2::parse_file(content) {
            Ok(f) => f,
            Err(e) => {
                let l = Loc::of(file, e.span());
                self.diag("parse_error", format!("neither verus_syn nor syn can parse {}: {}", file, e), Some(&l));
                return;
            }
        };
        self.fallback_items(&f.items, ctx, file);
    }

    fn fallback_items(&mut self, items: &[syn2::Item], ctx: &Ctx, file: &str) {
        for it in items {
            let toks = quote::ToTokens::to_token_stream(it);
            match syn::parse2::<syn::Item>(toks) {
                Ok(vi) => self.walk_item(&vi, ctx, file),
                Err(_) => match it {
                    syn2::Item::Mod(m) if m.content.is_some() => {
                        let mut c = ctx.clone();
                        c.module.push(m.ident.to_string());
                        c.dir = ctx.dir.join(m.ident.to_string());
                        self.fallback_items(&m.content.as_ref().unwrap().1, &c, file);
                    }
                    syn2::Item::Fn(fun) => {
                        // plain Rust the Verus grammar cannot read: Verus treats it as
                        // external unless it carries a verifier attribute
                        let has_verus_attr = fun.attrs.iter().any(|a| {
                            a.path().segments.first().map(|s| s.ident == "verifier" || s.ident == "verus_spec" || s.ident == "verus_verify").unwrap_or(false)
                        });
                        let name = join_name(ctx, &fun.sig.ident.to_string());
                        let loc = Loc::of(file, syn2::spanned::Spanned::span(fun));
                        if has_verus_attr || ctx.in_verus {
                            self.diag("unsupported_feature", format!("fn {} carries Verus attributes but verus_syn cannot parse it", name), Some(&loc));
                        }
                        self.functions.push(FnRec::plain_external(name, ctx, loc, "parsed with upstream syn: Verus keyword used as an identifier"));
                    }
                    _ => {
                        let loc = Loc::of(file, syn2::spanned::Spanned::span(it));
                        self.diag("parse_fallback", "item skipped: not parsable by verus_syn and not a fn or module".into(), Some(&loc));
                    }
                },
            }
        }
    }

    fn walk_items(&mut self, items: &[syn::Item], ctx: &Ctx, file: &str) {
        for item in items {
            self.walk_item(item, ctx, file);
        }
    }

    fn own_attrs(&self, attrs: &[syn::Attribute], file: &str) -> Vec<(String, String, Loc)> {
        attrs
            .iter()
            .filter_map(|a| verus_attr(a).map(|(n, args)| (n, args, Loc::of(file, a.span()))))
            .collect()
    }

    fn walk_item(&mut self, item: &syn::Item, ctx: &Ctx, file: &str) {
        let attrs: &[syn::Attribute] = match item {
            syn::Item::Fn(i) => &i.attrs,
            syn::Item::Mod(i) => &i.attrs,
            syn::Item::Impl(i) => &i.attrs,
            syn::Item::Trait(i) => &i.attrs,
            syn::Item::Macro(i) => &i.attrs,
            syn::Item::Const(i) => &i.attrs,
            syn::Item::Struct(i) => &i.attrs,
            syn::Item::Enum(i) => &i.attrs,
            _ => &[],
        };
        if let Some((pred, val)) = cfg_value(attrs, &self.cfgs) {
            if !val {
                let what = match item {
                    syn::Item::Mod(m) => format!("mod {}", m.ident),
                    syn::Item::Fn(f) => format!("fn {}", f.sig.ident),
                    _ => "item".to_string(),
                };
                self.files_cfg_skipped.push((format!("{} in {}", what, file), pred));
                return;
            }
        }
        match item {
            syn::Item::Fn(f) => {
                let body = if f.semi_token.is_some() { None } else { Some(&*f.block) };
                self.add_fn(&f.sig, &f.attrs, body, "fn", ctx, file, f.span());
            }
            syn::Item::Impl(i) => {
                let own = self.own_attrs(&i.attrs, file);
                self.check_known(&own, &format!("impl in {}", file));
                let mut c = ctx.clone();
                let self_name = type_last_ident(&i.self_ty);
                c.prefix.push(self_name);
                c.inherited.extend(own.iter().map(|a| a.0.clone()));
                if own.iter().any(|a| a.0 == "verifier::external") {
                    c.external_ctx = true;
                }
                c.trait_impl = i.trait_.as_ref().map(|(_, p, _)| quote_tokens(p).replace(' ', ""));
                for ii in &i.items {
                    match ii {
                        syn::ImplItem::Fn(f) => {
                            let body = if f.semi_token.is_some() { None } else { Some(&f.block) };
                            self.add_fn(&f.sig, &f.attrs, body, "impl_fn", &c, file, f.span());
                        }
                        syn::ImplItem::Macro(m) => {
                            let l = Loc::of(file, m.span());
                            self.diag("unsupported_feature", "macro invocation in impl item position".into(), Some(&l));
                        }
                        _ => {}
                    }
                }
            }
            syn::Item::Trait(t) => {
                let own = self.own_attrs(&t.attrs, file);
                self.check_known(&own, &format!("trait {}", t.ident));
                let mut info = TraitInfo::default();
                info.loc = Some(Loc::of(file, t.ident.span()));
                info.external = ctx.external_ctx
                    || own.iter().any(|a| a.0 == "verifier::external")
                    || !(ctx.in_verus || ctx.opted_in || !own.is_empty());
                let is_ext_spec = own.iter().any(|a| a.0 == "verifier::external_trait_specification");
                let mut c = ctx.clone();
                c.prefix.push(t.ident.to_string());
                c.inherited.extend(own.iter().map(|a| a.0.clone()));
                if own.iter().any(|a| a.0 == "verifier::external") {
                    c.external_ctx = true;
                }
                c.in_trait = Some(t.ident.to_string());
                c.ext_trait_spec = is_ext_spec;
                for ti in &t.items {
                    match ti {
                        syn::TraitItem::Fn(f) => {
                            let cl = Clauses::from_spec(&f.sig.spec);
                            info.methods.insert(f.sig.ident.to_string(), cl.ensures + cl.returns > 0);
                            self.add_fn(&f.sig, &f.attrs, f.default.as_ref(), "trait_fn", &c, file, f.span());
                        }
                        syn::TraitItem::Type(ty) if ty.ident == "ExternalTraitSpecificationFor" => {
                            if let Some(syn::TypeParamBound::Trait(tb)) = ty.bounds.first() {
                                info.ext_spec_for =
                                    tb.path.segments.last().map(|s| s.ident.to_string());
                            }
                        }
                        _ => {}
                    }
                }
                let key = if is_ext_spec {
                    format!("{}  (spec for {})", t.ident, info.ext_spec_for.clone().unwrap_or_default())
                } else {
                    t.ident.to_string()
                };
                self.traits.insert(key, info);
            }
            syn::Item::Mod(m) => {
                let own = self.own_attrs(&m.attrs, file);
                self.check_known(&own, &format!("mod {}", m.ident));
                let mut c = ctx.clone();
                c.module.push(m.ident.to_string());
                c.prefix.clear();
                c.inherited.extend(own.iter().map(|a| a.0.clone()));
                if own.iter().any(|a| a.0 == "verifier::external") {
                    c.external_ctx = true;
                }
                let path_attr = m.attrs.iter().find(|a| a.path().is_ident("path")).and_then(|a| {
                    if let syn::Meta::NameValue(nv) = &a.meta {
                        if let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = &nv.value {
                            return Some(s.value());
                        }
                    }
                    None
                });
                match &m.content {
                    Some((_, items)) => {
                        c.dir = ctx.dir.join(m.ident.to_string());
                        self.walk_items(items, &c, file);
                    }
                    None => {
                        if let Some(p) = path_attr {
                            // simplification: #[path] relative to the declaring file's directory
                            let fp = ctx.dir.join(&p);
                            self.load_file(&fp, &c, true);
                        } else {
                            let a = ctx.dir.join(format!("{}.rs", m.ident));
                            let b = ctx.dir.join(m.ident.to_string()).join("mod.rs");
                            if a.exists() {
                                self.load_file(&a, &c, false);
                            } else if b.exists() {
                                self.load_file(&b, &c, true);
                            } else {
                                let l = Loc::of(file, m.ident.span());
                                self.diag("source_file_unreadable", format!("module file for {} not found", m.ident), Some(&l));
                            }
                        }
                    }
                }
            }
            syn::Item::Macro(m) => self.walk_item_macro(m, ctx, file),
            syn::Item::AssumeSpecification(a) => {
                let l = Loc::of(file, a.span());
                let own = self.own_attrs(&a.attrs, file);
                self.check_known(&own, "assume_specification");
                let name = format!("assume_specification[{}]", quote_tokens(&a.path).replace(' ', ""));
                let cl = Clauses {
                    requires: a.requires.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
                    ensures: a.ensures.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
                    returns: a.returns.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
                    default_ensures: a.default_ensures.as_ref().map(|r| r.exprs.exprs.len()).unwrap_or(0),
                    ..Default::default()
                };
                self.functions.push(FnRec {
                    name: join_name(ctx, &name),
                    module: ctx.module.clone(),
                    kind: "assume_specification",
                    mode: "exec".into(),
                    syntax: if ctx.in_verus { "verus_macro" } else { "plain" },
                    loc: l,
                    attrs: own,
                    inherited: ctx.inherited.clone(),
                    clauses: cl,
                    has_body: false,
                    trait_impl: None,
                    in_trait: None,
                    ext_trait_spec: false,
                    class: "External_Body",
                    class_reason: "assume_specification: Verus trusts the requires/ensures".into(),
                    sites: vec![],
                    opaque_macros: vec![],
                    stmt_attrs: vec![],
                    closures: 0,
                    loop_clauses: 0,
                    missing_ensures: None,
                    excluded: None,
                    notes: vec![],
                });
            }
            syn::Item::Const(k) => {
                let own = self.own_attrs(&k.attrs, file);
                self.check_known(&own, &format!("const {}", k.ident));
                if own.iter().any(|a| a.0 == "verifier::external_body") {
                    self.other_trust_items.push(json!({"item": format!("const {}", k.ident),
                        "why": "external_body const: Verus does not check the value (counted as cheating by --no-cheating)",
                        "span": Loc::of(file, k.span()).json()}));
                }
            }
            syn::Item::Struct(s) => {
                let own = self.own_attrs(&s.attrs, file);
                self.check_known(&own, &format!("struct {}", s.ident));
                for (n, _, l) in &own {
                    if n == "verifier::external_body" || n == "verifier::external_type_specification" {
                        self.other_trust_items.push(json!({"item": format!("struct {}", s.ident), "attr": n,
                            "why": "datatype made opaque or given a trusted model; not reported by --no-cheating",
                            "span": l.json()}));
                    }
                }
            }
            syn::Item::Enum(e) => {
                let own = self.own_attrs(&e.attrs, file);
                self.check_known(&own, &format!("enum {}", e.ident));
            }
            _ => {}
        }
    }

    fn walk_item_macro(&mut self, m: &syn::ItemMacro, ctx: &Ctx, file: &str) {
        let name = m.mac.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        let l = Loc::of(file, m.span());
        if let Some(id) = &m.ident {
            // macro_rules! NAME { .. }: record definition and trust-relevant identifiers
            let mut mentions = BTreeSet::new();
            collect_idents(m.mac.tokens.clone(), &mut mentions);
            let mentions: Vec<String> =
                TRUST_IDENTS.iter().filter(|t| mentions.contains(**t)).map(|s| s.to_string()).collect();
            self.macro_defs.insert(id.to_string(), MacroDef { loc: l, mentions });
            return;
        }
        match name.as_str() {
            "verus" => {
                let toks = syn::rejoin_tokens(m.mac.tokens.clone());
                match syn::parse2::<syn::File>(toks) {
                    Ok(f) => {
                        let mut c = ctx.clone();
                        c.in_verus = true;
                        self.walk_items(&f.items, &c, file);
                    }
                    Err(e) => {
                        let el = Loc::of(file, e.span());
                        self.diag("parse_error", format!("cannot parse verus! body: {}", e), Some(&el));
                    }
                }
            }
            "include" => {
                let lit: Result<syn::LitStr, _> = syn::parse2(m.mac.tokens.clone());
                match lit {
                    Ok(s) => {
                        let fp = Path::new(&l.file);
                        let base = self.root.join(fp).parent().unwrap().to_path_buf();
                        let target = base.join(s.value());
                        let rel = self.rel(&target);
                        match std::fs::read_to_string(&target).map(|c| syn::parse_file(&c)) {
                            Ok(Ok(f)) => {
                                self.files_syntactic.push(rel.clone());
                                self.walk_items(&f.items, ctx, &rel);
                            }
                            Ok(Err(e)) => self.diag("parse_error", format!("{}: {}", rel, e), Some(&l)),
                            Err(e) => self.diag("source_file_unreadable", format!("{}: {}", rel, e), Some(&l)),
                        }
                    }
                    Err(_) => self.diag("unsupported_feature", "include! with a non-literal argument".into(), Some(&l)),
                }
            }
            _ => {
                // e.g. struct_with_invariants!, tokenized_state_machine!, user item macros
                self.diag("unsupported_feature", format!("item-level macro invocation {}! is not expanded; items it defines are not in the model", name), Some(&l));
            }
        }
    }

    fn check_known(&mut self, attrs: &[(String, String, Loc)], owner: &str) {
        for (n, args, l) in attrs {
            if !self.known.is_empty() && !self.known.contains(n) {
                let text = if args.is_empty() { n.clone() } else { format!("{}({})", n, args) };
                self.diag("unsupported_feature", format!("unknown Verus attribute #[{}] on {}", text, owner), Some(l));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_fn(
        &mut self,
        sig: &syn::Signature,
        attrs: &[syn::Attribute],
        body: Option<&syn::Block>,
        kind: &'static str,
        ctx: &Ctx,
        file: &str,
        span: Span,
    ) {
        if let Some((pred, val)) = cfg_value(attrs, &self.cfgs) {
            if !val {
                self.files_cfg_skipped.push((format!("fn {} in {}", sig.ident, file), pred));
                return;
            }
        }
        let own = self.own_attrs(attrs, file);
        let name = join_name(ctx, &sig.ident.to_string());
        self.check_known(&own, &format!("fn {}", name));
        let has = |n: &str| own.iter().any(|a| a.0 == n);
        let inh = |n: &str| ctx.inherited.iter().any(|a| a == n);

        let mut clauses = Clauses::from_spec(&sig.spec);
        let mut syntax = if ctx.in_verus { "verus_macro" } else { "plain" };
        for a in attrs {
            if a.path().is_ident("verus_spec") {
                syntax = "attribute_macro";
                if let syn::Meta::List(l) = &a.meta {
                    match syn::parse2::<syn::SignatureSpecAttr>(l.tokens.clone()) {
                        Ok(s) => clauses = Clauses::from_spec(&s.spec),
                        Err(e) => {
                            let el = Loc::of(file, e.span());
                            self.diag("parse_error", format!("cannot parse #[verus_spec]: {}", e), Some(&el));
                        }
                    }
                }
            }
            if a.path().is_ident("verus_verify") {
                syntax = "attribute_macro";
            }
        }
        let mode = match &sig.mode {
            syn::FnMode::Spec(_) => "spec",
            syn::FnMode::SpecChecked(_) => "spec(checked)",
            syn::FnMode::Proof(_) => "proof",
            syn::FnMode::ProofAxiom(_) => "proof(axiom)",
            syn::FnMode::Exec(_) | syn::FnMode::Default => {
                if has("verifier::spec") { "spec" } else if has("verifier::proof") { "proof" } else { "exec" }
            }
        }
        .to_string();
        let uninterp = matches!(sig.publish, syn::Publish::Uninterp(_));

        // Verus's opt-in rule (rust_verify/src/external.rs opts_in_to_verus): outside
        // verus! an item is external unless it or an ancestor carries one of these.
        let opt_in_attr = ["verifier::verify", "verifier::external_body", "verifier::external_fn_specification",
            "verifier::external_type_specification", "verifier::external_trait_specification",
            "verifier::spec", "verifier::proof", "verifier::exec", "verus_spec", "verus_verify"];
        let opted_in = ctx.in_verus || ctx.opted_in || opt_in_attr.iter().any(|n| has(n) || inh(n));
        let verus_verify_ext_body = attrs.iter().any(|a| {
            a.path().is_ident("verus_verify")
                && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().contains("external_body"))
        });
        let verus_verify_ext = attrs.iter().any(|a| {
            a.path().is_ident("verus_verify")
                && matches!(&a.meta, syn::Meta::List(l) if l.tokens.to_string().split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == "external"))
        });

        let (class, reason): (&'static str, String) = if has("verifier::external") || verus_verify_ext {
            ("External", "#[verifier::external] on the function".into())
        } else if ctx.external_ctx {
            ("External", if ctx.nested_in_fn {
                "nested in an external or external_body function".into()
            } else {
                "inside an item marked #[verifier::external]".into()
            })
        } else if !opted_in {
            ("External", "outside verus! with no opt-in attribute (Verus default: external)".into())
        } else if has("verifier::external_body") || verus_verify_ext_body {
            ("External_Body", "#[verifier::external_body]".into())
        } else if mode == "proof(axiom)" {
            ("External_Body", "axiom fn (the verus! macro adds external_body)".into())
        } else if has("verifier::external_fn_specification") {
            ("External_Body", "external_fn_specification: trusted spec of another function".into())
        } else if ctx.ext_trait_spec {
            ("External_Body", "method of an external_trait_specification trait: trusted spec".into())
        } else {
            ("Verified", String::new()) // refined below by the body search
        };

        let mut rec = FnRec {
            name: name.clone(),
            module: ctx.module.clone(),
            kind: if ctx.nested_in_fn { "nested_fn" } else { kind },
            mode,
            syntax,
            loc: Loc::of(file, span),
            attrs: own.clone(),
            inherited: ctx.inherited.clone(),
            clauses,
            has_body: body.is_some(),
            trait_impl: ctx.trait_impl.clone(),
            in_trait: ctx.in_trait.clone(),
            ext_trait_spec: ctx.ext_trait_spec,
            class,
            class_reason: reason,
            sites: vec![],
            opaque_macros: vec![],
            stmt_attrs: vec![],
            closures: 0,
            loop_clauses: 0,
            missing_ensures: None,
            excluded: None,
            notes: vec![],
        };
        if uninterp {
            rec.notes.push("uninterp spec fn: Verus marks it external_body and --no-cheating rejects it, but it assumes nothing".into());
        }
        if has("verifier::assume_termination") {
            rec.notes.push("assume_termination: termination of this exec fn is assumed (--no-cheating rejects it)".into());
        }
        if own.iter().any(|a| a.0 == "verifier::assume" && a.1.contains("externals_available_without_declaration")) {
            rec.notes.push("assume(externals_available_without_declaration): calls to undeclared external fns are allowed (unsound per Verus; --no-cheating rejects each call)".into());
        }

        let mut nested: Vec<syn::Item> = vec![];
        if let Some(b) = body {
            let mut v = BodyV { file, sites: vec![], macros: vec![], attrs: vec![], closures: 0, loops: 0, nested: vec![] };
            v.visit_block(b);
            rec.sites = v.sites;
            rec.closures = v.closures;
            rec.loop_clauses = v.loops;
            for (n, l) in v.attrs {
                if !self.known.is_empty() && !self.known.contains(&n) {
                    self.diag("unsupported_feature", format!("unknown Verus attribute #[{}] in body of {}", n, name), Some(&l));
                }
                rec.stmt_attrs.push((n, l));
            }
            for (n, l) in v.macros {
                let how = match self.macro_defs.get(&n) {
                    Some(d) if !d.mentions.is_empty() => "user macro_rules! whose body mentions a trust identifier",
                    Some(_) => "user macro_rules! (definition seen, expansion not inspected)",
                    None => "macro from another crate or defined later (expansion not inspected)",
                };
                rec.opaque_macros.push((n, l, how));
            }
            nested = v.nested;
        }
        if rec.class == "Verified" && !rec.sites.is_empty() {
            rec.class = "Contains_Assume";
            rec.class_reason = format!("{} assume/admit site(s) in the body", rec.sites.len());
        }
        let class_now = rec.class;
        for (mname, l, _) in &rec.opaque_macros {
            if class_now != "External" && class_now != "External_Body" {
                self.diag("unsupported_feature", format!("macro {}! in {} is not expanded (Requirement 3.14)", mname, name), Some(l));
            }
        }
        self.functions.push(rec);

        // nested items: their own functions (Requirement 3.1); inside an
        // external or external_body function Verus ignores them (external.rs)
        if !nested.is_empty() {
            let mut c = ctx.clone();
            c.prefix.push(sig.ident.to_string());
            c.nested_in_fn = true;
            c.trait_impl = None;
            c.in_trait = None;
            if class_now == "External" || class_now == "External_Body" {
                c.external_ctx = true;
            }
            for it in &nested {
                self.walk_item(it, &c, file);
            }
        }
    }

    fn finalize(&mut self, filter: &Filter) {
        // Missing_Ensures_Flag (Requirement 4) with trait linkage by last path segment.
        let mut trait_methods: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
        for (k, t) in &self.traits {
            if t.external {
                continue;
            }
            let key = t.ext_spec_for.clone().unwrap_or_else(|| k.clone());
            let e = trait_methods.entry(key).or_default();
            for (m, post) in &t.methods {
                *e.entry(m.clone()).or_insert(false) |= *post;
            }
        }
        for f in self.functions.iter_mut() {
            let own_post = f.clauses.ensures + f.clauses.returns > 0;
            if f.mode != "exec" || f.class == "External" || !f.has_body || own_post || f.kind == "assume_specification" {
                continue;
            }
            if f.kind == "trait_fn" {
                f.missing_ensures = Some("no_ensures");
                continue;
            }
            match &f.trait_impl {
                None => f.missing_ensures = Some("no_ensures"),
                Some(tp) => {
                    let last = tp.rsplit("::").next().unwrap().split('<').next().unwrap().to_string();
                    let meth = f.name.rsplit("::").next().unwrap().to_string();
                    match trait_methods.get(&last).and_then(|m| m.get(&meth)) {
                        Some(true) => {}
                        Some(false) => f.missing_ensures = Some("no_ensures"),
                        None => {
                            f.missing_ensures = Some("trait_spec_unknown");
                            f.notes.push(format!("trait {} not declared (or specified) in the crate source", tp));
                        }
                    }
                }
            }
        }
        // ExclusionSet from the Verus arguments, mirroring rust_verify/src/user_filter.rs
        if filter.active() {
            let names: Vec<(usize, String)> = self
                .functions
                .iter()
                .enumerate()
                .filter(|(_, f)| filter.module_selected(&f.module))
                .map(|(i, f)| (i, crate_relative(f)))
                .collect();
            let fn_matches = filter.function.as_ref().map(|p| match_functions(p, &names));
            for (i, f) in self.functions.iter_mut().enumerate() {
                let mut inc = filter.module_selected(&f.module);
                if let Some(Ok(m)) = &fn_matches {
                    inc = inc && m.contains(&i);
                }
                f.excluded = Some(!inc);
            }
            if let Some(Err(e)) = fn_matches {
                self.diag("verus_argument", e, None);
            }
        } else {
            for f in self.functions.iter_mut() {
                f.excluded = Some(false);
            }
        }
    }
}

fn crate_relative(f: &FnRec) -> String {
    let m = f.module.join("::");
    if m.is_empty() { f.name.clone() } else { f.name.trim_start_matches(&format!("{}::", m)).to_string() }
}

fn match_functions(pat: &str, names: &[(usize, String)]) -> Result<BTreeSet<usize>, String> {
    let clean = pat.trim_matches('*');
    let (l, r) = (pat.starts_with('*'), pat.ends_with('*'));
    let strict: BTreeSet<usize> = names
        .iter()
        .filter(|(_, n)| match (l, r) {
            (true, false) => n.ends_with(clean),
            (false, true) => n.starts_with(clean),
            (true, true) => n.contains(clean),
            _ => n == clean,
        })
        .map(|(i, _)| *i)
        .collect();
    if !strict.is_empty() {
        return Ok(strict);
    }
    let sub: Vec<usize> = names.iter().filter(|(_, n)| n.contains(clean)).map(|(i, _)| *i).collect();
    if clean == pat && sub.len() == 1 {
        return Ok(sub.into_iter().collect());
    }
    Err(format!("--verify-function {}: Verus would reject this pattern ({} substring matches)", pat, sub.len()))
}

fn join_name(ctx: &Ctx, n: &str) -> String {
    let mut v = ctx.module.clone();
    v.extend(ctx.prefix.iter().cloned());
    v.push(n.to_string());
    v.join("::")
}

fn type_last_ident(t: &syn::Type) -> String {
    match t {
        syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        _ => quote_tokens(t),
    }
}

fn collect_idents(ts: TokenStream, out: &mut BTreeSet<String>) {
    for t in ts {
        match t {
            TokenTree::Ident(i) => {
                out.insert(i.to_string());
            }
            TokenTree::Group(g) => collect_idents(g.stream(), out),
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Function body visitor

struct BodyV<'a> {
    file: &'a str,
    sites: Vec<(String, Loc)>,
    macros: Vec<(String, Loc)>,
    attrs: Vec<(String, Loc)>,
    closures: usize,
    loops: usize,
    nested: Vec<syn::Item>,
}

impl<'ast, 'a> Visit<'ast> for BodyV<'a> {
    fn visit_assume(&mut self, i: &'ast syn::Assume) {
        self.sites.push(("assume".into(), Loc::of(self.file, i.span())));
        visit::visit_assume(self, i);
    }
    fn visit_expr_call(&mut self, i: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = &*i.func {
            if let Some(last) = p.path.segments.last() {
                let n = last.ident.to_string();
                if n == "admit" && i.args.is_empty() {
                    self.sites.push(("admit".into(), Loc::of(self.file, i.span())));
                } else if n == "assume_" {
                    self.sites.push(("assume_ (builtin call)".into(), Loc::of(self.file, i.span())));
                }
            }
        }
        visit::visit_expr_call(self, i);
    }
    fn visit_expr_closure(&mut self, i: &'ast syn::ExprClosure) {
        self.closures += 1;
        visit::visit_expr_closure(self, i);
    }
    fn visit_invariant(&mut self, i: &'ast syn::Invariant) {
        self.loops += i.exprs.exprs.len();
        visit::visit_invariant(self, i);
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        let name = m.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        let l = Loc::of(self.file, m.span());
        if PROOF_MACROS.contains(&name.as_str()) {
            // proof! { .. } applies the Verus syntax to its input: parse and descend
            let toks = syn::rejoin_tokens(m.tokens.clone());
            let g = Group::new(Delimiter::Brace, toks);
            match syn::parse2::<syn::Block>(TokenStream::from(TokenTree::Group(g))) {
                Ok(b) => self.visit_block(&b),
                Err(_) => self.macros.push((name, l)),
            }
        } else if !KNOWN_SAFE_MACROS.contains(&name.as_str()) {
            self.macros.push((name, l));
        }
    }
    fn visit_attribute(&mut self, a: &'ast syn::Attribute) {
        if let Some((n, _)) = verus_attr(a) {
            self.attrs.push((n, Loc::of(self.file, a.span())));
        }
    }
    fn visit_item(&mut self, i: &'ast syn::Item) {
        // nested items are not part of this function's body search (Requirement 3.5)
        self.nested.push(i.clone());
    }
}

// ---------------------------------------------------------------------------
// Verus argument filter (subset of rust_verify/src/user_filter.rs)

#[derive(Default)]
struct Filter {
    root: bool,
    modules: Vec<String>,
    only_modules: Vec<String>,
    function: Option<String>,
}

impl Filter {
    fn active(&self) -> bool {
        self.root || !self.modules.is_empty() || !self.only_modules.is_empty() || self.function.is_some()
    }
    fn module_selected(&self, m: &[String]) -> bool {
        if !self.active() {
            return true;
        }
        let s = m.join("::");
        (self.root && m.is_empty())
            || self.only_modules.iter().any(|o| *o == s)
            || self.modules.iter().any(|o| s == *o || s.starts_with(&format!("{}::", o)))
    }
}

// ---------------------------------------------------------------------------

fn read_dep_info(p: &Path, base: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(p).unwrap_or_default();
    let first = text.lines().next().unwrap_or("");
    first
        .split_whitespace()
        .skip(1)
        .map(|s| {
            let pb = PathBuf::from(s);
            let abs = if pb.is_absolute() { pb } else { base.join(pb) };
            abs.strip_prefix(base).map(|r| r.to_string_lossy().to_string()).unwrap_or(s.to_string())
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut root_file = None;
    let mut dep = None;
    let mut known = None;
    let mut text = false;
    let mut cfgs = BTreeSet::new();
    let mut filter = Filter::default();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dep-info" => dep = it.next(),
            "--known" => known = it.next(),
            "--cfg" => {
                cfgs.insert(it.next().unwrap().replace(' ', ""));
            }
            "--verify-root" => filter.root = true,
            "--verify-module" => filter.modules.push(it.next().unwrap()),
            "--verify-only-module" => filter.only_modules.push(it.next().unwrap()),
            "--verify-function" => filter.function = it.next(),
            "--text" => text = true,
            _ => root_file = Some(a),
        }
    }
    let root_file = PathBuf::from(root_file.expect("crate root file"));
    let root_file = std::fs::canonicalize(&root_file).expect("crate root");
    // Report paths relative to the directory that holds src/ (the Cargo package
    // directory in a cargo layout); D-17 leaves this choice open.
    let root_dir = root_file.parent().unwrap().parent().unwrap().to_path_buf();
    let mut model = Model { root: root_dir.clone(), cfgs, ..Default::default() };
    if let Some(k) = known {
        let t = std::fs::read_to_string(k).expect("known attributes file");
        model.known = t
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| l.split_whitespace().next().unwrap().to_string())
            .collect();
    }
    let ctx = Ctx { dir: root_file.parent().unwrap().to_path_buf(), ..Default::default() };
    model.load_file(&root_file, &ctx, true);
    model.finalize(&filter);

    let dep_files = dep.map(|d| read_dep_info(Path::new(&d), &root_dir));

    if text {
        print_text(&model, &dep_files);
        return;
    }
    let mut fs: Vec<&FnRec> = model.functions.iter().collect();
    fs.sort_by(|a, b| (&a.loc.file, a.loc.l0, a.loc.c0).cmp(&(&b.loc.file, b.loc.l0, b.loc.c0)));
    let functions: Vec<Value> = fs
        .iter()
        .map(|f| {
            json!({
                "name": f.name, "module": f.module.join("::"), "kind": f.kind, "mode": f.mode,
                "syntax": f.syntax, "span": f.loc.json(),
                "attrs": f.attrs.iter().map(|(n, a, l)| json!({"attr": n, "args": a, "span": l.json()})).collect::<Vec<_>>(),
                "inherited_attrs": f.inherited, "clauses": f.clauses.json(), "has_body": f.has_body,
                "trait_impl": f.trait_impl, "in_trait": f.in_trait, "ext_trait_spec": f.ext_trait_spec,
                "function_class": f.class, "class_reason": f.class_reason,
                "trust_sites": f.sites.iter().map(|(k, l)| json!({"kind": k, "span": l.json()})).collect::<Vec<_>>(),
                "uninspected_macros": f.opaque_macros.iter().map(|(n, l, h)| json!({"macro": n, "span": l.json(), "what": h})).collect::<Vec<_>>(),
                "body_attrs": f.stmt_attrs.iter().map(|(n, l)| json!({"attr": n, "span": l.json()})).collect::<Vec<_>>(),
                "closures": f.closures, "loop_invariant_clauses": f.loop_clauses,
                "missing_ensures": f.missing_ensures, "excluded_by_arguments": f.excluded, "notes": f.notes,
            })
        })
        .collect();
    let out = json!({
        "target_crate_root": root_dir.to_string_lossy(),
        "source_files_syntactic": model.files_syntactic,
        "source_files_dep_info": dep_files,
        "cfg_skipped": model.files_cfg_skipped.iter().map(|(w, p)| json!({"item": w, "cfg": p})).collect::<Vec<_>>(),
        "macro_rules": model.macro_defs.iter().map(|(n, d)| json!({"name": n, "span": d.loc.json(), "mentions": d.mentions})).collect::<Vec<_>>(),
        "traits": model.traits.iter().map(|(n, t)| json!({"name": n, "external": t.external, "methods_with_post": t.methods, "span": t.loc.as_ref().map(|l| l.json())})).collect::<Vec<_>>(),
        "other_trust_items": model.other_trust_items,
        "functions": functions,
        "diagnostics": model.diags,
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}

fn print_text(model: &Model, dep: &Option<Vec<String>>) {
    println!("source files (syntactic): {}", model.files_syntactic.join(" "));
    if let Some(d) = dep {
        println!("source files (dep-info):  {}", d.join(" "));
    }
    for (w, p) in &model.files_cfg_skipped {
        println!("cfg-skipped: {} #[cfg({})]", w, p);
    }
    let mut fs: Vec<&FnRec> = model.functions.iter().collect();
    fs.sort_by(|a, b| (&a.loc.file, a.loc.l0).cmp(&(&b.loc.file, b.loc.l0)));
    println!("{:<52} {:<13} {:<15} {:<16} {:<5} {:<18} {}", "function", "mode", "kind", "class", "excl", "missing_ensures", "trust sites / uninspected macros");
    for f in fs {
        let sites: Vec<String> = f.sites.iter().map(|(k, l)| format!("{}@{}:{}", k, l.l0, l.c0)).collect();
        let macs: Vec<String> = f.opaque_macros.iter().map(|(n, l, _)| format!("{}!@{}:{}", n, l.l0, l.c0)).collect();
        println!(
            "{:<52} {:<13} {:<15} {:<16} {:<5} {:<18} {} {}",
            f.name,
            f.mode,
            f.kind,
            f.class,
            match f.excluded { Some(true) => "yes", _ => "no" },
            f.missing_ensures.unwrap_or("-"),
            sites.join(","),
            macs.join(",")
        );
    }
    for d in &model.diags {
        println!("diag: {}", d);
    }
}
