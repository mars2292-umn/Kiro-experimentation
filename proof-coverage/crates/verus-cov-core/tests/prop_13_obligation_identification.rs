// Feature: verus-cov, Property 13: Obligation identification is a bijection onto non-excluded goals, each with one kind and the category of that kind
//
// For all checked-goal sets with exclusions, the Core_Analyzer creates
// exactly one Proof_Obligation per goal of a non-excluded function and none
// otherwise, assigns exactly one Obligation_Kind to each, and sets the
// Obligation_Category to Spec/Safety/Unclassified as the fixed function of
// the kind.
// Validates: Requirements 6.1, 6.2, 6.3, 6.4
//
// The goal sets are generated here as the driver's records: goals of
// several functions, some excluded, some with no known owner (kept: Verus
// checked them, so their function was not excluded), goals checked once per
// pointer width (one record per width), goals the driver reported twice
// identically (one goal), and every kind including unclassified. A second
// property injects driver bugs: two different records with one identifier,
// and a pointer width other than 32 or 64, which must be refused.
//
// The oracle shares no code with `obligations.rs` or the model's
// `category_of`: the category table is written from Requirements 6.3 to 6.5.

use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use verus_cov_core::driver_api::RawObligation;
use verus_cov_core::obligations::{ObligationError, PickedSpan, identify_obligations};
use verus_cov_model::diagnostic::DiagnosticKind;
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_model::obligation::{ObligationCategory, ObligationKind};
use verus_cov_model::source::{ExclusionSet, MacroInvocation, SpanCandidates};
use verus_cov_model::span::{SourceSpan, SpanMark};

