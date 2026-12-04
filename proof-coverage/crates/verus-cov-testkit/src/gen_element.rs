//! G-element: realistic inputs of Element_Status aggregation (tasks 10.2 to
//! 10.5; design, Testing Strategy).
//!
//! An [`ElementCase`] is a [`StatusCase`] (G-status) with a Trust_Mapper
//! result for every element and the obligations of Requirement 11.9.
//! [`run_element_case`] runs it as the Core_Analyzer does: the Checks of
//! every obligation through [`run_status_case`], then
//! [`assign_obligation_statuses`] per obligation, giving an [`ElementRun`]
//! that holds exactly what
//! [`assign_element_statuses`](verus_cov_core::element_status::assign_element_statuses)
//! takes.
//!
//! To reach every branch of Requirement 11 often:
//!
//! - about a third of the cases are *clean*: no Unattributed_Hypothesis, no
//!   function subject to Requirement 11.7, and an unsat Initial_Check and
//!   Confirmation_Check forced on every obligation, so whole categories are
//!   clean and Redundant, Unused and no_hypothesis_occurrence occur;
//! - about a third are *promotion* cases: no Unattributed_Hypothesis, but
//!   functions subject to 11.7 (half of them) and some obligations with an
//!   arbitrary Initial_Check, up to six obligations so that categories are shared,
//!   and no 11.9 obligation, so the overrides of 11.11 replace Redundant
//!   and Unused statuses; the rest use G-status's defaults, which reach
//!   11.4 most;
//! - every Trust_Class occurs, with excluded_by_arguments on some
//!   Not_Verified elements; Trusted and Not_Verified elements keep the
//!   Obligation_Statuses their Labels get;
//! - some obligations of functions subject to 11.7 have Hypotheses that
//!   cannot be determined (11.9): their attribution is empty, so they give
//!   no Obligation_Status, and their Unattributed_Hypothesis count is 0, so
//!   only the 11.9 list makes them count as unattributed;
//! - an element appears in few queries, so most elements have no
//!   Obligation_Status in some category, and a category often has no
//!   obligation at all.
//!
//! [`reference_element_statuses`] is a reading of Requirement 11 written
//! from its text; it shares no code with `element_status.rs`.
//!
//! ```
//! use proptest::strategy::{Strategy, ValueTree};
//! use proptest::test_runner::TestRunner;
//! use verus_cov_testkit::gen_element::{ElementParams, element_case, run_element_case};
//!
//! let mut runner = TestRunner::deterministic();
//! let case = element_case(ElementParams::default())
//!     .new_tree(&mut runner)
//!     .unwrap()
//!     .current();
//! let run = run_element_case(&case);
//! assert_eq!(run.elements.len(), case.status.set.elements.len());
//! ```

use crate::gen_obligation::ObligationParams;
use crate::gen_status::{StatusCase, StatusParams, StatusRun, run_status_case, status_case};
use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::driver_api::HypothesisMap;
use verus_cov_core::element_status::ElementStatusInput;
use verus_cov_core::obligation_status::assign_obligation_statuses;
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ProofObligation};
use verus_cov_model::source::{ElementTrust, TrustClass};
use verus_cov_model::status::{
    ElementStatus, ObligationStatus, ObligationStatusEntry, StatusReason,
};

/// Weights of [`element_case`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementParams {
    /// G-status's weights for the cases that are not clean.
    pub status: StatusParams,
    /// The probability that a case is clean (module documentation).
    pub clean_probability: f64,
    /// The probability that a case is a promotion case.
    pub promotion_probability: f64,
    /// Relative weights of the Trust_Classes Checked, Trusted, Not_Verified.
    pub class_weights: (u32, u32, u32),
    /// The probability that a Not_Verified element is excluded by arguments.
    pub excluded_probability: f64,
    /// The probability that an obligation of a function subject to 11.7 has
    /// Hypotheses that cannot be determined (11.9).
    pub undetermined_probability: f64,
}

impl Default for ElementParams {
    fn default() -> Self {
        Self {
            status: StatusParams::default(),
            clean_probability: 0.3,
            promotion_probability: 0.3,
            class_weights: (8, 1, 1),
            excluded_probability: 0.5,
            undetermined_probability: 0.5,
        }
    }
}

/// The G-status weights of a clean case.
fn clean_params(base: StatusParams) -> StatusParams {
    StatusParams {
        obligations: ObligationParams {
            unattributed_probability: 0.0,
            unsupported_probability: 0.0,
            ..base.obligations
        },
        truthful_probability: 0.0,
        force_probability: 1.0,
        overlap_probability: 0.0,
    }
}

