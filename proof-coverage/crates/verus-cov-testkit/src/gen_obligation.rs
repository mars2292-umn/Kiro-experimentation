//! G-obligation: Proof_Obligations with their Label attribution (task 5.3;
//! design, Testing Strategy).
//!
//! An [`ObligationSet`] is a small universe for the Core_Analyzer's tests:
//! functions, Source_Elements with spans, and Proof_Obligations. Each
//! [`ObligationCase`] carries the obligation as identification leaves it
//! (kind, category, owner and Goal_Element span set, every Check-derived
//! field null), the Normal_Verus_Run's resource limit, and its
//! [`HypothesisMap`]: which elements have a Label in the query (the
//! Initial_Check's enabled set), which are unlabelable, and how many
//! Unattributed_Hypotheses it has. Labels are the Labeler's
//! ([`label_for`]), so a Label names its element.
//!
//! The same element may occur in several obligations' queries, and some
//! elements occur in none, as Properties 26 to 28 need. Spans come from a
//! narrow range, so ties and null spans are common for the span order of
//! the Shrinking_Pass (Property 18). Some functions are marked as holding a
//! construct without per-obligation Checks (Requirement 11.7).
//!
//! The Label count per query is capped by
//! [`ObligationParams::max_labels`] (at most [`MAX_LABELS`]), so G-oracle can
//! script every subset of a query's Labels.
//!
//! ```
//! use proptest::strategy::{Strategy, ValueTree};
//! use proptest::test_runner::TestRunner;
//! use verus_cov_testkit::gen_obligation::{ObligationParams, obligation_set};
//!
//! let mut runner = TestRunner::deterministic();
//! let set = obligation_set(ObligationParams::default())
//!     .new_tree(&mut runner)
//!     .unwrap()
//!     .current();
//! for case in &set.obligations {
//!     assert!(case.hypotheses.is_well_formed());
//!     assert!(case.labels().len() <= ObligationParams::default().max_labels);
//! }
//! ```

use proptest::prelude::*;
use proptest::sample::{Index, subsequence};
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::driver_api::HypothesisMap;
use verus_cov_core::labeler::label_for;
use verus_cov_core::solver_api::{Label, LabelSet};
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationKind, ProofObligation};
use verus_cov_model::span::{SourceSpan, SpanMark};

/// The most Labels one generated query has; G-oracle scripts all `2^n`
/// subsets.
pub const MAX_LABELS: usize = 6;

/// The files generated spans name.
pub const OBLIGATION_FILES: [&str; 2] = ["src/lib.rs", "src/m.rs"];

/// Sizes and weights of [`obligation_set`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ObligationParams {
    /// At least 1.
    pub max_functions: usize,
    /// At least 1.
    pub max_elements: usize,
    /// At least 1; an [`ObligationSet`] always has at least one obligation.
    pub max_obligations: usize,
    /// Labels per query, at most [`MAX_LABELS`].
    pub max_labels: usize,
    /// Unlabelable elements per query.
    pub max_unlabelable: usize,
    /// The probability that a query has Unattributed_Hypotheses.
    pub unattributed_probability: f64,
    /// The probability that a function holds a construct without
    /// per-obligation Checks (Requirement 11.7).
    pub unsupported_probability: f64,
}

impl Default for ObligationParams {
    fn default() -> Self {
        Self {
            max_functions: 3,
            max_elements: 10,
            max_obligations: 4,
            max_labels: MAX_LABELS,
            max_unlabelable: 2,
            unattributed_probability: 0.15,
            unsupported_probability: 0.1,
        }
    }
}

impl ObligationParams {
    /// One obligation, for the per-obligation properties (15 to 25).
    pub fn single() -> Self {
        Self {
            max_obligations: 1,
            ..Self::default()
        }
    }
}

/// A Source_Element of the universe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenElement {
    pub id: ElementId,
    pub owning_function: Option<FunctionId>,
    /// Null about a quarter of the time; ties are common.
    pub span: Option<SourceSpan>,
}

/// One Proof_Obligation with its query's attribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObligationCase {
    /// As identification leaves it: Check-derived fields null.
    pub obligation: ProofObligation,
    /// The Normal_Verus_Run's limit for the goal's query (Requirement 7.2).
    pub normal_rlimit: Option<u64>,
    /// Labels distinct and named by [`label_for`]; `unlabelable` disjoint
    /// from `labels`.
    pub hypotheses: HypothesisMap,
}

impl ObligationCase {
    pub fn id(&self) -> &ObligationId {
        &self.obligation.id
    }

    /// Every Label of the query: the Initial_Check's enabled set.
    pub fn labels(&self) -> LabelSet {
        self.hypotheses.labels.values().cloned().collect()
    }

