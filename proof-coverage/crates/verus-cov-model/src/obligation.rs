//! Proof_Obligations, their kinds and categories, Instrumentation_Divergences
//! and Failed_Obligations (task 4.3; Requirements 2.3, 6, 7.6).

use crate::check::CheckResult;
use crate::ids::{CheckId, ElementId, FunctionId, ObligationId};
use crate::span::{SourceSpan, SpanMark};
use serde::{Deserialize, Serialize};

/// The origin of a Proof_Obligation's goal (Requirement 6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationKind {
    Postcondition,
    Assertion,
    LoopInvariant,
    CalleePrecondition,
    ArithmeticOverflow,
    DivisionByZero,
    Bounds,
    Termination,
    Unclassified,
}

impl ObligationKind {
    /// Every kind, in declaration order. Rollups report a count for each,
    /// including 0 (Requirement 12.5).
    pub const ALL: [ObligationKind; 9] = [
        ObligationKind::Postcondition,
        ObligationKind::Assertion,
        ObligationKind::LoopInvariant,
        ObligationKind::CalleePrecondition,
        ObligationKind::ArithmeticOverflow,
        ObligationKind::DivisionByZero,
        ObligationKind::Bounds,
        ObligationKind::Termination,
        ObligationKind::Unclassified,
    ];
}

/// Spec, Safety or Unclassified (Requirements 6.3, 6.4, 6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationCategory {
    Spec,
    Safety,
    Unclassified,
}

impl ObligationCategory {
    /// Every category, in declaration order (Requirement 6.6).
    pub const ALL: [ObligationCategory; 3] = [
        ObligationCategory::Spec,
        ObligationCategory::Safety,
        ObligationCategory::Unclassified,
    ];
}

/// The Obligation_Category of a kind: a fixed function (Requirements 6.3 to
/// 6.5, Property 13).
pub const fn category_of(kind: ObligationKind) -> ObligationCategory {
    match kind {
        ObligationKind::Postcondition
        | ObligationKind::Assertion
        | ObligationKind::LoopInvariant
        | ObligationKind::CalleePrecondition => ObligationCategory::Spec,
        ObligationKind::ArithmeticOverflow
        | ObligationKind::DivisionByZero
        | ObligationKind::Bounds
        | ObligationKind::Termination => ObligationCategory::Safety,
        ObligationKind::Unclassified => ObligationCategory::Unclassified,
    }
}

/// One Proof_Obligation as the Coverage_Report lists it (Requirement 16.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofObligation {
    pub id: ObligationId,
    pub kind: ObligationKind,
    /// Always `category_of(kind)`; stored so that the report states it.
    pub category: ObligationCategory,
    pub owning_function: Option<FunctionId>,
    /// The Source_Span of the Goal_Element (Requirement 6.8).
    pub goal_span: Option<SourceSpan>,
    pub goal_span_mark: SpanMark,
    /// For a Goal_Element from a macro_rules expansion, its span inside the
    /// macro definition when that lies in a Source_File; null otherwise
    /// (Requirement 17.4). Absent from reports before Schema_Version 2.1.0.
    #[serde(default)]
    pub goal_definition_span: Option<SourceSpan>,
    /// 32 or 64 for a goal that Verus checks once per target pointer width;
    /// null otherwise (Requirements 6.1, 16.14).
    pub pointer_width: Option<u8>,
    /// Null when the Initial_Check did not run (Requirement 16.14).
    pub initial_check: Option<CheckResult>,
    /// Null when the Initial_Check result is not unsat.
    pub baseline_cost: Option<u64>,
    /// Null when the Initial_Check result is not unsat.
    pub initial_core: Option<Vec<ElementId>>,
    /// Null when the Confirmation_Check did not run.
    pub confirmation_check: Option<CheckResult>,
    /// Null when the Final_Core is undefined (glossary Final_Core).
    pub final_core: Option<Vec<ElementId>>,
    pub unattributed_hypotheses: usize,
}

