//! The fallback driver's [`QueryAccess`]: labeled Obligation_Queries and
//! Precondition_Check queries rebuilt as text from the SMT log.
//!
//! An Obligation_Query is the query block's module context (every command
//! outside a block before its `(push)`, so earlier queries, which Verus
//! popped, are left out) followed by the block's commands up to its first
//! `check-sat`, with:
//!
//! - statistics requests, `check-sat` and `rlimit` options dropped (the
//!   Solver_Driver sends its own; Spikes 2 and 3);
//! - assertions sorted by [`super::attribution`] and guarded by
//!   [`label_query`], the core Labeler, with the Label declarations placed
//!   before the first command that is not a `set-option`;
//! - every other goal label of the block disabled by `(assert (not
//!   %%location_label%%M))` at the end, and the obligation's own label left
//!   free, so goal labels never enter an Unsat_Core (Spike 4, 1.2).
//!
//! The script is sent at base level after a `(reset)` (Spike 3), so it holds
//! no `push`. The Precondition_Check query of a function is its main body
//! query without the negated goal and the goal label declarations, unlabeled
//! (Spike 6, Decision 3; Requirement 14.1).

use super::attribution::{self, Crate, LocalQuery, Piece};
use super::log::{Item, LogFile, command_head};
use crate::obligations::{Enumeration, PathResolver, QueryKey, QueryRecord, enumerate, smt_log};
use crate::pinned;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;
use verus_cov_core::driver_api::{HypothesisMap, QueryAccess};
use verus_cov_core::labeler::{Assertion, AttributedQuery, HypothesisRepr, label_for, label_query};
use verus_cov_core::solver_api::{Label, LabelSet, QueryError, QueryRef, SmtQuery};
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::source::{ElementKind, SourceModel};

// ---------------------------------------------------------------------------
// SMT-LIB text terms
// ---------------------------------------------------------------------------

/// One assertion of a logged query as SMT-LIB text (the `X` of `(assert X)`).
///
/// A term may have parts: sub-terms owned by different Source_Elements, as
/// the conjuncts of an `ens%` definition are owned by the callee's ensures
/// clauses. Guarding such a term guards each part whose owner's Label is
/// given, in place, as `(=> L part)`, and leaves the rest of the term as it
/// is, so disabling one clause's Label removes that clause's conjunct only
/// (Spike 1: "guarded inside `ens%`"). A term without parts is guarded
/// whole: `(=> L X)`, or `(=> (and L1 .. Ln) X)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtTerm {
    text: String,
    /// Byte ranges into `text`, in order and disjoint, with their owner.
    parts: Vec<(Range<usize>, ElementId)>,
}

impl SmtTerm {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            parts: Vec::new(),
        }
    }

    /// A term whose `parts` (byte ranges of `text`, in order and disjoint)
    /// are guarded separately.
    pub fn with_parts(text: impl Into<String>, parts: Vec<(Range<usize>, ElementId)>) -> Self {
        let text = text.into();
        assert!(
            parts.windows(2).all(|w| w[0].0.end <= w[1].0.start)
                && parts
                    .iter()
                    .all(|(r, _)| r.start <= r.end && r.end <= text.len()),
            "parts out of order or out of range"
        );
        Self { text, parts }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The owned parts, as text with their owner.
    pub fn parts(&self) -> impl Iterator<Item = (&str, &ElementId)> {
        self.parts.iter().map(|(r, e)| (&self.text[r.clone()], e))
    }
}

impl HypothesisRepr for SmtTerm {
    fn guard(&self, labels: &[Label]) -> Result<Self, String> {
        if labels.is_empty() {
            return Err("a guard with no Label".into());
        }
        if self.parts.is_empty() {
            let guard = match labels {
                [one] => one.as_str().to_owned(),
                many => format!(
                    "(and {})",
                    many.iter().map(Label::as_str).collect::<Vec<_>>().join(" ")
                ),
            };
            return Ok(SmtTerm::new(format!("(=> {guard} {})", self.text)));
        }
        let mut out = String::with_capacity(self.text.len() + 32 * self.parts.len());
        let mut at = 0;
        for (r, owner) in &self.parts {
            out.push_str(&self.text[at..r.start]);
            let l = label_for(owner);
            if labels.contains(&l) {
                out.push_str(&format!("(=> {} {})", l.as_str(), &self.text[r.clone()]));
            } else {
                out.push_str(&self.text[r.clone()]);
            }
            at = r.end;
        }
        out.push_str(&self.text[at..]);
        Ok(SmtTerm::new(out))
    }
}

