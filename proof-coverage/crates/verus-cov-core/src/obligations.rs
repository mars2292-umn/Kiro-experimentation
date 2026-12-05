//! Obligation identification and classification (task 7.1; Requirements
//! 6.1 to 6.5, 6.7, 6.8, 6.10).
//!
//! The Verus_Driver reports one [`RawObligation`] per goal it found: one per
//! goal of a query that checks several, one per target pointer width for a
//! goal checked once per width, none for re-checks, recommends queries and
//! expand-errors queries (6.1, Spikes 4 and 5). It also applies the pinned
//! classifier table, first match deciding, with index callees as bounds
//! (6.10, D-6), and records as owning function the function during whose
//! verification the goal is checked, which for callee_precondition is the
//! caller (6.7). This module turns those records into Proof_Obligations:
//!
//! - one Proof_Obligation per goal whose owning function is not in the
//!   ExclusionSet (6.1), sorted by identifier;
//! - exactly one Obligation_Kind each and the category `category_of` gives
//!   (6.2 to 6.4);
//! - for an unclassified goal, one Unsupported_Feature Diagnostic naming the
//!   owning function, with the Goal_Element span when there is one (6.5);
//! - the Goal_Element span and Span_Mark chosen by the caller's span
//!   selection from the driver's candidates (6.8, Requirement 17).
//!
//! Decisions where the requirements are silent:
//!
//! - A goal with no known owning function cannot belong to a function the
//!   Verus_Arguments exclude, since Verus checked it, so it is kept.
//! - Two records with the same identifier are one goal reported twice when
//!   they are equal, and kept once; records that differ are a driver bug and
//!   an error.
//! - A pointer width other than 32 or 64 is a driver bug and an error.

use crate::driver_api::RawObligation;
use std::collections::BTreeMap;
use std::fmt;
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::ids::ObligationId;
use verus_cov_model::obligation::{ObligationKind, ProofObligation};
use verus_cov_model::source::{ExclusionSet, SpanCandidates};
use verus_cov_model::span::{SourceSpan, SpanMark};

/// The span selection the caller supplies (Requirement 17; the report
/// crate's selector in the pipeline).
pub type SelectSpan<'a> = &'a (dyn Fn(&SpanCandidates) -> PickedSpan + Sync);

/// What the caller's span selection gives for one set of candidates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedSpan {
    /// Null exactly when `mark` is `Unmapped`.
    pub span: Option<SourceSpan>,
    pub mark: SpanMark,
    /// The span inside a macro_rules definition of a construct from a
    /// macro_rules expansion, when usable; null otherwise (Requirement 17.4).
    pub definition_span: Option<SourceSpan>,
}

impl PickedSpan {
    /// A span with no definition span: `Direct` when present, else
    /// `Unmapped`.
    pub fn direct(span: Option<SourceSpan>) -> Self {
        let mark = if span.is_some() {
            SpanMark::Direct
        } else {
            SpanMark::Unmapped
        };
        Self {
            span,
            mark,
            definition_span: None,
        }
    }
}

/// One identified Proof_Obligation and what the later Checks need from its
/// raw record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifiedObligation {
    /// Kind, category, owner, Goal_Element span and pointer width set; every
    /// Check-derived field still null.
    pub obligation: ProofObligation,
    /// The Normal_Verus_Run's resource limit for the goal's query
    /// (Requirement 7.2).
    pub normal_rlimit: Option<u64>,
}

/// The result of identification.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identification {
    /// Sorted by obligation identifier.
    pub obligations: Vec<IdentifiedObligation>,
    /// Requirement 6.5 Diagnostics, in obligation order.
    pub diagnostics: Vec<Diagnostic>,
}

/// A driver record that cannot be turned into a Proof_Obligation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObligationError {
    /// Two different records share an identifier.
    ConflictingDuplicate(ObligationId),
    /// A pointer width other than 32 or 64.
    InvalidPointerWidth { obligation: ObligationId, width: u8 },
}

impl fmt::Display for ObligationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ObligationError::ConflictingDuplicate(id) => write!(
                f,
                "two different goals have the obligation identifier {}",
                id.as_str()
            ),
            ObligationError::InvalidPointerWidth { obligation, width } => write!(
                f,
                "obligation {} has pointer width {width}, not 32 or 64",
                obligation.as_str()
            ),
        }
    }
}

impl std::error::Error for ObligationError {}

