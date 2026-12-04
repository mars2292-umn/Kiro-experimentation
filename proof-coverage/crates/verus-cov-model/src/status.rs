//! Status_Reasons, Obligation_Statuses and Element_Statuses (task 4.4;
//! Requirements 10, 11, 16.8, 16.14).
//!
//! In the Coverage_Report a status is written flat, as a `status` string and a
//! nullable `reason`. In memory it is an enum whose variants carry exactly the
//! reasons they allow, so a status with a missing or forbidden reason cannot
//! be built; reading the flat form back checks the same rules.

use crate::ids::{CheckId, ElementId, ObligationId};
use crate::obligation::ObligationCategory;
use serde::{Deserialize, Serialize};

/// The code that explains an Assumed_Necessary, Unused or Not_Verified status
/// (glossary Status_Reason).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusReason {
    Unknown,
    ResourceLimitExceeded,
    SolverError,
    BudgetExhausted,
    ShrinkingDisabled,
    CoreNotConfirmed,
    InstrumentationDivergence,
    Unlabelable,
    UnattributedHypothesis,
    UnsupportedFeature,
    NoHypothesisOccurrence,
    ExcludedByArguments,
}

impl StatusReason {
    /// Every Status_Reason, in declaration order.
    pub const ALL: [StatusReason; 12] = [
        StatusReason::Unknown,
        StatusReason::ResourceLimitExceeded,
        StatusReason::SolverError,
        StatusReason::BudgetExhausted,
        StatusReason::ShrinkingDisabled,
        StatusReason::CoreNotConfirmed,
        StatusReason::InstrumentationDivergence,
        StatusReason::Unlabelable,
        StatusReason::UnattributedHypothesis,
        StatusReason::UnsupportedFeature,
        StatusReason::NoHypothesisOccurrence,
        StatusReason::ExcludedByArguments,
    ];

    /// Whether the reason can explain an Assumed_Necessary status: the ten
    /// reasons of Requirement 10.6. The other two explain Unused
    /// (`no_hypothesis_occurrence`) and Not_Verified (`excluded_by_arguments`)
    /// Element_Statuses only.
    pub const fn is_assumed_reason(self) -> bool {
        !matches!(
            self,
            StatusReason::NoHypothesisOccurrence | StatusReason::ExcludedByArguments
        )
    }

    /// Whether an Assumed_Necessary Obligation_Status with this reason records
    /// a supporting Check_Record (Requirements 10.8, 10.9).
    pub const fn has_supporting_check(self) -> bool {
        !matches!(
            self,
            StatusReason::UnsupportedFeature
                | StatusReason::Unlabelable
                | StatusReason::ShrinkingDisabled
                | StatusReason::BudgetExhausted
        )
    }
}

/// The order in which an Assumed_Necessary Element_Status takes its reason
/// from the element's Assumed_Necessary Obligation_Statuses: the first that
/// occurs (Requirement 11.8).
pub const ASSUMED_REASON_PRECEDENCE: [StatusReason; 10] = [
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

/// The status names that appear in the Coverage_Report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusKind {
    Necessary,
    AssumedNecessary,
    Redundant,
    Unused,
    Trusted,
    NotVerified,
}

impl StatusKind {
    /// Every Element_Status kind, in the aggregation order of Requirement
    /// 11.2 followed by the two trust statuses. Rollups count each
    /// (Requirement 12).
    pub const ALL: [StatusKind; 6] = [
        StatusKind::Necessary,
        StatusKind::AssumedNecessary,
        StatusKind::Redundant,
        StatusKind::Unused,
        StatusKind::Trusted,
        StatusKind::NotVerified,
    ];

    /// Necessary or Assumed_Necessary (glossary Covered).
    pub const fn is_covered(self) -> bool {
        matches!(self, StatusKind::Necessary | StatusKind::AssumedNecessary)
    }

    /// Redundant or Unused (glossary Not_Covered).
    pub const fn is_not_covered(self) -> bool {
        matches!(self, StatusKind::Redundant | StatusKind::Unused)
    }
}

/// The status of one pair of a Proof_Obligation and a Source_Element
/// (Requirement 10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObligationStatus {
    Necessary,
    Redundant,
    /// Holds one of the ten reasons of Requirement 10.6; use
    /// [`ObligationStatus::assumed`] to build it.
    Assumed {
        reason: StatusReason,
    },
    Unused,
}

