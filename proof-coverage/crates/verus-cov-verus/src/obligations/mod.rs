//! Obligation enumeration and kind hints (task 22.5; Requirements 6.1, 6.2,
//! 6.3, 6.5, 6.7, 6.8, 6.10, 7.2).
//!
//! Both drivers describe what Verus checked as [`QueryRecord`]s: one per
//! Verus query, with the goals it declares. The primary driver (task 22.6)
//! builds them from the patched Verus's sidecar; the fallback (task 22.7)
//! from the `--log smt` files, with [`smt_log`]. [`enumerate`] turns them
//! into the core's [`RawObligation`]s by the rules of Spikes 4 and 5:
//!
//! - A goal is one `%%location_label%%N` of one query (Spike 4, 1.3): the
//!   only key that names exactly one goal. Verus's `AssertId` is not used: it
//!   is absent for loop invariants, decreases and termination goals and is
//!   shared by the ensures clauses of one return, and there is no
//!   `AssertIdKind` at the pinned commit.
//! - Goals of `Function-Recommends`, `Function-Expand-Errors` and
//!   `*-Profile-Rerun` queries are not Proof_Obligations (6.1;
//!   `pinned::query_yields_obligations`).
//! - Repeated goals: a query is identified by its [`QueryKey`]; only the
//!   first record of a key counts, as the query stood at its first
//!   `check-sat` (Spike 5, Decision 4). Re-checks never add obligations.
//! - A goal checked once per pointer width is one obligation per width
//!   query, with the width from the goal or its note (6.1; Spike 5,
//!   Decision 5, Option A).
//! - The kind is `pinned::classify_goal` of the note, the callee and whether
//!   the owning function is checked in bit-vector mode, first match
//!   deciding, index callees as bounds (6.2, 6.3, 6.10); an unlisted note
//!   gives unclassified, and the core records the 6.5 Diagnostic.
//! - The owning function is the function of the query, which for a callee
//!   precondition is the caller (6.7), as the caller's resolver maps it to a
//!   [`FunctionId`]; `None` when it cannot.
//! - The Goal_Element span candidates are the goal's (6.8); the normal
//!   resource limit is the query's (7.2).
//!
//! Obligation identifiers are `<function path>/<description>/<n>/<label>`,
//! where `n` counts, from 0, the counted queries with that description and
//! function in key order. They depend only on the records, so two runs over
//! the same logs give the same identifiers (Requirement 19.5).

pub mod smt_log;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use verus_cov_core::driver_api::RawObligation;
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_model::source::{SourceModel, SpanCandidates};

use crate::pinned;

/// Identifies one Verus query: where the driver found it and its position
/// there. Records are processed in key order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryKey {
    /// The log file name, or the sidecar's query source.
    pub source: String,
    /// The position of the query in its source, from 0.
    pub ordinal: u32,
}

/// The location Verus gives a query: the span of its function, as written in
/// the `;; <file>:<line>:<col>: <line>:<col>` comment of the SMT log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryLocation {
    /// As Verus prints it, relative to the directory Verus was run from.
    pub file: String,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

/// One Verus query and the goals it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryRecord {
    pub key: QueryKey,
    /// The query's kind, as Verus names it: `Function-Def`,
    /// `Spec-Termination`, `Function-Recommends`, ...
    pub description: String,
    /// The Verus path of the function being verified, such as
    /// `lib::m::f`.
    pub function_path: String,
    pub location: Option<QueryLocation>,
    /// The `rlimit` Verus set for the query's first check, `None` when it
    /// ran without one (Requirement 7.2).
    pub rlimit: Option<u64>,
    /// In label order.
    pub goals: Vec<GoalRecord>,
}

/// One goal of a query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalRecord {
    /// `N` of `%%location_label%%N`.
    pub label: u32,
    /// The goal's note (the message note, or the `;;` comment above the
    /// label's declaration), unchanged.
    pub note: String,
    /// The callee of a call's precondition goal: a Verus path
    /// (`vstd::std_specs::vec::vec_index`) or the SMT head
    /// (`req%vstd!std_specs.vec.vec_index.`).
    pub callee: Option<String>,
    /// Candidates for the Goal_Element span; empty when the driver has none.
    pub span: SpanCandidates,
    /// 32 or 64 for a goal checked once per pointer width, when the driver
    /// knows it; otherwise read from the note.
    pub pointer_width: Option<u8>,
}

