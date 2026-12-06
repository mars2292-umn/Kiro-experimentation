//! rsk-macros: the `rsk::app!` front end, which delegates to `rsk-gen`
//! (task 10.2, 10.5). Every Flight_Build compiles this crate for the host,
//! so PR-36 applies to it and to its dependencies.
//!
//! `rsk::app! { ... }` in the declaration crate validates the
//! App_Declaration (R21, R22; every violation is a compile error at the
//! span of the offending item naming the PR identifier, R21.4) and
//! exports two kinds of `macro_rules!` manifests:
//!
//! - `rsk_system!()` for the system crate: `CONFIG`, `LAYOUT`, the
//!   `System` implementation (R24.1);
//! - `rsk_partition_<name>!()` for each Partition crate: Resource cells,
//!   Context types, and Job wrappers.
//!
//! The proc-macro writes no files (R59); the `rsk-gen` CLI produces the
//! Task_Model and the linker script from the same source and parser, and
//! the Config_Checker compares the two (R26).
#![forbid(unsafe_code)]

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};

#[proc_macro]
pub fn app(input: TokenStream) -> TokenStream {
    expand(input.into()).into()
}

fn expand(input: TokenStream2) -> TokenStream2 {
    let parsed = match rsk_gen::syntax::parse_app(input) {
        Ok(p) => p,
        Err(e) => return e.to_compile_error(),
    };
    let outputs = match rsk_gen::outputs(&parsed.decl, "rsk-system") {
        Ok(o) => o,
        Err(diagnostics) => {
            let errors = parsed.spans.resolve(&diagnostics);
            let mut out = TokenStream2::new();
            for e in errors {
                out.extend(syn::Error::new(e.span, e.message).to_compile_error());
            }
            return out;
        }
    };
    let system: TokenStream2 = match outputs.system_source.parse() {
        Ok(t) => t,
        Err(e) => return syn::Error::new(proc_macro2::Span::call_site(), format!("rsk-gen produced unparsable code: {e}")).to_compile_error(),
    };
    let mut out = quote! {
        /// The system crate manifest (R24.1): expands to `CONFIG`, `LAYOUT`,
        /// and the `System` implementation. Invoke once at the root of the
        /// system crate, which depends on `rsk-kernel` and every Partition crate.
        #[macro_export]
        macro_rules! rsk_system {
            () => { #system };
        }
    };
    for (name, source) in &outputs.partition_sources {
        let mac = format_ident!("rsk_partition_{}", name);
        let body: TokenStream2 = match source.parse() {
            Ok(t) => t,
            Err(e) => return syn::Error::new(proc_macro2::Span::call_site(), format!("rsk-gen produced unparsable code for Partition `{name}`: {e}")).to_compile_error(),
        };
        let doc = format!("The manifest of Partition `{name}`: Resource cells, Context types, and Job wrappers. Invoke once at the root of the Partition crate.");
        out.extend(quote! {
            #[doc = #doc]
            #[macro_export]
            macro_rules! #mac {
                () => { #body };
            }
        });
    }
    out
}

/// `#[derive(rsk::Plain)]` (task 21.4; R42.1): implements `rsk::Plain` for
/// a `#[repr(C)]` or `#[repr(transparent)]` struct each of whose fields is
/// itself `Plain`, so that the type holds no reference, raw pointer,
/// function pointer, or interior mutability and every bit pattern of its
/// size is a value of it (the primitives and arrays of `Plain` types are
/// the base cases; `bool`, `char`, enums, and references are not `Plain`,
/// and a field of such a type is a trait-bound error naming it). Enums,
/// unions, generic structs, structs with padding bytes (2026-12-04) and
/// structs without a defined layout are rejected: the bytes
/// cross a Partition boundary as the Kernel copies them, so their layout
/// is part of the interface. The `unsafe impl` is the derive's, inside the
/// `rsk` boundary (PR-20): a Partition crate keeps `#![forbid(unsafe_code)]`.
#[proc_macro_derive(Plain)]
pub fn derive_plain(item: TokenStream) -> TokenStream {
    let input = syn::parse_macro_input!(item as syn::DeriveInput);
    match plain::expand(&input) {
        Ok(t) => t.into(),
        Err(e) => e.to_compile_error().into(),
    }
}

mod plain {
    use proc_macro2::TokenStream;
    use quote::quote;
    use syn::{Data, DeriveInput, Fields, Meta};

    pub fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
        let name = &input.ident;
        let fields = match &input.data {
            Data::Struct(s) => match &s.fields {
                Fields::Named(f) => f.named.iter().map(|f| f.ty.clone()).collect::<Vec<_>>(),
                Fields::Unnamed(f) => f.unnamed.iter().map(|f| f.ty.clone()).collect::<Vec<_>>(),
                Fields::Unit => Vec::new(),
            },
            Data::Enum(_) => return Err(syn::Error::new_spanned(name, "R42.1: `Plain` cannot be derived for an enum: not every bit pattern of its size is a value (declare a `#[repr(C)]` struct of `Plain` fields for the message)")),
            Data::Union(_) => return Err(syn::Error::new_spanned(name, "R42.1: `Plain` cannot be derived for a union")),
        };
        let mut layout = false;
        for attr in &input.attrs {
            if attr.path().is_ident("repr") {
                if let Meta::List(list) = &attr.meta {
                    let text = list.tokens.to_string();
                    if text.split(',').any(|r| matches!(r.trim(), "C" | "transparent")) {
                        layout = true;
                    }
                }
            }
        }
        if !layout {
            return Err(syn::Error::new_spanned(name, "R42.1: a `Plain` message type must be `#[repr(C)]` or `#[repr(transparent)]`: its bytes cross a Partition boundary as the Kernel copies them, so their layout is part of the interface"));
        }
        // 2026-12-04 (the audit's finding): no padding. The message is
        // written into the word buffer as a value of its type, which leaves
        // padding bytes undefined, and the Kernel copies every byte of the
        // buffer to the receiving Partition. The size must be the sum of
        // the fields' sizes; the test is a constant of the deriving crate,
        // so a generic type, whose layout is not known here, is refused.
        if !input.generics.params.is_empty() {
            return Err(syn::Error::new_spanned(&input.generics, "R42.1: a `Plain` message type cannot be generic: that it has no padding bytes cannot be checked where it is declared"));
        }
        let sizes = fields.iter().map(|ty| quote!(+ ::core::mem::size_of::<#ty>()));
        let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
        let mut bounds = Vec::new();
        for ty in &fields {
            bounds.push(quote!(#ty: ::rsk::Plain));
        }
        let where_all = match where_clause {
            Some(w) if !w.predicates.is_empty() => quote!(#w, #(#bounds),*),
            _ if bounds.is_empty() => quote!(),
            _ => quote!(where #(#bounds),*),
        };
        let checks = fields.iter().map(|ty| quote!(__rsk_plain_field::<#ty>();));
        // SAFETY (UJ-060): the emitted `unsafe impl Plain` holds for a
        // `#[repr(C)]` or `#[repr(transparent)]` struct whose every field is
        // `Plain` (the where-clause and the field assertions make the
        // compiler check it in the deriving crate): the bytes are those of
        // `Plain` fields, every bit pattern of which is a value, with no
        // padding between or after them (the size assertion below), and no
        // field holds a reference, pointer, or interior mutability.
        Ok(quote! {
            const _: () = {
                fn __rsk_plain_field<T: ::rsk::Plain>() {}
                #[allow(dead_code)]
                fn __rsk_plain_fields #impl_generics () #where_all { #(#checks)* }
                assert!(
                    ::core::mem::size_of::<#name>() == 0 #(#sizes)*,
                    "R42.1: a `Plain` message type must have no padding bytes: order or widen its fields so that its size is the sum of theirs"
                );
            };
            unsafe impl #impl_generics ::rsk::Plain for #name #ty_generics #where_all {}
        })
    }
}

/// `#[rsk::bounds('label = BOUND, ...)]` (R35, PR-16): the Loop_Bound_Annotation
/// of the labelled loops of one function. Each bound is an integer
/// constant or an expression over compile-time constants and
/// Generated_Config constants (R35.5); each label must name a loop of the
/// function. The Profile_Lint (`rsk-lint`) reads the annotation from the
/// source and exports it (R35.3); instrumented builds are task 14.3.
///
/// The attribute expands to the function with one addition (the audit's
/// low finding 40, 2026-12-05): for every bound that names something (a
/// path), a constant item at the head of the body that evaluates the
/// bound, so that the compiler refuses a bound that is not a
/// compile-time constant. The check of the bound's form is by spelling
/// (a name in capitals counts as a constant), and until this date a
/// parameter or a `let` spelled in capitals passed as one. A bound of
/// literals alone adds nothing to the function.
#[proc_macro_attribute]
pub fn bounds(args: TokenStream, item: TokenStream) -> TokenStream {
    let item2: TokenStream2 = item.clone().into();
    match bounds::check(args.into(), item2) {
        // The labels exist for the annotation and the Profile_Lint, not for
        // `break`/`continue`; `unused_labels` is a rustc lint, not a
        // Profile_Lint lint (R3.4), so allowing it here lowers nothing.
        Ok(named) => {
            let item: TokenStream2 = item.into();
            bounds::expand(item, &named).into()
        }
        Err(e) => e.to_compile_error().into(),
    }
}

mod bounds {
    use proc_macro2::TokenStream;
    use syn::parse::{Parse, ParseStream};
    use syn::punctuated::Punctuated;
    use syn::{Expr, Lifetime, Token};

    struct Bound {
        label: Lifetime,
        expr: Expr,
    }

    impl Parse for Bound {
        fn parse(input: ParseStream) -> syn::Result<Self> {
            let label: Lifetime = input.parse()?;
            input.parse::<Token![=]>()?;
            let expr: Expr = input.parse()?;
            Ok(Bound { label, expr })
        }
    }

    struct Bounds(Punctuated<Bound, Token![,]>);

    impl Parse for Bounds {
        fn parse(input: ParseStream) -> syn::Result<Self> {
            Ok(Bounds(Punctuated::parse_terminated(input)?))
        }
    }

    /// R35.5: an integer literal, a constant path (`N`, `Config::MAX`,
    /// `u32::MAX`), a cast, or arithmetic over those.
    pub fn constant_expr(e: &Expr) -> bool {
        match e {
            Expr::Lit(l) => matches!(l.lit, syn::Lit::Int(_)),
            Expr::Path(p) => p.path.segments.last().is_some_and(|s| {
                let name = s.ident.to_string();
                name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
            }),
            Expr::Paren(p) => constant_expr(&p.expr),
            Expr::Group(g) => constant_expr(&g.expr),
            Expr::Cast(c) => constant_expr(&c.expr),
            // 2026-12-05: a dereference is not arithmetic over constants.
            Expr::Unary(u) => !matches!(u.op, syn::UnOp::Deref(_)) && constant_expr(&u.expr),
            Expr::Binary(b) => {
                matches!(b.op, syn::BinOp::Add(_) | syn::BinOp::Sub(_) | syn::BinOp::Mul(_) | syn::BinOp::Div(_) | syn::BinOp::Rem(_) | syn::BinOp::Shl(_) | syn::BinOp::Shr(_))
                    && constant_expr(&b.left)
                    && constant_expr(&b.right)
            }
            _ => false,
        }
    }

    /// Whether the bound names anything: a bound of literals alone is a
    /// constant by its form.
    fn names_something(e: &Expr) -> bool {
        match e {
            Expr::Path(_) => true,
            Expr::Paren(p) => names_something(&p.expr),
            Expr::Group(g) => names_something(&g.expr),
            Expr::Cast(c) => names_something(&c.expr),
            Expr::Unary(u) => names_something(&u.expr),
            Expr::Binary(b) => names_something(&b.left) || names_something(&b.right),
            _ => false,
        }
    }

    /// The function with, at the head of its body, one constant item per
    /// bound in `named`: the compiler evaluates each bound as a constant
    /// and refuses one that is not (a parameter, a local, a mutable
    /// static), whatever its spelling.
    pub fn expand(item: TokenStream, named: &[Expr]) -> TokenStream {
        if named.is_empty() {
            return quote::quote!(#[allow(unused_labels)] #item);
        }
        let Ok(mut f) = syn::parse2::<syn::ItemFn>(item.clone()) else {
            return quote::quote!(#[allow(unused_labels)] #item);
        };
        for (i, e) in named.iter().enumerate() {
            let check: syn::Stmt = syn::parse_quote! {
                // PR-16 (R35.5): this bound must be a compile-time constant.
                const _: () = {
                    let _ = #e;
                };
            };
            f.block.stmts.insert(i, check);
        }
        quote::quote!(#[allow(unused_labels)] #f)
    }

    fn labels_of(f: &syn::ItemFn) -> Vec<String> {
        let mut out = Vec::new();
        collect_labels(&f.block.to_token_stream(), &mut out);
        out
    }

    use quote::ToTokens;

    /// Every `'label:` before `for`/`while`/`loop` in the token stream.
    fn collect_labels(ts: &TokenStream, out: &mut Vec<String>) {
        let tokens: Vec<proc_macro2::TokenTree> = ts.clone().into_iter().collect();
        for (i, t) in tokens.iter().enumerate() {
            match t {
                proc_macro2::TokenTree::Group(g) => collect_labels(&g.stream(), out),
                proc_macro2::TokenTree::Punct(p) if p.as_char() == '\'' => {
                    if let (Some(proc_macro2::TokenTree::Ident(name)), Some(proc_macro2::TokenTree::Punct(colon))) = (tokens.get(i + 1), tokens.get(i + 2)) {
                        if colon.as_char() == ':' {
                            if let Some(proc_macro2::TokenTree::Ident(kw)) = tokens.get(i + 3) {
                                if kw == "for" || kw == "while" || kw == "loop" {
                                    out.push(format!("'{name}"));
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Checks the annotation; returns the bounds that name something, for
    /// `expand`.
    pub fn check(args: TokenStream, item: TokenStream) -> syn::Result<Vec<Expr>> {
        let bounds: Bounds = syn::parse2(args)?;
        let f: syn::ItemFn = syn::parse2(item).map_err(|e| syn::Error::new(e.span(), format!("PR-16: `#[rsk::bounds]` applies to a function: {e}")))?;
        let labels = labels_of(&f);
        for b in &bounds.0 {
            if !constant_expr(&b.expr) {
                return Err(syn::Error::new_spanned(&b.expr, format!("PR-16 (R35.5): the bound of `{}` must be an integer constant or an expression over compile-time constants", b.label)));
            }
            if !labels.contains(&b.label.to_string()) {
                return Err(syn::Error::new_spanned(&b.label, format!("PR-16: `{}` names no labelled loop of `{}`", b.label, f.sig.ident)));
            }
        }
        Ok(bounds.0.iter().filter(|b| names_something(&b.expr)).map(|b| b.expr.clone()).collect())
    }
}