impl ObligationStatus {
    /// Assumed_Necessary with `reason`, or `None` if `reason` cannot explain
    /// an Obligation_Status (Requirement 10.6).
    pub fn assumed(reason: StatusReason) -> Option<Self> {
        reason
            .is_assumed_reason()
            .then_some(ObligationStatus::Assumed { reason })
    }

    pub const fn kind(self) -> StatusKind {
        match self {
            ObligationStatus::Necessary => StatusKind::Necessary,
            ObligationStatus::Redundant => StatusKind::Redundant,
            ObligationStatus::Assumed { .. } => StatusKind::AssumedNecessary,
            ObligationStatus::Unused => StatusKind::Unused,
        }
    }

    /// The Status_Reason: present exactly for Assumed_Necessary
    /// (Requirement 10.6).
    pub const fn reason(self) -> Option<StatusReason> {
        match self {
            ObligationStatus::Assumed { reason } => Some(reason),
            _ => None,
        }
    }

    pub const fn is_covered(self) -> bool {
        self.kind().is_covered()
    }

    pub const fn is_not_covered(self) -> bool {
        self.kind().is_not_covered()
    }

    /// Whether a status with this value records a supporting Check_Record:
    /// every status except Assumed_Necessary with unsupported_feature,
    /// unlabelable, shrinking_disabled or budget_exhausted (Requirements 10.7
    /// to 10.9).
    pub const fn has_supporting_check(self) -> bool {
        match self {
            ObligationStatus::Assumed { reason } => reason.has_supporting_check(),
            _ => true,
        }
    }

    /// The status for a kind and reason as the report writes them, if the
    /// pair is allowed.
    pub fn from_parts(kind: StatusKind, reason: Option<StatusReason>) -> Option<Self> {
        match (kind, reason) {
            (StatusKind::Necessary, None) => Some(ObligationStatus::Necessary),
            (StatusKind::Redundant, None) => Some(ObligationStatus::Redundant),
            (StatusKind::Unused, None) => Some(ObligationStatus::Unused),
            (StatusKind::AssumedNecessary, Some(r)) => ObligationStatus::assumed(r),
            _ => None,
        }
    }
}

/// The status of a Source_Element for one Obligation_Category
/// (Requirement 11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ElementStatus {
    Necessary,
    Redundant,
    /// Holds one of the ten reasons of Requirement 10.6.
    Assumed {
        reason: StatusReason,
    },
    /// With `no_hypothesis_occurrence` or no reason (Requirements 11.2, 11.3).
    Unused {
        reason: Option<StatusReason>,
    },
    Trusted,
    /// With `excluded_by_arguments` or no reason (Requirement 11.6).
    NotVerified {
        reason: Option<StatusReason>,
    },
}

impl ElementStatus {
    /// Assumed_Necessary with `reason`, if `reason` can explain it.
    pub fn assumed(reason: StatusReason) -> Option<Self> {
        reason
            .is_assumed_reason()
            .then_some(ElementStatus::Assumed { reason })
    }

    pub const fn kind(self) -> StatusKind {
        match self {
            ElementStatus::Necessary => StatusKind::Necessary,
            ElementStatus::Redundant => StatusKind::Redundant,
            ElementStatus::Assumed { .. } => StatusKind::AssumedNecessary,
            ElementStatus::Unused { .. } => StatusKind::Unused,
            ElementStatus::Trusted => StatusKind::Trusted,
            ElementStatus::NotVerified { .. } => StatusKind::NotVerified,
        }
    }

    pub const fn reason(self) -> Option<StatusReason> {
        match self {
            ElementStatus::Assumed { reason } => Some(reason),
            ElementStatus::Unused { reason } | ElementStatus::NotVerified { reason } => reason,
            _ => None,
        }
    }

    pub const fn is_covered(self) -> bool {
        self.kind().is_covered()
    }

    pub const fn is_not_covered(self) -> bool {
        self.kind().is_not_covered()
    }

