//! The syntax-directed checks over one parsed file.

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Item, Meta};

use crate::core_subset::{lookup, Item as CoreItem};
use crate::{cfg, config, verus, Finding, LoopRecord, Scope};

struct FnCtx {
    name: String,
    /// `#[rsk::bounds]`: label -> (bound text, constant?).
    bounds: Vec<(String, String, bool)>,
    used: Vec<String>,
    is_method: bool,
    /// The function's return type is `!` (audit of 2026-12-22, H10).
    diverges: bool,
    /// The names the function binds (parameters, `let`, patterns), and
    /// for each whether every binding of it starts at a value that is
    /// not below zero (`Locals`), with the place of the binding.
    locals: Vec<(String, bool, (usize, usize))>,
}

/// The bindings of a function (audit of 2026-12-20, M9). A derived bound
/// reads names: one in capitals is taken for a compile-time constant, and
/// a counter is taken to start at zero or above. Both are checked against
/// what the function itself binds: a bound that names a local is not a
/// constant, and a counter is counted from a start that is visibly not
/// negative (an integer literal without a sign, an unsigned type on the
/// binding, or a cast to one).
#[derive(Default)]
struct Locals {
    found: Vec<(String, bool, (usize, usize))>,
}

impl Locals {
    fn unsigned(ty: &syn::Type) -> bool {
        matches!(ty, syn::Type::Path(p) if p.path.segments.last().is_some_and(|s| matches!(s.ident.to_string().as_str(), "u8" | "u16" | "u32" | "u64" | "u128" | "usize")))
    }
    fn not_negative(e: &Expr) -> bool {
        match e {
            Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(_), .. }) => true,
            Expr::Cast(c) => Self::unsigned(&c.ty),
            Expr::Paren(p) => Self::not_negative(&p.expr),
            _ => false,
        }
    }
    fn names(p: &syn::Pat, out: &mut Vec<(String, (usize, usize))>) {
        struct N<'a>(&'a mut Vec<(String, (usize, usize))>);
        impl<'ast, 'a> Visit<'ast> for N<'a> {
            fn visit_pat_ident(&mut self, p: &'ast syn::PatIdent) {
                let at = p.ident.span().start();
                self.0.push((p.ident.to_string(), (at.line, at.column)));
                visit::visit_pat_ident(self, p);
            }
        }
        N(out).visit_pat(p);
    }
    fn bind(&mut self, p: &syn::Pat, good: bool) {
        // `x` or `x: T` alone binds one name whose start is known; any
        // other pattern binds its names with a start this reads nothing of.
        let (inner, typed) = match p {
            syn::Pat::Type(t) => (&*t.pat, Self::unsigned(&t.ty)),
            other => (other, false),
        };
        let simple = matches!(inner, syn::Pat::Ident(i) if i.subpat.is_none() && i.by_ref.is_none());
        let mut names = Vec::new();
        Self::names(p, &mut names);
        for (n, at) in names {
            self.found.push((n, simple && (good || typed), at));
        }
    }
}

impl<'ast> Visit<'ast> for Locals {
    fn visit_local(&mut self, l: &'ast syn::Local) {
        let good = l.init.as_ref().is_some_and(|i| i.diverge.is_none() && Self::not_negative(&i.expr));
        self.bind(&l.pat, good);
        visit::visit_local(self, l);
    }
    fn visit_fn_arg(&mut self, a: &'ast syn::FnArg) {
        if let syn::FnArg::Typed(t) = a {
            let whole = syn::Pat::Type(t.clone());
            self.bind(&whole, false);
        }
        visit::visit_fn_arg(self, a);
    }
    fn visit_arm(&mut self, a: &'ast syn::Arm) {
        self.bind(&a.pat, false);
        visit::visit_arm(self, a);
    }
    fn visit_expr_for_loop(&mut self, f: &'ast syn::ExprForLoop) {
        self.bind(&f.pat, false);
        visit::visit_expr_for_loop(self, f);
    }
    fn visit_expr_let(&mut self, l: &'ast syn::ExprLet) {
        self.bind(&l.pat, false);
        visit::visit_expr_let(self, l);
    }
    fn visit_expr_closure(&mut self, c: &'ast syn::ExprClosure) {
        for p in &c.inputs {
            self.bind(p, false);
        }
        visit::visit_expr_closure(self, c);
    }
}

/// The identifiers of a bound's text.
fn idents_of(text: &str) -> Vec<String> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty() && !w.chars().next().is_some_and(|c| c.is_ascii_digit())).map(str::to_string).collect()
}

pub struct Linter<'a> {
    file: String,
    scope: Scope,
    items: &'a [CoreItem],
    fns: Vec<FnCtx>,
    pub findings: Vec<Finding>,
    pub loops: Vec<LoopRecord>,
    /// Application code of this file names one of the Kernel's two loop
    /// functions otherwise than by a call through a path (`kernel_names`).
    own_idle: bool,
    /// The types this file defines that hold an interior-mutable type,
    /// directly or through another of them (`interior_types`).
    interior: Vec<String>,
    /// The functions of the Application that return `!`, by name: those
    /// the caller gave (the other files of the run) and this file's own
    /// (`never_fns`). Application and generated code only.
    never: Vec<String>,
}

/// Whether a signature's return type is `!`.
fn returns_never(sig: &syn::Signature) -> bool {
    matches!(&sig.output, syn::ReturnType::Type(_, t) if matches!(**t, syn::Type::Never(_)))
}

/// The functions of a file that return `!` (audit of 2026-12-22, H10), by
/// name: free functions, methods and trait methods outside items the
/// Flight_Build's cfg excludes, and functions written in a macro's tokens
/// (`verus!`), found there as `fn NAME .. -> !`.
pub fn never_fns(file: &syn::File) -> Vec<String> {
    let mut v = NeverFns::default();
    for item in &file.items {
        v.visit_item(item);
    }
    v.found.sort();
    v.found.dedup();
    v.found
}

#[derive(Default)]
struct NeverFns {
    found: Vec<String>,
}

impl<'ast> Visit<'ast> for NeverFns {
    fn visit_item(&mut self, i: &'ast Item) {
        if !cfg_excludes(item_attrs(i)) {
            visit::visit_item(self, i);
        }
    }
    fn visit_signature(&mut self, sig: &'ast syn::Signature) {
        if returns_never(sig) {
            self.found.push(sig.ident.to_string());
        }
    }
    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if !cfg_excludes(&f.attrs) {
            visit::visit_impl_item_fn(self, f);
        }
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        verus::never_fns(&m.tokens, &mut self.found);
    }
}

/// The names an interior-mutable type is known by (PR-05).
const INTERIOR: [&str; 5] = ["Cell", "RefCell", "UnsafeCell", "OnceCell", "ResourceCell"];

/// Whether the text of a type names an interior-mutable type, or one of `more`.
fn names_interior(ty: &str, more: &[String]) -> bool {
    ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| INTERIOR.contains(&w) || w.contains("Atomic") || more.iter().any(|m| m == w))
}

/// The type definitions of a file: (name, the text of what it holds).
#[derive(Default)]
struct TypeDefs {
    found: Vec<(String, String)>,
}

