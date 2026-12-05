//! Element_Status aggregation (task 10.1; Requirements 11.1 to 11.11, 21.2;
//! design, Core Algorithms, "Element_Status aggregation").
//!
//! [`assign_element_statuses`] gives each Source_Element exactly three
//! Element_Statuses, one per Obligation_Category (11.1), in this order:
//!
//! 1. Trust_Class Trusted → Trusted (11.5); Not_Verified → Not_Verified,
//!    with excluded_by_arguments when the Trust_Mapper set it (11.6).
//! 2. A Checked element with a Necessary Obligation_Status in the category
//!    → Necessary; else with an Assumed_Necessary one → Assumed_Necessary,
//!    its reason the first of [`ASSUMED_REASON_PRECEDENCE`] among them
//!    (11.2, 11.8).
//! 3. Otherwise, whether it has Redundant or Unused statuses or none, the
//!    first override that holds for the category's obligations:
//!    - one has an Unattributed_Hypothesis, counting those 11.9 treats as
//!      having one → Assumed unattributed_hypothesis (11.4);
//!    - one is subject to 11.7 → Assumed unsupported_feature (11.11).
//!
//!    An Initial_Check result other than unsat promotes nothing beyond its
//!    own query: 10.2 (c) already gives every element with a Hypothesis
//!    there an Assumed_Necessary instrumentation_divergence status, and an
//!    element without one is not among the facts that query's proof uses.
//!    An obligation whose query could not be obtained has no known
//!    Hypotheses; 11.9 counts it as having an Unattributed_Hypothesis.
//! 4. Otherwise Redundant if a Redundant status occurs, else Unused if an
//!    Unused one does (11.2), else Unused with no_hypothesis_occurrence
//!    (11.3).
//!
//! The category's obligations are every Proof_Obligation of the run in that
//! category, not only those of the element's function: the requirements
//! quantify over "every Proof_Obligation of that Obligation_Category".
//!
//! Before returning, [`check_element_invariants`] checks the result. A
//! violation is an internal error (1.10), never a status:
//!
//! - three Element_Statuses per element, one per category (11.1);
//! - Trusted and Not_Verified exactly as the Trust_Class says (11.5, 11.6);
//! - **element soundness** (11.10): Redundant or Unused only when every
//!   Obligation_Status of the element for the category is Redundant or
//!   Unused and every obligation of the category is not subject to 11.7
//!   and has zero Unattributed_Hypotheses (11.9 included);
//! - **no occurrence** (21.2): Unused with no_hypothesis_occurrence only
//!   when, in addition, the element has no Obligation_Status for the
//!   category.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ProofObligation};
use verus_cov_model::source::{ElementTrust, TrustClass};
use verus_cov_model::status::{
    ASSUMED_REASON_PRECEDENCE, ElementStatus, ElementStatusEntry, ObligationStatus,
    ObligationStatusEntry, StatusReason,
};

/// Everything Element_Status aggregation reads, after every
/// Obligation_Status of the run is assigned (11.1).
#[derive(Debug, Clone, Copy)]
pub struct ElementStatusInput<'a> {
    /// Every Source_Element of the run with its Trust_Mapper result
    /// (`TrustMap::elements`).
    pub elements: &'a BTreeMap<ElementId, ElementTrust>,
    /// Every Proof_Obligation of the run, with its Initial_Check result and
    /// Unattributed_Hypothesis count.
    pub obligations: &'a [ProofObligation],
    /// Every Obligation_Status of the run.
    pub obligation_statuses: &'a [ObligationStatusEntry],
    /// Functions containing a construct for which no per-obligation Checks
    /// can be produced (11.7); every obligation they own is subject to it.
    pub unsupported_functions: &'a BTreeSet<FunctionId>,
    /// Obligations whose Hypotheses cannot be determined: those of the
    /// functions subject to 11.7, and those whose query could not be
    /// obtained (Initial_Check solver_error); each counts as having an
    /// Unattributed_Hypothesis (11.9).
    pub undetermined_hypotheses: &'a BTreeSet<ObligationId>,
}

/// Inconsistent input or a violated invariant: an internal error
/// (Requirement 1.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ElementStatusError {
    /// Two Proof_Obligations share an id.
    DuplicateObligation { obligation: ObligationId },
    /// An Obligation_Status names an obligation that is not in the run.
    UnknownObligation {
        obligation: ObligationId,
        element: ElementId,
    },
    /// An Obligation_Status names an element that is not in the run.
    UnknownElement {
        obligation: ObligationId,
        element: ElementId,
    },
    /// Two Obligation_Statuses for one pair (Requirement 10.1).
    DuplicateStatus {
        obligation: ObligationId,
        element: ElementId,
    },
    /// An obligation not subject to 11.7 has no Initial_Check result.
    MissingInitialCheck { obligation: ObligationId },
    /// An obligation is listed under 11.9 but it is not in the run, or its
    /// function is not subject to 11.7 and its Initial_Check result is not
    /// solver_error.
    UndeterminedUnexplained { obligation: ObligationId },
    /// A Trust_Mapper result with excluded_by_arguments on a class other
    /// than Not_Verified.
    MalformedTrust { element: ElementId },
    /// The Element_Statuses break an invariant of Requirement 11 or 21.2.
    Invariant {
        element: ElementId,
        category: Option<ObligationCategory>,
        detail: &'static str,
    },
}