    /// Whether the reason is one this status allows. Values built through
    /// [`ElementStatus::from_parts`] or [`ElementStatus::assumed`] always are.
    pub const fn is_well_formed(self) -> bool {
        match self {
            ElementStatus::Assumed { reason } => reason.is_assumed_reason(),
            ElementStatus::Unused { reason } => {
                matches!(reason, None | Some(StatusReason::NoHypothesisOccurrence))
            }
            ElementStatus::NotVerified { reason } => {
                matches!(reason, None | Some(StatusReason::ExcludedByArguments))
            }
            ElementStatus::Necessary | ElementStatus::Redundant | ElementStatus::Trusted => true,
        }
    }

    /// The status for a kind and reason as the report writes them, if the
    /// pair is allowed.
    pub fn from_parts(kind: StatusKind, reason: Option<StatusReason>) -> Option<Self> {
        let status = match kind {
            StatusKind::Necessary => ElementStatus::Necessary,
            StatusKind::Redundant => ElementStatus::Redundant,
            StatusKind::Trusted => ElementStatus::Trusted,
            StatusKind::AssumedNecessary => ElementStatus::Assumed { reason: reason? },
            StatusKind::Unused => ElementStatus::Unused { reason },
            StatusKind::NotVerified => ElementStatus::NotVerified { reason },
        };
        (status.reason() == reason && status.is_well_formed()).then_some(status)
    }
}

impl From<ObligationStatus> for ElementStatus {
    /// The Element_Status with the same kind and reason (Requirement 11.2).
    fn from(s: ObligationStatus) -> Self {
        match s {
            ObligationStatus::Necessary => ElementStatus::Necessary,
            ObligationStatus::Redundant => ElementStatus::Redundant,
            ObligationStatus::Assumed { reason } => ElementStatus::Assumed { reason },
            ObligationStatus::Unused => ElementStatus::Unused { reason: None },
        }
    }
}

/// One Obligation_Status as the Coverage_Report lists it (Requirement 16.8).
///
/// `supporting_check` is set exactly when
/// [`ObligationStatus::has_supporting_check`] holds (Requirements 10.7 to
/// 10.9, 16.14); [`ObligationStatusEntry::new`] and deserialization enforce
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "ObligationStatusWire", try_from = "ObligationStatusWire")]
pub struct ObligationStatusEntry {
    pub element: ElementId,
    pub obligation: ObligationId,
    pub status: ObligationStatus,
    pub supporting_check: Option<CheckId>,
}