impl<'ast> Visit<'ast> for TypeDefs {
    fn visit_item_struct(&mut self, i: &'ast syn::ItemStruct) {
        self.found.push((i.ident.to_string(), i.fields.to_token_stream().to_string()));
        visit::visit_item_struct(self, i);
    }
    fn visit_item_enum(&mut self, i: &'ast syn::ItemEnum) {
        self.found.push((i.ident.to_string(), i.variants.to_token_stream().to_string()));
        visit::visit_item_enum(self, i);
    }
    fn visit_item_union(&mut self, i: &'ast syn::ItemUnion) {
        self.found.push((i.ident.to_string(), i.fields.to_token_stream().to_string()));
        visit::visit_item_union(self, i);
    }
    fn visit_item_type(&mut self, i: &'ast syn::ItemType) {
        self.found.push((i.ident.to_string(), i.ty.to_token_stream().to_string()));
        visit::visit_item_type(self, i);
    }
}

fn line_of<T: Spanned>(t: &T) -> usize {
    t.span().start().line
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
        // 2026-12-05 (the audit's low finding 40): as `#[rsk::bounds]`, a
        // dereference is not arithmetic over constants. That a name in
        // capitals is a compile-time constant is the attribute's check, by
        // the compiler; this function reads the spelling only.
        Expr::Unary(u) => !matches!(u.op, syn::UnOp::Deref(_)) && constant_expr(&u.expr),
        Expr::Binary(b) => {
            matches!(b.op, syn::BinOp::Add(_) | syn::BinOp::Sub(_) | syn::BinOp::Mul(_) | syn::BinOp::Div(_) | syn::BinOp::Rem(_) | syn::BinOp::Shl(_) | syn::BinOp::Shr(_))
                && constant_expr(&b.left)
                && constant_expr(&b.right)
        }
        Expr::MethodCall(m) if m.method == "len" && m.args.is_empty() => constant_expr(&m.receiver),
        _ => false,
    }
}

fn text(e: &Expr) -> String {
    e.to_token_stream().to_string().replace(" :: ", "::").replace(" ..", "..").replace(".. ", "..")
}

/// A `while` condition is bounded when some conjunct is `i < N` or
/// `i <= N` (or `N > i`, `N >= i`) with a local variable `i` and a
/// constant `N`: a counter against a constant. A comparison of a
/// computed value (`now() - start < N`) is not an iteration count.
/// Each such conjunct is returned with its counter's name; the loop is
/// bounded by one whose counter the body advances (`advances`). With
/// `<=` the count from zero is one more than the constant.
fn bounded_condition(e: &Expr, out: &mut Vec<(String, String, Option<String>)>) {
    fn local(e: &Expr) -> Option<String> {
        match e {
            Expr::Path(p) if p.path.segments.len() == 1 && !constant_expr(e) => Some(p.path.segments[0].ident.to_string()),
            Expr::Cast(c) => local(&c.expr),
            Expr::Paren(p) => local(&p.expr),
            _ => None,
        }
    }
    fn more(e: &Expr) -> String {
        match e {
            Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) if n.base10_parse::<u64>().is_ok_and(|v| v < u64::MAX) => (n.base10_parse::<u64>().unwrap_or(0) + 1).to_string(),
            Expr::Path(_) | Expr::Lit(_) => format!("{} + 1", text(e)),
            _ => format!("({}) + 1", text(e)),
        }
    }
    match e {
        Expr::Paren(p) => bounded_condition(&p.expr, out),
        Expr::Group(g) => bounded_condition(&g.expr, out),
        Expr::Binary(b) => match b.op {
            syn::BinOp::And(_) => {
                bounded_condition(&b.left, out);
                bounded_condition(&b.right, out);
            }
            syn::BinOp::Lt(_) | syn::BinOp::Le(_) if constant_expr(&b.right) => {
                if let Some(i) = local(&b.left) {
                    out.push(if matches!(b.op, syn::BinOp::Lt(_)) { (i, text(&b.right), Some(text(&b.right))) } else { (i, more(&b.right), None) });
                }
            }
            syn::BinOp::Gt(_) | syn::BinOp::Ge(_) if constant_expr(&b.left) => {
                if let Some(i) = local(&b.right) {
                    out.push(if matches!(b.op, syn::BinOp::Gt(_)) { (i, text(&b.left), Some(text(&b.left))) } else { (i, more(&b.left), None) });
                }
            }
            _ => {}
        },
        _ => {}
    }
}

