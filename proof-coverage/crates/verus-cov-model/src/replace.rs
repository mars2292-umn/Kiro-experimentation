//! The Replacement file (Requirement 28): for each Source_Element a proof
//! needs, whether the proof needs it whatever else is available.
//!
//! A Shrinking_Pass removes Labels one at a time from a set that shrinks, so
//! Necessary says that the proof found needs the element given the elements
//! the pass had kept by then: an element removed earlier might have taken
//! its place. The Replacement_Pass asks the other question, with every
//! Label of the query enabled but the element's own.

use crate::check::CheckResult;
use crate::ids::{CheckId, ElementId, ObligationId};
use crate::obligation::ObligationCategory;
use crate::status::StatusReason;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The version of the Replacement file's format.
pub const REPLACEMENT_VERSION: &str = "1.0.0";

/// What the Replacement_Pass found for a Necessary Source_Element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Replacement {
    /// With every other Label enabled the goal is not proven: the proof
    /// needs the element whatever else is available.
    Needed,
    /// With every other Label enabled the goal is proven: other elements
    /// can take its place.
    Replaceable,
    /// The Check gave no clear answer, or did not run.
    Undecided,
}

/// The result for one Proof_Obligation and one Source_Element that is
/// Necessary for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplacementEntry {
    pub obligation: ObligationId,
    pub element: ElementId,
    pub result: Replacement,
    /// Present exactly for [`Replacement::Undecided`].
    pub reason: Option<StatusReason>,
    /// The Check behind the result: one of this file's, or for an obligation
    /// whose Shrinking_Pass removed nothing the Shrink_Check of the
    /// Coverage_Report. Absent when no Check ran.
    pub check: Option<CheckId>,
}

/// A Check of the Replacement_Pass: every Label of the obligation's query
/// enabled but that of `disabled`. The enabled Labels are not listed (on a
/// 20,000-line crate that made the file 267 MB): they are the labeled
/// Source_Elements of the obligation in the Coverage_Report, less this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplacementCheck {
    pub id: CheckId,
    pub obligation: ObligationId,
    pub disabled: ElementId,
    pub result: CheckResult,
    pub resource_limit: u64,
    pub resources_consumed: u64,
    pub duration_ms: u64,
}

/// The result for one Source_Element in one Obligation_Category, over the
/// obligations of the category it is Necessary for: Needed if it is for one
/// of them, else Undecided if it is for one of them, else Replaceable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementReplacement {
    pub element: ElementId,
    pub category: ObligationCategory,
    pub result: Replacement,
}

/// The number of Source_Elements with each result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplacementCounts {
    pub needed: usize,
    pub replaceable: usize,
    pub undecided: usize,
}

/// The Replacement file, written beside the Coverage_Report of a run with
/// the Replacement_Pass enabled.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplacementFile {
    /// [`REPLACEMENT_VERSION`].
    pub schema_version: String,
    /// The Target_Crate, as Verus names it.
    pub target_crate: String,
    /// SHA-256 of the Coverage_Report file of the same run, lower-case hex.
    pub report_sha256: String,
    /// The Source_Elements of [`Self::element_results`] by result, per
    /// Obligation_Category.
    pub per_category: BTreeMap<ObligationCategory, ReplacementCounts>,
    /// By element, then category.
    pub element_results: Vec<ElementReplacement>,
    /// By obligation, then element.
    pub obligation_results: Vec<ReplacementEntry>,
    /// The Checks of the Replacement_Pass, in the order of the obligations
    /// and within one in the order they ran.
    pub check_records: Vec<ReplacementCheck>,
}