impl ObligationStatusEntry {
    /// An entry, or `None` if `supporting_check` is present where the status
    /// records none, or absent where it records one.
    pub fn new(
        element: ElementId,
        obligation: ObligationId,
        status: ObligationStatus,
        supporting_check: Option<CheckId>,
    ) -> Option<Self> {
        (status.has_supporting_check() == supporting_check.is_some()).then_some(Self {
            element,
            obligation,
            status,
            supporting_check,
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ObligationStatusWire {
    element: ElementId,
    obligation: ObligationId,
    status: StatusKind,
    reason: Option<StatusReason>,
    supporting_check: Option<CheckId>,
}

impl From<ObligationStatusEntry> for ObligationStatusWire {
    fn from(e: ObligationStatusEntry) -> Self {
        Self {
            element: e.element,
            obligation: e.obligation,
            status: e.status.kind(),
            reason: e.status.reason(),
            supporting_check: e.supporting_check,
        }
    }
}

impl TryFrom<ObligationStatusWire> for ObligationStatusEntry {
    type Error = String;

    fn try_from(w: ObligationStatusWire) -> Result<Self, String> {
        let status = ObligationStatus::from_parts(w.status, w.reason).ok_or_else(|| {
            format!(
                "Obligation_Status {:?} cannot have reason {:?}",
                w.status, w.reason
            )
        })?;
        let has_check = w.supporting_check.is_some();
        ObligationStatusEntry::new(w.element, w.obligation, status, w.supporting_check).ok_or_else(
            || {
                format!(
                    "Obligation_Status {:?} with reason {:?} {} a supporting Check_Record",
                    w.status,
                    w.reason,
                    if has_check { "cannot have" } else { "needs" }
                )
            },
        )
    }
}

/// One Element_Status as the Coverage_Report lists it (Requirement 16.8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "ElementStatusWire", try_from = "ElementStatusWire")]
pub struct ElementStatusEntry {
    pub element: ElementId,
    pub category: ObligationCategory,
    pub status: ElementStatus,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ElementStatusWire {
    element: ElementId,
    category: ObligationCategory,
    status: StatusKind,
    reason: Option<StatusReason>,
}

impl From<ElementStatusEntry> for ElementStatusWire {
    fn from(e: ElementStatusEntry) -> Self {
        Self {
            element: e.element,
            category: e.category,
            status: e.status.kind(),
            reason: e.status.reason(),
        }
    }
}

impl TryFrom<ElementStatusWire> for ElementStatusEntry {
    type Error = String;

    fn try_from(w: ElementStatusWire) -> Result<Self, String> {
        let status = ElementStatus::from_parts(w.status, w.reason).ok_or_else(|| {
            format!(
                "Element_Status {:?} cannot have reason {:?}",
                w.status, w.reason
            )
        })?;
        Ok(Self {
            element: w.element,
            category: w.category,
            status,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_sets_follow_requirement_10_6() {
        let assumed: Vec<_> = StatusReason::ALL
            .into_iter()
            .filter(|r| r.is_assumed_reason())
            .collect();
        assert_eq!(assumed.len(), 10);
        let mut prec = ASSUMED_REASON_PRECEDENCE.to_vec();
        prec.sort();
        assert_eq!(prec, assumed, "11.8 orders exactly the 10.6 reasons");
        let mut all = StatusReason::ALL;
        all.sort();
        assert_eq!(all, StatusReason::ALL);
    }

    #[test]
    fn covered_and_not_covered_partition_the_four_coverage_statuses() {
        for k in StatusKind::ALL {
            let expected = match k {
                StatusKind::Necessary | StatusKind::AssumedNecessary => (true, false),
                StatusKind::Redundant | StatusKind::Unused => (false, true),
                StatusKind::Trusted | StatusKind::NotVerified => (false, false),
            };
            assert_eq!((k.is_covered(), k.is_not_covered()), expected, "{k:?}");
        }
        assert!(ObligationStatus::Necessary.is_covered());
        assert!(ObligationStatus::Unused.is_not_covered());
        assert!(
            ElementStatus::Unused {
                reason: Some(StatusReason::NoHypothesisOccurrence)
            }
            .is_not_covered()
        );
    }

    #[test]
    fn obligation_status_parts_round_trip_exactly_on_allowed_pairs() {
        let mut allowed = 0;
        for k in StatusKind::ALL {
            for r in std::iter::once(None).chain(StatusReason::ALL.map(Some)) {
                if let Some(s) = ObligationStatus::from_parts(k, r) {
                    allowed += 1;
                    assert_eq!((s.kind(), s.reason()), (k, r));
                }
            }
        }
        // Necessary, Redundant, Unused, and Assumed with ten reasons.
        assert_eq!(allowed, 13);
        assert_eq!(
            ObligationStatus::assumed(StatusReason::NoHypothesisOccurrence),
            None
        );
    }

    #[test]
    fn element_status_parts_round_trip_exactly_on_allowed_pairs() {
        let mut allowed = 0;
        for k in StatusKind::ALL {
            for r in std::iter::once(None).chain(StatusReason::ALL.map(Some)) {
                if let Some(s) = ElementStatus::from_parts(k, r) {
                    allowed += 1;
                    assert!(s.is_well_formed());
                    assert_eq!((s.kind(), s.reason()), (k, r));
                }
            }
        }
        // Necessary, Redundant, Trusted; Assumed x10; Unused x2; Not_Verified x2.
        assert_eq!(allowed, 17);
        for s in [
            ObligationStatus::Necessary,
            ObligationStatus::Redundant,
            ObligationStatus::Unused,
            ObligationStatus::Assumed {
                reason: StatusReason::BudgetExhausted,
            },
        ] {
            let e = ElementStatus::from(s);
            assert_eq!((e.kind(), e.reason()), (s.kind(), s.reason()));
        }
    }

    #[test]
    fn supporting_check_rule_follows_requirement_10_9() {
        let none = [
            StatusReason::UnsupportedFeature,
            StatusReason::Unlabelable,
            StatusReason::ShrinkingDisabled,
            StatusReason::BudgetExhausted,
        ];
        for r in StatusReason::ALL
            .into_iter()
            .filter(|r| r.is_assumed_reason())
        {
            let s = ObligationStatus::assumed(r).unwrap();
            assert_eq!(s.has_supporting_check(), !none.contains(&r), "{r:?}");
        }
        let e = ObligationStatusEntry::new(
            ElementId::new("e1"),
            ObligationId::new("o1"),
            ObligationStatus::Redundant,
            None,
        );
        assert!(e.is_none(), "Redundant needs its Shrink_Check");
    }

    #[test]
    fn obligation_entry_json_is_flat_with_explicit_nulls() {
        let e = ObligationStatusEntry::new(
            ElementId::new("e1"),
            ObligationId::new("o1"),
            ObligationStatus::Assumed {
                reason: StatusReason::BudgetExhausted,
            },
            None,
        )
        .unwrap();
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "element": "e1",
                "obligation": "o1",
                "status": "assumed_necessary",
                "reason": "budget_exhausted",
                "supporting_check": null
            })
        );
        assert_eq!(
            serde_json::from_value::<ObligationStatusEntry>(v).unwrap(),
            e
        );

        let n = ObligationStatusEntry::new(
            ElementId::new("e2"),
            ObligationId::new("o1"),
            ObligationStatus::Necessary,
            Some(CheckId::new("c9")),
        )
        .unwrap();
        let v = serde_json::to_value(&n).unwrap();
        assert!(v["reason"].is_null());
        assert_eq!(v["supporting_check"], "c9");
    }

    #[test]
    fn malformed_entries_are_rejected() {
        let bad = [
            // Necessary with a reason.
            r#"{"element":"e","obligation":"o","status":"necessary","reason":"unknown","supporting_check":"c"}"#,
            // Assumed without one.
            r#"{"element":"e","obligation":"o","status":"assumed_necessary","reason":null,"supporting_check":"c"}"#,
            // An Element_Status-only reason on an Obligation_Status.
            r#"{"element":"e","obligation":"o","status":"unused","reason":"no_hypothesis_occurrence","supporting_check":"c"}"#,
            // Trusted is not an Obligation_Status.
            r#"{"element":"e","obligation":"o","status":"trusted","reason":null,"supporting_check":"c"}"#,
            // budget_exhausted records no Check_Record.
            r#"{"element":"e","obligation":"o","status":"assumed_necessary","reason":"budget_exhausted","supporting_check":"c"}"#,
            // Unused records the Confirmation_Check.
            r#"{"element":"e","obligation":"o","status":"unused","reason":null,"supporting_check":null}"#,
            // Unknown field.
            r#"{"element":"e","obligation":"o","status":"unused","reason":null,"supporting_check":"c","x":1}"#,
        ];
        for json in bad {
            assert!(
                serde_json::from_str::<ObligationStatusEntry>(json).is_err(),
                "{json}"
            );
        }
        let bad_elements = [
            r#"{"element":"e","category":"spec","status":"unused","reason":"excluded_by_arguments"}"#,
            r#"{"element":"e","category":"spec","status":"not_verified","reason":"no_hypothesis_occurrence"}"#,
            r#"{"element":"e","category":"spec","status":"trusted","reason":"unknown"}"#,
            r#"{"element":"e","category":"spec","status":"assumed_necessary","reason":null}"#,
        ];
        for json in bad_elements {
            assert!(
                serde_json::from_str::<ElementStatusEntry>(json).is_err(),
                "{json}"
            );
        }
    }

    #[test]
    fn element_entry_round_trips() {
        for status in [
            ElementStatus::Trusted,
            ElementStatus::NotVerified {
                reason: Some(StatusReason::ExcludedByArguments),
            },
            ElementStatus::NotVerified { reason: None },
            ElementStatus::Unused {
                reason: Some(StatusReason::NoHypothesisOccurrence),
            },
            ElementStatus::Assumed {
                reason: StatusReason::UnattributedHypothesis,
            },
        ] {
            let e = ElementStatusEntry {
                element: ElementId::new("e1"),
                category: ObligationCategory::Safety,
                status,
            };
            let json = serde_json::to_string(&e).unwrap();
            assert_eq!(
                serde_json::from_str::<ElementStatusEntry>(&json).unwrap(),
                e
            );
        }
    }
}