/// Whether every pass of a `while` body advances the counter `i` or
/// leaves the loop (audit of 2026-12-03: `while i < N` was taken as
/// bounded by `N` with no look at the body). Read on the syntax: each
/// path through the body reaches an increment of `i` by an integer
/// literal above zero (`i += k`, `i = i + k`, and under `i < N`
/// `i = i.saturating_add(k)` and `i = i.wrapping_add(1)`), a write of the limit itself (`i = N`
/// under `i < N`), a `break` or a `return`, with no `continue` before
/// it. The body's tokens hold no other write of `i`, no `&mut i`, no
/// `let i`, and no macro other than an assertion that is given `i`.
fn advances(body: &syn::Block, i: &str, limit: Option<&str>) -> bool {
    fn is(e: &Expr, i: &str) -> bool {
        match e {
            Expr::Path(p) => p.path.is_ident(i),
            Expr::Paren(p) => is(&p.expr, i),
            _ => false,
        }
    }
    fn step(e: &Expr) -> bool {
        match e {
            Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) => n.base10_parse::<u128>().is_ok_and(|v| v > 0),
            Expr::Paren(p) => step(&p.expr),
            _ => false,
        }
    }
    fn one(e: &Expr) -> bool {
        match e {
            Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) => n.base10_parse::<u128>().is_ok_and(|v| v == 1),
            Expr::Paren(p) => one(&p.expr),
            _ => false,
        }
    }
    /// A write that never lowers the counter below its next value.
    fn good_write(e: &Expr, i: &str, limit: Option<&str>) -> bool {
        match e {
            Expr::Binary(b) if matches!(b.op, syn::BinOp::AddAssign(_)) => is(&b.left, i) && step(&b.right),
            Expr::Assign(a) if is(&a.left, i) => match &*a.right {
                Expr::Binary(b) if matches!(b.op, syn::BinOp::Add(_)) => (is(&b.left, i) && step(&b.right)) || (is(&b.right, i) && step(&b.left)),
                // `saturating_add` under `i < N` only: under `i <= N` it
                // stays at the type's largest value and the loop never
                // ends. `wrapping_add` under `i < N` and by 1 only: a
                // larger step can wrap past the limit to a small value,
                // and under `i <= MAX` every value passes. Until
                // 2026-12-21 both were admitted in every form (audit of
                // 2026-12-20, M9).
                Expr::MethodCall(m) if m.method == "saturating_add" => limit.is_some() && is(&m.receiver, i) && m.args.len() == 1 && step(&m.args[0]),
                Expr::MethodCall(m) if m.method == "wrapping_add" => limit.is_some() && is(&m.receiver, i) && m.args.len() == 1 && one(&m.args[0]),
                r => limit.is_some_and(|l| text(r) == l),
            },
            _ => false,
        }
    }
    #[derive(Clone, Copy, PartialEq)]
    enum Flow {
        /// The counter is advanced, or the loop is left, on every path.
        Done,
        Open,
    }
    fn has_ident(tokens: TokenStream, name: &str) -> bool {
        tokens.into_iter().any(|t| match t {
            proc_macro2::TokenTree::Group(g) => has_ident(g.stream(), name),
            proc_macro2::TokenTree::Ident(id) => id == name,
            _ => false,
        })
    }
    fn block(b: &syn::Block, i: &str, limit: Option<&str>) -> Flow {
        for s in &b.stmts {
            let syn::Stmt::Expr(e, _) = s else {
                if has_ident(s.to_token_stream(), "continue") {
                    return Flow::Open;
                }
                continue;
            };
            if flow(e, i, limit) == Flow::Done {
                return Flow::Done;
            }
            if has_ident(e.to_token_stream(), "continue") {
                return Flow::Open;
            }
        }
        Flow::Open
    }
    fn flow(e: &Expr, i: &str, limit: Option<&str>) -> Flow {
        match e {
            _ if good_write(e, i, limit) => Flow::Done,
            Expr::Break(_) | Expr::Return(_) => Flow::Done,
            Expr::Paren(p) => flow(&p.expr, i, limit),
            Expr::Block(b) => block(&b.block, i, limit),
            Expr::Unsafe(u) => block(&u.block, i, limit),
            Expr::If(f) => match &f.else_branch {
                Some((_, other)) if block(&f.then_branch, i, limit) == Flow::Done => flow(other, i, limit),
                _ => Flow::Open,
            },
            Expr::Match(m) if !m.arms.is_empty() => {
                if m.arms.iter().all(|a| flow(&a.body, i, limit) == Flow::Done) {
                    Flow::Done
                } else {
                    Flow::Open
                }
            }
            _ => Flow::Open,
        }
    }
    /// The writes of `i` that `good_write` admits, anywhere in the body.
    struct Good<'a> {
        i: &'a str,
        limit: Option<&'a str>,
        count: usize,
    }
    impl<'ast, 'a> Visit<'ast> for Good<'a> {
        fn visit_expr(&mut self, e: &'ast Expr) {
            if good_write(e, self.i, self.limit) {
                self.count += 1;
            }
            visit::visit_expr(self, e);
        }
    }
    /// The writes of `i` in a token stream, and whether a form that could
    /// write it in a way this scan does not count is present.
    fn writes(tokens: TokenStream, i: &str, count: &mut usize, opaque: &mut bool) {
        let ts: Vec<proc_macro2::TokenTree> = tokens.into_iter().collect();
        for (k, t) in ts.iter().enumerate() {
            match t {
                proc_macro2::TokenTree::Group(g) => {
                    let of_macro = k >= 2 && matches!(&ts[k - 1], proc_macro2::TokenTree::Punct(p) if p.as_char() == '!');
                    if of_macro {
                        let name = match &ts[k - 2] {
                            proc_macro2::TokenTree::Ident(id) => id.to_string(),
                            _ => String::new(),
                        };
                        let asserting = matches!(name.as_str(), "assert" | "assert_eq" | "assert_ne" | "debug_assert" | "debug_assert_eq" | "debug_assert_ne" | "proof_assert" | "matches" | "snapshot" | "pearlite");
                        if !asserting && has_ident(g.stream(), i) {
                            *opaque = true;
                        }
                    }
                    writes(g.stream(), i, count, opaque);
                }
                // A field of the counter's name (`x.i = ..`) is not the counter.
                proc_macro2::TokenTree::Ident(id) if id == i && !(k >= 1 && matches!(&ts[k - 1], proc_macro2::TokenTree::Punct(p) if p.as_char() == '.')) => {
                    let mut op = String::new();
                    let mut j = k + 1;
                    while let Some(proc_macro2::TokenTree::Punct(p)) = ts.get(j) {
                        op.push(p.as_char());
                        if p.spacing() == proc_macro2::Spacing::Alone {
                            break;
                        }
                        j += 1;
                    }
                    if matches!(op.as_str(), "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "&=" | "|=" | "^=") {
                        *count += 1;
                    }
                    let before = |n: usize| match k.checked_sub(n).and_then(|x| ts.get(x)) {
                        Some(proc_macro2::TokenTree::Ident(b)) => b.to_string(),
                        Some(proc_macro2::TokenTree::Punct(p)) => p.as_char().to_string(),
                        _ => String::new(),
                    };
                    if before(1) == "let" || (before(1) == "mut" && (before(2) == "let" || before(2) == "&")) {
                        *opaque = true;
                    }
                }
                // `ref mut` anywhere in the body: a binding by mutable
                // reference whose subject is written elsewhere than after
                // the keywords (`let ref mut j = i`), so the counter may
                // be written through it (audit of 2026-12-20, M9).
                proc_macro2::TokenTree::Ident(id) if id == "ref" && matches!(ts.get(k + 1), Some(proc_macro2::TokenTree::Ident(m)) if m == "mut") => {
                    *opaque = true;
                }
                _ => {}
            }
        }
    }
    if block(body, i, limit) != Flow::Done {
        return false;
    }
    let mut good = Good { i, limit, count: 0 };
    good.visit_block(body);
    let (mut count, mut opaque) = (0, false);
    writes(body.to_token_stream(), i, &mut count, &mut opaque);
    count == good.count && !opaque
}

/// The loop keyword in a macro's tokens, if one is there: `loop`,
/// `while`, or a `for` followed in the same group by `in`.
fn loop_in_tokens(tokens: &TokenStream) -> Option<(&'static str, usize)> {
    let ts: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
    for (k, t) in ts.iter().enumerate() {
        match t {
            proc_macro2::TokenTree::Group(g) => {
                if let Some(f) = loop_in_tokens(&g.stream()) {
                    return Some(f);
                }
            }
            proc_macro2::TokenTree::Ident(id) if id == "loop" => return Some(("loop", id.span().start().line)),
            proc_macro2::TokenTree::Ident(id) if id == "while" => return Some(("while", id.span().start().line)),
            proc_macro2::TokenTree::Ident(id) if id == "for" => {
                if ts[k + 1..].iter().any(|u| matches!(u, proc_macro2::TokenTree::Ident(x) if x == "in")) {
                    return Some(("for", id.span().start().line));
                }
            }
            _ => {}
        }
    }
    None
}

/// A `for` iterator with a compile-time iteration count: a range of
/// constants, or an array literal.
fn bounded_iterator(e: &Expr) -> Option<String> {
    match e {
        Expr::Paren(p) => bounded_iterator(&p.expr),
        Expr::Reference(r) => bounded_iterator(&r.expr),
        // An inclusive range has one iteration more (until 2026-12-21
        // `0..=N` was given the bound `N`; audit of 2026-12-20, M9).
        Expr::Range(r) => {
            let one_more = |b: String| if matches!(r.limits, syn::RangeLimits::Closed(_)) { format!("({b}) + 1") } else { b };
            match (&r.start, &r.end) {
                (Some(s), Some(end)) if constant_expr(s) && constant_expr(end) => Some(one_more(if text(s) == "0" { text(end) } else { format!("{} - {}", text(end), text(s)) })),
                (None, Some(end)) if constant_expr(end) => Some(one_more(text(end))),
                _ => None,
            }
        }
        Expr::Array(a) => Some(a.elems.len().to_string()),
        Expr::MethodCall(m) if matches!(m.method.to_string().as_str(), "iter" | "iter_mut" | "into_iter" | "rev") && m.args.is_empty() => bounded_iterator(&m.receiver),
        Expr::Path(_) if constant_expr(e) => Some(format!("{}.len()", text(e))),
        _ => None,
    }
}