// ---------------------------------------------------------------------------
// The captured run
// ---------------------------------------------------------------------------

/// How the assertions of one Obligation_Query were sorted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AttributionCounts {
    /// Prelude assertions, goal definitions included.
    pub prelude: usize,
    /// Hypotheses attributed to a Source_Element: whole assertions, or parts
    /// of an `ens%` definition.
    pub attributed: usize,
    /// Assertions whose Prelude membership or owner could not be decided.
    pub uncertain: usize,
    /// Hypotheses inside the negated goal, all unattributed.
    pub body_hypotheses: usize,
}

impl AttributionCounts {
    /// Every Unattributed_Hypothesis of the query.
    pub fn unattributed(&self) -> usize {
        self.uncertain + self.body_hypotheses
    }
}

/// What the fallback driver read from a verified run's SMT log.
pub struct FallbackCapture {
    /// The Proof_Obligations, as task 22.5's [`enumerate`] gives them.
    pub enumeration: Enumeration,
    /// For each function, the largest `rlimit` of its queries.
    pub function_rlimits: BTreeMap<FunctionId, u64>,
    /// The requires clauses inherited from trait method declarations of
    /// other crates, where the log settles them
    /// ([`attribution::outside_trait_requires`]).
    pub outside_trait_requires: BTreeMap<FunctionId, usize>,
    pub queries: FallbackQueries,
}

/// The labeled queries of a run, rebuilt from its SMT log on request.
pub struct FallbackQueries {
    crate_name: String,
    model: SourceModel,
    resolver: PathResolver,
    files: Vec<LogFile>,
    /// Per file, per item: the context classification.
    context: Vec<Vec<Option<Piece>>>,
    /// Per file: each function's requires as its `req%` definition states them.
    requires: Vec<BTreeMap<String, Option<Vec<String>>>>,
    /// The first record of each query key.
    records: BTreeMap<QueryKey, QueryRecord>,
    /// Each obligation's query and goal label.
    obligations: BTreeMap<ObligationId, (QueryKey, u32)>,
}

impl FallbackCapture {
    /// Reads every `*.smt2` file of a `--log-dir`, in name order.
    pub fn from_log_dir(dir: &Path, model: SourceModel, crate_name: &str) -> Result<Self, String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".smt2"))
            .collect();
        names.sort();
        let mut logs = Vec::with_capacity(names.len());
        for n in names {
            let text = std::fs::read_to_string(dir.join(&n))
                .map_err(|e| format!("{}: {e}", dir.join(&n).display()))?;
            logs.push((n, text));
        }
        Self::from_logs(logs, model, crate_name)
    }

    /// `logs` are (file name, text) pairs. `crate_name` is the first segment
    /// of the Target_Crate's Verus paths.
    pub fn from_logs(
        mut logs: Vec<(String, String)>,
        model: SourceModel,
        crate_name: &str,
    ) -> Result<Self, String> {
        logs.sort_by(|a, b| a.0.cmp(&b.0));
        let mut records = Vec::new();
        let mut files = Vec::with_capacity(logs.len());
        for (name, text) in logs {
            records.extend(smt_log::parse_smt_log(&name, &text).map_err(|e| e.to_string())?);
            files.push(LogFile::parse(&name, text)?);
        }
        let resolver = PathResolver::new(&model, crate_name);
        let enumeration =
            enumerate(&records, &|q| resolver.resolve(q), &model).map_err(|e| e.to_string())?;
        let obligations = locate(&records, &enumeration)?;

        let mut function_rlimits: BTreeMap<FunctionId, u64> = BTreeMap::new();
        for q in &records {
            if let (Some(f), Some(l)) = (resolver.resolve(q), q.rlimit) {
                let e = function_rlimits.entry(f).or_insert(l);
                *e = (*e).max(l);
            }
        }

        let krate = Crate {
            name: crate_name,
            model: &model,
            resolver: &resolver,
        };
        let context = files
            .iter()
            .map(|f| attribution::context_pieces(f, &krate).map_err(|e| format!("{}: {e}", f.name)))
            .collect::<Result<Vec<_>, _>>()?;
        let requires: Vec<_> = files
            .iter()
            .map(attribution::requires_definitions)
            .collect();
        let outside_trait_requires = attribution::outside_trait_requires(&krate, &requires);
        let mut first: BTreeMap<QueryKey, QueryRecord> = BTreeMap::new();
        for q in records {
            first.entry(q.key.clone()).or_insert(q);
        }
        Ok(FallbackCapture {
            enumeration,
            function_rlimits,
            outside_trait_requires,
            queries: FallbackQueries {
                crate_name: crate_name.to_owned(),
                model,
                resolver,
                files,
                context,
                requires,
                records: first,
                obligations,
            },
        })
    }
}