/// Why a query gave no obligations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SkipReason {
    /// A recommends, expand-errors or profile-rerun query (6.1).
    NotAnObligationQuery,
    /// A later record of a key already counted (Spike 5, Decision 4).
    Repeated,
}

/// A query [`enumerate`] did not count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedQuery {
    pub key: QueryKey,
    pub description: String,
    pub function_path: String,
    pub reason: SkipReason,
}

/// The result of [`enumerate`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Enumeration {
    /// In query key order, then label order.
    pub obligations: Vec<RawObligation>,
    pub skipped: Vec<SkippedQuery>,
}

/// Records that cannot be enumerated: a driver bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnumerationError {
    /// One query declares a label twice.
    DuplicateLabel { key: QueryKey, label: u32 },
    /// A query with no description or no function.
    UnnamedQuery { key: QueryKey },
}

impl fmt::Display for EnumerationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EnumerationError::DuplicateLabel { key, label } => write!(
                f,
                "query {} #{} declares goal label {label} twice",
                key.source, key.ordinal
            ),
            EnumerationError::UnnamedQuery { key } => write!(
                f,
                "query {} #{} has no description or function",
                key.source, key.ordinal
            ),
        }
    }
}

impl std::error::Error for EnumerationError {}

/// One [`RawObligation`] per goal of each counted query.
///
/// `resolve` maps a query to its owning function's identifier, `None` when
/// it cannot (the obligation is then kept with no owner); see
/// [`PathResolver`]. `model` tells which functions are checked in
/// bit-vector mode, for the classification.
pub fn enumerate(
    queries: &[QueryRecord],
    resolve: &dyn Fn(&QueryRecord) -> Option<FunctionId>,
    model: &SourceModel,
) -> Result<Enumeration, EnumerationError> {
    // Key order; a stable sort keeps the first record of a repeated key
    // first.
    let mut ordered: Vec<&QueryRecord> = queries.iter().collect();
    ordered.sort_by(|a, b| a.key.cmp(&b.key));

    let mut out = Enumeration::default();
    let mut seen: BTreeSet<&QueryKey> = BTreeSet::new();
    let mut occurrences: BTreeMap<(&str, &str), u32> = BTreeMap::new();
    for q in ordered {
        if q.description.is_empty() || q.function_path.is_empty() {
            return Err(EnumerationError::UnnamedQuery { key: q.key.clone() });
        }
        let skip = |reason| SkippedQuery {
            key: q.key.clone(),
            description: q.description.clone(),
            function_path: q.function_path.clone(),
            reason,
        };
        if !seen.insert(&q.key) {
            out.skipped.push(skip(SkipReason::Repeated));
            continue;
        }
        if !pinned::query_yields_obligations(&q.description) {
            out.skipped.push(skip(SkipReason::NotAnObligationQuery));
            continue;
        }
        let n = occurrences
            .entry((q.description.as_str(), q.function_path.as_str()))
            .or_insert(0);
        let occurrence = *n;
        *n += 1;

        let mut goals: Vec<&GoalRecord> = q.goals.iter().collect();
        goals.sort_by_key(|g| g.label);
        if let Some(w) = goals.windows(2).find(|w| w[0].label == w[1].label) {
            return Err(EnumerationError::DuplicateLabel {
                key: q.key.clone(),
                label: w[0].label,
            });
        }
        let owner = resolve(q);
        let bit_vector = owner
            .as_ref()
            .and_then(|f| model.function(f))
            .is_some_and(|f| f.bit_vector);
        for g in goals {
            out.obligations.push(RawObligation {
                id: ObligationId::new(format!(
                    "{}/{}/{occurrence}/{}",
                    q.function_path, q.description, g.label
                )),
                goal_note: g.note.clone(),
                callee: g.callee.clone(),
                kind: pinned::classify_goal(&g.note, g.callee.as_deref(), bit_vector),
                owning_function: owner.clone(),
                goal_span: g.span.clone(),
                pointer_width: g
                    .pointer_width
                    .or_else(|| pinned::pointer_width_of_note(&g.note)),
                normal_rlimit: q.rlimit,
            });
        }
    }
    Ok(out)
}