fn cfg_excludes(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| match &a.meta {
        Meta::List(l) if l.path.is_ident("cfg") => !cfg::eval(&l.tokens),
        _ => false,
    })
}

/// The `mod x;` declarations of a file whose `cfg` excludes them from the
/// Flight_Build.
pub fn gated_modules(file: &syn::File) -> Vec<String> {
    let mut out = Vec::new();
    for i in &file.items {
        if let Item::Mod(m) = i {
            if m.content.is_none() && cfg_excludes(&m.attrs) {
                out.push(m.ident.to_string());
            }
        }
    }
    out
}

fn item_attrs(i: &Item) -> &[Attribute] {
    match i {
        Item::Const(x) => &x.attrs,
        Item::Enum(x) => &x.attrs,
        Item::ExternCrate(x) => &x.attrs,
        Item::Fn(x) => &x.attrs,
        Item::ForeignMod(x) => &x.attrs,
        Item::Impl(x) => &x.attrs,
        Item::Macro(x) => &x.attrs,
        Item::Mod(x) => &x.attrs,
        Item::Static(x) => &x.attrs,
        Item::Struct(x) => &x.attrs,
        Item::Trait(x) => &x.attrs,
        Item::TraitAlias(x) => &x.attrs,
        Item::Type(x) => &x.attrs,
        Item::Union(x) => &x.attrs,
        Item::Use(x) => &x.attrs,
        _ => &[],
    }
}

fn expr_attrs(e: &Expr) -> &[Attribute] {
    match e {
        Expr::Array(x) => &x.attrs,
        Expr::Assign(x) => &x.attrs,
        Expr::Async(x) => &x.attrs,
        Expr::Await(x) => &x.attrs,
        Expr::Binary(x) => &x.attrs,
        Expr::Block(x) => &x.attrs,
        Expr::Break(x) => &x.attrs,
        Expr::Call(x) => &x.attrs,
        Expr::Cast(x) => &x.attrs,
        Expr::Closure(x) => &x.attrs,
        Expr::Const(x) => &x.attrs,
        Expr::Continue(x) => &x.attrs,
        Expr::Field(x) => &x.attrs,
        Expr::ForLoop(x) => &x.attrs,
        Expr::Group(x) => &x.attrs,
        Expr::If(x) => &x.attrs,
        Expr::Index(x) => &x.attrs,
        Expr::Infer(x) => &x.attrs,
        Expr::Let(x) => &x.attrs,
        Expr::Lit(x) => &x.attrs,
        Expr::Loop(x) => &x.attrs,
        Expr::Macro(x) => &x.attrs,
        Expr::Match(x) => &x.attrs,
        Expr::MethodCall(x) => &x.attrs,
        Expr::Paren(x) => &x.attrs,
        Expr::Path(x) => &x.attrs,
        Expr::Range(x) => &x.attrs,
        Expr::Reference(x) => &x.attrs,
        Expr::Repeat(x) => &x.attrs,
        Expr::Return(x) => &x.attrs,
        Expr::Struct(x) => &x.attrs,
        Expr::Try(x) => &x.attrs,
        Expr::TryBlock(x) => &x.attrs,
        Expr::Tuple(x) => &x.attrs,
        Expr::Unary(x) => &x.attrs,
        Expr::Unsafe(x) => &x.attrs,
        Expr::While(x) => &x.attrs,
        Expr::Yield(x) => &x.attrs,
        _ => &[],
    }
}

/// The `#[rsk::bounds(...)]` / `#[bounds(...)]` annotations of a function.
fn bounds_of(attrs: &[Attribute]) -> Vec<(String, String, bool, usize)> {
    let mut out = Vec::new();
    for a in attrs {
        let Meta::List(l) = &a.meta else { continue };
        let is_bounds = l.path.segments.last().is_some_and(|s| s.ident == "bounds") && l.path.segments.len() <= 2 && (l.path.segments.len() == 1 || l.path.segments[0].ident == "rsk" || l.path.segments[0].ident == "rsk_macros");
        if !is_bounds {
            continue;
        }
        let parsed = l.parse_args_with(syn::punctuated::Punctuated::<Bound, syn::Token![,]>::parse_terminated);
        match parsed {
            Ok(list) => {
                for b in list {
                    out.push((b.label.to_string(), text(&b.expr), constant_expr(&b.expr), line_of(&b.expr)));
                }
            }
            Err(_) => out.push(("?".into(), l.tokens.to_string(), false, line_of(a))),
        }
    }
    out
}

