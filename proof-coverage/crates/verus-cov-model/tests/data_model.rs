//! Unit tests for the data model (task 4.6; Requirements 2.6, 6.3, 6.4, 8.2):
//! the span order with null spans last, `category_of` for every kind, and the
//! serialized name of every enum value the Coverage_Report writes.

use proptest::prelude::*;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cmp::Ordering;
use std::fmt::Debug;
use verus_cov_model::check::{CheckKind, CheckResult};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::obligation::{ObligationCategory, ObligationKind, category_of};
use verus_cov_model::report::{
    BodyIndependenceDetail, ResultStatus, SatisfiabilityKind, VacuityKind,
};
use verus_cov_model::source::{
    ElementKind, FlagReason, FunctionClass, FunctionMode, TrustClass, TrustedItemKind,
};
use verus_cov_model::span::{ColumnUnit, SourceSpan, SpanMark, cmp_spans_nulls_last};
use verus_cov_model::status::{StatusKind, StatusReason};

// ---------------------------------------------------------------------------
// Span order
// ---------------------------------------------------------------------------

fn span() -> impl Strategy<Value = SourceSpan> {
    (
        prop::sample::select(vec!["a.rs", "b.rs", "src/a.rs", "src/é.rs", "Z.rs"]),
        (1u32..4, 1u32..4),
        (1u32..4, 1u32..4),
    )
        .prop_map(|(file, p, q)| {
            let (start, end) = if p <= q { (p, q) } else { (q, p) };
            SourceSpan::new(file, start.0, start.1, end.0, end.1).unwrap()
        })
}

fn opt_span() -> impl Strategy<Value = Option<SourceSpan>> {
    prop::option::weighted(0.8, span())
}

fn cmp(a: &Option<SourceSpan>, b: &Option<SourceSpan>) -> Ordering {
    cmp_spans_nulls_last(a.as_ref(), b.as_ref())
}

