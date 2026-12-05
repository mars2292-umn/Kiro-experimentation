//! The walk over files, modules and items.

use super::attrs::{AttrSource, cfg_enabled, cfg_enabled_syn, verus_attributes};
use super::body::{BodyOutput, BodyWalker, FnElements, NestedItem};
use super::macros::{Expansion, MacroTable};
use super::paths::{compact, normalize_path, path_text, span_in};
use super::{ExtractConfig, ExtractNote, ExtractNoteKind, Extraction, SourceReader};
use proc_macro2::{Span, TokenStream};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use verus_cov_model::ids::FunctionId;
use verus_cov_model::source::{
    AttributeOrigin, DeclarationForm, ElementKind, FunctionMode, MacroInvocation, SourceAttribute,
    SourceFunction, SourceModel, SourceModelElement, SourceModule, SourceTrustedItem,
    SpanCandidates, TraitDeclaration, TraitLink, TrustedItemKind,
};
use verus_syn as vs;
use vs::spanned::Spanned;

/// Where the walk is: the module, the path prefix for item names, the
/// attributes of enclosing items, and the macro invocations around the
/// tokens being read.
#[derive(Debug, Clone)]
pub(super) struct Ctx {
    /// `crate` or `crate::a::b`.
    module: String,
    /// Path segments between the module and an item's name: an impl's
    /// self type, a trait, an enclosing function.
    prefix: Vec<String>,
    /// Verus attributes of enclosing modules, impls and traits.
    enclosing: Vec<SourceAttribute>,
    in_verus: bool,
    /// Macro invocations that produced the tokens, innermost first.
    chain: Vec<MacroInvocation>,
    /// The file the tokens' spans point into.
    file: String,
    /// The directory of the file being walked (for `#[path]`, `include!`).
    file_dir: PathBuf,
    /// The directory of the current module's child module files.
    dir: PathBuf,
    /// How many inline `mod m { .. }` blocks enclose the items.
    inline_depth: usize,
    parent_function: Option<FunctionId>,
    /// The trait path of an enclosing `impl Trait for Type`.
    trait_impl: Option<String>,
    /// The enclosing trait, as an index into [`Walker::traits`].
    in_trait: Option<usize>,
}

/// A trait declared in the crate.
#[derive(Debug, Clone)]
struct TraitDecl {
    name: String,
    module: String,
    /// For an `external_trait_specification` trait, the last segment of the
    /// trait it specifies.
    ext_spec_for: Option<String>,
    ext_spec: bool,
    methods: BTreeMap<String, FunctionId>,
}

/// An impl method whose trait is resolved after the walk.
#[derive(Debug, Clone)]
struct PendingLink {
    function: usize,
    trait_path: String,
    method: String,
    module: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FnKind {
    Item,
    ImplMethod,
    TraitMethod,
}

/// Macros whose expansion holds no assume or admit (Spike 7's list: std
/// and vstd macros).
pub(super) const KNOWN_SAFE_MACROS: &[&str] = &[
    "vec",
    "println",
    "print",
    "eprintln",
    "eprint",
    "format",
    "format_args",
    "panic",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "unreachable",
    "todo",
    "unimplemented",
    "write",
    "writeln",
    "matches",
    "seq",
    "set",
    "map",
    "calc",
    "assert_seqs_equal",
    "assert_sets_equal",
    "assert_maps_equal",
    "assert_by_contradiction",
    "open_local_invariant",
    "open_atomic_invariant",
    // Compiler built-ins: their expansion is a literal or a compile error.
    "stringify",
    "concat",
    "line",
    "column",
    "file",
    "module_path",
    "cfg",
    "env",
    "option_env",
    "include_str",
    "include_bytes",
    "compile_error",
];

pub(super) struct Walker<'r> {
    reader: &'r dyn SourceReader,
    cfgs: BTreeSet<String>,
    /// The text of every file read, by absolute path.
    texts: BTreeMap<String, String>,
    modules: BTreeMap<String, SourceModule>,
    functions: Vec<SourceFunction>,
    elements: Vec<SourceModelElement>,
    trusted_items: Vec<SourceTrustedItem>,
    notes: Vec<ExtractNote>,
    macros: MacroTable,
    traits: Vec<TraitDecl>,
    links: Vec<PendingLink>,
    used_ids: BTreeSet<String>,
    /// Whether some part of the crate was not read: then a trait not found
    /// in the crate may still be declared in it.
    incomplete: bool,
}

/// The parts of a `const` item that `Walker::add_const` reads, from a
/// free `const` or an associated one.
struct ConstParts<'a> {
    attrs: &'a [vs::Attribute],
    mode: &'a vs::FnMode,
    ident: &'a vs::Ident,
    ensures: &'a Option<vs::Ensures>,
    block: Option<&'a vs::Block>,
    expr: Option<&'a vs::Expr>,
    span: Span,
}

impl<'a> ConstParts<'a> {
    fn item(k: &'a vs::ItemConst) -> Self {
        Self {
            attrs: &k.attrs,
            mode: &k.mode,
            ident: &k.ident,
            ensures: &k.ensures,
            block: k.block.as_deref(),
            expr: k.expr.as_deref(),
            span: k.span(),
        }
    }

    fn impl_item(k: &'a vs::ImplItemConst) -> Self {
        Self {
            attrs: &k.attrs,
            mode: &k.mode,
            ident: &k.ident,
            ensures: &k.ensures,
            block: k.block.as_deref(),
            expr: k.expr.as_deref(),
            span: k.span(),
        }
    }
}