/// Resolves a query's function by its Verus path against a SourceModel.
///
/// Verus names a function `<crate>::<module path>::<name>`; the SourceModel
/// names it by its Rust path, `crate::<module path>::<name>`. A query
/// resolves when exactly one function of the model has that Rust path.
/// Verus's names for impl methods (`<crate>::impl&%N::f`) have no such
/// counterpart and do not resolve; the primary driver's sidecar is expected
/// to carry the function's span or identifier instead.
#[derive(Debug, Clone)]
pub struct PathResolver {
    crate_name: String,
    by_path: BTreeMap<String, Option<FunctionId>>,
}

impl PathResolver {
    /// `crate_name` is the name Verus gives the Target_Crate (the first
    /// segment of its paths).
    pub fn new(model: &SourceModel, crate_name: impl Into<String>) -> Self {
        let mut by_path: BTreeMap<String, Option<FunctionId>> = BTreeMap::new();
        for f in &model.functions {
            by_path
                .entry(f.rust_path.clone())
                .and_modify(|e| *e = None)
                .or_insert_with(|| Some(f.id.clone()));
        }
        Self {
            crate_name: crate_name.into(),
            by_path,
        }
    }

    /// The function a Verus path names, if exactly one.
    pub fn resolve_path(&self, verus_path: &str) -> Option<FunctionId> {
        let rest = verus_path
            .strip_prefix(&self.crate_name)?
            .strip_prefix("::")?;
        self.by_path.get(&format!("crate::{rest}"))?.clone()
    }