    /// How the query attributes `element`.
    pub fn classification(&self, element: &ElementId) -> Classification {
        if let Some(l) = self.hypotheses.labels.get(element) {
            Classification::Labeled(l.clone())
        } else if self.hypotheses.unlabelable.contains_key(element) {
            Classification::Unlabelable
        } else {
            Classification::Absent
        }
    }
}

/// How one query attributes one element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Classification {
    /// The element's Hypotheses are guarded by this Label.
    Labeled(Label),
    /// The element has a Hypothesis the Labeler could not guard
    /// (Requirement 5.6).
    Unlabelable,
    /// No Hypothesis of the element is in the query.
    Absent,
}

/// A universe of functions, elements and obligations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObligationSet {
    /// `f0`, `f1`, ...
    pub functions: Vec<FunctionId>,
    /// `e0`, `e1`, ..., each owned by one of `functions` or by none.
    pub elements: Vec<GenElement>,
    /// Non-empty, sorted by obligation identifier (`o0`, `o1`, ...).
    pub obligations: Vec<ObligationCase>,
    /// Functions holding a construct without per-obligation Checks
    /// (Requirement 11.7).
    pub unsupported_functions: BTreeSet<FunctionId>,
}

impl ObligationSet {
    pub fn element(&self, id: &ElementId) -> Option<&GenElement> {
        self.elements.iter().find(|e| &e.id == id)
    }

    pub fn obligation(&self, id: &ObligationId) -> Option<&ObligationCase> {
        self.obligations.iter().find(|o| o.id() == id)
    }

    /// The element of a Label of the query of `obligation`.
    pub fn element_of(&self, obligation: &ObligationId, label: &Label) -> Option<&ElementId> {
        self.obligation(obligation)?.hypotheses.element_of(label)
    }

    /// Whether `obligation` is subject to Requirement 11.7: its owning
    /// function holds a construct without per-obligation Checks.
    pub fn is_unsupported(&self, obligation: &ObligationCase) -> bool {
        obligation
            .obligation
            .owning_function
            .as_ref()
            .is_some_and(|f| self.unsupported_functions.contains(f))
    }

    /// Element spans by element, for the span order of the Shrinking_Pass.
    pub fn spans(&self) -> BTreeMap<ElementId, Option<SourceSpan>> {
        self.elements
            .iter()
            .map(|e| (e.id.clone(), e.span.clone()))
            .collect()
    }
}

/// A span from a narrow range: two files, a few lines and columns, so that
/// equal spans occur.
fn small_span() -> impl Strategy<Value = SourceSpan> {
    (0..OBLIGATION_FILES.len(), 1u32..6, 1u32..3, 0u32..2).prop_map(|(f, line, col, extra)| {
        SourceSpan::new(OBLIGATION_FILES[f], line, col, line + extra, col + 4).expect("well formed")
    })
}

fn optional_small_span() -> impl Strategy<Value = Option<SourceSpan>> {
    prop_oneof![1 => Just(None), 3 => small_span().prop_map(Some)]
}

fn kind() -> impl Strategy<Value = ObligationKind> {
    prop::sample::select(ObligationKind::ALL.to_vec())
}

/// The normal limit: absent about a fifth of the time.
fn normal_rlimit() -> impl Strategy<Value = Option<u64>> {
    prop_oneof![1 => Just(None), 4 => (1u64..5_000_000).prop_map(Some)]
}

#[derive(Debug, Clone)]
struct ObligationSeed {
    kind: ObligationKind,
    owner: Option<Index>,
    goal_span: Option<SourceSpan>,
    normal_rlimit: Option<u64>,
    /// Indices into the elements: the first `labeled` are labeled, the
    /// rest unlabelable.
    picked: Vec<usize>,
    labeled: usize,
    unattributed: usize,
}

fn obligation_seed(
    params: ObligationParams,
    elements: usize,
) -> impl Strategy<Value = ObligationSeed> {
    let max_labels = params.max_labels.min(MAX_LABELS);
    let max_picked = (max_labels + params.max_unlabelable).min(elements);
    (
        kind(),
        prop::option::weighted(0.85, any::<Index>()),
        optional_small_span(),
        normal_rlimit(),
        subsequence((0..elements).collect::<Vec<_>>(), 0..=max_picked)
            .prop_shuffle()
            .prop_flat_map(move |picked| {
                let n = picked.len();
                let lo = n.saturating_sub(params.max_unlabelable);
                let hi = n.min(max_labels);
                (Just(picked), lo..=hi)
            }),
        prop::bool::weighted(params.unattributed_probability),
        1usize..4,
    )
        .prop_map(
            |(kind, owner, goal_span, normal_rlimit, (picked, labeled), has_unattributed, n)| {
                ObligationSeed {
                    kind,
                    owner,
                    goal_span,
                    normal_rlimit,
                    picked,
                    labeled,
                    unattributed: if has_unattributed { n } else { 0 },
                }
            },
        )
}

