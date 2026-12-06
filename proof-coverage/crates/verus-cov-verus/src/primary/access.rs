//! The primary driver's [`QueryAccess`]: the sidecar's queries per
//! Proof_Obligation, attributed through the core Labeler.

use super::elements::{ElementMapping, from_std_derive, map_elements};
use super::paths::candidates;
use super::smt;
use super::{PrimaryError, Sidecar};
use crate::obligations::{
    Enumeration, GoalRecord, QueryKey, QueryLocation, QueryRecord, SkipReason, enumerate,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use verus_cov_core::driver_api::{HypothesisMap, QueryAccess};
use verus_cov_core::labeler::{
    Assertion, AttributedQuery, HypothesisRepr, LabeledQuery, label_for, label_query,
};
use verus_cov_core::solver_api::{Label, LabelSet, QueryError, QueryRef, SmtQuery};
use verus_cov_model::external::{ExternalElement, ExternalKind};
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::sidecar::{HypothesisClass, QueryFile, SidecarQuery, VerusSpan};
use verus_cov_model::source::SourceModel;

/// The Labeler's view of one sidecar assertion: only its guard matters,
/// since the patched Verus already guarded the text (`guard` never fails,
/// so no element is unlabelable through it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guard(pub Vec<Label>);

impl HypothesisRepr for Guard {
    fn guard(&self, labels: &[Label]) -> Result<Self, String> {
        Ok(Guard(labels.to_vec()))
    }
}

/// Where a Proof_Obligation's goal is: file, query, goal label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GoalAt {
    file: usize,
    query: usize,
    label: u32,
}

/// The sidecar of a verified run, mapped to the SourceModel.
#[derive(Debug, Clone)]
pub struct PrimaryQueries {
    sidecar: Sidecar,
    mapping: ElementMapping,
    /// Patch Label to the core Labeler's name for its element; an
    /// External_Element's Label keeps its name.
    rename: BTreeMap<String, String>,
    /// The External_Elements by patch Label (Requirement 27).
    external: BTreeMap<String, ExternalElement>,
    records: Vec<QueryRecord>,
    enumeration: Enumeration,
    goals: BTreeMap<ObligationId, GoalAt>,
    /// Each function's main body query: its last `Function-Def` query in key
    /// order (Spike 6), not counting spun-off queries unless the function has
    /// no other.
    main_queries: BTreeMap<FunctionId, (usize, usize)>,
}

fn location(text: Option<&str>) -> Option<QueryLocation> {
    let s = VerusSpan::parse(text?)?;
    Some(QueryLocation {
        file: s.file,
        start_line: s.start_line,
        start_col: s.start_col,
        end_line: s.end_line,
        end_col: s.end_col,
    })
}

