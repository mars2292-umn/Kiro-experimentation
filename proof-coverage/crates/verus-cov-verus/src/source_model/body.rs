//! The walk over a function body: statements, loop clauses, assume and
//! admit sites, statement attributes, macros and nested items.

use super::attrs::{AttrSource, cfg_enabled, verus_attributes};
use super::items::{KNOWN_SAFE_MACROS, macro_name};
use super::macros::{Expansion, MacroTable};
use super::paths::span_in;
use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{
    AssumeKind, AssumeSite, AttributeOrigin, ElementKind, MacroInvocation, SiteSource,
    SourceAttribute, SourceModelElement, SpanCandidates, UninspectedConstruct,
};
use verus_syn as vs;
use vs::spanned::Spanned;
use vs::visit::{self, Visit};

/// Macros that apply the Verus syntax to a block of ghost code.
const PROOF_MACROS: &[&str] = &["proof", "proof_with", "proof_decl"];

/// Known-safe macros whose statement is a proof statement.
const PROOF_STATEMENT_MACROS: &[&str] = &[
    "calc",
    "assert_seqs_equal",
    "assert_sets_equal",
    "assert_maps_equal",
    "assert_by_contradiction",
];

/// The Source_Elements of one function, numbered in source order.
#[derive(Debug)]
pub(super) struct FnElements {
    function: FunctionId,
    list: Vec<SourceModelElement>,
}

impl FnElements {
    pub(super) fn new(function: FunctionId) -> Self {
        Self {
            function,
            list: Vec::new(),
        }
    }

    /// Adds an element; its id is `<function>@<index>.<kind>`.
    pub(super) fn add(
        &mut self,
        kind: ElementKind,
        in_body: bool,
        span: SpanCandidates,
    ) -> ElementId {
        let tag = match kind {
            ElementKind::ExecStatement => "exec",
            ElementKind::ProofStatement => "proof",
            ElementKind::RequiresClause => "requires",
            ElementKind::EnsuresClause => "ensures",
            ElementKind::LoopInvariantClause => "invariant",
            ElementKind::DecreasesClause => "decreases",
        };
        let id = ElementId::new(format!("{}@{:04}.{tag}", self.function, self.list.len()));
        self.list.push(SourceModelElement {
            id: id.clone(),
            kind,
            function: Some(self.function.clone()),
            span,
            in_body,
        });
        id
    }

    /// The ids in source order, and the elements.
    pub(super) fn finish(self) -> (Vec<ElementId>, Vec<SourceModelElement>) {
        (self.list.iter().map(|e| e.id.clone()).collect(), self.list)
    }
}

/// An item written inside a body, with where its tokens come from.
#[derive(Debug, Clone)]
pub(super) struct NestedItem {
    pub item: vs::Item,
    pub file: String,
    pub chain: Vec<MacroInvocation>,
}

/// What the body walk found besides elements.
#[derive(Debug, Default)]
pub(super) struct BodyOutput {
    pub statement_attributes: Vec<SourceAttribute>,
    pub assume_sites: Vec<AssumeSite>,
    pub uninspected: Vec<UninspectedConstruct>,
    pub nested: Vec<NestedItem>,
}

pub(super) struct BodyWalker<'a> {
    els: &'a mut FnElements,
    macros: &'a MacroTable,
    /// `macro_rules!` macros defined inside the body.
    local_macros: MacroTable,
    texts: &'a BTreeMap<String, String>,
    cfgs: &'a BTreeSet<String>,
    file: String,
    chain: Vec<MacroInvocation>,
    ghost: bool,
    /// Reading code in a known-safe macro's arguments: it gives no elements
    /// of its own (see [`BodyWalker::macro_argument_blocks`]).
    folded: bool,
    /// The element whose content is being read, and whether it is a
    /// statement (an assume site belongs to a statement).
    current: Option<(ElementId, bool)>,
    out: BodyOutput,
}

impl<'a> BodyWalker<'a> {
    pub(super) fn new(
        els: &'a mut FnElements,
        macros: &'a MacroTable,
        texts: &'a BTreeMap<String, String>,
        cfgs: &'a BTreeSet<String>,
        file: &str,
        chain: Vec<MacroInvocation>,
        ghost: bool,
    ) -> Self {
        Self {
            els,
            macros,
            local_macros: MacroTable::default(),
            texts,
            cfgs,
            file: file.to_owned(),
            chain,
            ghost,
            folded: false,
            current: None,
            out: BodyOutput::default(),
        }
    }