/// An [`ObligationSet`] (G-obligation).
pub fn obligation_set(params: ObligationParams) -> impl Strategy<Value = ObligationSet> {
    assert!(params.max_functions >= 1 && params.max_elements >= 1 && params.max_obligations >= 1);
    (1..=params.max_functions, 1..=params.max_elements)
        .prop_flat_map(move |(nf, ne)| {
            (
                Just(nf),
                prop::collection::vec(
                    (prop::option::weighted(0.85, 0..nf), optional_small_span()),
                    ne,
                ),
                prop::collection::vec(obligation_seed(params, ne), 1..=params.max_obligations),
                prop::collection::vec(prop::bool::weighted(params.unsupported_probability), nf),
            )
        })
        .prop_map(|(nf, element_seeds, obligation_seeds, unsupported)| {
            let functions: Vec<FunctionId> =
                (0..nf).map(|i| FunctionId::new(format!("f{i}"))).collect();
            let elements: Vec<GenElement> = element_seeds
                .into_iter()
                .enumerate()
                .map(|(i, (owner, span))| GenElement {
                    id: ElementId::new(format!("e{i}")),
                    owning_function: owner.map(|f| functions[f].clone()),
                    span,
                })
                .collect();
            let obligations = obligation_seeds
                .into_iter()
                .enumerate()
                .map(|(i, s)| build_case(i, s, &functions, &elements))
                .collect();
            let unsupported_functions = functions
                .iter()
                .zip(unsupported)
                .filter(|(_, u)| *u)
                .map(|(f, _)| f.clone())
                .collect();
            ObligationSet {
                functions,
                elements,
                obligations,
                unsupported_functions,
            }
        })
}

fn build_case(
    i: usize,
    s: ObligationSeed,
    functions: &[FunctionId],
    elements: &[GenElement],
) -> ObligationCase {
    let owner = s
        .owner
        .map(|ix| functions[ix.index(functions.len())].clone());
    let mark = if s.goal_span.is_some() {
        SpanMark::Direct
    } else {
        SpanMark::Unmapped
    };
    // Two digits keep `o10` after `o9` in identifier order.
    let id = ObligationId::new(format!("o{i:02}"));
    let mut obligation = ProofObligation::new(id, s.kind, owner, s.goal_span, mark);
    obligation.unattributed_hypotheses = s.unattributed;
    let (labeled, unlabelable) = s.picked.split_at(s.labeled);
    let hypotheses = HypothesisMap {
        labels: labeled
            .iter()
            .map(|&e| {
                let id = elements[e].id.clone();
                let label = label_for(&id);
                (id, label)
            })
            .collect(),
        unlabelable: unlabelable
            .iter()
            .map(|&e| (elements[e].id.clone(), "quantifier trigger".to_owned()))
            .collect(),
        unattributed_hypotheses: s.unattributed,
    };
    ObligationCase {
        obligation,
        normal_rlimit: s.normal_rlimit,
        hypotheses,
    }
}