impl fmt::Display for ElementStatusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ElementStatusError::DuplicateObligation { obligation } => write!(
                f,
                "internal error: two Proof_Obligations have the id {obligation}"
            ),
            ElementStatusError::UnknownObligation {
                obligation,
                element,
            } => write!(
                f,
                "internal error: the Obligation_Status of element {element} names \
                 obligation {obligation}, which is not in the run"
            ),
            ElementStatusError::UnknownElement {
                obligation,
                element,
            } => write!(
                f,
                "internal error: an Obligation_Status of obligation {obligation} names \
                 element {element}, which is not in the run"
            ),
            ElementStatusError::DuplicateStatus {
                obligation,
                element,
            } => write!(
                f,
                "internal error: element {element} has more than one Obligation_Status \
                 for obligation {obligation}"
            ),
            ElementStatusError::MissingInitialCheck { obligation } => write!(
                f,
                "internal error: obligation {obligation} is not subject to Requirement \
                 11.7 but has no Initial_Check result"
            ),
            ElementStatusError::UndeterminedUnexplained { obligation } => write!(
                f,
                "internal error: obligation {obligation} is listed as having \
                 undetermined Hypotheses, but it is neither an obligation of a \
                 function subject to Requirement 11.7 nor one whose query could not \
                 be obtained"
            ),
            ElementStatusError::MalformedTrust { element } => write!(
                f,
                "internal error: element {element} is excluded by arguments but its \
                 Trust_Class is not not_verified"
            ),
            ElementStatusError::Invariant {
                element,
                category,
                detail,
            } => match category {
                Some(c) => write!(
                    f,
                    "internal error: Element_Status of element {element} for category \
                     {c:?}: {detail}"
                ),
                None => write!(
                    f,
                    "internal error: Element_Statuses of element {element}: {detail}"
                ),
            },
        }
    }
}

impl std::error::Error for ElementStatusError {}

/// What the obligations of one category say about every element.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CategoryFacts {
    /// An obligation has an Unattributed_Hypothesis, 11.9 included (11.4).
    unattributed: bool,
    /// An obligation is subject to 11.7 (11.11).
    unsupported: bool,
}

/// The obligations of the run, indexed, with the input checked.
struct Run<'a> {
    obligations: BTreeMap<&'a ObligationId, &'a ProofObligation>,
    /// Per element and category, the element's Obligation_Statuses.
    statuses: BTreeMap<(&'a ElementId, ObligationCategory), Vec<ObligationStatus>>,
    facts: BTreeMap<ObligationCategory, CategoryFacts>,
}

fn subject_to_11_7(input: &ElementStatusInput<'_>, o: &ProofObligation) -> bool {
    o.owning_function
        .as_ref()
        .is_some_and(|f| input.unsupported_functions.contains(f))
}

impl<'a> Run<'a> {
    fn new(input: &ElementStatusInput<'a>) -> Result<Self, ElementStatusError> {
        let mut obligations = BTreeMap::new();
        for o in input.obligations {
            if obligations.insert(&o.id, o).is_some() {
                return Err(ElementStatusError::DuplicateObligation {
                    obligation: o.id.clone(),
                });
            }
        }
        for id in input.undetermined_hypotheses {
            if !obligations.get(id).is_some_and(|o| {
                subject_to_11_7(input, o) || o.initial_check == Some(CheckResult::SolverError)
            }) {
                return Err(ElementStatusError::UndeterminedUnexplained {
                    obligation: id.clone(),
                });
            }
        }
        for (id, t) in input.elements {
            if t.excluded_by_arguments && t.class != TrustClass::NotVerified {
                return Err(ElementStatusError::MalformedTrust {
                    element: id.clone(),
                });
            }
        }

        let mut facts: BTreeMap<ObligationCategory, CategoryFacts> = ObligationCategory::ALL
            .into_iter()
            .map(|c| (c, CategoryFacts::default()))
            .collect();
        for o in input.obligations {
            let unsupported = subject_to_11_7(input, o);
            let fact = facts.get_mut(&o.category).expect("every category");
            if o.unattributed_hypotheses > 0 || input.undetermined_hypotheses.contains(&o.id) {
                fact.unattributed = true;
            }
            if unsupported {
                fact.unsupported = true;
            } else if o.initial_check.is_none() {
                return Err(ElementStatusError::MissingInitialCheck {
                    obligation: o.id.clone(),
                });
            }
        }

        let mut statuses: BTreeMap<(&ElementId, ObligationCategory), Vec<ObligationStatus>> =
            BTreeMap::new();
        let mut pairs = BTreeSet::new();
        for s in input.obligation_statuses {
            let o = obligations.get(&s.obligation).ok_or_else(|| {
                ElementStatusError::UnknownObligation {
                    obligation: s.obligation.clone(),
                    element: s.element.clone(),
                }
            })?;
            let (element, _) = input.elements.get_key_value(&s.element).ok_or_else(|| {
                ElementStatusError::UnknownElement {
                    obligation: s.obligation.clone(),
                    element: s.element.clone(),
                }
            })?;
            if !pairs.insert((&s.obligation, &s.element)) {
                return Err(ElementStatusError::DuplicateStatus {
                    obligation: s.obligation.clone(),
                    element: s.element.clone(),
                });
            }
            statuses
                .entry((element, o.category))
                .or_default()
                .push(s.status);
        }
        Ok(Self {
            obligations,
            statuses,
            facts,
        })
    }