impl<'r> Walker<'r> {
    pub(super) fn run(config: &ExtractConfig, reader: &'r dyn SourceReader) -> Extraction {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let root = normalize_path(&config.crate_root_file, &cwd);
        let mut cfgs = config.cfgs.clone();
        cfgs.insert("verus_keep_ghost".to_owned());
        let mut w = Walker {
            reader,
            cfgs,
            texts: BTreeMap::new(),
            modules: BTreeMap::new(),
            functions: Vec::new(),
            elements: Vec::new(),
            trusted_items: Vec::new(),
            notes: Vec::new(),
            macros: MacroTable::default(),
            traits: Vec::new(),
            links: Vec::new(),
            used_ids: BTreeSet::new(),
            incomplete: false,
        };
        let file_dir = root.parent().map(Path::to_path_buf).unwrap_or_default();
        let ctx = Ctx {
            module: "crate".to_owned(),
            prefix: Vec::new(),
            enclosing: Vec::new(),
            in_verus: false,
            chain: Vec::new(),
            file: path_text(&root),
            file_dir: file_dir.clone(),
            dir: file_dir,
            inline_depth: 0,
            parent_function: None,
            trait_impl: None,
            in_trait: None,
        };
        let read = w.walk_file(&root, &ctx, true, None);
        w.modules.insert(
            "crate".to_owned(),
            SourceModule {
                path: "crate".to_owned(),
                file: read.then(|| path_text(&root)),
            },
        );
        w.finish(config, &cwd)
    }

    fn note(&mut self, kind: ExtractNoteKind, message: String, span: Option<Span>, file: &str) {
        if matches!(
            kind,
            ExtractNoteKind::UnreadableFile
                | ExtractNoteKind::ParseError
                | ExtractNoteKind::UnexpandedItemMacro
                | ExtractNoteKind::BodyNotExtracted
        ) {
            self.incomplete = true;
        }
        self.notes.push(ExtractNote {
            kind,
            message,
            span: span.and_then(|s| span_in(file, s)),
        });
    }

    /// Reads and walks one file; `false` when it cannot be read.
    fn walk_file(&mut self, path: &Path, ctx: &Ctx, mod_rs: bool, at: Option<Span>) -> bool {
        let name = path_text(path);
        let Some(text) = self.reader.read(path) else {
            self.note(
                ExtractNoteKind::UnreadableFile,
                format!("{name} cannot be read; the items it holds are not in the model"),
                at,
                &ctx.file,
            );
            return false;
        };
        self.texts.insert(name.clone(), text.clone());
        let file_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let mut c = ctx.clone();
        c.file = name.clone();
        c.dir = if mod_rs {
            file_dir.clone()
        } else {
            file_dir.join(path.file_stem().unwrap_or_default())
        };
        c.file_dir = file_dir;
        c.inline_depth = 0;
        match vs::parse_file(&text) {
            Ok(f) => {
                let own = self.attributes(&f.attrs, AttributeOrigin::Module, &c);
                c.enclosing.extend(own);
                self.walk_items(&f.items, &c);
            }
            Err(e) => {
                self.note(
                    ExtractNoteKind::ParseFallback,
                    format!(
                        "verus_syn cannot parse {name} as a whole ({e}); reading it item by item"
                    ),
                    Some(e.span()),
                    &name,
                );
                match syn::parse_file(&text) {
                    Ok(f) => {
                        let own = self.attributes(&vs_attrs(&f.attrs), AttributeOrigin::Module, &c);
                        c.enclosing.extend(own);
                        self.fallback_items(&f.items, &c);
                    }
                    Err(e) => self.note(
                        ExtractNoteKind::ParseError,
                        format!("neither verus_syn nor syn can parse {name}: {e}"),
                        Some(e.span()),
                        &name,
                    ),
                }
            }
        }
        true
    }

    fn attributes(
        &self,
        attrs: &[vs::Attribute],
        origin: AttributeOrigin,
        ctx: &Ctx,
    ) -> Vec<SourceAttribute> {
        let text = self.texts.get(&ctx.file).map(String::as_str).unwrap_or("");
        let src = AttrSource {
            file: &ctx.file,
            text,
        };
        attrs
            .iter()
            .flat_map(|a| verus_attributes(a, origin, &src, &self.cfgs))
            .collect()
    }

    fn walk_items(&mut self, items: &[vs::Item], ctx: &Ctx) {
        for item in items {
            self.walk_item(item, ctx);
        }
    }

    fn item_path(ctx: &Ctx, name: &str) -> String {
        let mut parts = vec![ctx.module.clone()];
        parts.extend(ctx.prefix.iter().cloned());
        parts.push(name.to_owned());
        parts.join("::")
    }

    fn cands(ctx: &Ctx, span: Span) -> SpanCandidates {
        SpanCandidates {
            span: span_in(&ctx.file, span),
            invocation_chain: ctx.chain.clone(),
        }
    }

