//! Sorting the assertions of a logged query into Prelude, attributed
//! Hypotheses, Uncertain assertions and the negated goal (Requirements 5.7,
//! 5.8, 5.10), from what the SMT log contains: section comments, function
//! names in them, definition shapes, and positions (Spike 6, sections 2 and
//! 5, `scripts/classify.py`). No logged query carries a source location
//! (Spike 1), so an assertion is attributed only when the log ties it to one
//! Source_Element without doubt; everything else is Uncertain and counts as
//! an Unattributed_Hypothesis.
//!
//! # Module context (top-level assertions before the query's `(push)`)
//!
//! | section | class |
//! |---|---|
//! | `Prelude`, `AIR prelude` | Prelude |
//! | `Fuel`, `Trait-Decls`, `Datatypes`, `Associated-Type-*`, `Trait-Bounds`, `Opaque-Type-Constructors`, `Trait-Impl-Axiom` | Prelude (module background) |
//! | `Function-Axioms <fn>` | Prelude (spec function definitions, reveals, result types) |
//! | `Function-Specs <fn>`, `req%` definition | Prelude: a goal definition, neither guarded nor a Hypothesis (Spike 6, section 6) |
//! | `Function-Specs <fn>`, `Broadcast <fn>`, `<fn>` of another crate | Prelude (an item of another crate) |
//! | `Function-Specs <fn>`, `ens%` definition, `<fn>` of the Target_Crate | each ensures conjunct attributed to that ensures clause of `<fn>`, guarded in place; the return-type conjunct stays unguarded; Uncertain when the conjuncts cannot be matched to the clauses (below) |
//! | `Broadcast <fn>`, `<fn>` of the Target_Crate with one ensures clause | the axiom's consequent attributed to that clause, guarded in place ([`broadcast_axiom`]); Uncertain otherwise |
//! | other `Function-Specs <fn>` axioms of the Target_Crate (function values: `closure_req`, `closure_ens`) | Uncertain |
//! | anything else | Uncertain |
//!
//! # Query-local assertions (inside the `(push)`, before `check-sat`)
//!
//! Verus emits them in a fixed order (`vir/src/sst_to_air.rs`,
//! `body_stm_to_air`): the fuel switch, type-parameter bounds, parameter type
//! invariants, the requires clauses; the last assertion is the negated goal.
//!
//! - The fuel switch (`fuel_defaults`, or a quantifier whose qid ends in
//!   `_nondefault_fuel`) is Prelude.
//! - AIR's axiom for an array literal (qid `__AIR_ARRAY_QID__`), which
//!   defines a fresh function by the literal's elements, is Prelude.
//! - AIR's axiom for a `choose` (no qid, the one pattern a `%%choose%%N`
//!   application), which defines that fresh function by Hilbert choice, is
//!   Prelude.
//! - The requires: when the function has R requires clauses of its own in
//!   the SourceModel and the last R local assertions equal, in order and in
//!   [`super::sexp::normal_form`], the conjuncts of the function's `req%`
//!   definition, assertion i is attributed to requires clause i. Otherwise
//!   no local assertion is attributed.
//! - Type constraints and bounds (`uInv`, `iInv`, `charInv`, `has_type`,
//!   `sized`, `tr_bound%…`, and `(<= 0 x)` for `nat`) are Prelude. A user
//!   cannot write the first six forms, so they are Prelude anywhere. `(<= 0
//!   x)` is also how `requires 0 <= x` prints, so it is Prelude only where
//!   the requires are known: matched as above, or the function has no
//!   requires clause, implements no trait method, and has no `req%`.
//!   Anything else is Uncertain.
//! - Body Hypotheses are not separate assertions: they are antecedents
//!   inside the negated goal (Spike 1). [`body_hypotheses`] counts them; they
//!   are all Unattributed_Hypotheses, since nothing in the log names the
//!   statement they come from.
//!
//! # Requires inherited from a trait method of another crate
//!
//! A function that implements a trait method declared outside the
//! Target_Crate inherits that declaration's requires clauses, which are not
//! Source_Elements; the Precondition_Check needs their number (Requirements
//! 14.1, 15.7). Nothing in the log ties the implementation's query to the
//! declaration, so [`outside_trait_requires`] finds the declaration by name:
//! the one `Function-Specs` path of another crate ending in
//! `::<trait>::<method>` with a `req%` definition, counting its labeled
//! conjuncts. Two candidate paths (traits of the same name in two crates),
//! an unlabeled or inconsistent definition, or none at all leave the
//! function out, so its Precondition_Check lists only its own requires.
//!
//! # Matching `ens%` conjuncts to ensures clauses
//!
//! `req_ens_to_air` (`vir/src/sst_to_air_func.rs`) defines `ens%f` as
//! `mk_and` of the return type's invariant (at most one, first), then one
//! expression per ensures clause in order. `mk_and` drops literal `true`
//! conjuncts and returns a single conjunct unwrapped; it does not flatten.
//! The return-type invariant is recognized by its head (`uInv`, `iInv`,
//! `charInv`, `has_type`) applied to the definition's last bound variable;
//! `(<= 0 r)` (a `nat` result) is ambiguous with a user clause and makes the
//! definition Uncertain. The conjuncts are matched to the n ensures clauses
//! only when their number is exactly n (after the invariant), or when n is 1
//! and the definition is that one clause. A dropped `true` clause would
//! shift the match (`ensures true, a && b` gives `(and a b)`, two conjuncts
//! for two clauses), so functions with a literal `true` ensures clause, a
//! `returns` clause, `default_ensures` clauses, or that implement a trait
//! method (inherited ensures) are Uncertain.

use super::log::{LogFile, command_head};
use super::query::SmtTerm;
use super::sexp::{Node, normal_form, parse};
use crate::obligations::PathResolver;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use verus_cov_core::labeler::Assertion;
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::source::{ElementKind, SourceFunction, SourceModel, TraitDeclaration};

/// What the classification needs to know about the Target_Crate.
pub(crate) struct Crate<'a> {
    /// The first segment of the Target_Crate's Verus paths (`lib`).
    pub name: &'a str,
    pub model: &'a SourceModel,
    pub resolver: &'a PathResolver,
}

impl Crate<'_> {
    fn is_own(&self, verus_path: &str) -> bool {
        verus_path
            .strip_prefix(self.name)
            .is_some_and(|r| r.starts_with("::"))
    }

    fn function(&self, verus_path: &str) -> Option<&SourceFunction> {
        self.model
            .function(&self.resolver.resolve_path(verus_path)?)
    }
}