    /// The owning function of a query.
    pub fn resolve(&self, query: &QueryRecord) -> Option<FunctionId> {
        self.resolve_path(&query.function_path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::obligation::ObligationKind as K;
    use verus_cov_model::source::{DeclarationForm, FunctionMode, SourceFunction};

    fn goal(label: u32, note: &str, callee: Option<&str>) -> GoalRecord {
        GoalRecord {
            label,
            note: note.into(),
            callee: callee.map(Into::into),
            span: SpanCandidates::default(),
            pointer_width: None,
        }
    }

    fn query(
        source: &str,
        ordinal: u32,
        desc: &str,
        f: &str,
        goals: Vec<GoalRecord>,
    ) -> QueryRecord {
        QueryRecord {
            key: QueryKey {
                source: source.into(),
                ordinal,
            },
            description: desc.into(),
            function_path: f.into(),
            location: None,
            rlimit: Some(30_000_000),
            goals,
        }
    }

    fn none(_: &QueryRecord) -> Option<FunctionId> {
        None
    }

    fn ids(e: &Enumeration) -> Vec<&str> {
        e.obligations.iter().map(|o| o.id.as_str()).collect()
    }

    #[test]
    fn one_obligation_per_goal_with_kinds_callees_and_limits() {
        let q = query(
            "root.smt2",
            0,
            "Function-Def",
            "lib::g",
            vec![
                goal(1, "assertion failed", None),
                goal(
                    0,
                    "precondition not satisfied",
                    Some("req%vstd!std_specs.vec.vec_index."),
                ),
                goal(2, "precondition not satisfied", Some("req%lib!callee.")),
                goal(3, "possible division by zero", None),
                goal(4, "an unknown note", None),
            ],
        );
        let e = enumerate(&[q], &none, &SourceModel::default()).unwrap();
        assert_eq!(
            ids(&e),
            [
                "lib::g/Function-Def/0/0",
                "lib::g/Function-Def/0/1",
                "lib::g/Function-Def/0/2",
                "lib::g/Function-Def/0/3",
                "lib::g/Function-Def/0/4",
            ]
        );
        let kinds: Vec<K> = e.obligations.iter().map(|o| o.kind).collect();
        assert_eq!(
            kinds,
            [
                K::Bounds,
                K::Assertion,
                K::CalleePrecondition,
                K::DivisionByZero,
                K::Unclassified,
            ]
        );
        assert!(
            e.obligations
                .iter()
                .all(|o| o.normal_rlimit == Some(30_000_000))
        );
        assert_eq!(e.obligations[2].callee.as_deref(), Some("req%lib!callee."));
        assert!(e.skipped.is_empty());
    }

    #[test]
    fn recommends_expand_errors_and_profile_reruns_give_none() {
        let g = || vec![goal(0, "assertion failed", None)];
        let qs = [
            query("a", 0, "Function-Recommends", "lib::f", g()),
            query("a", 1, "Function-Expand-Errors", "lib::f", g()),
            query("a", 2, "Function-Def-Profile-Rerun", "lib::f", g()),
            query("a", 3, "Spec-Termination", "lib::f", g()),
        ];
        let e = enumerate(&qs, &none, &SourceModel::default()).unwrap();
        assert_eq!(ids(&e), ["lib::f/Spec-Termination/0/0"]);
        assert_eq!(e.skipped.len(), 3);
        assert!(
            e.skipped
                .iter()
                .all(|s| s.reason == SkipReason::NotAnObligationQuery)
        );
    }

    #[test]
    fn a_repeated_query_counts_once_and_the_first_record_wins() {
        let first = query(
            "a",
            0,
            "Function-Def",
            "lib::f",
            vec![goal(0, "assertion failed", None)],
        );
        let mut recheck = first.clone();
        recheck
            .goals
            .push(goal(1, "postcondition not satisfied", None));
        let e = enumerate(&[first, recheck], &none, &SourceModel::default()).unwrap();
        assert_eq!(ids(&e), ["lib::f/Function-Def/0/0"]);
        assert_eq!(e.skipped[0].reason, SkipReason::Repeated);
    }

    #[test]
    fn occurrences_number_queries_of_one_function_in_key_order() {
        // A loop body query and a spun-off nonlinear query of the same
        // function, given out of order.
        let g = || vec![goal(0, "assertion failed", None)];
        let qs = [
            query("rootlib!f._01.smt2", 0, "Function-Def", "lib::f", g()),
            query("root.smt2", 7, "Function-Def", "lib::f", g()),
            query("root.smt2", 3, "Function-Def", "lib::f", g()),
            query("root.smt2", 4, "Function-Def", "lib::h", g()),
        ];
        let e = enumerate(&qs, &none, &SourceModel::default()).unwrap();
        assert_eq!(
            ids(&e),
            [
                "lib::f/Function-Def/0/0",
                "lib::h/Function-Def/0/0",
                "lib::f/Function-Def/1/0",
                "lib::f/Function-Def/2/0",
            ]
        );
        // The same records in another order give the same identifiers.
        let mut rev = qs.to_vec();
        rev.reverse();
        assert_eq!(
            ids(&enumerate(&rev, &none, &SourceModel::default()).unwrap()),
            ids(&e)
        );
    }

    #[test]
    fn pointer_width_comes_from_the_goal_or_its_note() {
        let note =
            |w| format!("bitvector assertion not satisfied (with arch-size set to {w} bits)");
        let qs = [
            query(
                "a",
                0,
                "Function-Def",
                "lib::f",
                vec![goal(0, &note(32), None)],
            ),
            query(
                "a",
                1,
                "Function-Def",
                "lib::f",
                vec![goal(0, &note(64), None)],
            ),
            query(
                "a",
                2,
                "Function-Def",
                "lib::g",
                vec![GoalRecord {
                    pointer_width: Some(64),
                    ..goal(0, "assertion failed", None)
                }],
            ),
        ];
        let e = enumerate(&qs, &none, &SourceModel::default()).unwrap();
        let widths: Vec<Option<u8>> = e.obligations.iter().map(|o| o.pointer_width).collect();
        assert_eq!(widths, [Some(32), Some(64), Some(64)]);
        assert!(
            e.obligations[..2].iter().all(|o| o.kind == K::Assertion),
            "one obligation per width query, both assertions"
        );
    }

    #[test]
    fn driver_bugs_are_errors() {
        let q = query(
            "a",
            0,
            "Function-Def",
            "lib::f",
            vec![
                goal(0, "assertion failed", None),
                goal(0, "assertion failed", None),
            ],
        );
        assert!(matches!(
            enumerate(&[q], &none, &SourceModel::default()),
            Err(EnumerationError::DuplicateLabel { label: 0, .. })
        ));
        let q = query("a", 0, "", "lib::f", vec![]);
        assert!(matches!(
            enumerate(&[q], &none, &SourceModel::default()),
            Err(EnumerationError::UnnamedQuery { .. })
        ));
    }

    fn function(id: &str, rust_path: &str) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: FunctionId::new(id),
            rust_path: rust_path.into(),
            module_path: "crate".into(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::FnItem,
            in_verus_macro: true,
            attributes: vec![],
            has_body: true,
            body_span: None,
            span: SpanCandidates::default(),
            parent_function: None,
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: false,
            default_ensures_clauses: 0,
            elements: vec![],
            assume_sites: vec![],
            uninspected: vec![],
        }
    }

    #[test]
    fn the_path_resolver_maps_verus_paths_to_unique_rust_paths() {
        let model = SourceModel {
            functions: vec![
                function("crate::f", "crate::f"),
                function("crate::m::g", "crate::m::g"),
                function("crate::dup", "crate::dup"),
                function("crate::dup#2", "crate::dup"),
            ],
            ..Default::default()
        };
        let r = PathResolver::new(&model, "lib");
        assert_eq!(r.resolve_path("lib::f"), Some(FunctionId::new("crate::f")));
        assert_eq!(
            r.resolve_path("lib::m::g"),
            Some(FunctionId::new("crate::m::g"))
        );
        assert_eq!(r.resolve_path("lib::dup"), None, "ambiguous");
        assert_eq!(r.resolve_path("lib::impl&%0::f"), None);
        assert_eq!(r.resolve_path("other::f"), None);
        assert_eq!(r.resolve_path("libx::f"), None);

        let q = query(
            "a",
            0,
            "Function-Def",
            "lib::m::g",
            vec![goal(0, "assertion failed", None)],
        );
        let e = enumerate(&[q], &|q| r.resolve(q), &model).unwrap();
        assert_eq!(
            e.obligations[0].owning_function,
            Some(FunctionId::new("crate::m::g"))
        );
    }

    /// A bit-vector goal is a postcondition in a function checked in
    /// bit-vector mode and an assertion anywhere else, including when the
    /// owning function does not resolve (Requirement 6.10).
    #[test]
    fn bit_vector_goals_follow_the_owning_function() {
        let model = SourceModel {
            // sorted by identifier, as the model keeps them
            functions: vec![
                function("crate::f", "crate::f"),
                SourceFunction {
                    bit_vector: true,
                    ..function("crate::lemma", "crate::lemma")
                },
            ],
            ..Default::default()
        };
        let r = PathResolver::new(&model, "lib");
        let note = pinned::BIT_VECTOR_NOTE;
        let wide = format!("{note} (with arch-size set to 64 bits)");
        let qs = vec![
            query(
                "a",
                0,
                "Function-Def",
                "lib::lemma",
                vec![goal(0, note, None)],
            ),
            query(
                "a",
                1,
                "Function-Def",
                "lib::lemma",
                vec![goal(0, &wide, None)],
            ),
            query("a", 2, "Function-Def", "lib::f", vec![goal(0, note, None)]),
            query(
                "a",
                3,
                "Function-Def",
                "lib::other",
                vec![goal(0, note, None)],
            ),
            query(
                "a",
                4,
                "Function-Def",
                "lib::lemma",
                vec![goal(0, "assertion failed", None)],
            ),
        ];
        let e = enumerate(&qs, &|q| r.resolve(q), &model).unwrap();
        let kinds: Vec<K> = e.obligations.iter().map(|o| o.kind).collect();
        assert_eq!(
            kinds,
            [
                K::Postcondition,
                K::Postcondition,
                K::Assertion,
                K::Assertion,
                K::Assertion
            ]
        );
    }
}