/// Each obligation's query key and goal label, by walking the records in
/// [`enumerate`]'s order and checking every identifier it gave.
fn locate(
    records: &[QueryRecord],
    e: &Enumeration,
) -> Result<BTreeMap<ObligationId, (QueryKey, u32)>, String> {
    let mut ordered: Vec<&QueryRecord> = records.iter().collect();
    ordered.sort_by(|a, b| a.key.cmp(&b.key));
    let mut seen = BTreeSet::new();
    let mut occurrences: BTreeMap<(&str, &str), u32> = BTreeMap::new();
    let mut next = e.obligations.iter();
    let mut out = BTreeMap::new();
    for q in ordered {
        if !seen.insert(&q.key) || !pinned::query_yields_obligations(&q.description) {
            continue;
        }
        let n = occurrences
            .entry((q.description.as_str(), q.function_path.as_str()))
            .or_insert(0);
        let occurrence = *n;
        *n += 1;
        let mut labels: Vec<u32> = q.goals.iter().map(|g| g.label).collect();
        labels.sort();
        for label in labels {
            let want = format!("{}/{}/{occurrence}/{label}", q.function_path, q.description);
            match next.next() {
                Some(o) if o.id.as_str() == want => {
                    out.insert(o.id.clone(), (q.key.clone(), label));
                }
                other => {
                    return Err(format!(
                        "query {} #{}: expected obligation {want}, the enumeration gave {:?}",
                        q.key.source,
                        q.key.ordinal,
                        other.map(|o| o.id.as_str())
                    ));
                }
            }
        }
    }
    if let Some(o) = next.next() {
        return Err(format!("obligation {} has no query", o.id.as_str()));
    }
    Ok(out)
}

/// One command of a script being assembled.
enum Line<'a> {
    Raw(&'a str),
    /// An index into the query's assertions.
    Assertion(usize),
}

/// An Obligation_Query before labeling.
struct Unlabeled<'a> {
    lines: Vec<Line<'a>>,
    query: AttributedQuery<SmtTerm>,
    /// `(assert (not %%location_label%%M))` for the other goals.
    disable: Vec<String>,
    body_hypotheses: usize,
}

fn unavailable(reason: impl Into<String>) -> QueryError {
    QueryError::Unavailable {
        reason: reason.into(),
    }
}