impl PrimaryQueries {
    /// Maps the sidecar to `model` and enumerates the Proof_Obligations
    /// (task 22.5's rules).
    pub fn new(sidecar: Sidecar, model: &SourceModel) -> Result<Self, PrimaryError> {
        let mapping = map_elements(&sidecar.elements, model);
        let rename: BTreeMap<String, String> = mapping
            .by_label
            .iter()
            .map(|(l, e)| (l.clone(), label_for(e).as_str().to_owned()))
            .collect();
        let working_dir = Path::new(&sidecar.elements.working_dir).to_path_buf();
        // Requirement 27: the Tracked_Crates' ensures clauses. Their Labels
        // stay in the text under their own names.
        let mut rename = rename;
        let mut external = BTreeMap::new();
        for x in &sidecar.elements.external {
            let Some(span) = VerusSpan::parse(&x.span) else {
                // no place to report it at: its guard is always enabled
                continue;
            };
            let kind = match x.kind.as_str() {
                verus_cov_model::sidecar::EXTERNAL_SPEC_BODY => ExternalKind::SpecBody,
                verus_cov_model::sidecar::EXTERNAL_BROADCAST => ExternalKind::Broadcast,
                _ => ExternalKind::Ensures,
            };
            rename.insert(x.label.clone(), x.label.clone());
            external.insert(
                x.label.clone(),
                ExternalElement {
                    id: ExternalElement::id_of_kind(kind, &x.function, x.index),
                    kind,
                    crate_name: x.crate_name.clone(),
                    function: x.function.clone(),
                    index: x.index,
                    default_ensures: x.default_ensures,
                    file: span.file,
                    start_line: span.start_line,
                    start_col: span.start_col,
                    end_line: span.end_line,
                    end_col: span.end_col,
                },
            );
        }

        let mut records = Vec::new();
        let mut at: BTreeMap<QueryKey, (usize, usize)> = BTreeMap::new();
        for (fi, f) in sidecar.files.iter().enumerate() {
            for (qi, q) in f.queries.iter().enumerate() {
                let key = QueryKey {
                    source: f.source.clone(),
                    ordinal: q.ordinal,
                };
                at.insert(key.clone(), (fi, qi));
                records.push(QueryRecord {
                    key,
                    description: q.description.clone(),
                    function_path: q.function.clone(),
                    location: location(q.location.as_deref()),
                    rlimit: q.rlimit,
                    // A goal of a function Verus synthesizes for a
                    // standard-library derive checks Verus's own
                    // specification, not the Target_Crate's: no
                    // Proof_Obligation (Requirement 6.1).
                    goals: q
                        .goals
                        .iter()
                        .filter(|g| !from_std_derive(&g.expansion_chain))
                        .map(|g| GoalRecord {
                            label: g.label,
                            note: g.note.clone(),
                            callee: g.callee.clone(),
                            span: candidates(g.span.as_deref(), &g.expansion_chain, &working_dir),
                            pointer_width: g.pointer_width,
                        })
                        .collect(),
                });
            }
        }
        let functions = mapping.functions.clone();
        let resolve = |q: &QueryRecord| functions.get(&q.function_path).cloned();
        let enumeration =
            enumerate(&records, &resolve, model).map_err(PrimaryError::Enumeration)?;

        // The counted queries, in key order, each giving its goals' obligations
        // in label order (`enumerate`'s order).
        let skipped: BTreeSet<&QueryKey> = enumeration
            .skipped
            .iter()
            .filter(|s| s.reason == SkipReason::NotAnObligationQuery)
            .map(|s| &s.key)
            .collect();
        let mut counted: Vec<&QueryRecord> = records
            .iter()
            .filter(|r| !skipped.contains(&r.key))
            .collect();
        counted.sort_by(|a, b| a.key.cmp(&b.key));
        counted.dedup_by(|a, b| a.key == b.key);
        let mut goals = BTreeMap::new();
        let mut obligations = enumeration.obligations.iter();
        for r in counted {
            let (file, query) = at[&r.key];
            let mut labels: Vec<u32> = r.goals.iter().map(|g| g.label).collect();
            labels.sort_unstable();
            for label in labels {
                let ob = obligations.next().ok_or_else(|| {
                    PrimaryError::Inconsistent("fewer obligations than goals".into())
                })?;
                if !ob.id.as_str().ends_with(&format!("/{label}")) {
                    return Err(PrimaryError::Inconsistent(format!(
                        "obligation {} is not goal {label} of its query",
                        ob.id.as_str()
                    )));
                }
                goals.insert(ob.id.clone(), GoalAt { file, query, label });
            }
        }

        // A spun-off query carries its function's `Function-Def` comment but
        // holds an assert-by's requires, not the function's: it is the main
        // query only of a function that has no query in its bucket's file.
        let mut main_queries: BTreeMap<FunctionId, (usize, usize)> = BTreeMap::new();
        for &(fi, qi) in at.values() {
            let file = &sidecar.files[fi];
            let q = &file.queries[qi];
            if q.description != "Function-Def" {
                continue;
            }
            let Some(f) = mapping.functions.get(&q.function) else {
                continue;
            };
            let replaces = main_queries
                .get(f)
                .is_none_or(|&(prev, _)| !file.spinoff || sidecar.files[prev].spinoff);
            if replaces {
                main_queries.insert(f.clone(), (fi, qi));
            }
        }

        Ok(PrimaryQueries {
            sidecar,
            mapping,
            rename,
            external,
            records,
            enumeration,
            goals,
            main_queries,
        })
    }