/// The function's own clauses of one kind, in source order.
fn own_clauses(model: &SourceModel, f: &SourceFunction, kind: ElementKind) -> Vec<ElementId> {
    f.elements
        .iter()
        .filter(|e| {
            model
                .element(e)
                .is_some_and(|m| m.kind == kind && !m.in_body)
        })
        .cloned()
        .collect()
}

/// One command of a query's script, as the classification leaves it.
#[derive(Debug, Clone)]
pub(crate) enum Piece {
    /// Sent unchanged.
    Raw(Range<usize>),
    /// An assertion; the Labeler may guard it.
    Assert(Assertion<SmtTerm>),
    /// Not sent: statistics, `check-sat`, resource limits.
    Dropped,
}

/// `(assert X)`: X.
fn assert_body(text: &str, range: Range<usize>) -> Result<Node, String> {
    let n = parse(text, range.clone())?;
    match n.list() {
        Some([head, body]) if head.atom(text) == Some("assert") => Ok(body.clone()),
        _ => Err(format!("not an (assert X) command: {}", &text[range])),
    }
}

/// The term of an assertion, with no parts.
fn term(text: &str, body: &Node) -> SmtTerm {
    SmtTerm::new(body.text(text))
}

/// Whether a non-assert command is kept in the script.
fn keep_command(text: &str, range: &Range<usize>) -> Result<bool, String> {
    let c = &text[range.clone()];
    Ok(match command_head(c) {
        "get-info" | "get-value" | "get-model" | "get-unsat-core" | "get-assignment"
        | "get-proof" | "check-sat" | "check-sat-assuming" | "echo" => false,
        "push" | "pop" | "reset" | "reset-assertions" | "exit" => {
            return Err(format!("a stray {c} outside a query block"));
        }
        "set-option" => {
            let n = parse(text, range.clone())?;
            !matches!(n.list(), Some([_, opt, ..]) if opt.atom(text) == Some(":rlimit"))
        }
        _ => true,
    })
}

// ---------------------------------------------------------------------------
// Definitions: `req%` and `ens%`
// ---------------------------------------------------------------------------

/// A `req%`/`ens%` definition `(forall (B) (! (= (P args) BODY) ...))`, or
/// without the quantifier or the attributes.
struct Definition<'n> {
    binders: Option<&'n Node>,
    /// `req%lib!f.` or `ens%lib!f.`.
    predicate: String,
    body: &'n Node,
}

fn definition<'n>(text: &str, x: &'n Node) -> Option<Definition<'n>> {
    let (binders, mut inner) = match x.list() {
        Some([q, b, inner]) if q.atom(text) == Some("forall") => (Some(b), inner),
        _ => (None, x),
    };
    if let Some([bang, e, ..]) = inner.list()
        && bang.atom(text) == Some("!")
    {
        inner = e;
    }
    let [eq, lhs, body] = inner.list()? else {
        return None;
    };
    if eq.atom(text) != Some("=") {
        return None;
    }
    let predicate = lhs.atom(text).or_else(|| lhs.head(text))?;
    if !(predicate.starts_with("req%") || predicate.starts_with("ens%")) {
        return None;
    }
    Some(Definition {
        binders,
        predicate: predicate.to_owned(),
        body,
    })
}

/// The top-level conjuncts of a definition body: `mk_and`'s arguments.
fn conjuncts<'n>(text: &str, body: &'n Node) -> (bool, Vec<&'n Node>) {
    match body.list() {
        Some([and, rest @ ..]) if and.atom(text) == Some("and") && rest.len() >= 2 => {
            (true, rest.iter().collect())
        }
        _ => (false, vec![body]),
    }
}

/// The requires of a `req%` body, in normal form: each conjunct is
/// `(=> %%global_location_label%%N X)`. `None` if a conjunct is not.
fn req_conjuncts(text: &str, body: &Node) -> Option<Vec<String>> {
    let (_, cs) = conjuncts(text, body);
    cs.into_iter()
        .map(|c| match c.list() {
            Some([imp, label, x])
                if imp.atom(text) == Some("=>")
                    && label
                        .atom(text)
                        .is_some_and(|l| l.starts_with("%%global_location_label%%")) =>
            {
                Some(normal_form(text, x))
            }
            _ => None,
        })
        .collect()
}

/// For each function path, its requires as its `req%` definition states
/// them (the latest definition in the file). A definition whose conjuncts
/// are not all labeled maps to `None`.
pub(crate) fn requires_definitions(file: &LogFile) -> BTreeMap<String, Option<Vec<String>>> {
    let mut out = BTreeMap::new();
    for item in &file.items {
        let super::log::Item::Command(c) = item else {
            continue;
        };
        let Some(path) = file
            .section(c.section)
            .and_then(|s| s.strip_prefix("Function-Specs "))
        else {
            continue;
        };
        if command_head(&file.text[c.range.clone()]) != "assert" {
            continue;
        }
        let Ok(x) = assert_body(&file.text, c.range.clone()) else {
            continue;
        };
        if let Some(d) = definition(&file.text, &x)
            && d.predicate.starts_with("req%")
        {
            out.insert(path.to_owned(), req_conjuncts(&file.text, d.body));
        }
    }
    out
}

/// For each function of the Target_Crate that implements a trait method
/// declared outside the Target_Crate, the number of requires clauses it
/// inherits from that declaration (Requirements 14.1, 15.7), when the log
/// settles it without doubt: among the `req%` definitions of `requires`
/// ([`requires_definitions`] of every file), exactly one function path of
/// another crate ends in `::<trait>::<method>`, where `<trait>` is the last
/// segment of the trait path as written, and every definition of that path
/// has all its conjuncts labeled, in the same number. Otherwise, and when
/// that number is zero, the function is left out.
pub(crate) fn outside_trait_requires(
    krate: &Crate<'_>,
    requires: &[BTreeMap<String, Option<Vec<String>>>],
) -> BTreeMap<FunctionId, usize> {
    let mut out = BTreeMap::new();
    for f in &krate.model.functions {
        let Some(link) = &f.implements else {
            continue;
        };
        if link.declaration != TraitDeclaration::OutsideTargetCrate {
            continue;
        }
        let written = link.trait_path.split('<').next().unwrap_or_default();
        let Some(name) = written.rsplit("::").next().filter(|n| !n.is_empty()) else {
            continue;
        };
        let suffix = format!("::{name}::{}", link.method);
        let mut found: BTreeMap<&str, BTreeSet<Option<usize>>> = BTreeMap::new();
        for (path, conjuncts) in requires.iter().flatten() {
            if path.ends_with(&suffix) && !krate.is_own(path) {
                found
                    .entry(path.as_str())
                    .or_default()
                    .insert(conjuncts.as_ref().map(Vec::len));
            }
        }
        let mut paths = found.into_values();
        if let (Some(counts), None) = (paths.next(), paths.next())
            && let [Some(n)] = counts.into_iter().collect::<Vec<_>>()[..]
            && n > 0
        {
            out.insert(f.id.clone(), n);
        }
    }
    out
}