    fn statuses(
        &self,
        element: &'a ElementId,
        category: ObligationCategory,
    ) -> &[ObligationStatus] {
        self.statuses
            .get(&(element, category))
            .map_or(&[], Vec::as_slice)
    }
}

/// The Element_Status of a Checked element for one category (11.2 to 11.4,
/// 11.8, 11.11).
fn checked_status(statuses: &[ObligationStatus], facts: CategoryFacts) -> ElementStatus {
    if statuses.contains(&ObligationStatus::Necessary) {
        return ElementStatus::Necessary;
    }
    let assumed: BTreeSet<StatusReason> = statuses.iter().filter_map(|s| s.reason()).collect();
    if let Some(reason) = ASSUMED_REASON_PRECEDENCE
        .into_iter()
        .find(|r| assumed.contains(r))
    {
        return ElementStatus::Assumed { reason };
    }
    let promoted = if facts.unattributed {
        Some(StatusReason::UnattributedHypothesis)
    } else if facts.unsupported {
        Some(StatusReason::UnsupportedFeature)
    } else {
        None
    };
    if let Some(reason) = promoted {
        ElementStatus::Assumed { reason }
    } else if statuses.contains(&ObligationStatus::Redundant) {
        ElementStatus::Redundant
    } else if statuses.contains(&ObligationStatus::Unused) {
        ElementStatus::Unused { reason: None }
    } else {
        ElementStatus::Unused {
            reason: Some(StatusReason::NoHypothesisOccurrence),
        }
    }
}

/// Three Element_Statuses per Source_Element of `input.elements`, sorted by
/// element and then category in the order Spec, Safety, Unclassified
/// (Requirement 11). The result is checked by [`check_element_invariants`]
/// before it is returned.
pub fn assign_element_statuses(
    input: &ElementStatusInput<'_>,
) -> Result<Vec<ElementStatusEntry>, ElementStatusError> {
    let run = Run::new(input)?;
    let mut entries = Vec::with_capacity(3 * input.elements.len());
    for (element, trust) in input.elements {
        for category in ObligationCategory::ALL {
            let status = match trust.class {
                TrustClass::Trusted => ElementStatus::Trusted,
                TrustClass::NotVerified => ElementStatus::NotVerified {
                    reason: trust
                        .excluded_by_arguments
                        .then_some(StatusReason::ExcludedByArguments),
                },
                TrustClass::Checked => {
                    checked_status(run.statuses(element, category), run.facts[&category])
                }
            };
            entries.push(ElementStatusEntry {
                element: element.clone(),
                category,
                status,
            });
        }
    }
    check_element_invariants(input, &entries)?;
    Ok(entries)
}