    fn walk_item(&mut self, item: &vs::Item, ctx: &Ctx) {
        match item {
            vs::Item::Fn(f) => {
                if cfg_enabled(&f.attrs, &self.cfgs) {
                    let body = f.semi_token.is_none().then_some(&*f.block);
                    self.add_fn(&f.sig, &f.attrs, body, FnKind::Item, ctx, f.span());
                }
            }
            vs::Item::Impl(i) if cfg_enabled(&i.attrs, &self.cfgs) => {
                let mut c = ctx.clone();
                c.enclosing
                    .extend(self.attributes(&i.attrs, AttributeOrigin::Impl, ctx));
                let self_ty = compact(&quote::ToTokens::to_token_stream(&*i.self_ty).to_string());
                match &i.trait_ {
                    Some((_, path, _)) => {
                        let tr = compact(&quote::ToTokens::to_token_stream(path).to_string());
                        c.prefix.push(format!("<{self_ty} as {tr}>"));
                        c.trait_impl = Some(tr);
                    }
                    None => {
                        c.prefix.push(self_ty);
                        c.trait_impl = None;
                    }
                }
                c.in_trait = None;
                for ii in &i.items {
                    match ii {
                        vs::ImplItem::Fn(f) if cfg_enabled(&f.attrs, &self.cfgs) => {
                            let body = f.semi_token.is_none().then_some(&f.block);
                            self.add_fn(&f.sig, &f.attrs, body, FnKind::ImplMethod, &c, f.span());
                        }
                        vs::ImplItem::Const(k) if cfg_enabled(&k.attrs, &self.cfgs) => {
                            self.trusted_item(&k.attrs, &k.ident, &c, k.span(), false);
                            self.add_const(ConstParts::impl_item(k), &c);
                        }
                        vs::ImplItem::Macro(m) => {
                            let name = macro_name(&m.mac);
                            self.note(
                                ExtractNoteKind::UnexpandedItemMacro,
                                format!("macro {name}! in an impl block is not expanded; the items it defines are not in the model"),
                                Some(m.span()),
                                &c.file,
                            );
                        }
                        _ => {}
                    }
                }
            }
            vs::Item::Trait(t) if cfg_enabled(&t.attrs, &self.cfgs) => self.walk_trait(t, ctx),
            vs::Item::Mod(m) if cfg_enabled(&m.attrs, &self.cfgs) => self.walk_mod(m, ctx),
            vs::Item::Macro(m) if cfg_enabled(&m.attrs, &self.cfgs) => self.walk_item_macro(m, ctx),
            vs::Item::AssumeSpecification(a) if cfg_enabled(&a.attrs, &self.cfgs) => {
                self.add_assume_specification(a, ctx)
            }
            vs::Item::Const(k) if cfg_enabled(&k.attrs, &self.cfgs) => {
                self.trusted_item(&k.attrs, &k.ident, ctx, k.span(), false);
                self.add_const(ConstParts::item(k), ctx);
            }
            vs::Item::Struct(s) if cfg_enabled(&s.attrs, &self.cfgs) => {
                self.trusted_item(&s.attrs, &s.ident, ctx, s.span(), true)
            }
            vs::Item::Enum(e) if cfg_enabled(&e.attrs, &self.cfgs) => {
                self.trusted_item(&e.attrs, &e.ident, ctx, e.span(), true)
            }
            vs::Item::Union(u) if cfg_enabled(&u.attrs, &self.cfgs) => {
                self.trusted_item(&u.attrs, &u.ident, ctx, u.span(), true)
            }
            _ => {}
        }
    }

    /// Records a constant or datatype that Verus trusts (Requirement 3.17).
    fn trusted_item(
        &mut self,
        attrs: &[vs::Attribute],
        ident: &vs::Ident,
        ctx: &Ctx,
        span: Span,
        datatype: bool,
    ) {
        let own = self.attributes(attrs, AttributeOrigin::Function, ctx);
        let has = |p: &str| own.iter().any(|a| a.path == p);
        let kind = if datatype && has("verifier::external_type_specification") {
            TrustedItemKind::TypeSpecification
        } else if has("verifier::external_body") {
            if datatype {
                TrustedItemKind::Datatype
            } else {
                TrustedItemKind::Constant
            }
        } else {
            return;
        };
        self.trusted_items.push(SourceTrustedItem {
            rust_path: Self::item_path(ctx, &ident.to_string()),
            kind,
            module_path: ctx.module.clone(),
            span: Self::cands(ctx, span),
        });
    }

    fn walk_trait(&mut self, t: &vs::ItemTrait, ctx: &Ctx) {
        let own = self.attributes(&t.attrs, AttributeOrigin::Trait, ctx);
        let ext_spec = own
            .iter()
            .any(|a| a.path == "verifier::external_trait_specification");
        let ext_spec_for = t.items.iter().find_map(|ti| match ti {
            vs::TraitItem::Type(ty) if ty.ident == "ExternalTraitSpecificationFor" => {
                ty.bounds.iter().find_map(|b| match b {
                    vs::TypeParamBound::Trait(tb) => {
                        tb.path.segments.last().map(|s| s.ident.to_string())
                    }
                    _ => None,
                })
            }
            _ => None,
        });
        let index = self.traits.len();
        self.traits.push(TraitDecl {
            name: t.ident.to_string(),
            module: ctx.module.clone(),
            ext_spec_for,
            ext_spec,
            methods: BTreeMap::new(),
        });
        let mut c = ctx.clone();
        c.enclosing.extend(own);
        c.prefix.push(t.ident.to_string());
        c.trait_impl = None;
        c.in_trait = Some(index);
        for ti in &t.items {
            match ti {
                vs::TraitItem::Fn(f) if cfg_enabled(&f.attrs, &self.cfgs) => {
                    self.add_fn(
                        &f.sig,
                        &f.attrs,
                        f.default.as_ref(),
                        FnKind::TraitMethod,
                        &c,
                        f.span(),
                    );
                }
                vs::TraitItem::Macro(m) => {
                    let name = macro_name(&m.mac);
                    self.note(
                        ExtractNoteKind::UnexpandedItemMacro,
                        format!("macro {name}! in a trait is not expanded; the items it defines are not in the model"),
                        Some(m.span()),
                        &c.file,
                    );
                }
                _ => {}
            }
        }
    }