/// The App_Prover's `variant(...)` among a loop's attributes, written
/// directly or under `cfg_attr(creusot, ...)`: the text inside the
/// parentheses (R35.2).
fn creusot_variant(attrs: &[Attribute]) -> Option<String> {
    for a in attrs {
        let s = a.meta.to_token_stream().to_string();
        let mut rest = s.as_str();
        while let Some(k) = rest.find("variant") {
            let before = &rest[..k];
            let after = rest[k + "variant".len()..].trim_start();
            let is_path_end = before.is_empty() || before.ends_with("::") || before.ends_with(':') || before.ends_with(' ') || before.ends_with(',') || before.ends_with('(');
            if is_path_end && after.starts_with('(') {
                let mut depth = 0usize;
                let mut end = None;
                for (i, c) in after.char_indices() {
                    match c {
                        '(' => depth += 1,
                        ')' => {
                            depth -= 1;
                            if depth == 0 {
                                end = Some(i);
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(e) = end {
                    return Some(after[1..e].split_whitespace().collect::<Vec<_>>().join(" "));
                }
            }
            rest = &rest[k + "variant".len()..];
        }
    }
    None
}

/// The bound a loop variant states: the text before its last ` - ` (the
/// variant is `<bound> - <iteration count>`, so that it is non-negative
/// under the invariant `count <= bound` and decreases by one per
/// iteration).
fn variant_bound(text: &str) -> Option<String> {
    let k = text.rfind(" - ")?;
    // A constant's logical view (`PW@`, task 21.4: the generated role
    // modules' loops) states the constant itself.
    let b = text[..k].trim().trim_end_matches('@').trim();
    if b.is_empty() { None } else { Some(b.to_string()) }
}

/// A bound's text without underscores and spaces, for comparison.
fn normalized(text: &str) -> String {
    text.chars().filter(|c| *c != '_' && !c.is_whitespace()).collect()
}

struct Bound {
    label: syn::Lifetime,
    expr: Expr,
}

impl syn::parse::Parse for Bound {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let label: syn::Lifetime = input.parse()?;
        input.parse::<syn::Token![=]>()?;
        let expr: Expr = input.parse()?;
        Ok(Bound { label, expr })
    }
}

impl<'a> Linter<'a> {
    pub fn new(file: &str, scope: Scope, items: &'a [CoreItem]) -> Linter<'a> {
        Linter { file: file.to_string(), scope, items, fns: Vec::new(), findings: Vec::new(), loops: Vec::new(), own_idle: false, interior: Vec::new(), never: Vec::new() }
    }

    /// The functions of the other Application files of the run that return
    /// `!` (`never_fns`); this file's own are added by `run`.
    pub fn with_never(mut self, names: &[String]) -> Linter<'a> {
        self.never = names.to_vec();
        self
    }

    /// Application or generated code: where a loop without an end and a
    /// function that returns `!` are judged by the rule of 2026-12-29.
    fn app_code(&self) -> bool {
        matches!(self.scope, Scope::Application | Scope::Generated)
    }

    /// PR-16 (audit of 2026-12-22, H10): a function of the Application
    /// that returns `!` is named in a function that is to return. A loop
    /// without an end is admitted in a `!` function only (`visit_expr_loop`);
    /// were such a function callable from a Task body, the Job would not
    /// end all the same. By name, over the files of the run: a call, a use
    /// as a value, a method call, a mention in a macro's tokens. Not
    /// reported: inside a function that itself returns `!`, outside any
    /// function (the declaration names the safe state by its path), and a
    /// name the function binds itself. Not covered: a `!` function of a
    /// crate outside the directories linted.
    fn never_named(&mut self, name: &str, line: usize) {
        if !self.app_code() || !self.never.iter().any(|n| n == name) {
            return;
        }
        let Some(f) = self.fns.last() else { return };
        if f.diverges || f.locals.iter().any(|(n, _, _)| n == name) {
            return;
        }
        let function = f.name.clone();
        self.err("PR-16", line, format!("`{function}` names `{name}`, a function of the Application that returns `!`: a function that is to return calls no function that does not, or its Job would not end (R35.1)"));
    }

    pub fn run(&mut self, file: &syn::File) {
        for a in &file.attrs {
            self.lint_levels(a);
        }
        // The `rsk` crate defines these constructors (and its harnesses
        // use them); no Task's code is in it.
        if matches!(self.scope, Scope::Application) && !self.file.replace('\\', "/").contains("crates/rsk/src/") {
            self.generated_constructors(file.to_token_stream());
        }
        if matches!(self.scope, Scope::Application) {
            self.kernel_names(file.to_token_stream());
            self.interior_types(file);
        }
        if self.app_code() {
            for n in never_fns(file) {
                if !self.never.contains(&n) {
                    self.never.push(n);
                }
            }
        }
        for item in &file.items {
            self.visit_item(item);
        }
    }

    /// R17.5 (audit of 2026-12-03): the constructors named `generated`
    /// (`rsk::DmaChannel::generated`, `rsk::PeekCell::generated`, and since
    /// the audit of 2026-12-20, M1, `rsk::Receipt::generated`, the evidence
    /// that opens a gate, A-P8) are the Generator's. A Task that made an EasyDMA channel of its own could
    /// pair its channel's index with another address, and `reclaim` would
    /// then take its evidence of the stop from that address. The check is
    /// on the file's tokens, so that a macro's body, an alias of the type
    /// or a use of the function as a value are all covered: the
    /// identifier does not occur in Application code at all.
    fn generated_constructors(&mut self, tokens: TokenStream) {
        for t in tokens {
            match t {
                proc_macro2::TokenTree::Group(g) => self.generated_constructors(g.stream()),
                proc_macro2::TokenTree::Ident(id) if id == "generated" => {
                    self.err("R17.5", id.span().start().line, "`generated`: a constructor of the Generator's (an EasyDMA channel or a handle of generated code) named in Partition code; a Task names a channel by a constant of `rsk_target::DMA`".to_string());
                }
                _ => {}
            }
        }
    }

    /// PR-05 (audit of 2026-12-20, low): the structs, enums, unions and
    /// type aliases of this file that hold an interior-mutable type, by
    /// its name or through another such type of the file. Until then the
    /// check read the text of a static's type only, and `static X: S` with
    /// `struct S { v: AtomicU32 }` passed. Not covered: a type defined in
    /// another file (its name says nothing here); an atomic is named in no
    /// Application code at all (PR-21), and the other interior-mutable
    /// types are not `Sync`, so a static of such a type needs an `unsafe
    /// impl`.
    fn interior_types(&mut self, file: &syn::File) {
        let mut defs = TypeDefs::default();
        defs.visit_file(file);
        loop {
            let before = self.interior.len();
            for (name, text) in &defs.found {
                if !self.interior.contains(name) && names_interior(text, &self.interior) {
                    self.interior.push(name.clone());
                }
            }
            if self.interior.len() == before {
                break;
            }
        }
    }

    /// PR-16 (audit of 2026-12-20, M9): `loop { wait_for_interrupt() }`
    /// and `loop { safe_state_idle() }` are exempt from a bound by the
    /// name of the function called, which is the Kernel's. Until
    /// 2026-12-21 a function of that name defined by the Application gave
    /// the same exemption. In Application code the two names are therefore
    /// written only as a call through a path (`hw::safe_state_idle()`): a
    /// definition, an alias, a binding or a bare call is reported, and the
    /// file then has no loop exempt by name. As for `generated`, the check
    /// is on the file's tokens. Not covered: a function of that name in a
    /// crate the Application depends on, called through its path.
    fn kernel_names(&mut self, tokens: TokenStream) {
        let ts: Vec<proc_macro2::TokenTree> = tokens.into_iter().collect();
        for (k, t) in ts.iter().enumerate() {
            match t {
                proc_macro2::TokenTree::Group(g) => self.kernel_names(g.stream()),
                proc_macro2::TokenTree::Ident(id) if id == "wait_for_interrupt" || id == "safe_state_idle" => {
                    let colon = |n: usize| k.checked_sub(n).and_then(|x| ts.get(x)).is_some_and(|t| matches!(t, proc_macro2::TokenTree::Punct(p) if p.as_char() == ':'));
                    let called = matches!(ts.get(k + 1), Some(proc_macro2::TokenTree::Group(g)) if g.delimiter() == proc_macro2::Delimiter::Parenthesis);
                    if !(colon(1) && colon(2) && called) {
                        self.own_idle = true;
                        self.err("PR-16", id.span().start().line, format!("`{id}` is the Kernel's function, by whose name a loop is exempt from a bound: Application code names it only as a call through a path, and defines, aliases or binds nothing of that name (R35.1)"));
                    }
                }
                _ => {}
            }
        }
    }

    fn err(&mut self, rule: &'static str, line: usize, message: String) {
        // One attribute can be reached twice (its item's own check and
        // the walk over every attribute): one finding.
        if self.findings.iter().any(|f| f.rule == rule && f.line == line && f.message == message) {
            return;
        }
        self.findings.push(Finding { rule, file: self.file.clone(), line, message });
    }

    fn fn_name(&self) -> String {
        self.fns.last().map(|f| f.name.clone()).unwrap_or_default()
    }

    fn enter_fn(&mut self, name: &str, attrs: &[Attribute], is_method: bool, sig: &syn::Signature, line: usize) {
        let asyncness = sig.asyncness.is_some();
        if asyncness {
            self.err("PR-09", line, format!("`{name}` is an `async` function; a Task body has exactly one Release_Point and no other suspension point (R20)"));
        }
        let mut bounds = Vec::new();
        for (label, expr, ok, bline) in bounds_of(attrs) {
            if !ok {
                self.err("PR-16", bline, format!("the bound `{expr}` of `{label}` in `{name}` is not an integer constant or an expression over compile-time constants (R35.5)"));
            }
            bounds.push((label, expr, ok));
        }
        self.fns.push(FnCtx { name: name.to_string(), bounds, used: Vec::new(), is_method, diverges: returns_never(sig), locals: Vec::new() });
    }

    fn leave_fn(&mut self, line: usize) {
        if let Some(f) = self.fns.pop() {
            for (label, _, _) in &f.bounds {
                if !f.used.contains(label) && label != "?" {
                    self.err("PR-16", line, format!("`#[rsk::bounds]` of `{}` names `{label}`, which labels no loop of the function", f.name));
                }
            }
        }
    }

    /// Whether the bound `text` names nothing the function binds itself: a
    /// local in capitals is no compile-time constant.
    fn names_no_local(&self, text: &str) -> bool {
        let Some(f) = self.fns.last() else { return true };
        !idents_of(text).iter().any(|w| f.locals.iter().any(|(n, _, _)| n == w))
    }

    /// Whether the counter `i` is bound in the function before the loop
    /// at `at` (line, column), and every such binding of that name starts
    /// at a value that is visibly not negative. A binding written after
    /// the loop is not in scope at it.
    fn starts_not_negative(&self, i: &str, at: (usize, usize)) -> bool {
        let Some(f) = self.fns.last() else { return false };
        let mut of_i = f.locals.iter().filter(|(n, _, place)| n == i && *place < at).peekable();
        of_i.peek().is_some() && of_i.all(|(_, good, _)| *good)
    }

    /// A loop outside `verus!`. `attrs` are the loop expression's own
    /// attributes, where the App_Prover's `variant` lives (R35.2).
    fn record_loop(&mut self, keyword: &str, label: Option<&syn::Label>, attrs: &[Attribute], derived: Option<String>, exempt: bool, line: usize) {
        let label = label.map(|l| l.name.to_string());
        let function = self.fn_name();
        let variant = creusot_variant(attrs);
        if let Some(l) = &label {
            if let Some(f) = self.fns.last_mut() {
                if let Some((_, expr, ok)) = f.bounds.iter().find(|(x, _, _)| x == l).cloned() {
                    f.used.push(l.clone());
                    if ok {
                        let proof = self.variant_proof(&function, line, &expr, variant);
                        self.loops.push(LoopRecord { file: self.file.clone(), line, function, label, kind: "annotated", bound: Some(expr), proof });
                    }
                    return;
                }
            }
        }
        if let Some(b) = derived {
            let proof = self.variant_proof(&function, line, &b, variant);
            self.loops.push(LoopRecord { file: self.file.clone(), line, function, label, kind: "derived", bound: Some(b), proof });
            return;
        }
        if exempt {
            self.loops.push(LoopRecord { file: self.file.clone(), line, function, label, kind: "exempt", bound: None, proof: None });
            return;
        }
        let what = match &label {
            Some(l) => format!("`{l}: {keyword}`"),
            None => format!("`{keyword}`"),
        };
        self.err("PR-16", line, format!("{what} in `{function}` has no Loop_Bound_Annotation (`#[rsk::bounds('label = N)]` on the function) and no iteration count derivable from compile-time constants (R35.1)"));
    }

    /// R35.2: the App_Prover's `variant` on a loop, `<bound> - <count>`,
    /// states the same bound as the loop's Loop_Bound_Annotation (the same
    /// text, underscores and spaces aside), or the lint reports the loop; the
    /// record keeps the variant's text. A loop without a variant has no
    /// proof of its bound here (the Kernel's loops have `decreases`).
    fn variant_proof(&mut self, function: &str, line: usize, bound: &str, variant: Option<String>) -> Option<String> {
        let v = variant?;
        match variant_bound(&v) {
            Some(b) if normalized(&b) == normalized(bound) => Some(v),
            Some(b) => {
                self.err("PR-16", line, format!("the App_Prover variant `{v}` of the loop in `{function}` states the bound `{b}`, but its Loop_Bound_Annotation is `{bound}` (R35.2)"));
                None
            }
            None => {
                self.err("PR-16", line, format!("the App_Prover variant `{v}` of the loop in `{function}` is not of the form `<bound> - <count>`, so it states no bound to compare with its Loop_Bound_Annotation `{bound}` (R35.2)"));
                None
            }
        }
    }

    fn lint_levels(&mut self, a: &Attribute) {
        let name = a.path().segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        if !matches!(name.as_str(), "allow" | "warn" | "expect" | "cfg_attr") {
            return;
        }
        let s: String = a.meta.to_token_stream().to_string().chars().filter(|c| !c.is_whitespace()).collect();
        for level in ["allow(", "warn(", "expect("] {
            let mut rest = s.as_str();
            while let Some(k) = rest.find(level) {
                let after = &rest[k + level.len()..];
                let end = after.find(')').unwrap_or(after.len());
                for lint in after[..end].split(',') {
                    if config::is_profile_lint(lint) {
                        self.err("R3.4", line_of(a), format!("`#[{}]` lowers the Profile_Lint lint `{lint}` below error (PR-10, PR-11, PR-22, PR-35)", &level[..level.len() - 1]));
                    }
                }
                rest = after;
            }
        }
    }

    fn core_path(&mut self, line: usize, path: &str) {
        // Audit of 2026-12-20 (low): `core` under another name. Every path
        // through the alias would begin with it and be read by no check.
        if let Some(alias) = path.strip_prefix("core as ") {
            self.err("PR-21", line, format!("`core` is given the name `{alias}`: the Core_Subset is checked on paths that begin with `core`, so the crate is named by no other name (R57.2)"));
            return;
        }
        match lookup(path, self.items) {
            None => self.err("PR-21", line, format!("`{path}` is no Core_Subset item (R57.2)")),
            Some(item) => {
                let mine = self.scope.core_scope();
                let ok = item.scope.iter().any(|s| s == mine) || (self.scope == Scope::KernelUnsafe && item.scope.iter().any(|s| s == "kernel"));
                if !ok {
                    self.err("PR-21", line, format!("`{path}` (Core_Subset item `{}`) is not admitted in {} code: its scope is [{}] (R57.2)", item.raw, mine, item.scope.join(", ")));
                }
            }
        }
    }

    fn macro_tokens(&mut self, tokens: &TokenStream, is_verus: bool) {
        let mut paths = Vec::new();
        verus::core_paths(tokens, &mut paths);
        for (line, p) in paths {
            self.core_path(line, &p);
        }
        // Audit of 2026-12-22, H10: a `!` function of the Application
        // named in a macro's tokens (`never_named`). The tokens' own
        // functions (`verus!`) are judged each by its return type; tokens
        // outside them by the function the macro stands in, and a macro
        // outside any function names what it likes (the declaration).
        if self.app_code() && !self.never.is_empty() {
            let outer = self.fns.last().map(|f| (f.name.clone(), f.diverges, f.locals.iter().map(|(n, _, _)| n.clone()).collect::<Vec<_>>()));
            let mut named = Vec::new();
            verus::never_named(tokens, &self.never, outer.as_ref().map(|(n, d, _)| (n.as_str(), *d)), &mut named);
            for (function, name, line) in named {
                if outer.as_ref().is_some_and(|(n, _, locals)| *n == function && locals.contains(&name)) {
                    continue;
                }
                self.err("PR-16", line, format!("`{function}` names `{name}`, a function of the Application that returns `!`: a function that is to return calls no function that does not, or its Job would not end (R35.1)"));
            }
        }
        if !is_verus {
            // PR-16 (audit of 2026-12-03): a loop in another macro's tokens
            // (a `macro_rules!` body, a macro's arguments) reached neither
            // the bound check nor the export.
            if let Some((keyword, line)) = loop_in_tokens(tokens) {
                self.err("PR-16", line, format!("`{keyword}` inside the tokens of a macro in `{}`: the Profile_Lint examines no loop written in a macro, so it has no bound here (R35.1); write the loop in a function", self.fn_name()));
            }
        }
        if is_verus {
            let mut loops = Vec::new();
            verus::loops(tokens, &mut loops);
            for l in loops {
                let function = l.function.clone();
                if l.bounded {
                    self.loops.push(LoopRecord { file: self.file.clone(), line: l.line, function, label: l.label, kind: "verus", bound: Some("decreases".into()), proof: None });
                } else if l.empty && self.app_code() && !l.diverges {
                    // Audit of 2026-12-22, H10: as `visit_expr_loop`.
                    self.err("PR-16", l.line, format!("`loop {{}}` in `{function}` inside `verus!` never ends: in Application code a loop without an end is admitted only in a function that returns `!` (the safe state), and `{function}` is to return (R35.1)"));
                } else if l.empty {
                    self.loops.push(LoopRecord { file: self.file.clone(), line: l.line, function, label: l.label, kind: "exempt", bound: None, proof: None });
                } else {
                    self.err("PR-16", l.line, format!("`{}` in `{}` inside `verus!` has no `decreases` clause (R35.2)", l.keyword, l.function));
                }
            }
            // Token-level async check inside the macro body.
            let s: Vec<proc_macro2::TokenTree> = tokens.clone().into_iter().collect();
            for t in &s {
                if let proc_macro2::TokenTree::Ident(id) = t {
                    if id == "async" || id == "await" {
                        self.err("PR-09", id.span().start().line, format!("`{id}` inside `verus!`"));
                    }
                }
            }
        }
    }
}

impl<'ast, 'a> Visit<'ast> for Linter<'a> {
    fn visit_item(&mut self, i: &'ast Item) {
        if cfg_excludes(item_attrs(i)) {
            return;
        }
        for a in item_attrs(i) {
            self.lint_levels(a);
        }
        visit::visit_item(self, i);
    }

    fn visit_impl_item(&mut self, i: &'ast syn::ImplItem) {
        let attrs = match i {
            syn::ImplItem::Const(x) => &x.attrs[..],
            syn::ImplItem::Fn(x) => &x.attrs[..],
            syn::ImplItem::Type(x) => &x.attrs[..],
            syn::ImplItem::Macro(x) => &x.attrs[..],
            _ => &[],
        };
        if cfg_excludes(attrs) {
            return;
        }
        for a in attrs {
            self.lint_levels(a);
        }
        visit::visit_impl_item(self, i);
    }

    fn visit_trait_item(&mut self, i: &'ast syn::TraitItem) {
        let attrs = match i {
            syn::TraitItem::Const(x) => &x.attrs[..],
            syn::TraitItem::Fn(x) => &x.attrs[..],
            syn::TraitItem::Type(x) => &x.attrs[..],
            syn::TraitItem::Macro(x) => &x.attrs[..],
            _ => &[],
        };
        if cfg_excludes(attrs) {
            return;
        }
        visit::visit_trait_item(self, i);
    }

    fn visit_stmt(&mut self, s: &'ast syn::Stmt) {
        let attrs: &[Attribute] = match s {
            syn::Stmt::Local(l) => &l.attrs,
            syn::Stmt::Macro(m) => &m.attrs,
            syn::Stmt::Expr(e, _) => expr_attrs(e),
            syn::Stmt::Item(_) => &[],
        };
        if cfg_excludes(attrs) {
            return;
        }
        for a in attrs {
            self.lint_levels(a);
        }
        visit::visit_stmt(self, s);
    }

    /// R3.4 (audit of 2026-12-03): every attribute the walk reaches, so
    /// that one on a trait item, a match arm, a field, a parameter or an
    /// argument expression is read as one on an item is.
    fn visit_attribute(&mut self, a: &'ast Attribute) {
        self.lint_levels(a);
        visit::visit_attribute(self, a);
    }

    fn visit_expr(&mut self, e: &'ast Expr) {
        if cfg_excludes(expr_attrs(e)) {
            return;
        }
        visit::visit_expr(self, e);
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        self.enter_fn(&f.sig.ident.to_string(), &f.attrs, false, &f.sig, line_of(&f.sig.ident));
        let mut locals = Locals::default();
        locals.visit_item_fn(f);
        if let Some(ctx) = self.fns.last_mut() {
            ctx.locals = locals.found;
        }
        visit::visit_item_fn(self, f);
        self.leave_fn(line_of(&f.sig.ident));
    }

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        self.enter_fn(&f.sig.ident.to_string(), &f.attrs, true, &f.sig, line_of(&f.sig.ident));
        let mut locals = Locals::default();
        locals.visit_impl_item_fn(f);
        if let Some(ctx) = self.fns.last_mut() {
            ctx.locals = locals.found;
        }
        visit::visit_impl_item_fn(self, f);
        self.leave_fn(line_of(&f.sig.ident));
    }

    fn visit_trait_item_fn(&mut self, f: &'ast syn::TraitItemFn) {
        self.enter_fn(&f.sig.ident.to_string(), &f.attrs, true, &f.sig, line_of(&f.sig.ident));
        let mut locals = Locals::default();
        locals.visit_trait_item_fn(f);
        if let Some(ctx) = self.fns.last_mut() {
            ctx.locals = locals.found;
        }
        visit::visit_trait_item_fn(self, f);
        self.leave_fn(line_of(&f.sig.ident));
    }

    fn visit_expr_async(&mut self, e: &'ast syn::ExprAsync) {
        self.err("PR-09", line_of(e), format!("`async` block in `{}` (R20)", self.fn_name()));
        visit::visit_expr_async(self, e);
    }

    fn visit_expr_await(&mut self, e: &'ast syn::ExprAwait) {
        self.err("PR-09", line_of(e), format!("`.await` in `{}` (R20)", self.fn_name()));
        visit::visit_expr_await(self, e);
    }

    fn visit_expr_closure(&mut self, c: &'ast syn::ExprClosure) {
        if c.asyncness.is_some() {
            self.err("PR-09", line_of(c), format!("`async` closure in `{}` (R20)", self.fn_name()));
        }
        visit::visit_expr_closure(self, c);
    }

    fn visit_expr_for_loop(&mut self, e: &'ast syn::ExprForLoop) {
        let derived = bounded_iterator(&e.expr).filter(|b| self.names_no_local(b));
        self.record_loop("for", e.label.as_ref(), &e.attrs, derived, false, line_of(&e.for_token));
        visit::visit_expr_for_loop(self, e);
    }

    fn visit_expr_while(&mut self, e: &'ast syn::ExprWhile) {
        let mut counters = Vec::new();
        bounded_condition(&e.cond, &mut counters);
        let at = e.while_token.span.start();
        let derived = counters.into_iter().find(|(i, b, limit)| self.starts_not_negative(i, (at.line, at.column)) && self.names_no_local(b) && advances(&e.body, i, limit.as_deref())).map(|(_, b, _)| b);
        self.record_loop("while", e.label.as_ref(), &e.attrs, derived, false, line_of(&e.while_token));
        visit::visit_expr_while(self, e);
    }

    fn visit_expr_loop(&mut self, e: &'ast syn::ExprLoop) {
        // `loop {}` after a diverging call, the idle loop (R7.6), and the
        // safe-state loop that feeds the watchdog (ORQ-31): the unbounded
        // loops PR-16 admits.
        // The exemption by name is not given in a file of Application
        // code that names either function as its own (`kernel_names`;
        // audit of 2026-12-20, M9).
        let empty = e.body.stmts.is_empty();
        let endless = empty
            || (!self.own_idle
                && e.body.stmts.len() == 1
                && matches!(&e.body.stmts[0], syn::Stmt::Expr(Expr::Call(c), _) if matches!(&*c.func, Expr::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "wait_for_interrupt" || s.ident == "safe_state_idle"))));
        // Audit of 2026-12-22, H10: in Application code such a loop is
        // admitted only in a function that returns `!` (a system crate's
        // safe state). Until 2026-12-29 it was exempt wherever it stood:
        // `if stuck { loop {} }` in a Task body had no finding, and nothing
        // looked for the diverging call the comment above speaks of. In a
        // function that is to return it is reported, whatever stands
        // before it; an empty loop also whatever `#[rsk::bounds]` says of
        // its label, since a loop with nothing in it has no last pass.
        // Kernel code is judged as before.
        let line = line_of(&e.loop_token);
        if self.app_code() && endless && !self.fns.last().is_some_and(|f| f.diverges) {
            let label = e.label.as_ref().map(|l| l.name.to_string());
            let annotated = match (&label, self.fns.last_mut()) {
                (Some(l), Some(f)) if f.bounds.iter().any(|(x, _, _)| x == l) => {
                    f.used.push(l.clone());
                    true
                }
                _ => false,
            };
            if empty || !annotated {
                let function = self.fn_name();
                let what = if empty { "`loop {}`" } else { "the idle loop" };
                self.err("PR-16", line, format!("{what} in `{function}` never ends: in Application code a loop without an end is admitted only in a function that returns `!` (the safe state), and `{function}` is to return (R35.1)"));
                visit::visit_expr_loop(self, e);
                return;
            }
        }
        self.record_loop("loop", e.label.as_ref(), &e.attrs, None, endless, line);
        visit::visit_expr_loop(self, e);
    }

    fn visit_expr_path(&mut self, p: &'ast syn::ExprPath) {
        if let Some(seg) = p.path.segments.last() {
            self.never_named(&seg.ident.to_string(), line_of(&seg.ident));
        }
        visit::visit_expr_path(self, p);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        let last = m.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        if matches!(self.scope, Scope::Application | Scope::Generated) && matches!(last.as_str(), "asm" | "naked_asm" | "global_asm") {
            self.err("PR-22", line_of(m), format!("`{last}!` in Application code: assembly belongs to the Kernel_Unsafe_Module (R6.3, R16.10)"));
        }
        let is_verus = last == "verus";
        self.macro_tokens(&m.tokens, is_verus);
        visit::visit_macro(self, m);
    }

    fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
        let mut paths = Vec::new();
        verus::core_paths(&u.to_token_stream(), &mut paths);
        for (line, p) in paths {
            self.core_path(line, &p);
        }
    }

    fn visit_item_extern_crate(&mut self, x: &'ast syn::ItemExternCrate) {
        if x.ident == "core" {
            if let Some((_, alias)) = &x.rename {
                self.core_path(line_of(&x.ident), &format!("core as {alias}"));
            }
        }
        visit::visit_item_extern_crate(self, x);
    }

    fn visit_path(&mut self, p: &'ast syn::Path) {
        if p.segments.first().is_some_and(|s| s.ident == "core") && p.segments.len() > 1 {
            let path = p.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().join("::");
            self.core_path(line_of(p), &path);
        }
        visit::visit_path(self, p);
    }

    fn visit_item_static(&mut self, s: &'ast syn::ItemStatic) {
        if matches!(self.scope, Scope::Application) {
            if matches!(s.mutability, syn::StaticMutability::Mut(_)) {
                self.err("PR-05", line_of(&s.ident), format!("`static mut {}`: shared state outside the Kernel is a declared Resource (R15)", s.ident));
            } else {
                let ty = s.ty.to_token_stream().to_string();
                // `ResourceCell` is the Kernel's cell: in Application code it is
                // emitted by the Generator only (Resources and per-Task state,
                // `Generated` scope); a hand-written one is shared state outside
                // a Resource (PR-05, PR-25).
                let interior = INTERIOR.iter().any(|n| ty.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == *n)) || ty.contains("Atomic");
                if interior {
                    self.err("PR-05", line_of(&s.ident), format!("`static {}` has an interior-mutable type (`{ty}`); shared state outside the Kernel is a declared Resource (R15)", s.ident));
                } else if names_interior(&ty, &self.interior) {
                    self.err("PR-05", line_of(&s.ident), format!("`static {}` has a type (`{ty}`) that this file defines with an interior-mutable type inside it; shared state outside the Kernel is a declared Resource (R15)", s.ident));
                }
            }
        }
        visit::visit_item_static(self, s);
    }

    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        if let (Some(f), Expr::Path(p)) = (self.fns.last(), &*c.func) {
            let segs = &p.path.segments;
            let last = segs.last().map(|s| s.ident.to_string()).unwrap_or_default();
            if last == f.name && (segs.len() == 1 || (segs.len() == 2 && segs[0].ident == "Self")) {
                let name = f.name.clone();
                self.err("PR-17", line_of(c), format!("`{name}` calls itself (direct recursion)"));
            }
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_expr_method_call(&mut self, m: &'ast syn::ExprMethodCall) {
        self.never_named(&m.method.to_string(), line_of(&m.method));
        if let Some(f) = self.fns.last() {
            if f.is_method && m.method == f.name && matches!(&*m.receiver, Expr::Path(p) if p.path.is_ident("self")) {
                let name = f.name.clone();
                self.err("PR-17", line_of(m), format!("`{name}` calls itself (direct recursion)"));
            }
        }
        visit::visit_expr_method_call(self, m);
    }

    fn visit_type_trait_object(&mut self, t: &'ast syn::TypeTraitObject) {
        if matches!(self.scope, Scope::Application) {
            self.err("PR-18", line_of(t), format!("`{}`: dynamic dispatch in Partition code (static call graph, R37)", t.to_token_stream()));
        }
        visit::visit_type_trait_object(self, t);
    }

    fn visit_type_bare_fn(&mut self, t: &'ast syn::TypeBareFn) {
        if matches!(self.scope, Scope::Application) {
            self.err("PR-18", line_of(t), format!("`{}`: a function-pointer type in Partition code (static call graph, R37)", t.to_token_stream()));
        }
        visit::visit_type_bare_fn(self, t);
    }
}