/// Identify and classify the Proof_Obligations of a verified run.
pub fn identify_obligations(
    raw: &[RawObligation],
    exclusions: &ExclusionSet,
    select_span: SelectSpan<'_>,
) -> Result<Identification, ObligationError> {
    let mut unique: BTreeMap<&ObligationId, &RawObligation> = BTreeMap::new();
    for r in raw {
        if let Some(width) = r.pointer_width.filter(|w| *w != 32 && *w != 64) {
            return Err(ObligationError::InvalidPointerWidth {
                obligation: r.id.clone(),
                width,
            });
        }
        if let Some(previous) = unique.insert(&r.id, r)
            && previous != r
        {
            return Err(ObligationError::ConflictingDuplicate(r.id.clone()));
        }
    }

    let mut out = Identification::default();
    for r in unique.into_values() {
        if r.owning_function
            .as_ref()
            .is_some_and(|f| exclusions.contains(f))
        {
            continue;
        }
        let PickedSpan {
            span: goal_span,
            mark: goal_span_mark,
            definition_span,
        } = select_span(&r.goal_span);
        if r.kind == ObligationKind::Unclassified {
            let owner = r
                .owning_function
                .as_ref()
                .map_or("an unknown function".to_owned(), |f| {
                    format!("function {}", f.as_str())
                });
            let message = format!(
                "the goal of Proof_Obligation {} in {owner} matches no Obligation_Kind \
                 (Verus note: \"{}\"); it is unclassified",
                r.id.as_str(),
                r.goal_note
            );
            out.diagnostics.push(
                Diagnostic::new(
                    DiagnosticKind::UnsupportedFeature,
                    message,
                    goal_span.clone(),
                )
                .expect("non-empty message"),
            );
        }
        let mut obligation = ProofObligation::new(
            r.id.clone(),
            r.kind,
            r.owning_function.clone(),
            goal_span,
            goal_span_mark,
        );
        obligation.goal_definition_span = definition_span;
        obligation.pointer_width = r.pointer_width;
        out.obligations.push(IdentifiedObligation {
            obligation,
            normal_rlimit: r.normal_rlimit,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::ids::FunctionId;
    use verus_cov_model::obligation::{ObligationCategory, category_of};

    fn raw(id: &str, kind: ObligationKind, owner: Option<&str>) -> RawObligation {
        RawObligation {
            id: ObligationId::new(id),
            goal_note: "note".into(),
            callee: None,
            kind,
            owning_function: owner.map(FunctionId::new),
            goal_span: SpanCandidates::default(),
            pointer_width: None,
            normal_rlimit: Some(30_000_000),
        }
    }

    fn span() -> SourceSpan {
        SourceSpan::new("src/lib.rs", 4, 5, 4, 12).unwrap()
    }

    fn select(c: &SpanCandidates) -> PickedSpan {
        PickedSpan::direct(c.span.clone())
    }

    #[test]
    fn excluded_functions_are_dropped_and_the_rest_sorted() {
        let ex: ExclusionSet = [FunctionId::new("f_excl")].into_iter().collect();
        let raws = vec![
            raw("o3", ObligationKind::Bounds, Some("f")),
            raw("o1", ObligationKind::Postcondition, Some("f_excl")),
            raw("o2", ObligationKind::CalleePrecondition, None),
            raw("o0", ObligationKind::Termination, Some("g")),
        ];
        let id = identify_obligations(&raws, &ex, &select).unwrap();
        let ids: Vec<&str> = id
            .obligations
            .iter()
            .map(|o| o.obligation.id.as_str())
            .collect();
        assert_eq!(ids, ["o0", "o2", "o3"]);
        for o in &id.obligations {
            assert_eq!(o.obligation.category, category_of(o.obligation.kind));
            assert!(o.obligation.initial_check.is_none());
            assert_eq!(o.normal_rlimit, Some(30_000_000));
        }
        assert!(id.diagnostics.is_empty());
    }

    #[test]
    fn unclassified_goals_get_one_diagnostic_with_the_goal_span() {
        let mut a = raw("o1", ObligationKind::Unclassified, Some("crate::f"));
        a.goal_span.span = Some(span());
        a.goal_note = "cannot show this call will not unwind".into();
        let b = raw("o2", ObligationKind::Unclassified, None);
        let id = identify_obligations(&[a, b], &ExclusionSet::default(), &select).unwrap();
        assert_eq!(id.diagnostics.len(), 2);
        let d = &id.diagnostics[0];
        assert_eq!(d.kind(), DiagnosticKind::UnsupportedFeature);
        assert!(d.message().contains("crate::f"));
        assert!(d.message().contains("o1"));
        assert_eq!(d.span(), Some(&span()));
        assert!(id.diagnostics[1].span().is_none());
        assert!(id.diagnostics[1].message().contains("unknown function"));
        assert_eq!(
            id.obligations[0].obligation.category,
            ObligationCategory::Unclassified
        );
        assert_eq!(id.obligations[0].obligation.goal_span, Some(span()));
        assert_eq!(
            id.obligations[0].obligation.goal_span_mark,
            SpanMark::Direct
        );
        assert_eq!(
            id.obligations[1].obligation.goal_span_mark,
            SpanMark::Unmapped
        );
    }

    #[test]
    fn per_width_goals_and_duplicates() {
        let mut w32 = raw("o#32", ObligationKind::Assertion, Some("f"));
        w32.pointer_width = Some(32);
        let mut w64 = raw("o#64", ObligationKind::Assertion, Some("f"));
        w64.pointer_width = Some(64);
        let id = identify_obligations(
            &[w32.clone(), w64.clone(), w32.clone()],
            &ExclusionSet::default(),
            &select,
        )
        .unwrap();
        assert_eq!(id.obligations.len(), 2, "an equal repeat counts once");
        assert_eq!(id.obligations[0].obligation.pointer_width, Some(32));
        assert_eq!(id.obligations[1].obligation.pointer_width, Some(64));

        let mut other = w32.clone();
        other.kind = ObligationKind::Bounds;
        assert_eq!(
            identify_obligations(&[w32.clone(), other], &ExclusionSet::default(), &select),
            Err(ObligationError::ConflictingDuplicate(ObligationId::new(
                "o#32"
            )))
        );
        let mut bad = w32;
        bad.pointer_width = Some(16);
        assert!(matches!(
            identify_obligations(&[bad], &ExclusionSet::default(), &select),
            Err(ObligationError::InvalidPointerWidth { width: 16, .. })
        ));
    }

    #[test]
    fn callee_precondition_keeps_the_callers_owner() {
        let mut r = raw("o1", ObligationKind::CalleePrecondition, Some("caller"));
        r.callee = Some("crate::callee".into());
        let id = identify_obligations(&[r], &ExclusionSet::default(), &select).unwrap();
        assert_eq!(
            id.obligations[0].obligation.owning_function,
            Some(FunctionId::new("caller"))
        );
        assert_eq!(
            id.obligations[0].obligation.category,
            ObligationCategory::Spec
        );
    }
}