    fn walk_mod(&mut self, m: &vs::ItemMod, ctx: &Ctx) {
        let mut c = ctx.clone();
        c.enclosing
            .extend(self.attributes(&m.attrs, AttributeOrigin::Module, ctx));
        c.module = format!("{}::{}", ctx.module, m.ident);
        c.prefix.clear();
        c.trait_impl = None;
        c.in_trait = None;
        let path = c.module.clone();
        match &m.content {
            Some((_, items)) => {
                self.modules
                    .insert(path.clone(), SourceModule { path, file: None });
                c.dir = inline_dir(ctx, &m.ident.to_string(), &m.attrs);
                c.inline_depth += 1;
                self.walk_items(items, &c);
            }
            None => {
                let (target, mod_rs) = match path_attr(&m.attrs) {
                    Some(p) => (normalize_path(Path::new(&p), path_base(ctx)), true),
                    None => {
                        let a = ctx.dir.join(format!("{}.rs", m.ident));
                        let b = ctx.dir.join(m.ident.to_string()).join("mod.rs");
                        if self.reader.read(&a).is_some() || self.reader.read(&b).is_none() {
                            (normalize_path(&a, Path::new("/")), false)
                        } else {
                            (normalize_path(&b, Path::new("/")), true)
                        }
                    }
                };
                let read = self.walk_file(&target, &c, mod_rs, Some(m.ident.span()));
                self.modules.insert(
                    path.clone(),
                    SourceModule {
                        path,
                        file: read.then(|| path_text(&target)),
                    },
                );
            }
        }
    }

    fn walk_item_macro(&mut self, m: &vs::ItemMacro, ctx: &Ctx) {
        let name = macro_name(&m.mac);
        if let Some(id) = &m.ident {
            if m.mac.path.is_ident("macro_rules") {
                self.macros
                    .define(&id.to_string(), &ctx.file, &m.mac.tokens);
            }
            return;
        }
        let invocation = MacroInvocation {
            macro_name: name.clone(),
            is_macro_rules: false,
            span: span_in(&ctx.file, m.mac.span()),
        };
        match name.as_str() {
            "verus" => {
                let toks = vs::rejoin_tokens(m.mac.tokens.clone());
                match vs::parse2::<vs::File>(toks) {
                    Ok(f) => {
                        let mut c = ctx.clone();
                        c.in_verus = true;
                        c.chain.insert(0, invocation);
                        self.walk_items(&f.items, &c);
                    }
                    Err(e) => self.note(
                        ExtractNoteKind::ParseError,
                        format!("cannot parse the verus! body: {e}"),
                        Some(e.span()),
                        &ctx.file,
                    ),
                }
            }
            "include" => match vs::parse2::<vs::LitStr>(m.mac.tokens.clone()) {
                Ok(s) => {
                    let target = normalize_path(Path::new(&s.value()), &ctx.file_dir);
                    let mut c = ctx.clone();
                    c.chain.insert(0, invocation);
                    // An included file's items belong to the including module.
                    let saved_dir = c.dir.clone();
                    self.include_file(&target, &c, saved_dir, m.span());
                }
                Err(_) => self.note(
                    ExtractNoteKind::UnexpandedItemMacro,
                    "include! with an argument other than a string literal is not expanded".to_owned(),
                    Some(m.span()),
                    &ctx.file,
                ),
            },
            _ => match self.macros.expand(&name, &m.mac.tokens) {
                Some(Expansion::Tokens { tokens, file }) => match vs::parse2::<vs::File>(tokens) {
                    Ok(f) => {
                        let mut c = ctx.clone();
                        c.chain.insert(
                            0,
                            MacroInvocation {
                                is_macro_rules: true,
                                ..invocation
                            },
                        );
                        c.file = file;
                        self.walk_items(&f.items, &c);
                    }
                    Err(e) => self.note(
                        ExtractNoteKind::UnexpandedItemMacro,
                        format!("the expansion of {name}! does not parse as items ({e}); the items it defines are not in the model"),
                        Some(m.span()),
                        &ctx.file,
                    ),
                },
                _ => self.note(
                    ExtractNoteKind::UnexpandedItemMacro,
                    format!("item-level macro invocation {name}! is not expanded; the items it defines are not in the model"),
                    Some(m.span()),
                    &ctx.file,
                ),
            },
        }
    }

    /// Walks an `include!`d file as items of the including module.
    fn include_file(&mut self, target: &Path, ctx: &Ctx, dir: PathBuf, at: Span) {
        let name = path_text(target);
        let Some(text) = self.reader.read(target) else {
            self.note(
                ExtractNoteKind::UnreadableFile,
                format!(
                    "{name} (include!) cannot be read; the items it holds are not in the model"
                ),
                Some(at),
                &ctx.file,
            );
            return;
        };
        self.texts.insert(name.clone(), text.clone());
        let mut c = ctx.clone();
        c.file = name.clone();
        c.file_dir = target.parent().map(Path::to_path_buf).unwrap_or_default();
        c.dir = dir;
        match vs::parse_file(&text) {
            Ok(f) => self.walk_items(&f.items, &c),
            Err(e) => self.note(
                ExtractNoteKind::ParseError,
                format!("cannot parse {name} (include!): {e}"),
                Some(e.span()),
                &name,
            ),
        }
    }

