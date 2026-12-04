//! The Core_Analyzer's result as plain data (task 4.5).
//!
//! The Report_Writer and the Vacuity_Checker read an [`AnalysisResult`]
//! without depending on the Core_Analyzer itself.

use crate::check::CheckRecord;
use crate::diagnostic::Diagnostic;
use crate::ids::{ElementId, ObligationId};
use crate::obligation::{InstrumentationDivergence, ProofObligation};
use crate::status::{ElementStatusEntry, ObligationStatus, ObligationStatusEntry, StatusReason};
use std::collections::{BTreeMap, BTreeSet};

/// Everything the Core_Analyzer produces for a verified run.
///
/// The cores are part of each [`ProofObligation`] (`initial_core`,
/// `final_core`). Collections are `Vec`s in the order the producer sorts them
/// or `BTree` collections, so iteration is deterministic.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AnalysisResult {
    /// Every Proof_Obligation, with its Check results and cores
    /// (Requirement 16.7).
    pub obligations: Vec<ProofObligation>,
    /// Every Check_Record of an Initial, Confirmation or Shrink check. The
    /// Vacuity_Checker adds the Precondition_Checks' records.
    pub check_records: Vec<CheckRecord>,
    pub obligation_statuses: Vec<ObligationStatusEntry>,
    /// Three per Source_Element, one per Obligation_Category (Requirement 11).
    pub element_statuses: Vec<ElementStatusEntry>,
    pub divergences: Vec<InstrumentationDivergence>,
    /// The Source_Elements marked unlabelable in each Obligation_Query
    /// (Requirement 5.6); obligations with none are absent. The
    /// Vacuity_Checker reads it for Requirement 15.
    pub unlabelable: BTreeMap<ObligationId, BTreeSet<ElementId>>,
    /// Diagnostics recorded by the Labeler and the Core_Analyzer
    /// (Requirements 5.6, 6.5, 11.7).
    pub diagnostics: Vec<Diagnostic>,
    /// Whether the Time_Budget ran out during the Shrinking_Pass (Requirement
    /// 9.4).
    pub time_budget_exhausted: bool,
}

impl AnalysisResult {
    /// The number of Obligation_Statuses Assumed_Necessary with reason
    /// budget_exhausted (Requirement 9.4).
    pub fn budget_exhausted_status_count(&self) -> usize {
        self.obligation_statuses
            .iter()
            .filter(|e| {
                e.status
                    == ObligationStatus::Assumed {
                        reason: StatusReason::BudgetExhausted,
                    }
            })
            .count()
    }

    /// Whether `element` is unlabelable in the query of `obligation`.
    pub fn is_unlabelable(&self, obligation: &ObligationId, element: &ElementId) -> bool {
        self.unlabelable
            .get(obligation)
            .is_some_and(|s| s.contains(element))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::CheckId;

    #[test]
    fn budget_exhausted_count_and_unlabelable_lookup() {
        let e = |id: &str| ElementId::new(id);
        let o = |id: &str| ObligationId::new(id);
        let entry = |el: &str, status| ObligationStatusEntry::new(e(el), o("o1"), status, None);
        let exhausted = ObligationStatus::assumed(StatusReason::BudgetExhausted).unwrap();
        let disabled = ObligationStatus::assumed(StatusReason::ShrinkingDisabled).unwrap();
        let r = AnalysisResult {
            obligation_statuses: vec![
                entry("e1", exhausted).unwrap(),
                entry("e2", exhausted).unwrap(),
                entry("e3", disabled).unwrap(),
                ObligationStatusEntry::new(
                    e("e4"),
                    o("o1"),
                    ObligationStatus::Necessary,
                    Some(CheckId::new("c1")),
                )
                .unwrap(),
            ],
            unlabelable: [(o("o1"), [e("e9")].into_iter().collect())]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        assert_eq!(r.budget_exhausted_status_count(), 2);
        assert!(r.is_unlabelable(&o("o1"), &e("e9")));
        assert!(!r.is_unlabelable(&o("o1"), &e("e1")));
        assert!(!r.is_unlabelable(&o("o2"), &e("e9")));
    }
}