/// The invariants of a generated set, or the first one that fails.
pub fn obligation_set_is_consistent(set: &ObligationSet) -> Result<(), String> {
    let element_ids: BTreeSet<&ElementId> = set.elements.iter().map(|e| &e.id).collect();
    if element_ids.len() != set.elements.len() {
        return Err("duplicate element ids".into());
    }
    let functions: BTreeSet<&FunctionId> = set.functions.iter().collect();
    for e in &set.elements {
        if let Some(f) = &e.owning_function
            && !functions.contains(f)
        {
            return Err(format!("{:?}: unknown owner {f:?}", e.id));
        }
    }
    if set.obligations.is_empty() {
        return Err("no obligation".into());
    }
    let ids: Vec<&ObligationId> = set.obligations.iter().map(|o| o.id()).collect();
    if !ids.windows(2).all(|w| w[0] < w[1]) {
        return Err("obligations not sorted by unique id".into());
    }
    for o in &set.obligations {
        let ob = &o.obligation;
        if ob.category != verus_cov_model::obligation::category_of(ob.kind) {
            return Err(format!("{:?}: category does not match kind", ob.id));
        }
        if ob.initial_check.is_some()
            || ob.baseline_cost.is_some()
            || ob.initial_core.is_some()
            || ob.confirmation_check.is_some()
            || ob.final_core.is_some()
        {
            return Err(format!("{:?}: a Check-derived field is set", ob.id));
        }
        if !o.hypotheses.is_well_formed() {
            return Err(format!("{:?}: malformed hypothesis map", ob.id));
        }
        if o.hypotheses.labels.len() > MAX_LABELS {
            return Err(format!("{:?}: too many Labels", ob.id));
        }
        for (e, l) in &o.hypotheses.labels {
            if !element_ids.contains(e) || *l != label_for(e) {
                return Err(format!("{:?}: bad Label of {e:?}", ob.id));
            }
        }
        if o.hypotheses
            .unlabelable
            .keys()
            .any(|e| !element_ids.contains(e))
        {
            return Err(format!("{:?}: unknown unlabelable element", ob.id));
        }
        if o.hypotheses.unattributed_hypotheses != ob.unattributed_hypotheses {
            return Err(format!("{:?}: unattributed counts disagree", ob.id));
        }
        if let Some(f) = &ob.owning_function
            && !functions.contains(f)
        {
            return Err(format!("{:?}: unknown owner", ob.id));
        }
        if (ob.goal_span.is_none()) != (ob.goal_span_mark == SpanMark::Unmapped) {
            return Err(format!("{:?}: goal span and mark disagree", ob.id));
        }
    }
    if set
        .unsupported_functions
        .iter()
        .any(|f| !functions.contains(f))
    {
        return Err("unknown unsupported function".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    #[test]
    fn sets_are_consistent_and_cover_the_shapes() {
        let mut runner = TestRunner::deterministic();
        let strategy = obligation_set(ObligationParams::default());
        let mut seen = BTreeSet::new();
        let mut kinds = BTreeSet::new();
        for _ in 0..400 {
            let set = strategy.new_tree(&mut runner).unwrap().current();
            obligation_set_is_consistent(&set).unwrap();
            for o in &set.obligations {
                kinds.insert(o.obligation.kind);
                let n = o.hypotheses.labels.len();
                seen.insert(match n {
                    0 => "no Label",
                    MAX_LABELS => "most Labels",
                    _ => "some Labels",
                });
                if !o.hypotheses.unlabelable.is_empty() {
                    seen.insert("unlabelable");
                }
                if o.hypotheses.unattributed_hypotheses > 0 {
                    seen.insert("unattributed");
                }
                if o.obligation.owning_function.is_none() {
                    seen.insert("owner unknown");
                }
                if o.obligation.goal_span.is_none() {
                    seen.insert("goal unmapped");
                }
                if o.normal_rlimit.is_none() {
                    seen.insert("no normal limit");
                }
                if set.is_unsupported(o) {
                    seen.insert("unsupported owner");
                }
                let spans: Vec<Option<&SourceSpan>> = o
                    .hypotheses
                    .labels
                    .keys()
                    .map(|e| set.element(e).unwrap().span.as_ref())
                    .collect();
                if spans.iter().any(Option::is_none) {
                    seen.insert("labeled element without span");
                }
                let present: Vec<&SourceSpan> = spans.iter().flatten().copied().collect();
                if present.len() != present.iter().collect::<BTreeSet<_>>().len() {
                    seen.insert("tied spans");
                }
            }
            if set.obligations.len() > 1 {
                let shared = set.elements.iter().any(|e| {
                    set.obligations
                        .iter()
                        .filter(|o| o.hypotheses.labels.contains_key(&e.id))
                        .count()
                        > 1
                });
                if shared {
                    seen.insert("element in two queries");
                }
            }
            let in_no_query = set.elements.iter().any(|e| {
                set.obligations
                    .iter()
                    .all(|o| o.classification(&e.id) == Classification::Absent)
            });
            if in_no_query {
                seen.insert("element in no query");
            }
        }
        for case in [
            "no Label",
            "some Labels",
            "most Labels",
            "unlabelable",
            "unattributed",
            "owner unknown",
            "goal unmapped",
            "no normal limit",
            "unsupported owner",
            "labeled element without span",
            "tied spans",
            "element in two queries",
            "element in no query",
        ] {
            assert!(seen.contains(case), "never generated: {case}");
        }
        assert_eq!(kinds.len(), ObligationKind::ALL.len(), "every kind");
    }

    #[test]
    fn single_gives_one_obligation_and_labels_name_elements() {
        let mut runner = TestRunner::deterministic();
        let strategy = obligation_set(ObligationParams::single());
        for _ in 0..100 {
            let set = strategy.new_tree(&mut runner).unwrap().current();
            assert_eq!(set.obligations.len(), 1);
            let o = &set.obligations[0];
            for (e, l) in &o.hypotheses.labels {
                assert_eq!(set.element_of(o.id(), l), Some(e));
                assert_eq!(o.classification(e), Classification::Labeled(l.clone()));
            }
        }
    }
}