impl FallbackQueries {
    fn krate(&self) -> Crate<'_> {
        Crate {
            name: &self.crate_name,
            model: &self.model,
            resolver: &self.resolver,
        }
    }

    fn file(&self, name: &str) -> Option<usize> {
        self.files.iter().position(|f| f.name == name)
    }

    /// The file, the item index and the commands of a query block.
    fn block(&self, key: &QueryKey) -> Result<(usize, usize, &[Range<usize>]), QueryError> {
        let fi = self
            .file(&key.source)
            .ok_or_else(|| unavailable(format!("no log file {}", key.source)))?;
        let bi = self.files[fi]
            .block_index(key.ordinal)
            .ok_or_else(|| unavailable(format!("no query #{} in {}", key.ordinal, key.source)))?;
        let Item::Query(q) = &self.files[fi].items[bi] else {
            unreachable!("block_index finds query blocks");
        };
        Ok((fi, bi, &q.commands))
    }

    fn local(
        &self,
        fi: usize,
        commands: &[Range<usize>],
        record: &QueryRecord,
    ) -> Result<LocalQuery, QueryError> {
        attribution::local_query(
            &self.files[fi],
            commands,
            &record.function_path,
            &self.krate(),
            &self.requires[fi],
        )
        .map_err(|e| {
            unavailable(format!(
                "query #{} of {} ({} {}): {e}",
                record.key.ordinal, record.key.source, record.description, record.function_path
            ))
        })
    }

    /// The context lines of a block, and its assertions, in order.
    fn context_lines<'a>(
        &'a self,
        fi: usize,
        bi: usize,
        lines: &mut Vec<Line<'a>>,
        assertions: &mut Vec<Assertion<SmtTerm>>,
    ) {
        let text = &self.files[fi].text;
        for p in self.context[fi][..bi].iter().flatten() {
            match p {
                Piece::Raw(r) => lines.push(Line::Raw(&text[r.clone()])),
                Piece::Assert(a) => {
                    lines.push(Line::Assertion(assertions.len()));
                    assertions.push(a.clone());
                }
                Piece::Dropped => {}
            }
        }
    }

    fn unlabeled(&self, obligation: &ObligationId) -> Result<Unlabeled<'_>, QueryError> {
        let (key, label) = self
            .obligations
            .get(obligation)
            .ok_or_else(|| unavailable(format!("unknown obligation {}", obligation.as_str())))?;
        let record = &self.records[key];
        let (fi, bi, commands) = self.block(key)?;
        let local = self.local(fi, commands, record)?;
        let text = &self.files[fi].text;
        let mut lines = Vec::new();
        let mut assertions = Vec::new();
        self.context_lines(fi, bi, &mut lines, &mut assertions);
        for p in local.pieces {
            match p {
                Piece::Raw(r) => lines.push(Line::Raw(&text[r])),
                Piece::Assert(a) => {
                    lines.push(Line::Assertion(assertions.len()));
                    assertions.push(a);
                }
                Piece::Dropped => {}
            }
        }
        let disable = record
            .goals
            .iter()
            .filter(|g| g.label != *label)
            .map(|g| format!("(assert (not %%location_label%%{}))", g.label))
            .collect();
        Ok(Unlabeled {
            lines,
            query: AttributedQuery {
                obligation: obligation.clone(),
                assertions,
            },
            disable,
            body_hypotheses: local.body_hypotheses,
        })
    }

    fn element_span(&self, e: &ElementId) -> Option<verus_cov_model::span::SourceSpan> {
        self.model.element(e).and_then(|m| m.span.span.clone())
    }

    /// How the assertions of an Obligation_Query were sorted.
    pub fn attribution_counts(
        &self,
        obligation: &ObligationId,
    ) -> Result<AttributionCounts, QueryError> {
        let u = self.unlabeled(obligation)?;
        let mut c = AttributionCounts {
            body_hypotheses: u.body_hypotheses,
            ..Default::default()
        };
        for a in &u.query.assertions {
            match a {
                Assertion::Prelude(_) => c.prelude += 1,
                Assertion::Hypothesis { owners, .. } if owners.is_empty() => c.uncertain += 1,
                Assertion::Hypothesis { hypothesis, .. } => {
                    c.attributed += hypothesis.parts.len().max(1);
                }
                Assertion::Uncertain(_) => c.uncertain += 1,
                Assertion::NegatedGoal(_) => {}
            }
        }
        Ok(c)
    }

    /// The obligation identifiers this capture can answer for.
    pub fn obligation_ids(&self) -> impl Iterator<Item = &ObligationId> {
        self.obligations.keys()
    }

    /// The function's main body query: the `Function-Def` query that holds
    /// its requires clauses; for a function without requires clauses, its
    /// last `Function-Def` query when all are in one log file.
    fn main_query(
        &self,
        f: &FunctionId,
    ) -> Result<(usize, usize, &QueryRecord, LocalQuery), String> {
        let mut candidates = Vec::new();
        for (key, record) in &self.records {
            if record.description != "Function-Def"
                || self.resolver.resolve(record).as_ref() != Some(f)
            {
                continue;
            }
            let (fi, bi, commands) = self.block(key).map_err(|e| e.to_string())?;
            let local = self
                .local(fi, commands, record)
                .map_err(|e| e.to_string())?;
            candidates.push((fi, bi, record, local));
        }
        if candidates.is_empty() {
            return Err("the SMT log holds no body query of the function".into());
        }
        if let Some(i) = candidates.iter().position(|c| c.3.requires_matched) {
            return Ok(candidates.swap_remove(i));
        }
        let has_requires = self.model.function(f).is_some_and(|sf| {
            sf.elements.iter().any(|e| {
                self.model
                    .element(e)
                    .is_some_and(|m| m.kind == ElementKind::RequiresClause && !m.in_body)
            })
        });
        if has_requires {
            return Err(
                "the function's requires clauses were not found in any of its queries in the \
                 SMT log"
                    .into(),
            );
        }
        let first_file = candidates[0].0;
        if candidates.iter().any(|c| c.0 != first_file) {
            return Err(
                "the function's queries are in several SMT log files, so its main body query \
                 cannot be told from its spun-off queries"
                    .into(),
            );
        }
        // Verus pushes the main body query last (`body_stm_to_air`).
        Ok(candidates.pop().expect("not empty"))
    }

    fn precondition(&self, f: &FunctionId) -> Result<SmtQuery, QueryError> {
        let (fi, bi, _record, local) = self.main_query(f).map_err(|reason| {
            unavailable(format!(
                "no Precondition_Check query for {}: {reason}",
                f.as_str()
            ))
        })?;
        let text = &self.files[fi].text;
        let mut lines = Vec::new();
        let mut assertions = Vec::new();
        self.context_lines(fi, bi, &mut lines, &mut assertions);
        for (i, p) in local.pieces.into_iter().enumerate() {
            match p {
                _ if i == local.goal => {}
                Piece::Raw(r) if is_goal_label_declaration(&text[r.clone()]) => {}
                Piece::Raw(r) => lines.push(Line::Raw(&text[r])),
                Piece::Assert(a) => {
                    lines.push(Line::Assertion(assertions.len()));
                    assertions.push(a);
                }
                Piece::Dropped => {}
            }
        }
        let texts: Vec<String> = assertions.iter().map(|a| term_of(a).text.clone()).collect();
        Ok(SmtQuery {
            script: assemble(&lines, &texts, &LabelSet::new(), &[]),
            labels: LabelSet::new(),
        })
    }
}