    pub(super) fn finish(self) -> BodyOutput {
        self.out
    }

    fn cands(&self, span: Span) -> SpanCandidates {
        SpanCandidates {
            span: span_in(&self.file, span),
            invocation_chain: self.chain.clone(),
        }
    }

    fn with_ghost(&mut self, f: impl FnOnce(&mut Self)) {
        let saved = std::mem::replace(&mut self.ghost, true);
        f(self);
        self.ghost = saved;
    }

    /// Reads `f` with `element` as the current element.
    fn within(&mut self, element: (ElementId, bool), f: impl FnOnce(&mut Self)) {
        let saved = self.current.replace(element);
        f(self);
        self.current = saved;
    }

    fn statement(&mut self, kind: ElementKind, span: Span, f: impl FnOnce(&mut Self)) {
        if self.folded {
            return f(self);
        }
        let id = self.els.add(kind, false, self.cands(span));
        self.within((id, true), f);
    }

    fn statement_kind(&self, proof: bool) -> ElementKind {
        if self.ghost || proof {
            ElementKind::ProofStatement
        } else {
            ElementKind::ExecStatement
        }
    }

    /// The statements of a block, each its own element.
    pub(super) fn block(&mut self, b: &vs::Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &vs::Stmt) {
        match s {
            vs::Stmt::Local(l) => {
                if !cfg_enabled(&l.attrs, self.cfgs) {
                    return;
                }
                let kind = self.statement_kind(l.ghost.is_some() || l.tracked.is_some());
                self.statement(kind, l.span(), |w| visit::visit_local(w, l));
            }
            vs::Stmt::Item(i) => self.item(i),
            vs::Stmt::Macro(m) => {
                if !cfg_enabled(&m.attrs, self.cfgs) {
                    return;
                }
                for a in &m.attrs {
                    self.visit_attribute(a);
                }
                self.stmt_macro(&m.mac, m.span());
            }
            vs::Stmt::Expr(e, _) => {
                if cfg_enabled(statement_attrs(e), self.cfgs) {
                    self.stmt_expr(e);
                }
            }
        }
    }

    fn stmt_expr(&mut self, e: &vs::Expr) {
        match e {
            // Blocks and proof blocks are not elements; their statements are.
            vs::Expr::Block(b) => {
                for a in &b.attrs {
                    self.visit_attribute(a);
                }
                self.block(&b.block);
            }
            vs::Expr::Unsafe(u) => {
                for a in &u.attrs {
                    self.visit_attribute(a);
                }
                self.block(&u.block);
            }
            vs::Expr::Unary(u) if matches!(u.op, vs::UnOp::Proof(_)) => {
                self.with_ghost(|w| w.stmt_expr(&u.expr));
            }
            vs::Expr::Macro(m) => {
                for a in &m.attrs {
                    self.visit_attribute(a);
                }
                self.stmt_macro(&m.mac, m.span());
            }
            _ => {
                let proof = matches!(
                    e,
                    vs::Expr::Assert(_)
                        | vs::Expr::AssertForall(_)
                        | vs::Expr::Assume(_)
                        | vs::Expr::RevealHide(_)
                );
                let kind = self.statement_kind(proof);
                self.statement(kind, e.span(), |w| w.visit_expr(e));
            }
        }
    }

    fn item(&mut self, i: &vs::Item) {
        // `broadcast use` in a body is a proof statement: Verus guards the
        // broadcast facts it brings into the function's queries with that
        // statement's Label.
        if let vs::Item::BroadcastUse(b) = i {
            if cfg_enabled(&b.attrs, self.cfgs) {
                self.statement(ElementKind::ProofStatement, b.span(), |_| {});
            }
            return;
        }
        if let vs::Item::Macro(m) = i
            && let Some(id) = &m.ident
        {
            if m.mac.path.is_ident("macro_rules") {
                self.local_macros
                    .define(&id.to_string(), &self.file, &m.mac.tokens);
            }
            return;
        }
        self.out.nested.push(NestedItem {
            item: i.clone(),
            file: self.file.clone(),
            chain: self.chain.clone(),
        });
    }