    /// The query records, for the core's obligation enumeration.
    pub fn records(&self) -> &[QueryRecord] {
        &self.records
    }

    /// The Proof_Obligations, as task 22.5 enumerates them.
    pub fn enumeration(&self) -> &Enumeration {
        &self.enumeration
    }

    /// The VIR-to-SourceModel element correspondence.
    pub fn mapping(&self) -> &ElementMapping {
        &self.mapping
    }

    /// For each function, the largest `rlimit` of its queries
    /// (Requirement 14.2).
    pub fn function_rlimits(&self) -> BTreeMap<FunctionId, u64> {
        let mut out: BTreeMap<FunctionId, u64> = BTreeMap::new();
        for r in &self.records {
            if let (Some(f), Some(l)) = (self.mapping.functions.get(&r.function_path), r.rlimit) {
                let e = out.entry(f.clone()).or_insert(l);
                *e = (*e).max(l);
            }
        }
        out
    }

    /// For each function implementing a trait method declared in another
    /// crate, the number of requires clauses it inherits from that
    /// declaration, as the patched Verus counted them; absent when none or
    /// when the function maps to no SourceModel function (Requirements 14.1,
    /// 15.7).
    pub fn outside_trait_requires(&self) -> BTreeMap<FunctionId, usize> {
        self.sidecar
            .elements
            .functions
            .iter()
            .filter_map(|f| {
                let n = f.outside_trait_requires.filter(|&n| n > 0)?;
                let id = self.mapping.functions.get(&f.function)?;
                Some((id.clone(), n as usize))
            })
            .collect()
    }

    fn goal(&self, ob: &ObligationId) -> Result<(&QueryFile, &SidecarQuery, u32), QueryError> {
        let at = self.goals.get(ob).ok_or_else(|| QueryError::Unavailable {
            reason: format!("no query for Proof_Obligation {}", ob.as_str()),
        })?;
        let f = &self.sidecar.files[at.file];
        Ok((f, &f.queries[at.query], at.label))
    }

    /// The query of a Proof_Obligation, labeled by the core Labeler: the
    /// assertion records of the sidecar with their owners mapped to
    /// SourceModel elements.
    pub fn labeled(&self, ob: &ObligationId) -> Result<LabeledQuery<Guard>, QueryError> {
        let (file, q, _) = self.goal(ob)?;
        let mut assertions: Vec<Assertion<Guard>> = file
            .hypotheses(q)
            .map(|h| {
                let g = Guard(h.labels.iter().map(|l| Label::new(l.clone())).collect());
                match h.class {
                    HypothesisClass::Prelude | HypothesisClass::ControlFlow => {
                        Assertion::Prelude(g)
                    }
                    HypothesisClass::Uncertain => Assertion::Uncertain(g),
                    // Guarded only by Labels of a function Verus synthesizes
                    // for a `#[derive]` or of a const's value: Prelude by
                    // Requirement 5.10.
                    HypothesisClass::Hypothesis
                        if !h.labels.is_empty()
                            && h.labels.iter().all(|l| self.mapping.prelude.contains(l)) =>
                    {
                        Assertion::Prelude(g)
                    }
                    // Guarded only by Labels of External_Elements: part of
                    // another crate, as it is without tracking; the
                    // External_Pass tests it (Requirement 27).
                    HypothesisClass::Hypothesis
                        if !h.labels.is_empty()
                            && h.labels.iter().all(|l| self.external.contains_key(l)) =>
                    {
                        Assertion::Prelude(g)
                    }
                    HypothesisClass::Hypothesis => Assertion::Hypothesis {
                        owners: h
                            .labels
                            .iter()
                            .filter_map(|l| self.mapping.by_label.get(l).cloned())
                            .collect::<BTreeSet<ElementId>>(),
                        hypothesis: g,
                    },
                }
            })
            .collect();
        assertions.push(Assertion::NegatedGoal(Guard(vec![])));
        let query = AttributedQuery {
            obligation: ob.clone(),
            assertions,
        };
        Ok(label_query(&query, &|_| None))
    }