/// The order of Requirements 2.6 and 8.2, written out field by field.
fn key(s: &SourceSpan) -> (&[u8], u32, u32, u32, u32) {
    (
        s.file().as_bytes(),
        s.start_line(),
        s.start_col(),
        s.end_line(),
        s.end_col(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn span_order_is_path_bytes_then_positions_with_nulls_last(
        a in opt_span(),
        b in opt_span(),
    ) {
        let expected = match (&a, &b) {
            (Some(x), Some(y)) => key(x).cmp(&key(y)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };
        prop_assert_eq!(cmp(&a, &b), expected);
    }

    #[test]
    fn span_order_is_a_total_order(
        a in opt_span(),
        b in opt_span(),
        c in opt_span(),
    ) {
        // Antisymmetric, and equal only for equal values.
        prop_assert_eq!(cmp(&a, &b), cmp(&b, &a).reverse());
        prop_assert_eq!(cmp(&a, &b) == Ordering::Equal, a == b);
        // Transitive.
        if cmp(&a, &b) != Ordering::Greater && cmp(&b, &c) != Ordering::Greater {
            prop_assert_ne!(cmp(&a, &c), Ordering::Greater);
        }
    }

    #[test]
    fn sorting_puts_every_null_span_after_every_span(
        mut v in prop::collection::vec(opt_span(), 0..20),
    ) {
        v.sort_by(cmp);
        let first_null = v.iter().position(Option::is_none).unwrap_or(v.len());
        prop_assert!(v[first_null..].iter().all(Option::is_none));
        prop_assert!(v.windows(2).all(|w| cmp(&w[0], &w[1]) != Ordering::Greater));
    }
}

// ---------------------------------------------------------------------------
// Categories
// ---------------------------------------------------------------------------

#[test]
fn category_of_every_kind_is_the_requirement_6_table() {
    use ObligationCategory as C;
    use ObligationKind as K;
    let table = [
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
    assert_eq!(table.len(), K::ALL.len());
    for (kind, category) in table {
        assert_eq!(category_of(kind), category, "{kind:?}");
    }
    for kind in K::ALL {
        assert!(
            table.iter().any(|(k, _)| *k == kind),
            "{kind:?} not in table"
        );
    }
}

// ---------------------------------------------------------------------------
// Serialized names
// ---------------------------------------------------------------------------

/// Each value serializes to its name as a JSON string, the names are
/// distinct, and each name deserializes to the value.
fn check_names<T>(table: &[(T, &str)])
where
    T: Serialize + DeserializeOwned + PartialEq + Debug + Copy,
{
    let mut seen = std::collections::HashSet::new();
    for (value, name) in table {
        assert!(seen.insert(*name), "{name} used twice");
        assert_eq!(
            serde_json::to_value(value).unwrap(),
            serde_json::Value::String((*name).to_owned()),
            "{value:?}"
        );
        assert_eq!(
            serde_json::from_value::<T>(serde_json::Value::String((*name).to_owned())).unwrap(),
            *value
        );
    }
}

/// A `match` with no wildcard: adding a variant to an enum without adding it
/// to the table below fails to compile here.
macro_rules! complete {
    ($t:ty, $table:expr, $($variant:path),+ $(,)?) => {{
        let table: &[($t, &str)] = $table;
        for (v, _) in table {
            match v {
                $($variant)|+ => {}
            }
        }
        let n = [$(stringify!($variant)),+].len();
        assert_eq!(table.len(), n, "{} table is incomplete", stringify!($t));
        check_names(table);
    }};
}

#[test]
fn every_enum_value_has_its_snake_case_name() {
    use ObligationKind as K;
    complete!(
        ObligationKind,
        &[
            (K::Postcondition, "postcondition"),
            (K::Assertion, "assertion"),
            (K::LoopInvariant, "loop_invariant"),
            (K::CalleePrecondition, "callee_precondition"),
            (K::ArithmeticOverflow, "arithmetic_overflow"),
            (K::DivisionByZero, "division_by_zero"),
            (K::Bounds, "bounds"),
            (K::Termination, "termination"),
            (K::Unclassified, "unclassified"),
        ],
        K::Postcondition,
        K::Assertion,
        K::LoopInvariant,
        K::CalleePrecondition,
        K::ArithmeticOverflow,
        K::DivisionByZero,
        K::Bounds,
        K::Termination,
        K::Unclassified,
    );
    use ObligationCategory as C;
    complete!(
        ObligationCategory,
        &[
            (C::Spec, "spec"),
            (C::Safety, "safety"),
            (C::Unclassified, "unclassified")
        ],
        C::Spec,
        C::Safety,
        C::Unclassified,
    );
    use CheckResult as R;
    complete!(
        CheckResult,
        &[
            (R::Unsat, "unsat"),
            (R::Sat, "sat"),
            (R::Unknown, "unknown"),
            (R::Incomplete, "incomplete"),
            (R::ResourceLimitExceeded, "resource_limit_exceeded"),
            (R::SolverError, "solver_error"),
            (R::Stopped, "stopped"),
        ],
        R::Unsat,
        R::Sat,
        R::Unknown,
        R::Incomplete,
        R::ResourceLimitExceeded,
        R::SolverError,
        R::Stopped,
    );
    complete!(
        CheckKind,
        &[
            (CheckKind::Initial, "initial"),
            (CheckKind::Confirmation, "confirmation"),
            (CheckKind::Shrink, "shrink"),
            (CheckKind::Precondition, "precondition"),
        ],
        CheckKind::Initial,
        CheckKind::Confirmation,
        CheckKind::Shrink,
        CheckKind::Precondition,
    );
    use StatusReason as S;
    complete!(
        StatusReason,
        &[
            (S::Unknown, "unknown"),
            (S::ResourceLimitExceeded, "resource_limit_exceeded"),
            (S::SolverError, "solver_error"),
            (S::BudgetExhausted, "budget_exhausted"),
            (S::ShrinkingDisabled, "shrinking_disabled"),
            (S::CoreNotConfirmed, "core_not_confirmed"),
            (S::InstrumentationDivergence, "instrumentation_divergence"),
            (S::Unlabelable, "unlabelable"),
            (S::UnattributedHypothesis, "unattributed_hypothesis"),
            (S::UnsupportedFeature, "unsupported_feature"),
            (S::NoHypothesisOccurrence, "no_hypothesis_occurrence"),
            (S::ExcludedByArguments, "excluded_by_arguments"),
        ],
        S::Unknown,
        S::ResourceLimitExceeded,
        S::SolverError,
        S::BudgetExhausted,
        S::ShrinkingDisabled,
        S::CoreNotConfirmed,
        S::InstrumentationDivergence,
        S::Unlabelable,
        S::UnattributedHypothesis,
        S::UnsupportedFeature,
        S::NoHypothesisOccurrence,
        S::ExcludedByArguments,
    );
    use StatusKind as St;
    complete!(
        StatusKind,
        &[
            (St::Necessary, "necessary"),
            (St::Redundant, "redundant"),
            (St::AssumedNecessary, "assumed_necessary"),
            (St::Unused, "unused"),
            (St::Trusted, "trusted"),
            (St::NotVerified, "not_verified"),
        ],
        St::Necessary,
        St::Redundant,
        St::AssumedNecessary,
        St::Unused,
        St::Trusted,
        St::NotVerified,
    );
    complete!(
        SpanMark,
        &[
            (SpanMark::Direct, "direct"),
            (SpanMark::MacroInvocationSite, "macro_invocation_site"),
            (SpanMark::Unmapped, "unmapped"),
        ],
        SpanMark::Direct,
        SpanMark::MacroInvocationSite,
        SpanMark::Unmapped,
    );
    complete!(
        ColumnUnit,
        &[
            (ColumnUnit::Utf8Bytes, "utf8_bytes"),
            (ColumnUnit::Utf16CodeUnits, "utf16_code_units"),
            (ColumnUnit::UnicodeScalarValues, "unicode_scalar_values"),
        ],
        ColumnUnit::Utf8Bytes,
        ColumnUnit::Utf16CodeUnits,
        ColumnUnit::UnicodeScalarValues,
    );
    use FunctionClass as F;
    complete!(
        FunctionClass,
        &[
            (F::Verified, "verified"),
            (F::ExternalBody, "external_body"),
            (F::External, "external"),
            (F::ContainsAssume, "contains_assume"),
        ],
        F::Verified,
        F::ExternalBody,
        F::External,
        F::ContainsAssume,
    );
    complete!(
        FunctionMode,
        &[
            (FunctionMode::Spec, "spec"),
            (FunctionMode::Proof, "proof"),
            (FunctionMode::Exec, "exec"),
        ],
        FunctionMode::Spec,
        FunctionMode::Proof,
        FunctionMode::Exec,
    );
    use ElementKind as E;
    complete!(
        ElementKind,
        &[
            (E::ExecStatement, "exec_statement"),
            (E::ProofStatement, "proof_statement"),
            (E::RequiresClause, "requires_clause"),
            (E::EnsuresClause, "ensures_clause"),
            (E::LoopInvariantClause, "loop_invariant_clause"),
            (E::DecreasesClause, "decreases_clause"),
        ],
        E::ExecStatement,
        E::ProofStatement,
        E::RequiresClause,
        E::EnsuresClause,
        E::LoopInvariantClause,
        E::DecreasesClause,
    );
    complete!(
        TrustClass,
        &[
            (TrustClass::Checked, "checked"),
            (TrustClass::Trusted, "trusted"),
            (TrustClass::NotVerified, "not_verified"),
        ],
        TrustClass::Checked,
        TrustClass::Trusted,
        TrustClass::NotVerified,
    );
    complete!(
        FlagReason,
        &[
            (FlagReason::NoEnsures, "no_ensures"),
            (FlagReason::TraitSpecUnknown, "trait_spec_unknown"),
        ],
        FlagReason::NoEnsures,
        FlagReason::TraitSpecUnknown,
    );
    use TrustedItemKind as T;
    complete!(
        TrustedItemKind,
        &[
            (T::Constant, "constant"),
            (T::Datatype, "datatype"),
            (T::TypeSpecification, "type_specification"),
        ],
        T::Constant,
        T::Datatype,
        T::TypeSpecification,
    );
    complete!(
        ResultStatus,
        &[
            (ResultStatus::Verified, "verified"),
            (ResultStatus::VerificationFailed, "verification_failed"),
        ],
        ResultStatus::Verified,
        ResultStatus::VerificationFailed,
    );
    use DiagnosticKind as D;
    complete!(
        DiagnosticKind,
        &[
            (D::UnsupportedFeature, "unsupported_feature"),
            (D::SpecAlias, "spec_alias"),
            (
                D::TraitDeclarationNotLocated,
                "trait_declaration_not_located"
            ),
            (D::UnmappedElement, "unmapped_element"),
            (D::DiscardedSpan, "discarded_span"),
            (
                D::PreconditionCheckNotPossible,
                "precondition_check_not_possible"
            ),
            (
                D::BodyIndependenceCheckNotPossible,
                "body_independence_check_not_possible"
            ),
        ],
        D::UnsupportedFeature,
        D::SpecAlias,
        D::TraitDeclarationNotLocated,
        D::UnmappedElement,
        D::DiscardedSpan,
        D::PreconditionCheckNotPossible,
        D::BodyIndependenceCheckNotPossible,
    );
    complete!(
        VacuityKind,
        &[
            (
                VacuityKind::UnsatisfiablePreconditions,
                "unsatisfiable_preconditions"
            ),
            (
                VacuityKind::BodyIndependentPostcondition,
                "body_independent_postcondition"
            ),
        ],
        VacuityKind::UnsatisfiablePreconditions,
        VacuityKind::BodyIndependentPostcondition,
    );
    complete!(
        BodyIndependenceDetail,
        &[
            (BodyIndependenceDetail::PreludeOnly, "prelude_only"),
            (BodyIndependenceDetail::RequiresOnly, "requires_only"),
        ],
        BodyIndependenceDetail::PreludeOnly,
        BodyIndependenceDetail::RequiresOnly,
    );
    use SatisfiabilityKind as Sa;
    complete!(
        SatisfiabilityKind,
        &[
            (Sa::Satisfiable, "satisfiable"),
            (Sa::Unsatisfiable, "unsatisfiable"),
            (Sa::Unknown, "unknown"),
            (Sa::NotChecked, "not_checked"),
        ],
        Sa::Satisfiable,
        Sa::Unsatisfiable,
        Sa::Unknown,
        Sa::NotChecked,
    );
}

#[test]
fn unknown_names_are_rejected() {
    assert!(serde_json::from_str::<ObligationKind>("\"Postcondition\"").is_err());
    assert!(serde_json::from_str::<CheckResult>("\"timeout\"").is_err());
    assert!(serde_json::from_str::<StatusKind>("\"covered\"").is_err());
}