/// The variable a definition binds last: the result, when the function has
/// one.
fn last_binder<'t>(text: &'t str, binders: Option<&Node>) -> Option<&'t str> {
    binders?.list()?.last()?.list()?.first()?.atom(text)
}

fn mentions(text: &str, node: &Node, atom: &str) -> bool {
    match node.list() {
        None => node.atom(text) == Some(atom),
        Some(kids) => kids.iter().any(|k| mentions(text, k, atom)),
    }
}

/// A type invariant Verus generates and a user cannot write.
fn is_generated_invariant(text: &str, node: &Node, var: &str) -> bool {
    matches!(
        node.head(text),
        Some("uInv" | "iInv" | "charInv" | "has_type")
    ) && mentions(text, node, var)
}

/// `(<= 0 x)`: a `nat` type invariant, or a user's `0 <= x`.
fn is_nat_bound(text: &str, node: &Node, var: Option<&str>) -> bool {
    match node.list() {
        Some([le, zero, x]) => {
            le.atom(text) == Some("<=")
                && zero.atom(text) == Some("0")
                && x.atom(text).is_some_and(|x| var.is_none_or(|v| v == x))
        }
        _ => false,
    }
}

/// The class of an `ens%` definition of a Target_Crate function `callee`.
fn ensures_definition(
    text: &str,
    x: &Node,
    d: &Definition<'_>,
    callee: Option<&SourceFunction>,
    model: &SourceModel,
) -> Assertion<SmtTerm> {
    let uncertain = || Assertion::Uncertain(term(text, x));
    let Some(callee) = callee else {
        return uncertain();
    };
    let Some(clauses) = plain_ensures(model, callee) else {
        return uncertain();
    };
    let n = clauses.len();
    let (is_and, cs) = conjuncts(text, d.body);
    let ret = last_binder(text, d.binders);
    let generated = ret.is_some_and(|r| is_generated_invariant(text, cs[0], r));
    if ret.is_some() && is_nat_bound(text, cs[0], ret) {
        return uncertain();
    }
    let matched: Vec<&Node> = match (is_and, generated) {
        (true, true) if cs.len() == n + 1 => cs[1..].to_vec(),
        (true, false) if cs.len() == n => cs,
        (true, false) if n == 1 => vec![d.body],
        (false, true) if n == 0 => return Assertion::Prelude(term(text, x)),
        (false, false) if n == 1 => cs,
        _ => return uncertain(),
    };
    let base = x.range.start;
    let parts = matched
        .iter()
        .zip(&clauses)
        .map(|(c, e)| (c.range.start - base..c.range.end - base, e.clone()))
        .collect::<Vec<_>>();
    let owners: BTreeSet<ElementId> = clauses.into_iter().collect();
    Assertion::Hypothesis {
        owners,
        hypothesis: SmtTerm::with_parts(x.text(text), parts),
    }
}

/// A function's own ensures clauses, when its definitions can be matched to
/// them at all: no `returns` clause, no `default_ensures`, no inherited
/// ensures, and no clause that is the literal `true`, which the definition
/// leaves out.
fn plain_ensures(model: &SourceModel, f: &SourceFunction) -> Option<Vec<ElementId>> {
    (!f.has_returns_clause
        && f.default_ensures_clauses == 0
        && f.implements.is_none()
        && !f.literal_true_ensures)
        .then(|| own_clauses(model, f, ElementKind::EnsuresClause))
}

fn mentions_prefix(text: &str, node: &Node, prefix: &str) -> bool {
    match node.list() {
        None => node.atom(text).is_some_and(|a| a.starts_with(prefix)),
        Some(kids) => kids.iter().any(|k| mentions_prefix(text, k, prefix)),
    }
}

/// The class of the broadcast axiom of a Target_Crate lemma.
///
/// `ast_to_sst_func.rs` builds it as `req ==> ens`, with `req` the
/// conjunction of the type-parameter bounds and the requires clauses and
/// `ens` the conjunction of the ensures clauses, under the fuel switch and a
/// quantifier over the parameters with their type constraints:
/// `(=> (fuel_bool F) (forall B (! (=> TYPES X) ...)))`, X being `(=> REQ
/// ENS)`, or ENS when `req` is empty. The conjunction of several ensures
/// clauses is a chain of `&&` that cannot be told from a clause's own `&&`,
/// so only a lemma with exactly one ensures clause is attributed: its
/// consequent ENS, guarded in place (Spike 6: the consequent only, since
/// disabling the antecedent would strengthen the axiom).
fn broadcast_axiom(
    text: &str,
    x: &Node,
    lemma: Option<&SourceFunction>,
    model: &SourceModel,
) -> Assertion<SmtTerm> {
    let uncertain = || Assertion::Uncertain(term(text, x));
    let Some(lemma) = lemma else {
        return uncertain();
    };
    let Some(clauses) = plain_ensures(model, lemma) else {
        return uncertain();
    };
    let [clause] = clauses.as_slice() else {
        return uncertain();
    };
    let requires = own_clauses(model, lemma, ElementKind::RequiresClause).len();
    let Some([imp, fuel, quant]) = x.list() else {
        return uncertain();
    };
    if imp.atom(text) != Some("=>") || fuel.head(text) != Some("fuel_bool") {
        return uncertain();
    }
    let Some([forall, binders, body]) = quant.list() else {
        return uncertain();
    };
    if forall.atom(text) != Some("forall") || binders.list().is_none_or(|b| b.is_empty()) {
        return uncertain();
    }
    let inner = match body.list() {
        Some([bang, e, ..]) if bang.atom(text) == Some("!") => e,
        _ => body,
    };
    let Some([imp, types, x2]) = inner.list() else {
        return uncertain();
    };
    let typing = |n: &Node| n.head(text) == Some("has_type");
    let types_ok = typing(types)
        || matches!(types.list(), Some([and, rest @ ..])
            if and.atom(text) == Some("and") && rest.iter().all(typing));
    if imp.atom(text) != Some("=>") || !types_ok {
        return uncertain();
    }
    let ens = match x2.list() {
        Some([i, a, b])
            if i.atom(text) == Some("=>")
                && (requires > 0 || mentions_prefix(text, a, "tr_bound%")) =>
        {
            b
        }
        _ if requires == 0 => x2,
        _ => return uncertain(),
    };
    let base = x.range.start;
    Assertion::Hypothesis {
        owners: BTreeSet::from([clause.clone()]),
        hypothesis: SmtTerm::with_parts(
            x.text(text),
            vec![(ens.range.start - base..ens.range.end - base, clause.clone())],
        ),
    }
}