impl ProofObligation {
    /// A Proof_Obligation before any Check: kind and category set, every
    /// Check-derived field null.
    pub fn new(
        id: ObligationId,
        kind: ObligationKind,
        owning_function: Option<FunctionId>,
        goal_span: Option<SourceSpan>,
        goal_span_mark: SpanMark,
    ) -> Self {
        Self {
            id,
            kind,
            category: category_of(kind),
            owning_function,
            goal_span,
            goal_span_mark,
            goal_definition_span: None,
            pointer_width: None,
            initial_check: None,
            baseline_cost: None,
            initial_core: None,
            confirmation_check: None,
            final_core: None,
            unattributed_hypotheses: 0,
        }
    }
}

/// A Proof_Obligation that Verus verified but whose Initial_Check did not
/// return unsat (Requirement 7.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstrumentationDivergence {
    pub obligation: ObligationId,
    pub initial_check_result: CheckResult,
    /// The Check_Record of the Initial_Check.
    pub initial_check: CheckId,
}

/// A goal that Verus reported as not verified (Requirement 2.3).
///
/// For a failure that Verus reports for a whole query, such as an exceeded
/// resource limit, the Goal_Element is the function whose query failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedObligation {
    pub span: Option<SourceSpan>,
    pub span_mark: SpanMark,
    /// For a Goal_Element from a macro_rules expansion, its span inside the
    /// macro definition when that lies in a Source_File; null otherwise
    /// (Requirement 17.4). Absent from reports before Schema_Version 2.1.0.
    #[serde(default)]
    pub definition_span: Option<SourceSpan>,
    /// The error text Verus reported, unchanged.
    pub message: String,
    /// The position, from 0, in which Verus reported the failure: the
    /// tie-break among null spans (Requirement 2.6).
    pub verus_order: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_mapping_is_the_requirement_6_table() {
        use ObligationCategory as C;
        use ObligationKind as K;
        let expected = [
            (K::Postcondition, C::Spec),
            (K::Assertion, C::Spec),
            (K::LoopInvariant, C::Spec),
            (K::CalleePrecondition, C::Spec),
            (K::ArithmeticOverflow, C::Safety),
            (K::DivisionByZero, C::Safety),
            (K::Bounds, C::Safety),
            (K::Termination, C::Safety),
            (K::Unclassified, C::Unclassified),
        ];
        assert_eq!(expected.len(), K::ALL.len());
        for (k, c) in expected {
            assert_eq!(category_of(k), c, "{k:?}");
        }
    }

    #[test]
    fn all_is_complete_and_sorted() {
        let mut sorted = ObligationKind::ALL;
        sorted.sort();
        assert_eq!(sorted, ObligationKind::ALL);
        let mut cats = ObligationCategory::ALL;
        cats.sort();
        assert_eq!(cats, ObligationCategory::ALL);
    }

    #[test]
    fn new_obligation_has_null_check_fields() {
        let o = ProofObligation::new(
            ObligationId::new("o1"),
            ObligationKind::DivisionByZero,
            Some(FunctionId::new("f1")),
            None,
            SpanMark::Unmapped,
        );
        assert_eq!(o.category, ObligationCategory::Safety);
        let v = serde_json::to_value(&o).unwrap();
        assert_eq!(v["kind"], "division_by_zero");
        for field in [
            "goal_span",
            "goal_definition_span",
            "pointer_width",
            "initial_check",
            "baseline_cost",
            "initial_core",
            "confirmation_check",
            "final_core",
        ] {
            assert!(v[field].is_null(), "{field}");
        }
        assert_eq!(serde_json::from_value::<ProofObligation>(v).unwrap(), o);
    }

    #[test]
    fn failed_obligation_round_trips() {
        let f = FailedObligation {
            span: Some(SourceSpan::new("src/lib.rs", 3, 5, 3, 20).unwrap()),
            span_mark: SpanMark::Direct,
            definition_span: None,
            message: "assertion failed".into(),
            verus_order: 0,
        };
        let json = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<FailedObligation>(&json).unwrap(), f);
    }
}