const KINDS: [ObligationKind; 9] = [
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

/// Requirements 6.3 (Spec), 6.4 (Safety) and 6.5 (Unclassified).
fn category(kind: ObligationKind) -> ObligationCategory {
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

const FUNCTIONS: usize = 5;

fn function(i: usize) -> FunctionId {
    FunctionId::new(format!("crate::f{i}"))
}

/// The caller's span selection, as a fixed function of the candidates: a
/// macro_rules invocation site, with the own span as the definition span,
/// when the chain has one; else the own span.
fn select(c: &SpanCandidates) -> PickedSpan {
    match c.invocation_chain.iter().find(|m| m.is_macro_rules) {
        Some(m) => PickedSpan {
            span: m.span.clone(),
            mark: SpanMark::MacroInvocationSite,
            definition_span: c.span.clone(),
        },
        None => PickedSpan::direct(c.span.clone()),
    }
}

// ---------------------------------------------------------------------------
// Generator
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct GoalSeed {
    owner: Option<usize>,
    kind: ObligationKind,
    per_width: bool,
    spanned: bool,
    /// The goal comes from a macro_rules expansion.
    in_macro: bool,
    rlimit: Option<u64>,
    reported_twice: bool,
}

fn goal_seed() -> impl Strategy<Value = GoalSeed> {
    (
        prop::option::weighted(0.85, 0..FUNCTIONS),
        prop::sample::select(KINDS.to_vec()),
        prop::bool::weighted(0.15),
        any::<bool>(),
        prop::bool::weighted(0.3),
        prop::option::of(1u64..100_000_000),
        prop::bool::weighted(0.15),
    )
        .prop_map(
            |(owner, kind, per_width, spanned, in_macro, rlimit, reported_twice)| GoalSeed {
                owner,
                kind,
                per_width,
                spanned,
                in_macro,
                rlimit,
                reported_twice,
            },
        )
}

#[derive(Debug, Clone)]
struct Case {
    raw: Vec<RawObligation>,
    exclusions: ExclusionSet,
}

fn record(i: usize, g: &GoalSeed, width: Option<u8>) -> RawObligation {
    let suffix = width.map_or(String::new(), |w| format!("/w{w}"));
    RawObligation {
        id: ObligationId::new(format!("g{i:02}{suffix}")),
        goal_note: format!("note of goal {i}"),
        callee: (g.kind == ObligationKind::CalleePrecondition).then(|| "crate::callee".into()),
        kind: g.kind,
        owning_function: g.owner.map(function),
        goal_span: SpanCandidates {
            span: g.spanned.then(|| {
                SourceSpan::new("src/lib.rs", 10 + i as u32, 5, 10 + i as u32, 9).unwrap()
            }),
            invocation_chain: if g.in_macro {
                vec![MacroInvocation {
                    macro_name: "m".into(),
                    is_macro_rules: true,
                    span: Some(
                        SourceSpan::new("src/lib.rs", 50 + i as u32, 1, 50 + i as u32, 8).unwrap(),
                    ),
                }]
            } else {
                vec![]
            },
        },
        pointer_width: width,
        normal_rlimit: g.rlimit,
    }
}

fn case() -> impl Strategy<Value = Case> {
    (
        prop::collection::vec(goal_seed(), 0..14),
        prop::collection::btree_set(0..FUNCTIONS, 0..3),
        any::<u64>(),
    )
        .prop_map(|(goals, excluded, shuffle)| {
            let mut raw = Vec::new();
            for (i, g) in goals.iter().enumerate() {
                let widths: Vec<Option<u8>> = if g.per_width {
                    vec![Some(32), Some(64)]
                } else {
                    vec![None]
                };
                for w in widths {
                    let r = record(i, g, w);
                    if g.reported_twice {
                        raw.push(r.clone());
                    }
                    raw.push(r);
                }
            }
            // The driver's order is not meaningful: rotate it.
            if !raw.is_empty() {
                let k = (shuffle as usize) % raw.len();
                raw.rotate_left(k);
            }
            let mut exclusions = excluded.into_iter().map(function).collect::<ExclusionSet>();
            // An excluded function that owns nothing is harmless.
            exclusions.insert(FunctionId::new("crate::never"));
            Case { raw, exclusions }
        })
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn one_obligation_per_non_excluded_goal_with_its_kind_and_category(c in case()) {
        let out = identify_obligations(&c.raw, &c.exclusions, &select)
            .expect("a well-formed goal set is accepted");

        // The goals: one per identifier (a goal reported twice is one goal),
        // without those of excluded functions (6.1).
        let goals: BTreeMap<&ObligationId, &RawObligation> = c
            .raw
            .iter()
            .filter(|r| !r.owning_function.as_ref().is_some_and(|f| c.exclusions.contains(f)))
            .map(|r| (&r.id, r))
            .collect();

        let ids: Vec<&ObligationId> = out.obligations.iter().map(|o| &o.obligation.id).collect();
        let want: Vec<&ObligationId> = goals.keys().copied().collect();
        prop_assert_eq!(&ids, &want, "a bijection onto the non-excluded goals, sorted");

        for o in &out.obligations {
            let p = &o.obligation;
            let r = goals[&p.id];
            prop_assert_eq!(p.kind, r.kind, "exactly the goal's kind (6.2)");
            prop_assert_eq!(p.category, category(r.kind), "the kind's category (6.3, 6.4)");
            prop_assert_eq!(&p.owning_function, &r.owning_function);
            prop_assert!(p.owning_function.as_ref().is_none_or(|f| !c.exclusions.contains(f)));
            prop_assert_eq!(p.pointer_width, r.pointer_width);
            prop_assert_eq!(o.normal_rlimit, r.normal_rlimit);
            let picked = select(&r.goal_span);
            prop_assert_eq!(&p.goal_span, &picked.span);
            prop_assert_eq!(p.goal_span_mark, picked.mark);
            prop_assert_eq!(&p.goal_definition_span, &picked.definition_span, "17.4");
            // Nothing a Check decides is set yet.
            prop_assert!(p.initial_check.is_none() && p.confirmation_check.is_none());
            prop_assert!(p.initial_core.is_none() && p.final_core.is_none());
            prop_assert!(p.baseline_cost.is_none());
        }

        // A goal checked once per pointer width counts once per width.
        for o in &out.obligations {
            if let Some(w) = o.obligation.pointer_width {
                let other = if w == 32 { "/w64" } else { "/w32" };
                let base = o.obligation.id.as_str().rsplit_once('/').unwrap().0;
                let twin = ObligationId::new(format!("{base}{other}"));
                prop_assert!(goals.contains_key(&twin), "both widths of {} kept", base);
            }
        }

        // One Requirement 6.5 Diagnostic per unclassified obligation, in
        // obligation order, and none otherwise.
        let unclassified: Vec<&RawObligation> = goals
            .values()
            .copied()
            .filter(|r| r.kind == ObligationKind::Unclassified)
            .collect();
        prop_assert_eq!(out.diagnostics.len(), unclassified.len());
        for (d, r) in out.diagnostics.iter().zip(&unclassified) {
            prop_assert_eq!(d.kind(), DiagnosticKind::UnsupportedFeature);
            prop_assert!(d.message().contains(r.id.as_str()));
            prop_assert!(d.message().contains(&r.goal_note));
            if let Some(f) = &r.owning_function {
                prop_assert!(d.message().contains(f.as_str()));
            }
            prop_assert_eq!(d.span().cloned(), select(&r.goal_span).span);
        }
    }

    #[test]
    fn driver_bugs_are_refused(
        c in case(),
        conflict in prop::option::of(any::<prop::sample::Index>()),
        bad_width in prop::option::of((any::<prop::sample::Index>(), prop::sample::select(vec![0u8, 8, 16, 33, 63, 128]))),
    ) {
        prop_assume!(!c.raw.is_empty() && (conflict.is_some() || bad_width.is_some()));
        let mut raw = c.raw.clone();
        let mut defects: BTreeSet<(ObligationId, &str)> = BTreeSet::new();
        if let Some(ix) = conflict {
            // A second record with the same identifier but another kind.
            let mut twin = raw[ix.index(raw.len())].clone();
            twin.kind = KINDS[(KINDS.iter().position(|k| *k == twin.kind).unwrap() + 1) % 9];
            defects.insert((twin.id.clone(), "conflict"));
            raw.push(twin);
        }
        if let Some((ix, w)) = bad_width {
            let i = ix.index(raw.len());
            raw[i].pointer_width = Some(w);
            // Its identical twin, if any, now conflicts with it too.
            defects.insert((raw[i].id.clone(), "width"));
            defects.insert((raw[i].id.clone(), "conflict"));
        }
        let err = identify_obligations(&raw, &c.exclusions, &select)
            .expect_err("a driver bug is refused, whatever its owner");
        let found = match &err {
            ObligationError::ConflictingDuplicate(id) => (id.clone(), "conflict"),
            ObligationError::InvalidPointerWidth { obligation, width } => {
                prop_assert!(*width != 32 && *width != 64);
                (obligation.clone(), "width")
            }
        };
        prop_assert!(defects.contains(&found), "{} names an injected defect: {:?}", err, defects);
    }
}

#[test]
fn the_generator_covers_the_interesting_cases() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let mut seen = BTreeSet::new();
    for _ in 0..500 {
        let c = case().new_tree(&mut runner).unwrap().current();
        let mut ids = BTreeSet::new();
        for r in &c.raw {
            if !ids.insert(&r.id) {
                seen.insert("goal reported twice");
            }
            match &r.owning_function {
                None => seen.insert("no owner"),
                Some(f) if c.exclusions.contains(f) => seen.insert("excluded owner"),
                Some(_) => seen.insert("kept owner"),
            };
            if r.pointer_width.is_some() {
                seen.insert("per width");
            }
            seen.insert(match category(r.kind) {
                ObligationCategory::Spec => "spec",
                ObligationCategory::Safety => "safety",
                ObligationCategory::Unclassified => "unclassified",
            });
        }
    }
    for want in [
        "goal reported twice",
        "no owner",
        "excluded owner",
        "kept owner",
        "per width",
        "spec",
        "safety",
        "unclassified",
    ] {
        assert!(seen.contains(want), "never generated: {want}");
    }
}