// ---------------------------------------------------------------------------
// The module context
// ---------------------------------------------------------------------------

const BACKGROUND_SECTIONS: [&str; 8] = [
    "Fuel",
    "Trait-Decls",
    "Datatypes",
    "Associated-Type-Decls",
    "Associated-Type-Impls",
    "Trait-Bounds",
    "Opaque-Type-Constructors",
    "Trait-Impl-Axiom",
];

fn classify_context_assert(
    text: &str,
    x: &Node,
    section: Option<&str>,
    krate: &Crate<'_>,
) -> Assertion<SmtTerm> {
    let prelude = || Assertion::Prelude(term(text, x));
    let uncertain = || Assertion::Uncertain(term(text, x));
    let Some(section) = section else {
        return uncertain();
    };
    if section == "Prelude" || section == "AIR prelude" || BACKGROUND_SECTIONS.contains(&section) {
        return prelude();
    }
    let (kind, path) = section.split_once(' ').unwrap_or((section, ""));
    let function_section = matches!(kind, "Function-Axioms" | "Function-Specs" | "Broadcast");
    if !function_section || path.is_empty() {
        return uncertain();
    }
    if !krate.is_own(path) || kind == "Function-Axioms" {
        return prelude();
    }
    match (kind, definition(text, x)) {
        ("Function-Specs", Some(d)) if d.predicate.starts_with("req%") => prelude(),
        ("Function-Specs", Some(d)) => {
            ensures_definition(text, x, &d, krate.function(path), krate.model)
        }
        ("Broadcast", _) => broadcast_axiom(text, x, krate.function(path), krate.model),
        // A Target_Crate function's function-value axioms (`closure_req`,
        // `closure_ens`).
        _ => uncertain(),
    }
}