    fn expand(&self, name: &str, input: &TokenStream) -> Option<Expansion> {
        self.local_macros
            .expand(name, input)
            .or_else(|| self.macros.expand(name, input))
    }

    fn uninspected(&mut self, name: &str, span: Span) {
        self.out.uninspected.push(UninspectedConstruct {
            description: format!("macro invocation {name}!"),
            span: span_in(&self.file, span),
            covered_by_front_end: false,
        });
    }

    /// The blocks in a known-safe macro's arguments: the steps of `calc!`,
    /// the body of `open_atomic_invariant!`, the proof of
    /// `assert_by_contradiction!`, a block expression in `vec!`. The
    /// macro's expansion keeps them, so their assume and admit sites and the
    /// macros they invoke count (Requirements 3.5, 3.14) and belong to the
    /// macro's statement. They give no elements of their own: Verus anchors
    /// their code at the macro call, where the macro's statement is.
    fn macro_argument_blocks(&mut self, tokens: &TokenStream) {
        let saved = std::mem::replace(&mut self.folded, true);
        self.argument_blocks(tokens);
        self.folded = saved;
    }

    fn argument_blocks(&mut self, tokens: &TokenStream) {
        for tt in tokens.clone() {
            let TokenTree::Group(g) = tt else { continue };
            match parse_block(vs::rejoin_tokens(g.stream())) {
                Ok(b) if g.delimiter() == Delimiter::Brace => self.block(&b),
                _ => self.argument_blocks(&g.stream()),
            }
        }
    }

    /// Reads tokens from a `macro_rules!` expansion: their spans lie in the
    /// definition's file, and the invocation joins the chain.
    fn in_expansion(&mut self, name: &str, at: Span, file: String, f: impl FnOnce(&mut Self)) {
        let invocation = MacroInvocation {
            macro_name: name.to_owned(),
            is_macro_rules: true,
            span: span_in(&self.file, at),
        };
        let saved_file = std::mem::replace(&mut self.file, file);
        self.chain.insert(0, invocation);
        f(self);
        self.chain.remove(0);
        self.file = saved_file;
    }

    /// `span` is the whole statement, its `;` included, and is the span of
    /// a statement element; the invocation site (Requirement 17.4: the macro
    /// path through the closing delimiter) is the macro's own span.
    fn stmt_macro(&mut self, mac: &vs::Macro, span: Span) {
        let name = macro_name(mac);
        let site = mac.span();
        if PROOF_MACROS.contains(&name.as_str()) {
            match parse_block(vs::rejoin_tokens(mac.tokens.clone())) {
                Ok(b) => self.with_ghost(|w| w.block(&b)),
                Err(_) => {
                    let kind = self.statement_kind(true);
                    self.statement(kind, span, |_| {});
                    self.uninspected(&name, site);
                }
            }
            return;
        }
        match self.expand(&name, &mac.tokens) {
            Some(Expansion::Tokens { tokens, file }) => {
                match parse_block(vs::rejoin_tokens(tokens)) {
                    // A macro invocation that only wraps statements is not an
                    // element; the statements it expands to are.
                    Ok(b) => self.in_expansion(&name, site, file, |w| w.block(&b)),
                    Err(_) => {
                        let kind = self.statement_kind(false);
                        self.statement(kind, span, |_| {});
                        self.uninspected(&name, site);
                    }
                }
            }
            Some(Expansion::NotExpandable) => {
                let kind = self.statement_kind(false);
                self.statement(kind, span, |_| {});
                self.uninspected(&name, site);
            }
            None => {
                let kind = self.statement_kind(PROOF_STATEMENT_MACROS.contains(&name.as_str()));
                let safe = KNOWN_SAFE_MACROS.contains(&name.as_str());
                self.statement(kind, span, |w| {
                    if safe {
                        w.macro_argument_blocks(&mac.tokens);
                    }
                });
                if !safe {
                    self.uninspected(&name, site);
                }
            }
        }
    }

    fn site(&mut self, kind: AssumeKind, span: Span) {
        let element = self
            .current
            .as_ref()
            .filter(|(_, statement)| *statement)
            .map(|(id, _)| id.clone());
        let span = self.cands(span);
        self.out.assume_sites.push(AssumeSite {
            kind,
            element,
            source: SiteSource::Syntax,
            span,
        });
    }