    /// The query text with the patch's Labels renamed, the Labels of
    /// `keep` declared, and every other Label of the text enabled.
    fn script(&self, text: &str, keep: &LabelSet) -> String {
        let renamed = smt::rename_labels(text, &self.rename);
        let used: BTreeSet<&str> = smt::labels_in(text)
            .iter()
            .filter_map(|l| self.rename.get(l).map(String::as_str))
            .collect();
        let mut script = smt::declare_labels(&renamed, used.iter().copied());
        script.push_str(&smt::enable_labels(
            used.iter()
                .copied()
                .filter(|l| !keep.contains(&Label::new(*l))),
        ));
        script
    }
}

impl PrimaryQueries {
    /// The Obligation_Query of `ob`; with `externals`, the Labels of its
    /// External_Elements are Labels of the query too instead of enabled.
    fn obligation_query(&self, ob: &ObligationId, externals: bool) -> Result<SmtQuery, QueryError> {
        let (file, q, label) = self.goal(ob)?;
        let mut labels: LabelSet = self.labeled(ob)?.map.labels.into_values().collect();
        if externals {
            labels.extend(self.externals(ob).into_keys());
        }
        let text = file.context_text(q) + &q.body;
        let mut script = self.script(&text, &labels);
        let goal_labels: Vec<u32> = q.goals.iter().map(|g| g.label).collect();
        script.push_str(&smt::disable_other_goals(&goal_labels, label));
        Ok(SmtQuery { script, labels })
    }
}

impl QueryAccess for PrimaryQueries {
    fn hypotheses(&self, ob: &ObligationId) -> Result<HypothesisMap, QueryError> {
        Ok(self.labeled(ob)?.map)
    }

    fn external_elements(&self) -> Option<(Vec<String>, Vec<ExternalElement>)> {
        let tracked = &self.sidecar.elements.tracked_crates;
        (!tracked.is_empty()).then(|| (tracked.clone(), self.external.values().cloned().collect()))
    }

    fn externals(&self, ob: &ObligationId) -> BTreeMap<Label, ElementId> {
        let Ok((file, q, _)) = self.goal(ob) else {
            return BTreeMap::new();
        };
        file.hypotheses(q)
            .flat_map(|h| h.labels.iter())
            .filter_map(|l| {
                let x = self.external.get(l)?;
                Some((Label::new(l.clone()), x.id.clone()))
            })
            .collect()
    }

    fn query(&self, query: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
        match query {
            QueryRef::Obligation(ob) => self.obligation_query(ob, false),
            QueryRef::ExternalUse(ob) => self.obligation_query(ob, true),
            QueryRef::Precondition(f) => {
                let &(fi, qi) =
                    self.main_queries
                        .get(f)
                        .ok_or_else(|| QueryError::Unavailable {
                            reason: format!("function {} has no main body query", f.as_str()),
                        })?;
                let file = &self.sidecar.files[fi];
                let q = &file.queries[qi];
                let text = file.context_text(q) + &q.body[..q.goal_offset];
                Ok(SmtQuery {
                    script: self.script(&text, &LabelSet::new()),
                    labels: LabelSet::new(),
                })
            }
        }
    }
}
