//! Checks and their records (task 4.3; Requirements 7, 8, 14.7, 16.7, 19.4).

use crate::ids::{CheckId, ElementId, FunctionId, ObligationId};
use serde::{Deserialize, Serialize};

/// The result of one Check (glossary Check).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckResult {
    Unsat,
    Sat,
    Unknown,
    /// Z3 answered unknown with an incomplete reason (`(incomplete …)`, such
    /// as `(incomplete quantifiers)`) without using up the Resource_Limit:
    /// it gave up on finding a refutation. Verus reports a goal with this
    /// answer as failing, as it does for sat (DECISIONS.md, 2026-12-04).
    Incomplete,
    ResourceLimitExceeded,
    SolverError,
    /// Interrupted before Z3 returned a result, for example because the
    /// Time_Budget was exhausted. Never a Z3 verdict (Requirement 21.3).
    Stopped,
}

impl CheckResult {
    /// Whether the result is unsat, the only result that is evidence for
    /// Redundant or Unused (Requirement 21).
    pub fn is_unsat(self) -> bool {
        self == CheckResult::Unsat
    }

    /// Whether a Shrink_Check with this result shows the disabled Label's
    /// Source_Element Necessary: sat or incomplete, the answers under which
    /// Verus reports the goal as failing (Requirement 8.7).
    pub fn shows_necessity(self) -> bool {
        matches!(self, CheckResult::Sat | CheckResult::Incomplete)
    }
}

/// Which step of the analysis a Check belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Initial,
    Confirmation,
    Shrink,
    Precondition,
}

/// The stored record of one Check (glossary Check_Record).
///
/// Exactly one of `obligation` and `function` is set: the Proof_Obligation
/// for an Initial, Confirmation or Shrink check, and the checked function for
/// a Precondition_Check (Requirements 14.7, 16.14). Use the constructors to
/// keep that invariant; [`CheckRecord::subject_is_consistent`] checks it on a
/// parsed value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckRecord {
    pub id: CheckId,
    pub kind: CheckKind,
    pub obligation: Option<ObligationId>,
    pub function: Option<FunctionId>,
    /// The Source_Elements whose Labels were enabled (Requirement 16.7).
    pub enabled_labels: Vec<ElementId>,
    pub result: CheckResult,
    /// In Z3 rlimit units; null when the Check ran without a Resource_Limit
    /// (Requirements 7.2, 16.14, 19.4).
    pub resource_limit: Option<u64>,
    /// The `rlimit-count` difference across the check command (19.4).
    pub resources_consumed: u64,
    /// Wall-clock duration in milliseconds. A Timing_Field (Requirement 19.6).
    pub duration_ms: u64,
}

/// The parts of a Check_Record that do not depend on what was checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutcomeData {
    pub enabled_labels: Vec<ElementId>,
    pub result: CheckResult,
    pub resource_limit: Option<u64>,
    pub resources_consumed: u64,
    pub duration_ms: u64,
}

impl CheckRecord {
    /// The record of an Initial, Confirmation or Shrink check.
    ///
    /// # Panics
    /// If `kind` is [`CheckKind::Precondition`].
    pub fn for_obligation(
        id: CheckId,
        kind: CheckKind,
        obligation: ObligationId,
        data: CheckOutcomeData,
    ) -> Self {
        assert!(
            kind != CheckKind::Precondition,
            "a Precondition_Check names a function, not a Proof_Obligation"
        );
        Self::build(id, kind, Some(obligation), None, data)
    }

    /// The record of a Precondition_Check (Requirement 14.7).
    pub fn for_precondition(id: CheckId, function: FunctionId, data: CheckOutcomeData) -> Self {
        Self::build(id, CheckKind::Precondition, None, Some(function), data)
    }

    fn build(
        id: CheckId,
        kind: CheckKind,
        obligation: Option<ObligationId>,
        function: Option<FunctionId>,
        d: CheckOutcomeData,
    ) -> Self {
        Self {
            id,
            kind,
            obligation,
            function,
            enabled_labels: d.enabled_labels,
            result: d.result,
            resource_limit: d.resource_limit,
            resources_consumed: d.resources_consumed,
            duration_ms: d.duration_ms,
        }
    }

    /// Whether exactly the right one of `obligation` and `function` is set
    /// for the record's kind.
    pub fn subject_is_consistent(&self) -> bool {
        match self.kind {
            CheckKind::Precondition => self.obligation.is_none() && self.function.is_some(),
            _ => self.obligation.is_some() && self.function.is_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(result: CheckResult, limit: Option<u64>) -> CheckOutcomeData {
        CheckOutcomeData {
            enabled_labels: vec![ElementId::new("e1"), ElementId::new("e2")],
            result,
            resource_limit: limit,
            resources_consumed: 1234,
            duration_ms: 5,
        }
    }

    #[test]
    fn only_sat_and_incomplete_show_necessity() {
        use CheckResult as R;
        for r in [R::Sat, R::Incomplete] {
            assert!(r.shows_necessity(), "{r:?}");
        }
        for r in [
            R::Unsat,
            R::Unknown,
            R::ResourceLimitExceeded,
            R::SolverError,
            R::Stopped,
        ] {
            assert!(!r.shows_necessity(), "{r:?}");
        }
    }

    #[test]
    fn constructors_keep_the_subject_invariant() {
        let a = CheckRecord::for_obligation(
            CheckId::new("c1"),
            CheckKind::Shrink,
            ObligationId::new("o1"),
            data(CheckResult::Unsat, Some(10_000)),
        );
        assert!(a.subject_is_consistent());
        let b = CheckRecord::for_precondition(
            CheckId::new("c2"),
            FunctionId::new("f1"),
            data(CheckResult::Unknown, None),
        );
        assert!(b.subject_is_consistent());
        let mut bad = a.clone();
        bad.function = Some(FunctionId::new("f1"));
        assert!(!bad.subject_is_consistent());
    }

    #[test]
    #[should_panic(expected = "names a function")]
    fn precondition_kind_needs_a_function() {
        CheckRecord::for_obligation(
            CheckId::new("c1"),
            CheckKind::Precondition,
            ObligationId::new("o1"),
            data(CheckResult::Sat, None),
        );
    }

    #[test]
    fn json_shape_has_explicit_nulls() {
        let r = CheckRecord::for_precondition(
            CheckId::new("c2"),
            FunctionId::new("f1"),
            data(CheckResult::ResourceLimitExceeded, None),
        );
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["kind"], "precondition");
        assert_eq!(v["result"], "resource_limit_exceeded");
        assert!(v["obligation"].is_null());
        assert!(v["resource_limit"].is_null());
        assert_eq!(v["function"], "f1");
        let back: CheckRecord = serde_json::from_value(v).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn only_unsat_is_unsat() {
        use CheckResult::*;
        for r in [Sat, Unknown, ResourceLimitExceeded, SolverError, Stopped] {
            assert!(!r.is_unsat());
        }
        assert!(Unsat.is_unsat());
    }
}