    /// The clauses of a loop, each its own element.
    fn loop_clauses(
        &mut self,
        invariants: [Option<&vs::Specification>; 4],
        decreases: Option<&vs::Decreases>,
    ) {
        let clauses = invariants
            .into_iter()
            .flatten()
            .flat_map(|s| s.exprs.iter())
            .map(|e| (ElementKind::LoopInvariantClause, e))
            .chain(
                decreases
                    .into_iter()
                    .flat_map(|d| d.exprs.exprs.iter())
                    .map(|e| (ElementKind::DecreasesClause, e)),
            );
        for (kind, e) in clauses {
            if self.folded {
                self.visit_expr(e);
                continue;
            }
            let in_body = kind == ElementKind::DecreasesClause;
            let id = self.els.add(kind, in_body, self.cands(e.span()));
            self.within((id, false), |w| w.visit_expr(e));
        }
    }

    /// The requires and ensures clauses of a closure or an assert-by proof:
    /// each its own element, a Body_Element of the enclosing function.
    fn body_clauses<'s>(
        &mut self,
        clauses: impl IntoIterator<Item = (Option<&'s vs::Specification>, ElementKind)>,
    ) {
        for (spec, kind) in clauses {
            for e in spec.into_iter().flat_map(|s| s.exprs.iter()) {
                if self.folded {
                    self.visit_expr(e);
                    continue;
                }
                let id = self.els.add(kind, true, self.cands(e.span()));
                self.within((id, false), |w| w.visit_expr(e));
            }
        }
    }
}

/// The attributes of an expression statement. For an assignment, binary
/// operation or cast the parser puts them on the left operand instead, and
/// rustc refuses a false `#[cfg]` there, so those are not looked for.
fn statement_attrs(e: &vs::Expr) -> &[vs::Attribute] {
    macro_rules! attrs_of {
        ($($v:ident),* $(,)?) => {
            match e {
                $(vs::Expr::$v(x) => &x.attrs,)*
                _ => &[],
            }
        };
    }
    // Braces, so rustfmt keeps the list as written.
    attrs_of! {
        Array, Async, Await, Block, Break, Call, Closure, Const, Continue, Field, ForLoop, Group,
        If, Index, Infer, Let, Lit, Loop, Macro, Match, MethodCall, Paren, Path, Range, RawAddr,
        Reference, Repeat, Return, Struct, Try, TryBlock, Tuple, Unary, Unsafe, While, Yield,
        Assume, Assert, AssertForall, RevealHide, View, Is, IsNot, Has, HasNot, GetField, Final,
        Matches,
    }
}

fn parse_block(tokens: TokenStream) -> vs::Result<vs::Block> {
    let group = Group::new(Delimiter::Brace, tokens);
    vs::parse2::<vs::Block>(TokenStream::from(TokenTree::Group(group)))
}