    /// Items of a file `verus_syn` rejects, read with upstream `syn` and
    /// re-parsed one by one with `verus_syn`.
    fn fallback_items(&mut self, items: &[syn::Item], ctx: &Ctx) {
        for it in items {
            let toks: TokenStream = quote::ToTokens::to_token_stream(it);
            match vs::parse2::<vs::Item>(toks) {
                Ok(vi) => self.walk_item(&vi, ctx),
                Err(_) => match it {
                    syn::Item::Mod(m) if cfg_enabled_syn(&m.attrs, &self.cfgs) => {
                        if let Some((_, inner)) = &m.content {
                            let attrs = vs_attrs(&m.attrs);
                            let mut c = ctx.clone();
                            c.enclosing.extend(self.attributes(
                                &attrs,
                                AttributeOrigin::Module,
                                ctx,
                            ));
                            c.module = format!("{}::{}", ctx.module, m.ident);
                            c.prefix.clear();
                            c.dir = inline_dir(ctx, &m.ident.to_string(), &attrs);
                            c.inline_depth += 1;
                            self.modules.insert(
                                c.module.clone(),
                                SourceModule {
                                    path: c.module.clone(),
                                    file: None,
                                },
                            );
                            self.fallback_items(inner, &c);
                        } else {
                            let span = syn::spanned::Spanned::span(it);
                            self.note(
                                ExtractNoteKind::ParseError,
                                format!("module {} could not be read with verus_syn", m.ident),
                                Some(span),
                                &ctx.file,
                            );
                        }
                    }
                    syn::Item::Fn(f) if cfg_enabled_syn(&f.attrs, &self.cfgs) => {
                        self.fallback_fn(f, ctx)
                    }
                    syn::Item::Impl(i) if cfg_enabled_syn(&i.attrs, &self.cfgs) => {
                        let self_ty =
                            compact(&quote::ToTokens::to_token_stream(&*i.self_ty).to_string());
                        let mut c = ctx.clone();
                        c.enclosing.extend(self.attributes(
                            &vs_attrs(&i.attrs),
                            AttributeOrigin::Impl,
                            ctx,
                        ));
                        c.prefix.push(match &i.trait_ {
                            Some((_, path, _)) => {
                                let tr =
                                    compact(&quote::ToTokens::to_token_stream(path).to_string());
                                format!("<{self_ty} as {tr}>")
                            }
                            None => self_ty,
                        });
                        for ii in &i.items {
                            if let syn::ImplItem::Fn(f) = ii
                                && cfg_enabled_syn(&f.attrs, &self.cfgs)
                            {
                                let as_item = syn::ItemFn {
                                    attrs: f.attrs.clone(),
                                    vis: f.vis.clone(),
                                    sig: f.sig.clone(),
                                    block: Box::new(f.block.clone()),
                                };
                                self.fallback_fn(&as_item, &c);
                            }
                        }
                    }
                    _ => {
                        let span = syn::spanned::Spanned::span(it);
                        self.note(
                            ExtractNoteKind::ParseError,
                            "an item verus_syn cannot parse, other than a function, impl or module, is not in the model".to_owned(),
                            Some(span),
                            &ctx.file,
                        );
                    }
                },
            }
        }
    }

    /// A function only upstream `syn` can read: in the model with its
    /// attributes and spans, without body elements.
    fn fallback_fn(&mut self, f: &syn::ItemFn, ctx: &Ctx) {
        let attrs = vs_attrs(&f.attrs);
        let mut attributes = self.attributes(&attrs, AttributeOrigin::Function, ctx);
        attributes.extend(ctx.enclosing.iter().cloned());
        let rust_path = Self::item_path(ctx, &f.sig.ident.to_string());
        let id = self.unique_id(&rust_path);
        let span = syn::spanned::Spanned::span(f);
        self.note(
            ExtractNoteKind::BodyNotExtracted,
            format!("{rust_path} can only be read with upstream syn; its clauses and body elements are not in the model"),
            Some(span),
            &ctx.file,
        );
        self.functions.push(SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id,
            rust_path,
            module_path: ctx.module.clone(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::FnItem,
            in_verus_macro: ctx.in_verus,
            attributes,
            has_body: true,
            body_span: span_in(&ctx.file, f.block.brace_token.span.join()),
            span: Self::cands(ctx, span),
            parent_function: ctx.parent_function.clone(),
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: false,
            default_ensures_clauses: 0,
            elements: Vec::new(),
            assume_sites: Vec::new(),
            uninspected: Vec::new(),
        });
    }

    fn unique_id(&mut self, rust_path: &str) -> FunctionId {
        let mut id = rust_path.to_owned();
        let mut k = 2;
        while self.used_ids.contains(&id) {
            id = format!("{rust_path}#{k}");
            k += 1;
        }
        self.used_ids.insert(id.clone());
        FunctionId::new(id)
    }