/// The pieces of every item of a file outside query blocks, by item index
/// (`None` for a query block).
pub(crate) fn context_pieces(
    file: &LogFile,
    krate: &Crate<'_>,
) -> Result<Vec<Option<Piece>>, String> {
    let text = &file.text;
    file.items
        .iter()
        .map(|item| {
            let super::log::Item::Command(c) = item else {
                return Ok(None);
            };
            let piece = if command_head(&text[c.range.clone()]) == "assert" {
                let x = assert_body(text, c.range.clone())?;
                Piece::Assert(classify_context_assert(
                    text,
                    &x,
                    file.section(c.section),
                    krate,
                ))
            } else if keep_command(text, &c.range)? {
                Piece::Raw(c.range.clone())
            } else {
                Piece::Dropped
            };
            Ok(Some(piece))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The query block
// ---------------------------------------------------------------------------

/// The classified commands of one query block.
#[derive(Debug, Clone)]
pub(crate) struct LocalQuery {
    /// One per block command, in order.
    pub pieces: Vec<Piece>,
    /// The index in `pieces` of the negated goal.
    pub goal: usize,
    /// Hypotheses inside the negated goal ([`body_hypotheses`]).
    pub body_hypotheses: usize,
    /// Whether the function's requires were found and attributed.
    pub requires_matched: bool,
}

fn is_fuel_switch(text: &str, x: &Node) -> bool {
    // `(forall ((id FuelId)) (! ... :qid <fn>_nondefault_fuel ...))`
    x.atom(text) == Some("fuel_defaults")
        || forall_qid(text, x).is_some_and(|q| q.ends_with("_nondefault_fuel"))
}

/// The qid of a quantifier `(forall (..) (! .. :qid Q ..))`.
fn forall_qid<'t>(text: &'t str, x: &Node) -> Option<&'t str> {
    let [q, _, inner] = x.list()? else {
        return None;
    };
    if q.atom(text) != Some("forall") {
        return None;
    }
    inner
        .list()?
        .windows(2)
        .find(|w| w[0].atom(text) == Some(":qid"))
        .and_then(|w| w[1].atom(text))
}

/// AIR's axiom for an array literal, `(forall ((%%hole%%0 Poly) ..) (! ..
/// :qid __AIR_ARRAY_QID__ ..))`: it defines the fresh function `%%array%%N`
/// by the literal's elements and constrains nothing else.
fn is_array_axiom(text: &str, x: &Node) -> bool {
    forall_qid(text, x) == Some("__AIR_ARRAY_QID__")
}

/// AIR's axiom for a `choose` (`air::closure::simplify_choose`):
/// `(forall ((%%hole%%0 ..) ..) (! (=> (exists ..) (exists ..)) :pattern
/// ((%%choose%%N %%hole%%0 ..))))`, with no qid. It defines the fresh
/// function `%%choose%%N` and constrains nothing else.
fn is_choose_axiom(text: &str, x: &Node) -> bool {
    let Some([q, _, inner]) = x.list() else {
        return false;
    };
    let Some([bang, _, attrs @ ..]) = inner.list() else {
        return false;
    };
    if q.atom(text) != Some("forall") || bang.atom(text) != Some("!") {
        return false;
    }
    // Exactly one attribute: the pattern, with no qid.
    let [key, pattern] = attrs else {
        return false;
    };
    key.atom(text) == Some(":pattern")
        && matches!(pattern.list(), Some([call]) if call.head(text).is_some_and(|h| h.starts_with("%%choose%%")))
}

/// Whether `x` is the axiom AIR gives a lifted closure
/// (`closure::simplify_lambda`):
/// `(forall (holes params) (! (=> cond (= T body)) :pattern (T) ..))`, where
/// `T` is `(%%apply%%K F params..)` and `F` is `(%%lambda%%N holes..)` or
/// `(wrap id (%%lambda%%N holes..))`, every hole and `id` bound by the
/// quantifier. It defines `%%apply%%K` only at values of the fresh
/// `%%lambda%%N`, so it constrains nothing else (the same rule as the patch's
/// `is_lambda_definition`).
fn is_lambda_axiom(text: &str, x: &Node) -> bool {
    let Some([q, binders, inner]) = x.list() else {
        return false;
    };
    let Some([bang, body, attrs @ ..]) = inner.list() else {
        return false;
    };
    if q.atom(text) != Some("forall") || bang.atom(text) != Some("!") {
        return false;
    }
    let names: Vec<&str> = binders
        .list()
        .unwrap_or_default()
        .iter()
        .filter_map(|b| b.list()?.first()?.atom(text))
        .collect();
    let bound = |n: &Node| n.atom(text).is_some_and(|a| names.contains(&a));
    let lambda_of_holes = |n: &Node| {
        n.head(text).is_some_and(|h| h.starts_with("%%lambda%%"))
            && n.list().is_some_and(|l| l[1..].iter().all(bound))
    };
    // The first attribute is the first pattern, of one term.
    let [key, pattern, ..] = attrs else {
        return false;
    };
    let Some([t]) = pattern.list() else {
        return false;
    };
    if key.atom(text) != Some(":pattern")
        || !t.head(text).is_some_and(|h| h.starts_with("%%apply%%"))
    {
        return false;
    }
    let defined = match t.list().and_then(|l| l.get(1)) {
        Some(f) if lambda_of_holes(f) => true,
        Some(w) => matches!(w.list(), Some([_, id, f]) if bound(id) && lambda_of_holes(f)),
        None => false,
    };
    let eq = match body.list() {
        Some([imp, _, eq]) if imp.atom(text) == Some("=>") => eq,
        _ => body,
    };
    defined
        && matches!(eq.list(), Some([op, lhs, _]) if op.atom(text) == Some("=") && lhs.text(text) == t.text(text))
}

/// A type constraint or bound that a user cannot write, including the
/// associated type bindings of a bound, `(and (= T (proj%..Output F ..)) ..)`.
fn is_generated_constraint(text: &str, x: &Node) -> bool {
    let proj = |n: &Node| n.head(text).is_some_and(|h| h.starts_with("proj%"));
    match x.head(text) {
        Some("uInv" | "iInv" | "charInv" | "has_type" | "sized") => true,
        Some("=") => matches!(x.list(), Some([_, a, b]) if proj(a) || proj(b)),
        Some("and") => x.list().is_some_and(|l| {
            l.len() > 1 && l[1..].iter().all(|c| is_generated_constraint(text, c))
        }),
        Some(h) => h.starts_with("tr_bound%"),
        None => false,
    }
}

/// Classify a query block of the function `function_path`.
pub(crate) fn local_query(
    file: &LogFile,
    commands: &[Range<usize>],
    function_path: &str,
    krate: &Crate<'_>,
    requires: &BTreeMap<String, Option<Vec<String>>>,
) -> Result<LocalQuery, String> {
    let text = &file.text;
    let mut bodies: Vec<Option<Node>> = Vec::with_capacity(commands.len());
    for r in commands {
        bodies.push(if command_head(&text[r.clone()]) == "assert" {
            Some(assert_body(text, r.clone())?)
        } else {
            None
        });
    }
    let asserts: Vec<usize> = (0..commands.len())
        .filter(|&i| bodies[i].is_some())
        .collect();
    let &goal = asserts
        .last()
        .ok_or("the query has no assertion before its check-sat")?;
    let goal_node = bodies[goal].as_ref().expect("an assert");
    let negated = match goal_node.list() {
        Some([not, g]) if not.atom(text) == Some("not") => g,
        _ => return Err("the query's last assertion is not a negated goal".into()),
    };

    // The local axioms other than the fuel switch.
    let pre: Vec<usize> = asserts[..asserts.len() - 1]
        .iter()
        .copied()
        .filter(|&i| !is_fuel_switch(text, bodies[i].as_ref().expect("an assert")))
        .collect();

    let function = krate.function(function_path);
    let clauses = function
        .map(|f| own_clauses(krate.model, f, ElementKind::RequiresClause))
        .unwrap_or_default();
    let definition = requires.get(function_path);
    let r = clauses.len();
    let requires_matched = r > 0
        && pre.len() >= r
        && definition.is_some_and(|d| {
            d.as_ref().is_some_and(|conj| {
                conj.len() == r
                    && pre[pre.len() - r..].iter().zip(conj).all(|(&i, c)| {
                        normal_form(text, bodies[i].as_ref().expect("an assert")) == *c
                    })
            })
        });
    let requires_known = requires_matched
        || (function.is_some_and(|f| f.implements.is_none()) && r == 0 && definition.is_none());
    let owner_of: BTreeMap<usize, &ElementId> = if requires_matched {
        pre[pre.len() - r..].iter().copied().zip(&clauses).collect()
    } else {
        BTreeMap::new()
    };

    let mut pieces = Vec::with_capacity(commands.len());
    for (i, r) in commands.iter().enumerate() {
        let piece = match &bodies[i] {
            None if keep_command(text, r)? => Piece::Raw(r.clone()),
            None => Piece::Dropped,
            Some(x) if i == goal => Piece::Assert(Assertion::NegatedGoal(term(text, x))),
            Some(x) if is_fuel_switch(text, x) => Piece::Assert(Assertion::Prelude(term(text, x))),
            Some(x) => Piece::Assert(match owner_of.get(&i) {
                Some(&e) => Assertion::Hypothesis {
                    owners: BTreeSet::from([e.clone()]),
                    hypothesis: term(text, x),
                },
                None if is_generated_constraint(text, x)
                    || is_array_axiom(text, x)
                    || is_choose_axiom(text, x)
                    || is_lambda_axiom(text, x)
                    || (requires_known && is_nat_bound(text, x, None)) =>
                {
                    Assertion::Prelude(term(text, x))
                }
                None => Assertion::Uncertain(term(text, x)),
            }),
        };
        pieces.push(piece);
    }
    Ok(LocalQuery {
        pieces,
        goal,
        body_hypotheses: body_hypotheses(text, negated),
        requires_matched,
    })
}

/// The Hypotheses inside a goal expression (the operand of the negated
/// goal): each antecedent `A` of an implication `(=> A B)` reached from the
/// top through `and`, `or`, `not`, `=>` and the body of `let`, where `A` is
/// not one of Verus's label constants (`%%…`) or its negation, nor the
/// definition `(= tmp%… e)` of a Verus temporary, which is part of the goals
/// that use the temporary (Requirement 5.10). These are the body's
/// `assume`s: callee ensures, assumed copies of earlier goals, branch
/// conditions and the equalities of `let` statements (Spikes 1, 3, 4). The
/// consequent of a goal label `(=> %%location_label%%N g)` is a goal, not
/// searched.
/// The prefix of the temporaries Verus introduces to evaluate an expression
/// (`vir::def::PREFIX_TEMP_VAR`); a user's variable cannot contain `%`.
const TEMP_VAR_PREFIX: &str = "tmp%";

pub(crate) fn body_hypotheses(text: &str, node: &Node) -> usize {
    let Some(kids) = node.list() else {
        return 0;
    };
    let is_label = |n: &Node| n.atom(text).is_some_and(|a| a.starts_with("%%"));
    match node.head(text) {
        Some("and" | "or" | "not") => kids[1..].iter().map(|k| body_hypotheses(text, k)).sum(),
        Some("let") if kids.len() == 3 => body_hypotheses(text, &kids[2]),
        Some("=>") if kids.len() == 3 => {
            let (a, b) = (&kids[1], &kids[2]);
            if a.atom(text)
                .is_some_and(|l| l.starts_with("%%location_label%%"))
            {
                return 0;
            }
            let negated_label =
                matches!(a.list(), Some([n, l]) if n.atom(text) == Some("not") && is_label(l));
            let temporary = matches!(a.list(), Some([eq, x, _])
                if eq.atom(text) == Some("=")
                    && x.atom(text).is_some_and(|x| x.starts_with(TEMP_VAR_PREFIX)));
            let own = usize::from(!is_label(a) && !negated_label && !temporary);
            own + body_hypotheses(text, b)
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(t: &str) -> Node {
        parse(t, 0..t.len()).unwrap()
    }

    #[test]
    fn body_hypotheses_are_non_label_antecedents() {
        let g = "(or (and (=> (> x! 10) (=> (= r! 0) (and (=> %%location_label%%0 (=> a b)) \
                 (=> %%location_label%%1 c)))) (=> (not (> x! 10)) %%switch_label%%0)) \
                 (and (not %%switch_label%%0) (=> (= r! x!) (=> %%location_label%%2 d))) \
                 (=> (not %%switch_label%%1) (=> tmp%2 e)) (let ((y 1)) (=> (> y 0) f)) \
                 (=> (= tmp%3 (< x! 20)) (=> (= tmp%%4@1 x!) (=> (= tmp%5 tmp%3) g))))";
        // (> x! 10), (= r! 0), (not (> x! 10)), (= r! x!), tmp%2, (> y 0);
        // `(=> a b)` is a goal, not searched; the definitions of tmp%3,
        // tmp%%4@1 and tmp%5 are part of the goal, not Hypotheses.
        assert_eq!(body_hypotheses(g, &node(g)), 6);
        let user = "(=> (= x@1 tmp%3) (=> (= (f tmp%1) 0) g))";
        assert_eq!(body_hypotheses(user, &node(user)), 2);
        assert_eq!(body_hypotheses("true", &node("true")), 0);
    }

    #[test]
    fn definitions_and_requires_conjuncts() {
        let t = "(forall ((v! Poly) (i! Int)) (! (= (req%lib!g. v! i!) (and \
                 (=> %%global_location_label%%62 (< i! (len v!))) \
                 (=> %%global_location_label%%63 (< i! 100)))) \
                 :pattern ((req%lib!g. v! i!)) :qid q :skolemid s))";
        let x = node(t);
        let d = definition(t, &x).unwrap();
        assert_eq!(d.predicate, "req%lib!g.");
        assert_eq!(last_binder(t, d.binders), Some("i!"));
        assert_eq!(
            req_conjuncts(t, d.body).unwrap(),
            ["( < i! ( len v! ) )", "( < i! 100 )"]
        );
        let one = "(= (req%lib!h. x!) (=> %%global_location_label%%1 (> x! 0)))";
        let x = node(one);
        let d = definition(one, &x).unwrap();
        assert_eq!(req_conjuncts(one, d.body).unwrap(), ["( > x! 0 )"]);
        let unlabeled = "(= (req%lib!h. x!) (> x! 0))";
        let x = node(unlabeled);
        assert_eq!(
            req_conjuncts(unlabeled, definition(unlabeled, &x).unwrap().body),
            None
        );
        assert!(definition("(= (f x) 1)", &node("(= (f x) 1)")).is_none());
    }

    #[test]
    fn fuel_switches_and_constraints() {
        let f = "(forall ((id FuelId)) (! (or a b) :pattern ((fuel_bool id)) :qid internal_lib__f_nondefault_fuel :skolemid s))";
        assert!(is_fuel_switch(f, &node(f)));
        assert!(is_fuel_switch("fuel_defaults", &node("fuel_defaults")));
        assert!(!is_fuel_switch("(> x 0)", &node("(> x 0)")));
        let a = "(forall ((%%hole%%0 Poly)) (! (let ((%%x%% (%%array%%0 %%hole%%0))) \
            (= (%%apply%%1 %%x%% 0) %%hole%%0)) :pattern ((%%array%%0 %%hole%%0)) \
            :qid __AIR_ARRAY_QID__ :skolemid skolem___AIR_ARRAY_QID__))";
        assert!(is_array_axiom(a, &node(a)));
        assert!(!is_array_axiom(f, &node(f)));
        assert!(!is_fuel_switch(a, &node(a)));
        // A choose axiom, as Verus prints one for `choose|j: int| 0 <= j < n`.
        let c = "(forall ((%%hole%%0 Int) (%%hole%%1 Int)) (! (=> (exists ((j$1 Poly)) \
            (! (and (<= %%hole%%0 (%I j$1)) (< (%I j$1) %%hole%%1)) :pattern ((%I j$1)) \
            :qid user_lib__f_3 :skolemid skolem_user_lib__f_3)) (exists ((j$1 Poly)) \
            (! (and (and (<= %%hole%%0 (%I j$1)) (< (%I j$1) %%hole%%1)) \
            (= (%%choose%%0 %%hole%%0 %%hole%%1) j$1)) :pattern ((%I j$1))))) \
            :pattern ((%%choose%%0 %%hole%%0 %%hole%%1))))";
        assert!(is_choose_axiom(c, &node(c)));
        assert!(!is_choose_axiom(a, &node(a)));
        assert!(!is_choose_axiom(f, &node(f)));
        // A user's quantifier, even one triggered on a choose function, is not.
        let with_qid = "(forall ((x Int)) (! (> (%%choose%%0 x) 0) :pattern ((%%choose%%0 x)) :qid user_lib__g_1))";
        assert!(!is_choose_axiom(with_qid, &node(with_qid)));
        let other = "(forall ((x Int)) (! (> (f x) 0) :pattern ((f x))))";
        assert!(!is_choose_axiom(other, &node(other)));
        let two = "(forall ((x Int)) (! (> (%%choose%%0 x) 0) :pattern ((%%choose%%0 x) (g x))))";
        assert!(!is_choose_axiom(two, &node(two)));
        // A lifted closure's axiom, as Verus prints one for `|k, op| op.label`.
        let l = "(forall ((%%x%% Type) (%%hole%%0 Type) (k$ Poly) (op$ Poly)) (! (=> (has_type k$ \
            %%hole%%0) (= (%%apply%%1 (mk_fun %%x%% (%%lambda%%5 %%hole%%0)) k$ op$) (I (f op$)))) \
            :pattern ((%%apply%%1 (mk_fun %%x%% (%%lambda%%5 %%hole%%0)) k$ op$))))";
        assert!(is_lambda_axiom(l, &node(l)));
        let unwrapped = "(forall ((%%hole%%0 Int) (k$ Poly)) (! (= (%%apply%%1 (%%lambda%%2 \
            %%hole%%0) k$) k$) :pattern ((%%apply%%1 (%%lambda%%2 %%hole%%0) k$))))";
        assert!(is_lambda_axiom(unwrapped, &node(unwrapped)));
        assert!(!is_lambda_axiom(c, &node(c)));
        assert!(!is_lambda_axiom(a, &node(a)));
        // A quantifier that only mentions a closure: a free hole, or an
        // equation about another term.
        let free = "(forall ((k$ Poly)) (! (= (%%apply%%1 (%%lambda%%2 y!) k$) k$) \
            :pattern ((%%apply%%1 (%%lambda%%2 y!) k$))))";
        assert!(!is_lambda_axiom(free, &node(free)));
        let other_eq = "(forall ((%%hole%%0 Int) (k$ Poly)) (! (= (g k$) k$) \
            :pattern ((%%apply%%1 (%%lambda%%2 %%hole%%0) k$))))";
        assert!(!is_lambda_axiom(other_eq, &node(other_eq)));
        for c in [
            "(and (= $ (proj%%core!ops.function.FnOnce./Output F&. F& (DST (REF S&.)))) (= BOOL (proj%core!ops.function.FnOnce./Output F&. F& (DST (REF S&.)))))",
            "(uInv 8 a!)",
            "(iInv SZ a!)",
            "(has_type v!@0 (MUTREF $ T))",
            "(tr_bound%lib!M. T&. T&)",
        ] {
            assert!(is_generated_constraint(c, &node(c)), "{c}");
        }
        assert!(!is_generated_constraint("(<= 0 n!)", &node("(<= 0 n!)")));
        // A conjunction with a user fact, and an equation without `proj%`.
        let mixed = "(and (= $ (proj%%core!ops.function.FnOnce./Output F&. F&)) (= x! 1))";
        assert!(!is_generated_constraint(mixed, &node(mixed)));
        assert!(!is_generated_constraint("(= x! 1)", &node("(= x! 1)")));
        assert!(is_nat_bound("(<= 0 n!)", &node("(<= 0 n!)"), None));
        assert!(!is_nat_bound("(<= 0 n!)", &node("(<= 0 n!)"), Some("r!")));
        assert!(!is_nat_bound("(<= 1 n!)", &node("(<= 1 n!)"), None));
    }

    // -- definitions against a SourceModel ---------------------------------

    use verus_cov_model::ids::FunctionId;
    use verus_cov_model::source::{
        DeclarationForm, FunctionMode, SourceModelElement, SpanCandidates, TraitLink,
    };

    /// `crate::<name>` with `req` requires and `ens` ensures clauses.
    fn model(fns: &[(&str, usize, usize, bool)]) -> SourceModel {
        let mut m = SourceModel::default();
        for &(name, req, ens, returns) in fns {
            let id = FunctionId::new(format!("crate::{name}"));
            let mut elements = Vec::new();
            for (kind, n, tag) in [
                (ElementKind::RequiresClause, req, "req"),
                (ElementKind::EnsuresClause, ens, "ens"),
            ] {
                for i in 0..n {
                    let e = ElementId::new(format!("crate::{name}/{tag}/{i}"));
                    m.elements.push(SourceModelElement {
                        id: e.clone(),
                        kind,
                        function: Some(id.clone()),
                        span: SpanCandidates::default(),
                        in_body: false,
                    });
                    elements.push(e);
                }
            }
            m.functions.push(SourceFunction {
                bit_vector: false,
                literal_true_ensures: false,
                id: id.clone(),
                rust_path: id.as_str().to_owned(),
                module_path: "crate".into(),
                mode: FunctionMode::Proof,
                form: DeclarationForm::FnItem,
                in_verus_macro: true,
                attributes: vec![],
                has_body: true,
                body_span: None,
                span: SpanCandidates::default(),
                parent_function: None,
                is_trait_method_declaration: false,
                implements: None,
                has_returns_clause: returns,
                default_ensures_clauses: 0,
                elements,
                assume_sites: vec![],
                uninspected: vec![],
            });
        }
        m.normalize();
        m
    }

    /// The class of `x` under `section`, shown as `P`, `U`, or the owned
    /// parts with their owners.
    fn class(m: &SourceModel, section: &str, x: &str) -> String {
        let resolver = PathResolver::new(m, "lib");
        let krate = Crate {
            name: "lib",
            model: m,
            resolver: &resolver,
        };
        match classify_context_assert(x, &node(x), Some(section), &krate) {
            Assertion::Prelude(_) => "P".into(),
            Assertion::Uncertain(_) => "U".into(),
            Assertion::Hypothesis { hypothesis, .. } => hypothesis
                .parts()
                .map(|(t, e)| format!("{t}@{}", e.as_str()))
                .collect::<Vec<_>>()
                .join(" "),
            Assertion::NegatedGoal(_) => "G".into(),
        }
    }

    const ENS3: &str = "(forall ((x! Int) (r! Int)) (! (= (ens%lib!f. x! r!) \
        (and (uInv 8 r!) (> r! x!) (< r! 9))) :pattern ((ens%lib!f. x! r!)) :qid q :skolemid s))";

    #[test]
    fn ensures_conjuncts_match_clauses_only_by_exact_count() {
        let s = "Function-Specs lib::f";
        let two = model(&[("f", 0, 2, false)]);
        assert_eq!(
            class(&two, s, ENS3),
            "(> r! x!)@crate::f/ens/0 (< r! 9)@crate::f/ens/1"
        );
        // Three clauses for two conjuncts: one was dropped (`true`).
        assert_eq!(class(&model(&[("f", 0, 3, false)]), s, ENS3), "U");
        // One clause written `a && b`, no return-type invariant.
        let one = model(&[("f", 0, 1, false)]);
        let and = "(= (ens%lib!f. x! r!) (and (> r! x!) (< r! 9)))";
        assert_eq!(
            class(&one, s, and),
            "(and (> r! x!) (< r! 9))@crate::f/ens/0"
        );
        // One clause, after the invariant.
        let inv1 =
            "(forall ((x! Int) (r! Int)) (= (ens%lib!f. x! r!) (and (uInv 8 r!) (> r! x!))))";
        assert_eq!(class(&one, s, inv1), "(> r! x!)@crate::f/ens/0");
        // `(<= 0 r!)` first: a nat result or a user's `0 <= r`.
        let nat = "(forall ((x! Int) (r! Int)) (= (ens%lib!f. x! r!) (and (<= 0 r!) (> r! x!))))";
        assert_eq!(class(&one, s, nat), "U");
        // Only the invariant: no clause.
        let only = "(forall ((x! Int) (r! Int)) (= (ens%lib!f. x! r!) (uInv 8 r!)))";
        assert_eq!(class(&model(&[("f", 0, 0, false)]), s, only), "P");
        // A `returns` clause: not matched.
        assert_eq!(class(&model(&[("f", 0, 2, true)]), s, ENS3), "U");
        // `ensures true, r > x && r < 9`: the same two conjuncts for two
        // clauses, but the first clause is the dropped `true`.
        let mut with_true = model(&[("f", 0, 2, false)]);
        with_true.functions[0].literal_true_ensures = true;
        assert_eq!(class(&with_true, s, ENS3), "U");
        // An unknown function of the crate.
        assert_eq!(class(&two, "Function-Specs lib::g", ENS3), "U");
        // Another crate's definitions, and every `req%`, are Prelude.
        assert_eq!(class(&two, "Function-Specs vstd::f", ENS3), "P");
        let req = "(= (req%lib!f. x!) (=> %%global_location_label%%0 (> x! 0)))";
        assert_eq!(class(&two, s, req), "P");
        // A crate function's other axioms (function values) are Uncertain.
        assert_eq!(class(&two, s, "(forall ((c Poly)) (closure_req c))"), "U");
    }

    #[test]
    fn broadcast_axioms_attribute_the_consequent_of_a_single_clause() {
        let s = "Broadcast lib::f";
        let with_req = "(=> (fuel_bool fuel%lib!f.) (forall ((a! Poly)) (! (=> (has_type a! INT) \
            (=> (> (%I a!) 0) (> (lib!g.? a!) 0))) :pattern ((lib!g.? a!)) :qid q :skolemid s)))";
        assert_eq!(
            class(&model(&[("f", 1, 1, false)]), s, with_req),
            "(> (lib!g.? a!) 0)@crate::f/ens/0"
        );
        // Without requires the whole body is the ensures, even an implication.
        let no_req = "(=> (fuel_bool fuel%lib!f.) (forall ((a! Poly) (b! Poly)) (! (=> (and \
            (has_type a! INT) (has_type b! INT)) (=> (> a 0) (> b 0))) :qid q)))";
        assert_eq!(
            class(&model(&[("f", 0, 1, false)]), s, no_req),
            "(=> (> a 0) (> b 0))@crate::f/ens/0"
        );
        // Two ensures clauses: `&&` chains cannot be split.
        assert_eq!(class(&model(&[("f", 1, 2, false)]), s, with_req), "U");
        // Requires declared but the body is not an implication.
        assert_eq!(
            class(
                &model(&[("f", 1, 1, false)]),
                s,
                no_req.replace("(=> (> a 0) (> b 0))", "(> b 0)").as_str()
            ),
            "U"
        );
        // Another crate's broadcast is Prelude.
        assert_eq!(class(&model(&[]), "Broadcast vstd::f", with_req), "P");
    }

    #[test]
    fn sections_outside_functions() {
        let m = model(&[]);
        for s in [
            "Prelude",
            "AIR prelude",
            "Datatypes",
            "Trait-Impl-Axiom",
            "Fuel",
        ] {
            assert_eq!(class(&m, s, "(> x 0)"), "P", "{s}");
        }
        for s in [
            "MODULE 'root module'",
            "Function-Decl lib::f",
            "Something-New lib::f",
        ] {
            assert_eq!(class(&m, s, "(> x 0)"), "U", "{s}");
        }
        assert_eq!(class(&m, "Function-Axioms lib::s", "(> x 0)"), "P");
    }

    #[test]
    fn inherited_requires_of_outside_trait_methods() {
        let mut m = model(&[("Never::valid_op", 0, 0, false), ("local", 0, 0, false)]);
        let link = |path: &str, declaration| TraitLink {
            trait_path: path.into(),
            method: "valid_op".into(),
            declaration,
        };
        m.functions[0].implements = Some(link(
            "ResourceAlgebra",
            TraitDeclaration::OutsideTargetCrate,
        ));
        m.functions[1].implements = Some(link(
            "ResourceAlgebra",
            TraitDeclaration::InTargetCrate {
                function: FunctionId::new("crate::other"),
            },
        ));
        let resolver = PathResolver::new(&m, "lib");
        let krate = Crate {
            name: "lib",
            model: &m,
            resolver: &resolver,
        };
        let defs = |entries: &[(&str, Option<usize>)]| -> BTreeMap<String, Option<Vec<String>>> {
            entries
                .iter()
                .map(|(p, n)| (p.to_string(), n.map(|n| vec!["c".to_string(); n])))
                .collect()
        };
        let trait_path = "vstd::resource::algebra::ResourceAlgebra::valid_op";
        let got = outside_trait_requires(&krate, &[defs(&[(trait_path, Some(1))])]);
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            [(FunctionId::new("crate::Never::valid_op"), 1)]
        );
        // A generic or qualified trait path names the same trait.
        m.functions[0].implements = Some(link(
            "vstd::resource::algebra::ResourceAlgebra<u8>",
            TraitDeclaration::OutsideTargetCrate,
        ));
        let krate = Crate {
            name: "lib",
            model: &m,
            resolver: &resolver,
        };
        assert_eq!(
            outside_trait_requires(&krate, &[defs(&[(trait_path, Some(2))])]).len(),
            1
        );
        // In doubt: two candidate paths, an unlabeled definition, disagreeing
        // definitions, the crate's own path, or no requires at all.
        for files in [
            vec![defs(&[
                (trait_path, Some(1)),
                ("other::ResourceAlgebra::valid_op", Some(1)),
            ])],
            vec![defs(&[(trait_path, None)])],
            vec![
                defs(&[(trait_path, Some(1))]),
                defs(&[(trait_path, Some(2))]),
            ],
            vec![defs(&[("lib::ResourceAlgebra::valid_op", Some(1))])],
            vec![defs(&[(trait_path, Some(0))])],
            vec![],
        ] {
            assert!(
                outside_trait_requires(&krate, &files).is_empty(),
                "{files:?}"
            );
        }
        // Two files agreeing settle it.
        let files = [
            defs(&[(trait_path, Some(1))]),
            defs(&[(trait_path, Some(1))]),
        ];
        assert_eq!(outside_trait_requires(&krate, &files).len(), 1);
    }
}