impl<'ast> Visit<'ast> for BodyWalker<'_> {
    fn visit_block(&mut self, b: &'ast vs::Block) {
        self.block(b);
    }

    fn visit_item(&mut self, i: &'ast vs::Item) {
        self.item(i);
    }

    fn visit_attribute(&mut self, a: &'ast vs::Attribute) {
        let text = self.texts.get(&self.file).map(String::as_str).unwrap_or("");
        let src = AttrSource {
            file: &self.file,
            text,
        };
        let found = verus_attributes(a, AttributeOrigin::Statement, &src, self.cfgs);
        self.out.statement_attributes.extend(found);
    }

    fn visit_expr_unary(&mut self, u: &'ast vs::ExprUnary) {
        if matches!(u.op, vs::UnOp::Proof(_)) {
            self.with_ghost(|w| visit::visit_expr_unary(w, u));
        } else {
            visit::visit_expr_unary(self, u);
        }
    }

    fn visit_assert(&mut self, a: &'ast vs::Assert) {
        self.with_ghost(|w| {
            for attr in &a.attrs {
                w.visit_attribute(attr);
            }
            w.visit_expr(&a.expr);
            w.body_clauses([(
                a.requires.as_ref().map(|r| &r.exprs),
                ElementKind::RequiresClause,
            )]);
            if let Some(b) = &a.body {
                w.block(b);
            }
        });
    }

    fn visit_expr_closure(&mut self, c: &'ast vs::ExprClosure) {
        for attr in c.attrs.iter().chain(&c.inner_attrs) {
            self.visit_attribute(attr);
        }
        self.body_clauses([
            (
                c.requires.as_ref().map(|r| &r.exprs),
                ElementKind::RequiresClause,
            ),
            (
                c.ensures.as_ref().map(|r| &r.exprs),
                ElementKind::EnsuresClause,
            ),
        ]);
        self.visit_expr(&c.body);
    }

    fn visit_assert_forall(&mut self, a: &'ast vs::AssertForall) {
        self.with_ghost(|w| visit::visit_assert_forall(w, a));
    }

    fn visit_assume(&mut self, a: &'ast vs::Assume) {
        self.site(AssumeKind::Assume, a.span());
        self.with_ghost(|w| visit::visit_assume(w, a));
    }

    fn visit_expr_call(&mut self, c: &'ast vs::ExprCall) {
        if let vs::Expr::Path(p) = &*c.func
            && let Some(last) = p.path.segments.last()
        {
            if last.ident == "admit" && c.args.is_empty() {
                self.site(AssumeKind::Admit, c.span());
            } else if last.ident == "assume_" {
                self.site(AssumeKind::Assume, c.span());
            }
        }
        visit::visit_expr_call(self, c);
    }

    fn visit_expr_while(&mut self, e: &'ast vs::ExprWhile) {
        for a in &e.attrs {
            self.visit_attribute(a);
        }
        self.visit_expr(&e.cond);
        self.loop_clauses(
            [
                e.invariant_except_break.as_ref().map(|c| &c.exprs),
                e.invariant.as_ref().map(|c| &c.exprs),
                e.invariant_ensures.as_ref().map(|c| &c.exprs),
                e.ensures.as_ref().map(|c| &c.exprs),
            ],
            e.decreases.as_ref(),
        );
        self.block(&e.body);
    }

    fn visit_expr_loop(&mut self, e: &'ast vs::ExprLoop) {
        for a in &e.attrs {
            self.visit_attribute(a);
        }
        self.loop_clauses(
            [
                e.invariant_except_break.as_ref().map(|c| &c.exprs),
                e.invariant.as_ref().map(|c| &c.exprs),
                e.invariant_ensures.as_ref().map(|c| &c.exprs),
                e.ensures.as_ref().map(|c| &c.exprs),
            ],
            e.decreases.as_ref(),
        );
        self.block(&e.body);
    }

    fn visit_expr_for_loop(&mut self, e: &'ast vs::ExprForLoop) {
        for a in &e.attrs {
            self.visit_attribute(a);
        }
        self.visit_expr(&e.expr);
        self.loop_clauses(
            [
                e.invariant_except_break.as_ref().map(|c| &c.exprs),
                e.invariant.as_ref().map(|c| &c.exprs),
                None,
                e.ensures.as_ref().map(|c| &c.exprs),
            ],
            e.decreases.as_ref(),
        );
        self.block(&e.body);
    }

    fn visit_macro(&mut self, mac: &'ast vs::Macro) {
        let name = macro_name(mac);
        let span = mac.span();
        if PROOF_MACROS.contains(&name.as_str()) {
            match parse_block(vs::rejoin_tokens(mac.tokens.clone())) {
                Ok(b) => self.with_ghost(|w| w.block(&b)),
                Err(_) => self.uninspected(&name, span),
            }
            return;
        }
        match self.expand(&name, &mac.tokens) {
            Some(Expansion::Tokens { tokens, file }) => {
                match vs::parse2::<vs::Expr>(vs::rejoin_tokens(tokens)) {
                    Ok(e) => self.in_expansion(&name, span, file, |w| w.visit_expr(&e)),
                    Err(_) => self.uninspected(&name, span),
                }
            }
            Some(Expansion::NotExpandable) => self.uninspected(&name, span),
            None if KNOWN_SAFE_MACROS.contains(&name.as_str()) => {
                self.macro_argument_blocks(&mac.tokens);
            }
            None => self.uninspected(&name, span),
        }
    }
}