/// Checks `entries` against the input: exactly three per element (11.1),
/// the trust statuses (11.5, 11.6), element soundness (11.10) and the
/// per-category no-occurrence invariant (21.2). The obligation-side
/// conditions are read from the obligations themselves, not from the
/// aggregation's own summary.
pub fn check_element_invariants(
    input: &ElementStatusInput<'_>,
    entries: &[ElementStatusEntry],
) -> Result<(), ElementStatusError> {
    let run = Run::new(input)?;
    let invariant = |element: &ElementId, category, detail| ElementStatusError::Invariant {
        element: element.clone(),
        category,
        detail,
    };

    let mut by_element: BTreeMap<&ElementId, BTreeMap<ObligationCategory, ElementStatus>> =
        BTreeMap::new();
    for e in entries {
        if !input.elements.contains_key(&e.element) {
            return Err(invariant(
                &e.element,
                Some(e.category),
                "the element is not in the run",
            ));
        }
        if by_element
            .entry(&e.element)
            .or_default()
            .insert(e.category, e.status)
            .is_some()
        {
            return Err(invariant(
                &e.element,
                Some(e.category),
                "more than one Element_Status for the category",
            ));
        }
    }

    // Per category: whether every obligation is not subject to 11.7 and has
    // zero Unattributed_Hypotheses (11.9 too).
    let all_clean: BTreeMap<ObligationCategory, bool> = ObligationCategory::ALL
        .into_iter()
        .map(|c| {
            let clean = run
                .obligations
                .values()
                .filter(|o| o.category == c)
                .all(|o| {
                    !subject_to_11_7(input, o)
                        && o.unattributed_hypotheses == 0
                        && !input.undetermined_hypotheses.contains(&o.id)
                });
            (c, clean)
        })
        .collect();

    for (element, trust) in input.elements {
        let Some(got) = by_element.get(element).filter(|m| m.len() == 3) else {
            return Err(invariant(
                element,
                None,
                "not exactly one Element_Status per Obligation_Category",
            ));
        };
        for (&category, &status) in got {
            if !status.is_well_formed() {
                return Err(invariant(
                    element,
                    Some(category),
                    "a reason the status does not allow",
                ));
            }
            let trust_ok = match trust.class {
                TrustClass::Trusted => status == ElementStatus::Trusted,
                TrustClass::NotVerified => {
                    status
                        == ElementStatus::NotVerified {
                            reason: trust
                                .excluded_by_arguments
                                .then_some(StatusReason::ExcludedByArguments),
                        }
                }
                TrustClass::Checked => !matches!(
                    status,
                    ElementStatus::Trusted | ElementStatus::NotVerified { .. }
                ),
            };
            if !trust_ok {
                return Err(invariant(
                    element,
                    Some(category),
                    "the status does not follow the Trust_Class",
                ));
            }
            if trust.class != TrustClass::Checked || !status.is_not_covered() {
                continue;
            }
            let own = run.statuses(element, category);
            if !own.iter().all(|s| s.is_not_covered()) {
                return Err(invariant(
                    element,
                    Some(category),
                    "Redundant or Unused with a Necessary or Assumed_Necessary \
                     Obligation_Status (element soundness)",
                ));
            }
            if !all_clean[&category] {
                return Err(invariant(
                    element,
                    Some(category),
                    "Redundant or Unused while an obligation of the category is subject \
                     to Requirement 11.7 or has an Unattributed_Hypothesis (element \
                     soundness)",
                ));
            }
            let no_occurrence = status.reason() == Some(StatusReason::NoHypothesisOccurrence);
            if no_occurrence && !own.is_empty() {
                return Err(invariant(
                    element,
                    Some(category),
                    "no_hypothesis_occurrence for an element with an Obligation_Status \
                     in the category (per-category no-occurrence invariant)",
                ));
            }
            if !no_occurrence && own.is_empty() {
                return Err(invariant(
                    element,
                    Some(category),
                    "Redundant or Unused without a reason for an element with no \
                     Obligation_Status in the category",
                ));
            }
            if status == ElementStatus::Redundant && !own.contains(&ObligationStatus::Redundant) {
                return Err(invariant(
                    element,
                    Some(category),
                    "Redundant without a Redundant Obligation_Status",
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::ids::CheckId;
    use verus_cov_model::obligation::ObligationKind;
    use verus_cov_model::span::SpanMark;

    use ObligationCategory::{Safety, Spec, Unclassified};

    fn el(id: &str) -> ElementId {
        ElementId::new(id)
    }

    fn assumed(r: StatusReason) -> ObligationStatus {
        ObligationStatus::assumed(r).unwrap()
    }

    fn kind_of(c: ObligationCategory) -> ObligationKind {
        ObligationKind::ALL
            .into_iter()
            .find(|k| {
                ProofObligation::new(ObligationId::new("x"), *k, None, None, SpanMark::Unmapped)
                    .category
                    == c
            })
            .expect("a kind per category")
    }

    /// A test run: elements, obligations and statuses built by hand.
    #[derive(Default)]
    struct Case {
        elements: BTreeMap<ElementId, ElementTrust>,
        obligations: Vec<ProofObligation>,
        statuses: Vec<ObligationStatusEntry>,
        unsupported: BTreeSet<FunctionId>,
        undetermined: BTreeSet<ObligationId>,
    }

    impl Case {
        fn element(mut self, id: &str, class: TrustClass, excluded: bool) -> Self {
            self.elements.insert(
                el(id),
                ElementTrust {
                    class,
                    excluded_by_arguments: excluded,
                },
            );
            self
        }

        fn checked(self, id: &str) -> Self {
            self.element(id, TrustClass::Checked, false)
        }

        /// An obligation of `category` owned by `owner`, with an Initial_Check
        /// result and Unattributed_Hypothesis count.
        fn obligation(
            mut self,
            id: &str,
            category: ObligationCategory,
            owner: &str,
            initial: Option<CheckResult>,
            unattributed: usize,
        ) -> Self {
            let mut o = ProofObligation::new(
                ObligationId::new(id),
                kind_of(category),
                Some(FunctionId::new(owner)),
                None,
                SpanMark::Unmapped,
            );
            o.initial_check = initial;
            o.unattributed_hypotheses = unattributed;
            self.obligations.push(o);
            self
        }

        fn clean(self, id: &str, category: ObligationCategory) -> Self {
            self.obligation(id, category, "f", Some(CheckResult::Unsat), 0)
        }

        fn status(mut self, element: &str, obligation: &str, status: ObligationStatus) -> Self {
            let check = status.has_supporting_check().then(|| CheckId::new("c"));
            self.statuses.push(
                ObligationStatusEntry::new(
                    el(element),
                    ObligationId::new(obligation),
                    status,
                    check,
                )
                .unwrap(),
            );
            self
        }

        fn unsupported(mut self, function: &str) -> Self {
            self.unsupported.insert(FunctionId::new(function));
            self
        }

        fn undetermined(mut self, obligation: &str) -> Self {
            self.undetermined.insert(ObligationId::new(obligation));
            self
        }

        fn input(&self) -> ElementStatusInput<'_> {
            ElementStatusInput {
                elements: &self.elements,
                obligations: &self.obligations,
                obligation_statuses: &self.statuses,
                unsupported_functions: &self.unsupported,
                undetermined_hypotheses: &self.undetermined,
            }
        }

        fn run(&self) -> Result<Vec<ElementStatusEntry>, ElementStatusError> {
            assign_element_statuses(&self.input())
        }

        fn get(&self, element: &str, category: ObligationCategory) -> ElementStatus {
            self.run()
                .unwrap()
                .into_iter()
                .find(|e| e.element == el(element) && e.category == category)
                .unwrap()
                .status
        }
    }

    fn a(r: StatusReason) -> ElementStatus {
        ElementStatus::Assumed { reason: r }
    }

    const NO_OCC: ElementStatus = ElementStatus::Unused {
        reason: Some(StatusReason::NoHypothesisOccurrence),
    };

    #[test]
    fn three_statuses_per_element_sorted() {
        let c = Case::default()
            .checked("e2")
            .checked("e1")
            .element("e3", TrustClass::Trusted, false)
            .clean("o1", Spec);
        let got = c.run().unwrap();
        assert_eq!(got.len(), 9);
        let keys: Vec<_> = got
            .iter()
            .map(|e| (e.element.clone(), e.category))
            .collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
        for id in ["e1", "e2", "e3"] {
            let cats: Vec<_> = got
                .iter()
                .filter(|e| e.element == el(id))
                .map(|e| e.category)
                .collect();
            assert_eq!(cats, ObligationCategory::ALL.to_vec());
        }
        assert!(Case::default().run().unwrap().is_empty());
    }

    #[test]
    fn trusted_and_not_verified_in_every_category() {
        // Their Obligation_Statuses do not change the Element_Status (11.5).
        let c = Case::default()
            .element("t", TrustClass::Trusted, false)
            .element("n", TrustClass::NotVerified, false)
            .element("x", TrustClass::NotVerified, true)
            .obligation("o1", Spec, "f", Some(CheckResult::Sat), 2)
            .status("t", "o1", ObligationStatus::Necessary)
            .status("n", "o1", ObligationStatus::Necessary)
            .status("x", "o1", assumed(StatusReason::InstrumentationDivergence));
        for cat in ObligationCategory::ALL {
            assert_eq!(c.get("t", cat), ElementStatus::Trusted);
            assert_eq!(c.get("n", cat), ElementStatus::NotVerified { reason: None });
            assert_eq!(
                c.get("x", cat),
                ElementStatus::NotVerified {
                    reason: Some(StatusReason::ExcludedByArguments)
                }
            );
        }
    }

    #[test]
    fn checked_precedence_necessary_assumed_redundant_unused() {
        let c = Case::default()
            .checked("all")
            .checked("no_nec")
            .checked("red_unused")
            .checked("unused")
            .clean("o1", Spec)
            .clean("o2", Spec)
            .clean("o3", Spec)
            .clean("o4", Spec)
            .status("all", "o1", ObligationStatus::Unused)
            .status("all", "o2", ObligationStatus::Redundant)
            .status("all", "o3", assumed(StatusReason::Unknown))
            .status("all", "o4", ObligationStatus::Necessary)
            .status("no_nec", "o1", ObligationStatus::Unused)
            .status("no_nec", "o2", assumed(StatusReason::SolverError))
            .status("no_nec", "o3", ObligationStatus::Redundant)
            .status("red_unused", "o1", ObligationStatus::Unused)
            .status("red_unused", "o2", ObligationStatus::Redundant)
            .status("unused", "o1", ObligationStatus::Unused)
            .status("unused", "o3", ObligationStatus::Unused);
        assert_eq!(c.get("all", Spec), ElementStatus::Necessary);
        assert_eq!(c.get("no_nec", Spec), a(StatusReason::SolverError));
        assert_eq!(c.get("red_unused", Spec), ElementStatus::Redundant);
        assert_eq!(
            c.get("unused", Spec),
            ElementStatus::Unused { reason: None }
        );
        // No obligation in the other categories: no occurrence (11.3).
        assert_eq!(c.get("all", Safety), NO_OCC);
        assert_eq!(c.get("unused", Unclassified), NO_OCC);
    }

    #[test]
    fn assumed_reason_follows_the_11_8_precedence() {
        // Each reason with every later one in the precedence: the earlier wins.
        for (i, &first) in ASSUMED_REASON_PRECEDENCE.iter().enumerate() {
            let mut c = Case::default().checked("e");
            let later = &ASSUMED_REASON_PRECEDENCE[i..];
            for (j, &r) in later.iter().enumerate().rev() {
                let o = format!("o{j}");
                c = c.clean(&o, Safety).status("e", &o, assumed(r));
            }
            assert_eq!(c.get("e", Safety), a(first), "{first:?}");
        }
        // Statuses in other categories do not count.
        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .clean("o2", Safety)
            .status("e", "o1", assumed(StatusReason::UnsupportedFeature))
            .status("e", "o2", assumed(StatusReason::ShrinkingDisabled));
        assert_eq!(c.get("e", Safety), a(StatusReason::ShrinkingDisabled));
        assert_eq!(c.get("e", Spec), a(StatusReason::UnsupportedFeature));
    }

    #[test]
    fn unattributed_hypothesis_replaces_redundant_and_unused_and_no_occurrence() {
        // o2 has an Unattributed_Hypothesis; it need not own any of e's
        // statuses (11.4 quantifies over the category).
        let base = || {
            Case::default()
                .checked("red")
                .checked("unused")
                .checked("none")
                .checked("nec")
                .checked("asm")
                .clean("o1", Spec)
                .obligation("o2", Spec, "g", Some(CheckResult::Unsat), 1)
                .status("red", "o1", ObligationStatus::Redundant)
                .status("unused", "o1", ObligationStatus::Unused)
                .status("nec", "o1", ObligationStatus::Necessary)
                .status("asm", "o1", assumed(StatusReason::BudgetExhausted))
        };
        let c = base();
        for e in ["red", "unused", "none"] {
            assert_eq!(
                c.get(e, Spec),
                a(StatusReason::UnattributedHypothesis),
                "{e}"
            );
        }
        // Covered statuses keep their own value.
        assert_eq!(c.get("nec", Spec), ElementStatus::Necessary);
        assert_eq!(c.get("asm", Spec), a(StatusReason::BudgetExhausted));
        // Other categories are not affected.
        assert_eq!(c.get("red", Safety), NO_OCC);
    }

    #[test]
    fn unattributed_comes_before_unsupported() {
        // 11.4 first, then 11.11; a divergence promotes nothing.
        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .obligation("o2", Spec, "g", Some(CheckResult::Unknown), 3)
            .obligation("o3", Spec, "u", None, 0)
            .unsupported("u")
            .status("e", "o1", ObligationStatus::Redundant);
        assert_eq!(c.get("e", Spec), a(StatusReason::UnattributedHypothesis));

        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .obligation("o2", Spec, "g", Some(CheckResult::Unknown), 0)
            .obligation("o3", Spec, "u", None, 0)
            .unsupported("u")
            .status("e", "o1", ObligationStatus::Redundant);
        assert_eq!(c.get("e", Spec), a(StatusReason::UnsupportedFeature));

        let c = Case::default()
            .checked("e")
            .checked("none")
            .clean("o1", Spec)
            .obligation("o2", Spec, "g", Some(CheckResult::Stopped), 0)
            .status("e", "o1", ObligationStatus::Unused);
        assert_eq!(c.get("e", Spec), ElementStatus::Unused { reason: None });
        assert_eq!(c.get("none", Spec), NO_OCC);
    }

    #[test]
    fn a_divergence_promotes_nothing_outside_its_query() {
        // 10.2 (c) gives the elements of the diverging query their status;
        // the others of the category keep theirs.
        for r in [
            CheckResult::Sat,
            CheckResult::Unknown,
            CheckResult::ResourceLimitExceeded,
            CheckResult::SolverError,
            CheckResult::Stopped,
        ] {
            let c = Case::default()
                .checked("in_query")
                .checked("elsewhere")
                .checked("none")
                .obligation("o1", Unclassified, "f", Some(r), 0)
                .clean("o2", Unclassified)
                .status(
                    "in_query",
                    "o1",
                    assumed(StatusReason::InstrumentationDivergence),
                )
                .status("elsewhere", "o2", ObligationStatus::Redundant);
            assert_eq!(
                c.get("in_query", Unclassified),
                a(StatusReason::InstrumentationDivergence),
                "{r:?}"
            );
            assert_eq!(
                c.get("elsewhere", Unclassified),
                ElementStatus::Redundant,
                "{r:?}"
            );
            assert_eq!(c.get("none", Unclassified), NO_OCC, "{r:?}");
        }
    }

    #[test]
    fn unsupported_function_obligations() {
        // The 9.1 statuses of an unsupported obligation are Assumed
        // unsupported_feature; elements without one are promoted by 11.11.
        let c = Case::default()
            .checked("in_query")
            .checked("elsewhere")
            .obligation("o1", Safety, "u", None, 0)
            .clean("o2", Safety)
            .unsupported("u")
            .status("in_query", "o1", assumed(StatusReason::UnsupportedFeature))
            .status("elsewhere", "o2", ObligationStatus::Redundant);
        assert_eq!(
            c.get("in_query", Safety),
            a(StatusReason::UnsupportedFeature)
        );
        assert_eq!(
            c.get("elsewhere", Safety),
            a(StatusReason::UnsupportedFeature)
        );
        assert_eq!(c.get("elsewhere", Spec), NO_OCC);
        // An unsupported function owning no obligation changes nothing.
        let c = Case::default()
            .checked("e")
            .clean("o1", Safety)
            .unsupported("u")
            .status("e", "o1", ObligationStatus::Unused);
        assert_eq!(c.get("e", Safety), ElementStatus::Unused { reason: None });
    }

    #[test]
    fn undetermined_hypotheses_count_as_unattributed() {
        // 11.9: the unsupported obligation counts as having an
        // Unattributed_Hypothesis, so 11.4 applies before 11.11.
        let c = Case::default()
            .checked("e")
            .obligation("o1", Spec, "u", None, 0)
            .unsupported("u")
            .undetermined("o1");
        assert_eq!(c.get("e", Spec), a(StatusReason::UnattributedHypothesis));
        // So does an obligation whose query could not be obtained.
        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .obligation("o2", Spec, "g", Some(CheckResult::SolverError), 0)
            .undetermined("o2")
            .status("e", "o1", ObligationStatus::Redundant);
        assert_eq!(c.get("e", Spec), a(StatusReason::UnattributedHypothesis));
        // Listing another obligation of a supported function is an internal
        // error.
        let bad = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .undetermined("o1");
        assert_eq!(
            bad.run(),
            Err(ElementStatusError::UndeterminedUnexplained {
                obligation: ObligationId::new("o1")
            })
        );
        let unknown = Case::default().checked("e").undetermined("o9");
        assert!(matches!(
            unknown.run(),
            Err(ElementStatusError::UndeterminedUnexplained { .. })
        ));
    }

    #[test]
    fn no_hypothesis_occurrence_needs_a_clean_category() {
        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .clean("o2", Spec);
        assert_eq!(c.get("e", Spec), NO_OCC);
        // An element with a status elsewhere in the category is not "no
        // occurrence".
        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .clean("o2", Spec)
            .status("e", "o2", ObligationStatus::Unused);
        assert_eq!(c.get("e", Spec), ElementStatus::Unused { reason: None });
    }

    #[test]
    fn input_errors() {
        let dup = Case::default().clean("o1", Spec).clean("o1", Safety);
        assert!(matches!(
            dup.run(),
            Err(ElementStatusError::DuplicateObligation { .. })
        ));

        let missing = Case::default().obligation("o1", Spec, "f", None, 0);
        assert_eq!(
            missing.run(),
            Err(ElementStatusError::MissingInitialCheck {
                obligation: ObligationId::new("o1")
            })
        );

        let unknown_o = Case::default()
            .checked("e")
            .status("e", "o9", ObligationStatus::Unused);
        assert!(matches!(
            unknown_o.run(),
            Err(ElementStatusError::UnknownObligation { .. })
        ));

        let unknown_e =
            Case::default()
                .clean("o1", Spec)
                .status("e", "o1", ObligationStatus::Unused);
        assert!(matches!(
            unknown_e.run(),
            Err(ElementStatusError::UnknownElement { .. })
        ));

        let twice = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .status("e", "o1", ObligationStatus::Unused)
            .status("e", "o1", ObligationStatus::Redundant);
        assert!(matches!(
            twice.run(),
            Err(ElementStatusError::DuplicateStatus { .. })
        ));

        let trust = Case::default().element("e", TrustClass::Checked, true);
        assert!(matches!(
            trust.run(),
            Err(ElementStatusError::MalformedTrust { .. })
        ));
    }

    /// A clean run and its correct statuses, for the guard tests.
    fn guarded() -> (Case, Vec<ElementStatusEntry>) {
        let c = Case::default()
            .checked("e")
            .checked("f")
            .element("t", TrustClass::Trusted, false)
            .clean("o1", Spec)
            .status("e", "o1", ObligationStatus::Redundant);
        let entries = c.run().unwrap();
        (c, entries)
    }

    fn set(entries: &mut [ElementStatusEntry], e: &str, cat: ObligationCategory, s: ElementStatus) {
        entries
            .iter_mut()
            .find(|x| x.element == el(e) && x.category == cat)
            .unwrap()
            .status = s;
    }

    fn guard_detail(c: &Case, entries: &[ElementStatusEntry]) -> &'static str {
        match check_element_invariants(&c.input(), entries) {
            Err(ElementStatusError::Invariant { detail, .. }) => detail,
            other => panic!("expected an invariant violation, got {other:?}"),
        }
    }

    #[test]
    fn guard_accepts_the_assignment_and_rejects_structural_breaks() {
        let (c, entries) = guarded();
        assert_eq!(check_element_invariants(&c.input(), &entries), Ok(()));

        let mut short = entries.clone();
        short.retain(|x| !(x.element == el("f") && x.category == Safety));
        assert!(guard_detail(&c, &short).contains("exactly one"));

        let mut doubled = entries.clone();
        doubled.push(doubled[0].clone());
        assert!(guard_detail(&c, &doubled).contains("more than one"));

        let mut stranger = entries.clone();
        stranger.push(ElementStatusEntry {
            element: el("zz"),
            category: Spec,
            status: ElementStatus::Necessary,
        });
        assert!(guard_detail(&c, &stranger).contains("not in the run"));

        let mut trust = entries.clone();
        set(&mut trust, "t", Safety, ElementStatus::Necessary);
        assert!(guard_detail(&c, &trust).contains("Trust_Class"));
        let mut trust = entries.clone();
        set(&mut trust, "e", Safety, ElementStatus::Trusted);
        assert!(guard_detail(&c, &trust).contains("Trust_Class"));

        let mut malformed = entries.clone();
        set(
            &mut malformed,
            "f",
            Spec,
            ElementStatus::Unused {
                reason: Some(StatusReason::Unknown),
            },
        );
        assert!(guard_detail(&c, &malformed).contains("does not allow"));
    }

    #[test]
    fn guard_enforces_element_soundness() {
        // Redundant claimed over a Necessary Obligation_Status.
        let c = Case::default()
            .checked("e")
            .clean("o1", Spec)
            .clean("o2", Spec)
            .status("e", "o1", ObligationStatus::Redundant)
            .status("e", "o2", ObligationStatus::Necessary);
        let mut entries = c.run().unwrap();
        set(&mut entries, "e", Spec, ElementStatus::Redundant);
        assert!(guard_detail(&c, &entries).contains("Necessary or Assumed"));

        // Redundant in a category with an unattributed or an unsupported
        // obligation, and with an 11.9 obligation of either kind.
        let dirty = [
            Case::default().checked("e").clean("o1", Spec).obligation(
                "o2",
                Spec,
                "g",
                Some(CheckResult::Unsat),
                1,
            ),
            Case::default()
                .checked("e")
                .clean("o1", Spec)
                .obligation("o2", Spec, "u", None, 0)
                .unsupported("u"),
            Case::default()
                .checked("e")
                .clean("o1", Spec)
                .obligation("o2", Spec, "u", None, 0)
                .unsupported("u")
                .undetermined("o2"),
            Case::default()
                .checked("e")
                .clean("o1", Spec)
                .obligation("o2", Spec, "g", Some(CheckResult::SolverError), 0)
                .undetermined("o2"),
        ];
        for c in dirty {
            let c = c.status("e", "o1", ObligationStatus::Redundant);
            let mut entries = c.run().unwrap();
            assert!(
                entries
                    .iter()
                    .all(|x| !(x.category == Spec && x.status.is_not_covered()))
            );
            set(&mut entries, "e", Spec, ElementStatus::Redundant);
            assert!(guard_detail(&c, &entries).contains("element soundness"));
            set(
                &mut entries,
                "e",
                Spec,
                ElementStatus::Unused { reason: None },
            );
            assert!(guard_detail(&c, &entries).contains("element soundness"));
        }
    }

    #[test]
    fn guard_enforces_the_no_occurrence_invariant() {
        let (c, mut entries) = guarded();
        // e has a Redundant status in Spec: no_hypothesis_occurrence is wrong.
        set(&mut entries, "e", Spec, NO_OCC);
        assert!(guard_detail(&c, &entries).contains("no-occurrence"));

        // f has none: plain Unused or Redundant is wrong.
        let (c, mut entries) = guarded();
        set(
            &mut entries,
            "f",
            Spec,
            ElementStatus::Unused { reason: None },
        );
        assert!(guard_detail(&c, &entries).contains("no Obligation_Status"));
        set(&mut entries, "f", Spec, ElementStatus::Redundant);
        assert!(guard_detail(&c, &entries).contains("no Obligation_Status"));

        // no_hypothesis_occurrence in a category with an unsupported
        // obligation.
        let c = Case::default()
            .checked("e")
            .obligation("o1", Safety, "u", None, 0)
            .unsupported("u");
        let mut entries = c.run().unwrap();
        set(&mut entries, "e", Safety, NO_OCC);
        assert!(guard_detail(&c, &entries).contains("element soundness"));
        // A divergent obligation alone does not forbid it.
        let c = Case::default().checked("e").obligation(
            "o1",
            Safety,
            "g",
            Some(CheckResult::Unknown),
            0,
        );
        assert_eq!(c.get("e", Safety), NO_OCC);
    }

    #[test]
    fn guard_rejects_redundant_without_a_redundant_status() {
        let c = Case::default().checked("e").clean("o1", Spec).status(
            "e",
            "o1",
            ObligationStatus::Unused,
        );
        let mut entries = c.run().unwrap();
        set(&mut entries, "e", Spec, ElementStatus::Redundant);
        assert!(guard_detail(&c, &entries).contains("without a Redundant"));
    }

    #[test]
    fn errors_display_as_internal_errors() {
        let errors = [
            ElementStatusError::DuplicateObligation {
                obligation: ObligationId::new("o"),
            },
            ElementStatusError::UnknownObligation {
                obligation: ObligationId::new("o"),
                element: el("e"),
            },
            ElementStatusError::UnknownElement {
                obligation: ObligationId::new("o"),
                element: el("e"),
            },
            ElementStatusError::DuplicateStatus {
                obligation: ObligationId::new("o"),
                element: el("e"),
            },
            ElementStatusError::MissingInitialCheck {
                obligation: ObligationId::new("o"),
            },
            ElementStatusError::UndeterminedUnexplained {
                obligation: ObligationId::new("o"),
            },
            ElementStatusError::MalformedTrust { element: el("e") },
            ElementStatusError::Invariant {
                element: el("e"),
                category: Some(Spec),
                detail: "d",
            },
            ElementStatusError::Invariant {
                element: el("e"),
                category: None,
                detail: "d",
            },
        ];
        for e in errors {
            assert!(e.to_string().starts_with("internal error"), "{e}");
        }
    }
}