/// The G-status weights of a promotion case: with functions subject to
/// 11.7, or with none so that divergence decides.
fn promotion_params(base: StatusParams, unsupported: bool) -> StatusParams {
    StatusParams {
        obligations: ObligationParams {
            unattributed_probability: 0.0,
            unsupported_probability: if unsupported { 0.35 } else { 0.0 },
            max_obligations: 6,
            ..base.obligations
        },
        truthful_probability: 0.0,
        force_probability: if unsupported { 1.0 } else { 0.75 },
        overlap_probability: 0.0,
    }
}

/// The kind of an [`ElementCase`] (module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseKind {
    Clean,
    /// A promotion case with functions subject to 11.7.
    PromotionUnsupported,
    /// A promotion case without them.
    PromotionDivergence,
    Default,
}

/// One generated run.
#[derive(Debug, Clone)]
pub struct ElementCase {
    pub status: StatusCase,
    pub kind: CaseKind,
    /// One Trust_Mapper result per element of `status.set`.
    pub trust: BTreeMap<ElementId, ElementTrust>,
    /// Obligations of functions subject to 11.7 whose Hypotheses cannot be
    /// determined (11.9).
    pub undetermined: BTreeSet<ObligationId>,
}

/// One run after every Obligation_Status is assigned, as the Core_Analyzer
/// would hold it.
#[derive(Debug, Clone)]
pub struct ElementRun {
    pub elements: BTreeMap<ElementId, ElementTrust>,
    /// With the Initial_Check, Confirmation_Check and Final_Core fields
    /// filled in, and the Unattributed_Hypothesis count of the attribution.
    pub obligations: Vec<ProofObligation>,
    pub obligation_statuses: Vec<ObligationStatusEntry>,
    pub unsupported_functions: BTreeSet<FunctionId>,
    pub undetermined: BTreeSet<ObligationId>,
    /// The per-obligation runs, with the 11.9 attributions emptied.
    pub runs: Vec<StatusRun>,
}

impl ElementRun {
    pub fn input(&self) -> ElementStatusInput<'_> {
        ElementStatusInput {
            elements: &self.elements,
            obligations: &self.obligations,
            obligation_statuses: &self.obligation_statuses,
            unsupported_functions: &self.unsupported_functions,
            undetermined_hypotheses: &self.undetermined,
        }
    }

    /// The category of an obligation of the run.
    pub fn category_of(&self, obligation: &ObligationId) -> Option<ObligationCategory> {
        self.obligations
            .iter()
            .find(|o| &o.id == obligation)
            .map(|o| o.category)
    }

    /// The Obligation_Statuses of `element` for obligations of `category`.
    pub fn statuses_of(
        &self,
        element: &ElementId,
        category: ObligationCategory,
    ) -> Vec<ObligationStatus> {
        self.obligation_statuses
            .iter()
            .filter(|s| &s.element == element && self.category_of(&s.obligation) == Some(category))
            .map(|s| s.status)
            .collect()
    }
}

fn trust(weights: (u32, u32, u32), excluded: f64) -> impl Strategy<Value = ElementTrust> {
    let (c, t, n) = weights;
    prop_oneof![
        c => Just(ElementTrust { class: TrustClass::Checked, excluded_by_arguments: false }),
        t => Just(ElementTrust { class: TrustClass::Trusted, excluded_by_arguments: false }),
        n => prop::bool::weighted(excluded).prop_map(|x| ElementTrust {
            class: TrustClass::NotVerified,
            excluded_by_arguments: x,
        }),
    ]
}