impl ReplacementFile {
    /// Fill [`Self::element_results`] and [`Self::per_category`] from
    /// [`Self::obligation_results`], given each obligation's category.
    pub fn summarize(&mut self, category: &BTreeMap<ObligationId, ObligationCategory>) {
        let mut by: BTreeMap<(&ElementId, ObligationCategory), Replacement> = BTreeMap::new();
        for r in &self.obligation_results {
            let Some(c) = category.get(&r.obligation) else {
                continue;
            };
            // Needed < Replaceable < Undecided as declared; the order wanted
            // is Needed, then Undecided, then Replaceable.
            let rank = |x: Replacement| match x {
                Replacement::Needed => 0,
                Replacement::Undecided => 1,
                Replacement::Replaceable => 2,
            };
            by.entry((&r.element, *c))
                .and_modify(|have| {
                    if rank(r.result) < rank(*have) {
                        *have = r.result;
                    }
                })
                .or_insert(r.result);
        }
        let mut counts: BTreeMap<ObligationCategory, ReplacementCounts> = BTreeMap::new();
        let mut elements = Vec::with_capacity(by.len());
        for ((element, category), result) in by {
            let c = counts.entry(category).or_default();
            match result {
                Replacement::Needed => c.needed += 1,
                Replacement::Replaceable => c.replaceable += 1,
                Replacement::Undecided => c.undecided += 1,
            }
            elements.push(ElementReplacement {
                element: element.clone(),
                category,
                result,
            });
        }
        self.element_results = elements;
        self.per_category = counts;
    }
}

/// The path of the Replacement file of the Coverage_Report at `report`:
/// `x.json` gives `x.replacement.json`, any other name gets
/// `.replacement.json` appended.
pub fn replacement_path(report: &std::path::Path) -> std::path::PathBuf {
    crate::external::beside(report, ".replacement.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn entry(ob: &str, el: &str, result: Replacement) -> ReplacementEntry {
        ReplacementEntry {
            obligation: ObligationId::new(ob),
            element: ElementId::new(el),
            result,
            reason: (result == Replacement::Undecided).then_some(StatusReason::Unknown),
            check: None,
        }
    }

    #[test]
    fn the_file_is_named_after_the_report() {
        assert_eq!(
            replacement_path(Path::new("out/r.json")),
            Path::new("out/r.replacement.json")
        );
        assert_eq!(
            replacement_path(Path::new("r")),
            Path::new("r.replacement.json")
        );
    }

    #[test]
    fn an_element_is_needed_if_one_goal_needs_it_whatever_else_there_is() {
        let category: BTreeMap<ObligationId, ObligationCategory> = [
            ("o1", ObligationCategory::Spec),
            ("o2", ObligationCategory::Spec),
            ("o3", ObligationCategory::Safety),
        ]
        .into_iter()
        .map(|(o, c)| (ObligationId::new(o), c))
        .collect();
        let mut file = ReplacementFile {
            obligation_results: vec![
                entry("o1", "a", Replacement::Replaceable),
                entry("o2", "a", Replacement::Needed),
                entry("o1", "b", Replacement::Replaceable),
                entry("o2", "b", Replacement::Undecided),
                entry("o1", "c", Replacement::Replaceable),
                entry("o3", "c", Replacement::Replaceable),
                entry("unknown", "d", Replacement::Needed),
            ],
            ..ReplacementFile::default()
        };
        file.summarize(&category);
        let of = |el: &str, c: ObligationCategory| {
            file.element_results
                .iter()
                .find(|e| e.element.as_str() == el && e.category == c)
                .map(|e| e.result)
        };
        assert_eq!(of("a", ObligationCategory::Spec), Some(Replacement::Needed));
        assert_eq!(
            of("b", ObligationCategory::Spec),
            Some(Replacement::Undecided)
        );
        assert_eq!(
            of("c", ObligationCategory::Spec),
            Some(Replacement::Replaceable)
        );
        assert_eq!(
            of("c", ObligationCategory::Safety),
            Some(Replacement::Replaceable)
        );
        assert_eq!(of("d", ObligationCategory::Spec), None);
        assert_eq!(
            file.per_category[&ObligationCategory::Spec],
            ReplacementCounts {
                needed: 1,
                replaceable: 1,
                undecided: 1
            }
        );
        assert_eq!(
            file.per_category[&ObligationCategory::Safety].replaceable,
            1
        );
    }
}