    fn add_assume_specification(&mut self, a: &vs::AssumeSpecification, ctx: &Ctx) {
        let mut attributes = self.attributes(&a.attrs, AttributeOrigin::Function, ctx);
        attributes.extend(ctx.enclosing.iter().cloned());
        let target = compact(&quote::ToTokens::to_token_stream(&a.path).to_string());
        let rust_path = Self::item_path(ctx, &format!("assume_specification[{target}]"));
        let id = self.unique_id(&rust_path);
        let mut els = FnElements::new(id.clone());
        let clauses: [(Option<&vs::Specification>, ElementKind); 4] = [
            (
                a.requires.as_ref().map(|r| &r.exprs),
                ElementKind::RequiresClause,
            ),
            (
                a.ensures.as_ref().map(|r| &r.exprs),
                ElementKind::EnsuresClause,
            ),
            (
                a.returns.as_ref().map(|r| &r.exprs),
                ElementKind::EnsuresClause,
            ),
            (
                a.default_ensures.as_ref().map(|r| &r.exprs),
                ElementKind::EnsuresClause,
            ),
        ];
        for (spec, kind) in clauses {
            for e in spec.into_iter().flat_map(|s| s.exprs.iter()) {
                els.add(kind, false, Self::cands(ctx, e.span()));
            }
        }
        let (ids, list) = els.finish();
        self.elements.extend(list);
        self.functions.push(SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id,
            rust_path,
            module_path: ctx.module.clone(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::AssumeSpecification,
            in_verus_macro: ctx.in_verus,
            attributes,
            has_body: false,
            body_span: None,
            span: Self::cands(ctx, a.span()),
            parent_function: ctx.parent_function.clone(),
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: a.returns.is_some(),
            default_ensures_clauses: a
                .default_ensures
                .as_ref()
                .map_or(0, |d| d.exprs.exprs.len()),
            elements: ids,
            assume_sites: Vec::new(),
            uninspected: Vec::new(),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn add_fn(
        &mut self,
        sig: &vs::Signature,
        attrs: &[vs::Attribute],
        body: Option<&vs::Block>,
        kind: FnKind,
        ctx: &Ctx,
        span: Span,
    ) {
        let own = self.attributes(attrs, AttributeOrigin::Function, ctx);
        let has = |p: &str| own.iter().any(|a| a.path == p);
        let rust_path = Self::item_path(ctx, &sig.ident.to_string());
        let id = self.unique_id(&rust_path);

        // `#[verus_spec(..)]` carries the specification in attribute syntax.
        let mut spec = sig.spec.clone();
        for a in attrs.iter().filter(|a| a.path().is_ident("verus_spec")) {
            if let vs::Meta::List(l) = &a.meta {
                match vs::parse2::<vs::SignatureSpecAttr>(vs::rejoin_tokens(l.tokens.clone())) {
                    Ok(s) => spec = s.spec,
                    Err(e) => self.note(
                        ExtractNoteKind::ParseError,
                        format!("cannot parse the #[verus_spec] of {rust_path}: {e}"),
                        Some(e.span()),
                        &ctx.file,
                    ),
                }
            }
        }

        let mode = match &sig.mode {
            vs::FnMode::Spec(_) | vs::FnMode::SpecChecked(_) => FunctionMode::Spec,
            vs::FnMode::Proof(_) | vs::FnMode::ProofAxiom(_) => FunctionMode::Proof,
            vs::FnMode::Exec(_) | vs::FnMode::Default => {
                if has("verifier::spec") {
                    FunctionMode::Spec
                } else if has("verifier::proof") {
                    FunctionMode::Proof
                } else {
                    FunctionMode::Exec
                }
            }
        };
        let in_ext_trait_spec = ctx.in_trait.is_some_and(|t| self.traits[t].ext_spec);
        let form = if matches!(sig.mode, vs::FnMode::ProofAxiom(_)) {
            DeclarationForm::AxiomFn
        } else if has("verifier::external_fn_specification") {
            DeclarationForm::ExternalFnSpecification
        } else if in_ext_trait_spec {
            DeclarationForm::ExternalTraitSpecificationMethod
        } else {
            DeclarationForm::FnItem
        };

        // Bit-vector mode (Requirements 6.10, 15.8): `by (bit_vector)` in the
        // signature, or the attribute.
        let bit_vector = spec.prover.as_ref().is_some_and(|p| p.id == "bit_vector")
            || has("verifier::bit_vector");

        let mut els = FnElements::new(id.clone());
        fn clause(spec: Option<&vs::Specification>) -> impl Iterator<Item = &vs::Expr> {
            spec.into_iter().flat_map(|s| s.exprs.iter())
        }
        let literal_true_ensures =
            clause(spec.ensures.as_ref().map(|r| &r.exprs)).any(is_literal_true);
        for e in clause(spec.requires.as_ref().map(|r| &r.exprs)) {
            els.add(
                ElementKind::RequiresClause,
                false,
                Self::cands(ctx, e.span()),
            );
        }
        for s in [
            spec.ensures.as_ref().map(|r| &r.exprs),
            spec.returns.as_ref().map(|r| &r.exprs),
            spec.default_ensures.as_ref().map(|r| &r.exprs),
        ] {
            for e in clause(s) {
                els.add(
                    ElementKind::EnsuresClause,
                    false,
                    Self::cands(ctx, e.span()),
                );
            }
        }
        for e in clause(spec.decreases.as_ref().map(|d| &d.decreases.exprs)) {
            els.add(
                ElementKind::DecreasesClause,
                false,
                Self::cands(ctx, e.span()),
            );
        }
        // The `when` condition of a decreases clause: Verus makes it a
        // requires clause of the spec function (the function is defined only
        // where it holds) and assumes it in the termination check.
        if let Some((_, w)) = spec.decreases.as_ref().and_then(|d| d.when.as_ref()) {
            els.add(
                ElementKind::RequiresClause,
                false,
                Self::cands(ctx, w.span()),
            );
        }

        let output = match body {
            Some(b) => {
                let mut walker = BodyWalker::new(
                    &mut els,
                    &self.macros,
                    &self.texts,
                    &self.cfgs,
                    &ctx.file,
                    ctx.chain.clone(),
                    mode != FunctionMode::Exec,
                );
                walker.block(b);
                walker.finish()
            }
            None => BodyOutput::default(),
        };
        let (ids, list) = els.finish();
        self.elements.extend(list);

        let mut attributes = own;
        attributes.extend(ctx.enclosing.iter().cloned());
        attributes.extend(output.statement_attributes);

        let index = self.functions.len();
        if let Some(tr) = &ctx.trait_impl {
            self.links.push(PendingLink {
                function: index,
                trait_path: tr.clone(),
                method: sig.ident.to_string(),
                module: ctx.module.clone(),
            });
        }
        if let (FnKind::TraitMethod, Some(t)) = (kind, ctx.in_trait) {
            self.traits[t]
                .methods
                .insert(sig.ident.to_string(), id.clone());
        }
        self.functions.push(SourceFunction {
            bit_vector,
            literal_true_ensures,
            id: id.clone(),
            rust_path,
            module_path: ctx.module.clone(),
            mode,
            form,
            in_verus_macro: ctx.in_verus,
            attributes,
            has_body: body.is_some(),
            body_span: body.and_then(|b| span_in(&ctx.file, b.brace_token.span.join())),
            span: Self::cands(ctx, span),
            parent_function: ctx.parent_function.clone(),
            is_trait_method_declaration: kind == FnKind::TraitMethod,
            implements: None,
            has_returns_clause: spec.returns.is_some(),
            default_ensures_clauses: spec
                .default_ensures
                .as_ref()
                .map_or(0, |d| d.exprs.exprs.len()),
            elements: ids,
            assume_sites: output.assume_sites,
            uninspected: output.uninspected,
        });

        // Nested items are functions of their own (Requirement 3.1). They
        // keep the modules' attributes, not those of the impl or trait the
        // enclosing function is in; an impl or trait among them adds its own.
        let mut c = ctx.clone();
        c.enclosing.retain(|a| a.origin == AttributeOrigin::Module);
        c.prefix.push(sig.ident.to_string());
        c.parent_function = Some(id);
        c.trait_impl = None;
        c.in_trait = None;
        for NestedItem { item, file, chain } in output.nested {
            c.file = file;
            c.chain = chain;
            self.walk_item(&item, &c);
        }
    }

    /// A `const` item with a value inside `verus!` (not external_body):
    /// Verus checks its value, and its `ensures` if it has one, as a
    /// function body, so it is a function that owns those goals. Its
    /// elements are its ensures clauses only: the value is the const's
    /// definition, which every user of the const relies on through an
    /// assertion that is Prelude (Requirement 5.10), so no claim that the
    /// value is unused could hold. Never flagged for a missing ensures
    /// clause (4.5). An associated const in an inherent or trait impl is the
    /// same, under the impl's path prefix.
    fn add_const(&mut self, k: ConstParts<'_>, ctx: &Ctx) {
        if !ctx.in_verus {
            return;
        }
        let own = self.attributes(k.attrs, AttributeOrigin::Function, ctx);
        if own.iter().any(|a| a.path == "verifier::external_body") {
            return;
        }
        let block = match (k.block, k.expr) {
            (Some(b), _) => b.clone(),
            (None, Some(e)) => vs::Block {
                brace_token: Default::default(),
                stmts: vec![vs::Stmt::Expr(e.clone(), None)],
            },
            (None, None) => return,
        };
        let body_span = match (k.block, k.expr) {
            (Some(b), _) => span_in(&ctx.file, b.brace_token.span.join()),
            (_, Some(e)) => span_in(&ctx.file, e.span()),
            _ => None,
        };
        let rust_path = Self::item_path(ctx, &k.ident.to_string());
        let id = self.unique_id(&rust_path);
        let mode = match &k.mode {
            vs::FnMode::Spec(_) | vs::FnMode::SpecChecked(_) => FunctionMode::Spec,
            vs::FnMode::Proof(_) | vs::FnMode::ProofAxiom(_) => FunctionMode::Proof,
            vs::FnMode::Exec(_) | vs::FnMode::Default => FunctionMode::Exec,
        };
        let mut els = FnElements::new(id.clone());
        let ensures: Vec<&vs::Expr> = k
            .ensures
            .iter()
            .flat_map(|e| e.exprs.exprs.iter())
            .collect();
        for e in &ensures {
            els.add(
                ElementKind::EnsuresClause,
                false,
                Self::cands(ctx, e.span()),
            );
        }
        // The value is walked for its assume sites and statement attributes,
        // but its statements are no elements: the value is the const's
        // definition, Prelude by Requirement 5.10.
        let mut value = FnElements::new(id.clone());
        let mut walker = BodyWalker::new(
            &mut value,
            &self.macros,
            &self.texts,
            &self.cfgs,
            &ctx.file,
            ctx.chain.clone(),
            mode != FunctionMode::Exec,
        );
        walker.block(&block);
        let output = walker.finish();
        let (ids, list) = els.finish();
        self.elements.extend(list);
        let mut attributes = own;
        attributes.extend(ctx.enclosing.iter().cloned());
        attributes.extend(output.statement_attributes);
        self.functions.push(SourceFunction {
            bit_vector: false,
            literal_true_ensures: ensures.iter().any(|e| is_literal_true(e)),
            id,
            rust_path,
            module_path: ctx.module.clone(),
            mode,
            form: DeclarationForm::ConstItem,
            in_verus_macro: ctx.in_verus,
            attributes,
            has_body: true,
            body_span,
            span: Self::cands(ctx, k.span),
            parent_function: ctx.parent_function.clone(),
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: false,
            default_ensures_clauses: 0,
            elements: ids,
            assume_sites: output.assume_sites,
            uninspected: output.uninspected,
        });
    }

    /// The trait method declaration an impl method implements (Requirement
    /// 4.4): the crate's trait of that name (or the
    /// `external_trait_specification` trait for it) and its method; outside
    /// the crate when no crate trait has that name and the walk read the
    /// whole crate; otherwise unknown.
    fn resolve(&self, link: &PendingLink) -> TraitDeclaration {
        let bare = path_without_arguments(&link.trait_path);
        let segments: Vec<&str> = bare.split("::").map(str::trim).collect();
        let last = *segments.last().unwrap_or(&"");
        let module_of = |segs: &[&str]| -> Option<String> {
            match segs.first() {
                Some(&"crate") if segs.len() > 1 => Some(segs[..segs.len() - 1].join("::")),
                Some(&"self") => Some(
                    std::iter::once(link.module.as_str())
                        .chain(segs[1..segs.len() - 1].iter().copied())
                        .collect::<Vec<_>>()
                        .join("::"),
                ),
                Some(&"super") => {
                    let parent = link
                        .module
                        .rsplit_once("::")
                        .map(|(p, _)| p)
                        .unwrap_or("crate");
                    Some(
                        std::iter::once(parent)
                            .chain(segs[1..segs.len() - 1].iter().copied())
                            .collect::<Vec<_>>()
                            .join("::"),
                    )
                }
                _ => None,
            }
        };
        let module = module_of(&segments);
        let candidates: Vec<&TraitDecl> = self
            .traits
            .iter()
            .filter(|t| {
                (t.ext_spec && t.ext_spec_for.as_deref() == Some(last))
                    || (!t.ext_spec
                        && t.name == last
                        && module.as_ref().is_none_or(|m| *m == t.module))
            })
            .collect();
        let chosen = match candidates.as_slice() {
            [one] => Some(*one),
            [] => None,
            many => {
                let here: Vec<&&TraitDecl> =
                    many.iter().filter(|t| t.module == link.module).collect();
                match here.as_slice() {
                    [one] => Some(**one),
                    _ => return TraitDeclaration::Unknown,
                }
            }
        };
        match chosen {
            Some(t) => match t.methods.get(&link.method) {
                Some(f) => TraitDeclaration::InTargetCrate {
                    function: f.clone(),
                },
                None => TraitDeclaration::Unknown,
            },
            None if !self.incomplete && module.is_none() => TraitDeclaration::OutsideTargetCrate,
            None => TraitDeclaration::Unknown,
        }
    }

    fn finish(mut self, config: &ExtractConfig, cwd: &Path) -> Extraction {
        for link in std::mem::take(&mut self.links) {
            let declaration = self.resolve(&link);
            self.functions[link.function].implements = Some(TraitLink {
                trait_path: link.trait_path,
                method: link.method,
                declaration,
            });
        }
        let read: BTreeSet<String> = self.texts.keys().cloned().collect();
        let source_files: BTreeSet<String> = match &config.dep_info_files {
            Some(files) => {
                let listed: BTreeSet<String> = files
                    .iter()
                    .map(|f| path_text(&normalize_path(f, cwd)))
                    .collect();
                for f in listed
                    .iter()
                    .filter(|f| f.ends_with(".rs") && !read.contains(*f))
                {
                    self.notes.push(ExtractNote {
                        kind: ExtractNoteKind::UnparsedSourceFile,
                        message: format!("{f} is a Source_File in the dep-info that the walk did not reach; the functions it holds are not in the model"),
                        span: None,
                    });
                }
                for f in read.iter().filter(|f| !listed.contains(*f)) {
                    self.notes.push(ExtractNote {
                        kind: ExtractNoteKind::NotInDepInfo,
                        message: format!("{f} was read by the walk but is not in the dep-info; it is not a Source_File"),
                        span: None,
                    });
                }
                listed
            }
            None => read,
        };
        let modules = self
            .modules
            .into_values()
            .map(|mut m| {
                if m.file.as_ref().is_some_and(|f| !source_files.contains(f)) {
                    m.file = None;
                }
                m
            })
            .collect();
        let mut model = SourceModel {
            source_files,
            modules,
            functions: self.functions,
            elements: self.elements,
            trusted_items: self.trusted_items,
        };
        model.normalize();
        Extraction {
            model,
            notes: self.notes,
        }
    }
}

/// The last path segment of a macro invocation.
pub(super) fn macro_name(mac: &vs::Macro) -> String {
    mac.path
        .segments
        .last()
        .map(|s| s.ident.to_string())
        .unwrap_or_default()
}

/// A path as written without its generic and parenthesized arguments, so
/// `a::Tr<b::C>` is `a::Tr` and `Fn(x::Y) -> z::W` is `Fn`: the `::` inside
/// the arguments are not separators of the path.
fn path_without_arguments(path: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth = depth.saturating_sub(1),
            '-' if chars.peek() == Some(&'>') => {
                if depth == 0 {
                    break;
                }
                chars.next();
            }
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Upstream `syn` attributes as `verus_syn` attributes, outer and inner.
fn vs_attrs(attrs: &[syn::Attribute]) -> Vec<vs::Attribute> {
    attrs
        .iter()
        .filter_map(|a| {
            let toks = quote::ToTokens::to_token_stream(a);
            let parse = match a.style {
                syn::AttrStyle::Outer => vs::Attribute::parse_outer,
                syn::AttrStyle::Inner(_) => vs::Attribute::parse_inner,
            };
            vs::parse::Parser::parse2(parse, toks)
                .ok()
                .and_then(|mut v| v.pop())
        })
        .collect()
}

/// The value of a `#[path = "..."]` attribute.
fn path_attr(attrs: &[vs::Attribute]) -> Option<String> {
    attrs
        .iter()
        .find(|a| a.path().is_ident("path"))
        .and_then(|a| match &a.meta {
            vs::Meta::NameValue(nv) => match &nv.value {
                vs::Expr::Lit(vs::ExprLit {
                    lit: vs::Lit::Str(s),
                    ..
                }) => Some(s.value()),
                _ => None,
            },
            _ => None,
        })
}

/// What a `#[path]` in this context is relative to: the file's directory
/// outside inline modules, the inline modules' directory inside (rustc's
/// module directory, without a non-mod-rs file's own name).
fn path_base(ctx: &Ctx) -> &Path {
    if ctx.inline_depth == 0 {
        &ctx.file_dir
    } else {
        &ctx.dir
    }
}

/// The directory of an inline module's file modules: its name under the
/// enclosing directory, or for `#[path = "p"] mod m { .. }` the directory
/// `p`, as rustc reads a `#[path]` on an inline module.
fn inline_dir(ctx: &Ctx, ident: &str, attrs: &[vs::Attribute]) -> PathBuf {
    match path_attr(attrs) {
        Some(p) => normalize_path(Path::new(&p), path_base(ctx)),
        None => ctx.dir.join(ident),
    }
}

/// `true`, in parentheses or not: a clause Verus's `mk_and` leaves out.
fn is_literal_true(e: &vs::Expr) -> bool {
    match e {
        vs::Expr::Lit(vs::ExprLit {
            lit: vs::Lit::Bool(b),
            ..
        }) => b.value,
        vs::Expr::Paren(p) => is_literal_true(&p.expr),
        vs::Expr::Group(g) => is_literal_true(&g.expr),
        _ => false,
    }
}