/// An [`ElementCase`] (G-element).
pub fn element_case(params: ElementParams) -> impl Strategy<Value = ElementCase> {
    let other = (1.0 - params.clean_probability - params.promotion_probability).max(0.0);
    let weight = |p: f64| (p * 1000.0).round() as u32;
    prop_oneof![
        weight(params.clean_probability) => Just(CaseKind::Clean),
        weight(params.promotion_probability / 2.0) => Just(CaseKind::PromotionUnsupported),
        weight(params.promotion_probability / 2.0) => Just(CaseKind::PromotionDivergence),
        weight(other) => Just(CaseKind::Default),
    ]
    .prop_flat_map(move |kind| {
        let p = match kind {
            CaseKind::Clean => clean_params(params.status),
            CaseKind::PromotionUnsupported => promotion_params(params.status, true),
            CaseKind::PromotionDivergence => promotion_params(params.status, false),
            CaseKind::Default => params.status,
        };
        (Just(kind), status_case(p))
    })
    .prop_flat_map(move |(kind, status)| {
        let n = status.set.elements.len();
        let m = status.set.obligations.len();
        (
            Just(kind),
            Just(status),
            prop::collection::vec(trust(params.class_weights, params.excluded_probability), n),
            prop::collection::vec(
                prop::bool::weighted(if kind == CaseKind::PromotionUnsupported {
                    0.0
                } else {
                    params.undetermined_probability
                }),
                m,
            ),
        )
    })
    .prop_map(|(kind, status, trusts, picks)| {
        let trust = status
            .set
            .elements
            .iter()
            .map(|e| e.id.clone())
            .zip(trusts)
            .collect();
        let undetermined = status
            .set
            .obligations
            .iter()
            .zip(picks)
            .filter(|(o, pick)| *pick && status.set.is_unsupported(o))
            .map(|(o, _)| o.id().clone())
            .collect();
        ElementCase {
            status,
            kind,
            trust,
            undetermined,
        }
    })
}

/// Run `case` as the Core_Analyzer does, up to the Obligation_Statuses.
///
/// # Panics
///
/// If Obligation_Status assignment reports an invariant violation
/// (Properties 22 to 25 cover those).
pub fn run_element_case(case: &ElementCase) -> ElementRun {
    let mut runs = run_status_case(&case.status);
    let mut obligations = Vec::with_capacity(runs.len());
    let mut obligation_statuses = Vec::new();
    for (run, o) in runs.iter_mut().zip(&case.status.set.obligations) {
        let mut obligation = o.obligation.clone();
        if case.undetermined.contains(&run.id) {
            // 11.9: no Check ran, and nothing is known of the Hypotheses.
            run.hypotheses = HypothesisMap::default();
        }
        if let Some(initial) = &run.initial {
            initial.apply_to(&mut obligation);
        }
        if let Some(shrink) = &run.shrink {
            shrink.apply_to(&mut obligation);
        }
        obligation.unattributed_hypotheses = run.hypotheses.unattributed_hypotheses;
        obligation_statuses.extend(
            assign_obligation_statuses(&run.input())
                .expect("Obligation_Status assignment keeps its invariants"),
        );
        obligations.push(obligation);
    }
    ElementRun {
        elements: case.trust.clone(),
        obligations,
        obligation_statuses,
        unsupported_functions: case.status.set.unsupported_functions.clone(),
        undetermined: case.undetermined.clone(),
        runs,
    }
}

// ---------------------------------------------------------------------------
// The reference reading of Requirement 11
// ---------------------------------------------------------------------------

/// The Status_Reason order of Requirement 11.8, copied from its text.
pub const REASON_ORDER_11_8: [StatusReason; 10] = [
    StatusReason::UnsupportedFeature,
    StatusReason::InstrumentationDivergence,
    StatusReason::UnattributedHypothesis,
    StatusReason::Unlabelable,
    StatusReason::CoreNotConfirmed,
    StatusReason::SolverError,
    StatusReason::Unknown,
    StatusReason::ResourceLimitExceeded,
    StatusReason::BudgetExhausted,
    StatusReason::ShrinkingDisabled,
];

/// What the obligations of one category say, read from the run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CategoryState {
    /// The category has at least one obligation.
    pub any: bool,
    /// One has an Unattributed_Hypothesis, counting 11.9.
    pub unattributed: bool,
    /// One is subject to 11.7.
    pub unsupported: bool,
    /// One has an Initial_Check result other than unsat.
    pub not_unsat: bool,
}

impl CategoryState {
    /// The condition shared by 11.3, 11.10 and 21.2: every obligation of the
    /// category had an unsat Initial_Check, is not subject to 11.7 and has
    /// zero Unattributed_Hypotheses (vacuously true with no obligation).
    pub fn clean(self) -> bool {
        !self.unattributed && !self.unsupported && !self.not_unsat
    }
}

/// The [`CategoryState`] of every category of `run`.
pub fn category_states(run: &ElementRun) -> BTreeMap<ObligationCategory, CategoryState> {
    let mut out: BTreeMap<ObligationCategory, CategoryState> = ObligationCategory::ALL
        .into_iter()
        .map(|c| (c, CategoryState::default()))
        .collect();
    for o in &run.obligations {
        let s = out.get_mut(&o.category).expect("every category");
        s.any = true;
        let under_11_7 = match &o.owning_function {
            Some(f) => run.unsupported_functions.contains(f),
            None => false,
        };
        if o.unattributed_hypotheses > 0 || run.undetermined.contains(&o.id) {
            s.unattributed = true;
        }
        if under_11_7 {
            s.unsupported = true;
        }
        if o.initial_check != Some(CheckResult::Unsat) {
            s.not_unsat = true;
        }
    }
    out
}