fn term_of(a: &Assertion<SmtTerm>) -> &SmtTerm {
    match a {
        Assertion::Prelude(h)
        | Assertion::Uncertain(h)
        | Assertion::NegatedGoal(h)
        | Assertion::Hypothesis { hypothesis: h, .. } => h,
    }
}

/// `(declare-const %%location_label%%N Bool)`.
fn is_goal_label_declaration(command: &str) -> bool {
    command_head(command) == "declare-const"
        && command["(declare-const".len()..]
            .trim_start()
            .starts_with("%%location_label%%")
}

/// The script: `lines` with each assertion's (labeled) text, the Label
/// declarations before the first command that is not a `set-option`, and
/// `extra` at the end.
fn assemble(
    lines: &[Line<'_>],
    assertions: &[String],
    labels: &LabelSet,
    extra: &[String],
) -> String {
    let mut out = String::new();
    let mut declared = labels.is_empty();
    let declare = |out: &mut String| {
        for l in labels {
            out.push_str(&format!("(declare-const {} Bool)\n", l.as_str()));
        }
    };
    for line in lines {
        let raw = match line {
            Line::Raw(r) => Some(*r),
            Line::Assertion(_) => None,
        };
        if !declared && raw.is_none_or(|r| command_head(r) != "set-option") {
            declare(&mut out);
            declared = true;
        }
        match line {
            Line::Raw(r) => out.push_str(r),
            Line::Assertion(i) => {
                out.push_str("(assert ");
                out.push_str(&assertions[*i]);
                out.push(')');
            }
        }
        out.push('\n');
    }
    if !declared {
        declare(&mut out);
    }
    for e in extra {
        out.push_str(e);
        out.push('\n');
    }
    out
}

impl QueryAccess for FallbackQueries {
    fn hypotheses(&self, obligation: &ObligationId) -> Result<HypothesisMap, QueryError> {
        let u = self.unlabeled(obligation)?;
        let labeled = label_query(&u.query, &|e| self.element_span(e));
        let mut map = labeled.map;
        map.unattributed_hypotheses += u.body_hypotheses;
        Ok(map)
    }

    fn query(&self, query: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
        match query {
            // The fallback driver tracks no crate (Requirement 27).
            QueryRef::ExternalUse(_) => Err(QueryError::Unavailable {
                reason: "the fallback driver has no External_Elements".into(),
            }),
            QueryRef::Obligation(id) => {
                let u = self.unlabeled(id)?;
                let labeled = label_query(&u.query, &|e| self.element_span(e));
                let texts: Vec<String> = labeled
                    .assertions
                    .iter()
                    .map(|a| a.assertion.text.clone())
                    .collect();
                Ok(SmtQuery {
                    script: assemble(&u.lines, &texts, &labeled.declarations, &u.disable),
                    labels: labeled.declarations,
                })
            }
            QueryRef::Precondition(f) => self.precondition(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(s: &str) -> ElementId {
        ElementId::new(s)
    }

    #[test]
    fn whole_terms_are_guarded_by_the_conjunction_of_their_labels() {
        let t = SmtTerm::new("(< a! 100)");
        let l1 = label_for(&e("crate::f/requires/0"));
        let l2 = label_for(&e("crate::f/requires/1"));
        assert_eq!(
            t.guard(std::slice::from_ref(&l1)).unwrap().text(),
            format!("(=> {} (< a! 100))", l1.as_str())
        );
        assert_eq!(
            t.guard(&[l1.clone(), l2.clone()]).unwrap().text(),
            format!("(=> (and {} {}) (< a! 100))", l1.as_str(), l2.as_str())
        );
        assert!(t.guard(&[]).is_err());
        // `assume(false)` becomes `(not L)` in effect.
        let f = SmtTerm::new("false")
            .guard(std::slice::from_ref(&l1))
            .unwrap();
        assert_eq!(f.text(), format!("(=> {} false)", l1.as_str()));
    }

    #[test]
    fn parts_are_guarded_in_place_by_their_own_label_only() {
        let text = "(= (ens%f. x! r!) (and (uInv 8 r!) (> r! x!) (< r! 9)))";
        let a = text.find("(> r!").unwrap();
        let b = text.find("(< r!").unwrap();
        let t = SmtTerm::with_parts(
            text,
            vec![
                (a..a + 9, e("crate::f/ens/0")),
                (b..b + 8, e("crate::f/ens/1")),
            ],
        );
        let parts: Vec<&str> = t.parts().map(|(p, _)| p).collect();
        assert_eq!(parts, ["(> r! x!)", "(< r! 9)"]);
        let l0 = label_for(&e("crate::f/ens/0"));
        let l1 = label_for(&e("crate::f/ens/1"));
        assert_eq!(
            t.guard(&[l0.clone(), l1.clone()]).unwrap().text(),
            format!(
                "(= (ens%f. x! r!) (and (uInv 8 r!) (=> {} (> r! x!)) (=> {} (< r! 9))))",
                l0.as_str(),
                l1.as_str()
            )
        );
        // An unlabelable owner's part stays unguarded.
        assert_eq!(
            t.guard(std::slice::from_ref(&l1)).unwrap().text(),
            format!(
                "(= (ens%f. x! r!) (and (uInv 8 r!) (> r! x!) (=> {} (< r! 9))))",
                l1.as_str()
            )
        );
    }

    #[test]
    #[should_panic(expected = "parts out of order")]
    fn overlapping_parts_are_refused() {
        SmtTerm::with_parts("abcdef", vec![(0..3, e("a")), (2..4, e("b"))]);
    }

    #[test]
    fn scripts_declare_labels_after_the_options() {
        let lines = [
            Line::Raw("(set-option :auto_config false)"),
            Line::Raw("(declare-const x Int)"),
            Line::Assertion(0),
        ];
        let labels: LabelSet = [Label::new("cov%a")].into_iter().collect();
        let s = assemble(
            &lines,
            &["(=> cov%a (> x 0))".into()],
            &labels,
            &["(assert (not %%location_label%%1))".into()],
        );
        assert_eq!(
            s,
            "(set-option :auto_config false)\n(declare-const cov%a Bool)\n\
             (declare-const x Int)\n(assert (=> cov%a (> x 0)))\n\
             (assert (not %%location_label%%1))\n"
        );
        assert!(is_goal_label_declaration(
            "(declare-const %%location_label%%3 Bool)"
        ));
        assert!(!is_goal_label_declaration(
            "(declare-const %%switch_label%%0 Bool)"
        ));
    }
}