/// Which criterion of Requirement 11 decided an Element_Status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementBranch {
    /// 11.5.
    Trusted,
    /// 11.6, with excluded_by_arguments.
    NotVerifiedExcluded,
    /// 11.6, without a reason.
    NotVerifiedPlain,
    /// 11.2: a Necessary Obligation_Status.
    Necessary,
    /// 11.2 and 11.8: Assumed_Necessary with this reason.
    Assumed(StatusReason),
    /// 11.4, the element having Redundant or Unused Obligation_Statuses in
    /// the category (`true`) or none (`false`).
    Unattributed(bool),
    /// 11.11 with unsupported_feature, likewise.
    Unsupported(bool),
    /// 11.11 with instrumentation_divergence, likewise.
    Divergence(bool),
    /// 11.2: Redundant.
    Redundant,
    /// 11.2: Unused without a reason.
    Unused,
    /// 11.3: Unused with no_hypothesis_occurrence.
    NoOccurrence,
}

/// The expected Element_Status of one element for one category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpectedElement {
    pub status: ElementStatus,
    pub branch: ElementBranch,
}

/// The Element_Statuses Requirement 11 prescribes for `run`, per element and
/// category.
pub fn reference_element_statuses(
    run: &ElementRun,
) -> BTreeMap<(ElementId, ObligationCategory), ExpectedElement> {
    let states = category_states(run);
    let mut out = BTreeMap::new();
    for (element, trust) in &run.elements {
        for category in ObligationCategory::ALL {
            let e = match trust.class {
                TrustClass::Trusted => ExpectedElement {
                    status: ElementStatus::Trusted,
                    branch: ElementBranch::Trusted,
                },
                TrustClass::NotVerified if trust.excluded_by_arguments => ExpectedElement {
                    status: ElementStatus::NotVerified {
                        reason: Some(StatusReason::ExcludedByArguments),
                    },
                    branch: ElementBranch::NotVerifiedExcluded,
                },
                TrustClass::NotVerified => ExpectedElement {
                    status: ElementStatus::NotVerified { reason: None },
                    branch: ElementBranch::NotVerifiedPlain,
                },
                TrustClass::Checked => {
                    checked(&run.statuses_of(element, category), states[&category])
                }
            };
            out.insert((element.clone(), category), e);
        }
    }
    out
}

fn checked(own: &[ObligationStatus], state: CategoryState) -> ExpectedElement {
    let assumed = |reason| ElementStatus::Assumed { reason };
    // 11.2: Necessary first.
    if own.iter().any(|s| matches!(s, ObligationStatus::Necessary)) {
        return ExpectedElement {
            status: ElementStatus::Necessary,
            branch: ElementBranch::Necessary,
        };
    }
    // 11.2 and 11.8: Assumed_Necessary, with the first reason that occurs.
    for reason in REASON_ORDER_11_8 {
        if own.contains(&ObligationStatus::Assumed { reason }) {
            return ExpectedElement {
                status: assumed(reason),
                branch: ElementBranch::Assumed(reason),
            };
        }
    }
    // No Necessary or Assumed_Necessary status: 11.4, then 11.11.
    let has = !own.is_empty();
    if state.unattributed {
        return ExpectedElement {
            status: assumed(StatusReason::UnattributedHypothesis),
            branch: ElementBranch::Unattributed(has),
        };
    }
    if state.unsupported {
        return ExpectedElement {
            status: assumed(StatusReason::UnsupportedFeature),
            branch: ElementBranch::Unsupported(has),
        };
    }
    if state.not_unsat {
        return ExpectedElement {
            status: assumed(StatusReason::InstrumentationDivergence),
            branch: ElementBranch::Divergence(has),
        };
    }
    // 11.2 for Redundant and Unused; else 11.3.
    if own.contains(&ObligationStatus::Redundant) {
        ExpectedElement {
            status: ElementStatus::Redundant,
            branch: ElementBranch::Redundant,
        }
    } else if own.contains(&ObligationStatus::Unused) {
        ExpectedElement {
            status: ElementStatus::Unused { reason: None },
            branch: ElementBranch::Unused,
        }
    } else {
        ExpectedElement {
            status: ElementStatus::Unused {
                reason: Some(StatusReason::NoHypothesisOccurrence),
            },
            branch: ElementBranch::NoOccurrence,
        }
    }
}
