//! Obligation_Status assignment for one Proof_Obligation (task 9.1;
//! Requirements 10.1 to 10.10, 21.1, 21.3, 21.6, 1.10; design, Core
//! Algorithms, "Obligation_Status assignment").
//!
//! [`assign_obligation_statuses`] gives one Obligation_Status to each
//! Source_Element that has a Label or is unlabelable in the obligation's
//! query (10.1). The status comes from the first of these conditions that
//! holds (10.2), in this order:
//!
//! | | Condition | Status | Supporting Check |
//! |---|---|---|---|
//! | (a) | owner subject to Requirement 11.7 | Assumed unsupported_feature | none |
//! | (b) | element unlabelable (10.4) | Assumed unlabelable | none |
//! | (c) | Initial_Check not unsat | Assumed instrumentation_divergence | Initial_Check |
//! | (d) | Confirmation_Check not unsat | Assumed core_not_confirmed | Confirmation_Check |
//! | (e) | Label outside the Initial_Core | Unused | Confirmation_Check |
//! | (f) | shrinking disabled | Assumed shrinking_disabled | none |
//! | (g) | its Shrink_Check completed | Redundant, Necessary, or Assumed with the result | that Shrink_Check |
//! | (h) | otherwise | Assumed budget_exhausted | none |
//!
//! Then, when the query has an Unattributed_Hypothesis, Redundant and Unused
//! become Assumed_Necessary with unattributed_hypothesis and keep their
//! supporting Check (10.5, 10.9). A stopped Shrink_Check is not a completed
//! one: its Label gets budget_exhausted (21.3).
//!
//! The Trust_Class of an element is not an input: Trusted and Not_Verified
//! elements get their Obligation_Statuses by the same rules (10.10).
//!
//! Before returning, [`check_status_invariants`] checks the result against
//! the Check_Records. A violation is an internal error (1.10), never a
//! status:
//!
//! - **Unsat-backing** (21.1): each Redundant or Unused status names a
//!   Check_Record of the same obligation with result unsat whose enabled
//!   Labels exclude the element.
//! - **Complete-disabling** (21.6): Redundant or Unused only for an
//!   obligation with zero Unattributed_Hypotheses and an element that is not
//!   unlabelable.
//! - **Stopped** (21.3): a stopped Check never supports Redundant or Unused.
//! - **One status per pair** (10.1).

use crate::checks::{Core, InitialChecks, NextStep};
use crate::driver_api::HypothesisMap;
use crate::shrink::{LabelOutcome, LabelShrink, ShrinkOutcome};
use crate::solver_api::Label;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use verus_cov_model::check::{CheckKind, CheckRecord, CheckResult};
use verus_cov_model::ids::{CheckId, ElementId, ObligationId};
use verus_cov_model::status::{ObligationStatus, ObligationStatusEntry, StatusReason};

/// Which Checks ran for the obligation.
#[derive(Debug, Clone, Copy)]
pub enum ObligationChecks<'a> {
    /// The owning function contains a construct the Core_Analyzer cannot
    /// check (Requirement 11.7): no Check ran.
    Unsupported,
    /// The Initial_Check ran, and the Confirmation_Check when it applied.
    Ran {
        initial: &'a InitialChecks,
        /// The Shrinking_Pass: always given when `initial.next` is
        /// [`NextStep::Confirmed`], where a disabled pass is
        /// [`run_shrinking_pass`](crate::shrink::run_shrinking_pass) with
        /// [`Shrinking::Disabled`](crate::shrink::Shrinking::Disabled); when
        /// it is [`NextStep::CoreNotConfirmed`], the Fallback_Pass, which
        /// starts from every Label of the query (Requirement 8.15), if it
        /// ran; never after a divergence.
        shrink: Option<&'a ShrinkOutcome>,
    },
}

/// The inputs of [`assign_obligation_statuses`].
#[derive(Debug, Clone, Copy)]
pub struct StatusInput<'a> {
    pub obligation: &'a ObligationId,
    /// The obligation's Label attribution: its labeled and unlabelable
    /// elements are the pairs that get a status, and its
    /// Unattributed_Hypothesis count decides the replacement of 10.5.
    pub hypotheses: &'a HypothesisMap,
    pub checks: ObligationChecks<'a>,
}

/// A violated invariant of the status assignment: an internal error
/// (Requirement 1.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusError {
    /// The Check results, the next step and the Shrinking_Pass contradict
    /// each other.
    InconsistentChecks {
        obligation: ObligationId,
        detail: &'static str,
    },
    /// An Initial_Core Label has no outcome in the Shrinking_Pass, or its
    /// outcome names another element.
    LabelOutcome {
        obligation: ObligationId,
        label: Label,
        element: ElementId,
    },
    /// A status and its supporting Check disagree (Requirements 10.7 to
    /// 10.9).
    MalformedEntry {
        obligation: ObligationId,
        element: ElementId,
        status: ObligationStatus,
    },
    /// The statuses are not exactly one per labeled or unlabelable element
    /// of the obligation (Requirement 10.1).
    PairInvariant {
        obligation: ObligationId,
        element: ElementId,
        detail: &'static str,
    },
    /// A Redundant or Unused status without an unsat Check_Record of the same
    /// obligation that disabled the element's Label (Requirement 21.1).
    UnsatBacking {
        obligation: ObligationId,
        element: ElementId,
        check: Option<CheckId>,
        detail: &'static str,
    },
    /// A Redundant or Unused status for an obligation with an
    /// Unattributed_Hypothesis or for an unlabelable element (Requirement
    /// 21.6).
    CompleteDisabling {
        obligation: ObligationId,
        element: ElementId,
        detail: &'static str,
    },
    /// A stopped Check offered as evidence for Redundant or Unused
    /// (Requirement 21.3).
    StoppedEvidence {
        obligation: ObligationId,
        element: ElementId,
        check: CheckId,
    },
}

impl fmt::Display for StatusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StatusError::InconsistentChecks { obligation, detail } => write!(
                f,
                "internal error: inconsistent Checks for {}: {detail}",
                obligation.as_str()
            ),
            StatusError::LabelOutcome {
                obligation,
                label,
                element,
            } => write!(
                f,
                "internal error: the Shrinking_Pass of {} has no outcome for Label {label} of \
                 element {}",
                obligation.as_str(),
                element.as_str()
            ),
            StatusError::MalformedEntry {
                obligation,
                element,
                status,
            } => write!(
                f,
                "internal error: the Obligation_Status {status:?} of {} for {} has the wrong \
                 supporting Check_Record",
                element.as_str(),
                obligation.as_str()
            ),
            StatusError::PairInvariant {
                obligation,
                element,
                detail,
            } => write!(
                f,
                "internal error: Obligation_Status pair invariant violated for {} and {}: {detail}",
                obligation.as_str(),
                element.as_str()
            ),
            StatusError::UnsatBacking {
                obligation,
                element,
                check,
                detail,
            } => write!(
                f,
                "internal error: unsat-backing invariant violated for {} in {} (supporting \
                 Check_Record {}): {detail}",
                element.as_str(),
                obligation.as_str(),
                check.as_ref().map_or("none", |c| c.as_str())
            ),
            StatusError::CompleteDisabling {
                obligation,
                element,
                detail,
            } => write!(
                f,
                "internal error: complete-disabling invariant violated for {} in {}: {detail}",
                element.as_str(),
                obligation.as_str()
            ),
            StatusError::StoppedEvidence {
                obligation,
                element,
                check,
            } => write!(
                f,
                "internal error: the stopped Check {} was taken as evidence for a Redundant or \
                 Unused status of {} in {}",
                check.as_str(),
                element.as_str(),
                obligation.as_str()
            ),
        }
    }
}

impl std::error::Error for StatusError {}

/// What the Checks of the obligation established, before any element is
/// looked at.
enum Stage<'a> {
    Unsupported,
    Divergence {
        initial_check: &'a CheckId,
    },
    NotConfirmed {
        confirmation_check: &'a CheckId,
    },
    /// The Confirmation_Check was not unsat and the Fallback_Pass ran: every
    /// Label has an outcome, and none is outside the pass's start.
    Fallback {
        outcomes: BTreeMap<&'a Label, &'a LabelOutcome>,
    },
    Confirmed {
        initial_core: &'a Core,
        confirmation_check: &'a CheckId,
        outcomes: BTreeMap<&'a Label, &'a LabelOutcome>,
    },
}

/// Assign the Obligation_Statuses of one Proof_Obligation (Requirement 10),
/// sorted by element identifier, and check them (Requirements 10.1, 21.1,
/// 21.3, 21.6).
pub fn assign_obligation_statuses(
    input: &StatusInput<'_>,
) -> Result<Vec<ObligationStatusEntry>, StatusError> {
    let obligation = input.obligation;
    let hypotheses = input.hypotheses;
    let stage = stage(input)?;

    let elements: BTreeSet<&ElementId> = hypotheses
        .labels
        .keys()
        .chain(hypotheses.unlabelable.keys())
        .collect();

    let mut entries = Vec::with_capacity(elements.len());
    for element in elements {
        let (status, check) = criterion_2(obligation, hypotheses, &stage, element)?;
        let status = match status {
            // Requirement 10.5: the supporting Check stays (10.9).
            ObligationStatus::Redundant | ObligationStatus::Unused
                if hypotheses.unattributed_hypotheses > 0 =>
            {
                assumed(StatusReason::UnattributedHypothesis)
            }
            status => status,
        };
        let entry = ObligationStatusEntry::new(element.clone(), obligation.clone(), status, check)
            .ok_or_else(|| StatusError::MalformedEntry {
                obligation: obligation.clone(),
                element: element.clone(),
                status,
            })?;
        entries.push(entry);
    }

    // An unsupported obligation ran no Check, so it has no records.
    let records: Vec<&CheckRecord> = match input.checks {
        ObligationChecks::Unsupported => Vec::new(),
        ObligationChecks::Ran { initial, shrink } => initial
            .records
            .iter()
            .chain(shrink.into_iter().flat_map(|s| s.records.iter()))
            .collect(),
    };
    check_status_invariants(obligation, hypotheses, records, &entries)?;
    Ok(entries)
}

/// The status and supporting Check that criterion 2 of Requirement 10 gives
/// `element`, before the replacement of criterion 5.
fn criterion_2(
    obligation: &ObligationId,
    hypotheses: &HypothesisMap,
    stage: &Stage<'_>,
    element: &ElementId,
) -> Result<(ObligationStatus, Option<CheckId>), StatusError> {
    // (a) comes before (b): an unsupported owner wins over unlabelable
    // (Requirement 10.4).
    if let Stage::Unsupported = stage {
        return Ok((assumed(StatusReason::UnsupportedFeature), None));
    }
    // (b), whether or not the element also has a Label (10.4).
    if hypotheses.unlabelable.contains_key(element) {
        return Ok((assumed(StatusReason::Unlabelable), None));
    }
    let (initial_core, outcomes) = match stage {
        Stage::Unsupported => unreachable!("handled above"),
        // (c)
        Stage::Divergence { initial_check } => {
            return Ok((
                assumed(StatusReason::InstrumentationDivergence),
                Some((*initial_check).clone()),
            ));
        }
        // (d)
        Stage::NotConfirmed { confirmation_check } => {
            return Ok((
                assumed(StatusReason::CoreNotConfirmed),
                Some((*confirmation_check).clone()),
            ));
        }
        // (d) does not apply when the Fallback_Pass ran (8.15): every Label
        // goes to (g) or (h).
        Stage::Fallback { outcomes } => (None, outcomes),
        Stage::Confirmed {
            initial_core,
            confirmation_check,
            outcomes,
        } => (Some((initial_core, confirmation_check)), outcomes),
    };
    let label = &hypotheses.labels[element];
    // (e): supported by the Confirmation_Check, which enabled exactly the
    // Initial_Core (10.7).
    if let Some((initial_core, confirmation_check)) = initial_core
        && !initial_core.labels.contains(label)
    {
        return Ok((
            ObligationStatus::Unused,
            Some((*confirmation_check).clone()),
        ));
    }
    let outcome = outcomes
        .get(label)
        .filter(|o| &o.element == element)
        .ok_or_else(|| StatusError::LabelOutcome {
            obligation: obligation.clone(),
            label: label.clone(),
            element: element.clone(),
        })?;
    // A stopped Shrink_Check recorded as completed would read as a verdict
    // (21.3); `LabelOutcome::status` treats that case as unreachable.
    if let LabelShrink::Completed {
        result: CheckResult::Stopped,
        check,
    } = &outcome.shrink
    {
        return Err(StatusError::StoppedEvidence {
            obligation: obligation.clone(),
            element: element.clone(),
            check: check.clone(),
        });
    }
    // (f) to (h), with the supporting Checks of 10.7 to 10.9.
    Ok(outcome.status())
}

/// What the Checks established, after checking that they agree.
fn stage<'a>(input: &StatusInput<'a>) -> Result<Stage<'a>, StatusError> {
    let inconsistent = |detail| StatusError::InconsistentChecks {
        obligation: input.obligation.clone(),
        detail,
    };
    let (initial, shrink) = match input.checks {
        ObligationChecks::Unsupported => return Ok(Stage::Unsupported),
        ObligationChecks::Ran { initial, shrink } => (initial, shrink),
    };

    if !initial.initial_result.is_unsat() {
        if initial.next != NextStep::Divergence {
            return Err(inconsistent(
                "the Initial_Check was not unsat but the next step is not divergence",
            ));
        }
        if shrink.is_some() {
            return Err(inconsistent(
                "a Shrinking_Pass ran after an Initial_Check that was not unsat",
            ));
        }
        return Ok(Stage::Divergence {
            initial_check: &initial.initial_check,
        });
    }

    let Some(confirmation_result) = initial.confirmation_result else {
        return Err(inconsistent(
            "the Initial_Check was unsat but no Confirmation_Check result is recorded",
        ));
    };
    if !confirmation_result.is_unsat() {
        if initial.next != NextStep::CoreNotConfirmed {
            return Err(inconsistent(
                "the Confirmation_Check was not unsat but the next step is not core_not_confirmed",
            ));
        }
        if let Some(shrink) = shrink {
            // The Fallback_Pass (8.15) started from every Label of the query.
            let outcomes: BTreeMap<&Label, &LabelOutcome> =
                shrink.labels.iter().map(|o| (&o.label, o)).collect();
            let all = hypotheses_labels(input);
            if outcomes.len() != shrink.labels.len()
                || outcomes.keys().copied().collect::<BTreeSet<_>>() != all
            {
                return Err(inconsistent(
                    "the Fallback_Pass did not start from every Label of the query",
                ));
            }
            return Ok(Stage::Fallback { outcomes });
        }
        let confirmation_check = initial
            .records
            .iter()
            .find(|r| r.kind == CheckKind::Confirmation)
            .map(|r| &r.id)
            .ok_or_else(|| inconsistent("the Confirmation_Check has no Check_Record"))?;
        return Ok(Stage::NotConfirmed { confirmation_check });
    }

    let NextStep::Confirmed {
        initial_core,
        confirmation_check,
        ..
    } = &initial.next
    else {
        return Err(inconsistent(
            "both Checks were unsat but the next step is not confirmed",
        ));
    };
    let shrink = shrink.ok_or_else(|| {
        inconsistent("the Confirmation_Check was unsat but no Shrinking_Pass outcome is given")
    })?;
    let outcomes = shrink.labels.iter().map(|o| (&o.label, o)).collect();
    Ok(Stage::Confirmed {
        initial_core,
        confirmation_check,
        outcomes,
    })
}

fn hypotheses_labels<'a>(input: &StatusInput<'a>) -> BTreeSet<&'a Label> {
    input.hypotheses.labels.values().collect()
}

/// Check the Obligation_Statuses of one obligation against its
/// Check_Records: one status per labeled or unlabelable element (10.1), and
/// for each Redundant or Unused status the complete-disabling (21.6),
/// stopped-evidence (21.3) and unsat-backing (21.1) invariants.
///
/// `records` are the Check_Records of the obligation's Checks; records of
/// other obligations may be included and are never accepted as support.
pub fn check_status_invariants<'r>(
    obligation: &ObligationId,
    hypotheses: &HypothesisMap,
    records: impl IntoIterator<Item = &'r CheckRecord>,
    entries: &[ObligationStatusEntry],
) -> Result<(), StatusError> {
    let records: BTreeMap<&CheckId, &CheckRecord> =
        records.into_iter().map(|r| (&r.id, r)).collect();
    let pair_error = |element: &ElementId, detail| StatusError::PairInvariant {
        obligation: obligation.clone(),
        element: element.clone(),
        detail,
    };

    let mut seen = BTreeSet::new();
    for entry in entries {
        let element = &entry.element;
        if &entry.obligation != obligation {
            return Err(pair_error(element, "the status names another obligation"));
        }
        let labeled = hypotheses.labels.contains_key(element);
        let unlabelable = hypotheses.unlabelable.contains_key(element);
        if !labeled && !unlabelable {
            return Err(pair_error(
                element,
                "the element has no Label and is not unlabelable in the query",
            ));
        }
        if !seen.insert(element) {
            return Err(pair_error(element, "the element has two statuses"));
        }
        if !entry.status.is_not_covered() {
            continue;
        }

        let complete = |detail| StatusError::CompleteDisabling {
            obligation: obligation.clone(),
            element: element.clone(),
            detail,
        };
        if hypotheses.unattributed_hypotheses > 0 {
            return Err(complete("the query has an Unattributed_Hypothesis"));
        }
        if unlabelable {
            return Err(complete("the element is unlabelable"));
        }

        let backing = |detail| StatusError::UnsatBacking {
            obligation: obligation.clone(),
            element: element.clone(),
            check: entry.supporting_check.clone(),
            detail,
        };
        let check = entry
            .supporting_check
            .as_ref()
            .ok_or_else(|| backing("no supporting Check_Record"))?;
        let record = records
            .get(check)
            .ok_or_else(|| backing("the supporting Check_Record is not recorded"))?;
        if record.obligation.as_ref() != Some(obligation) {
            return Err(backing(
                "the supporting Check_Record belongs to another obligation",
            ));
        }
        if record.result == CheckResult::Stopped {
            return Err(StatusError::StoppedEvidence {
                obligation: obligation.clone(),
                element: element.clone(),
                check: check.clone(),
            });
        }
        if !record.result.is_unsat() {
            return Err(backing("the supporting Check_Record is not unsat"));
        }
        if record.enabled_labels.contains(element) {
            return Err(backing(
                "the supporting Check_Record enabled the element's Label",
            ));
        }
    }

    let expected = hypotheses
        .labels
        .keys()
        .chain(hypotheses.unlabelable.keys());
    if let Some(missing) = expected.into_iter().find(|e| !seen.contains(e)) {
        return Err(pair_error(missing, "the element has no status"));
    }
    Ok(())
}

fn assumed(reason: StatusReason) -> ObligationStatus {
    ObligationStatus::assumed(reason).expect("an Obligation_Status reason")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check_ids;
    use crate::solver_api::LabelSet;
    use verus_cov_model::check::CheckOutcomeData;
    use verus_cov_model::status::StatusKind;

    fn ob() -> ObligationId {
        ObligationId::new("o")
    }

    fn el(n: &str) -> ElementId {
        ElementId::new(n)
    }

    fn lab(n: &str) -> Label {
        Label::new(format!("L_{n}"))
    }

    fn hyps(labeled: &[&str], unlabelable: &[&str], unattributed: usize) -> HypothesisMap {
        HypothesisMap {
            labels: labeled.iter().map(|n| (el(n), lab(n))).collect(),
            unlabelable: unlabelable
                .iter()
                .map(|n| (el(n), "construct".to_string()))
                .collect(),
            unattributed_hypotheses: unattributed,
        }
    }

    fn record(id: CheckId, kind: CheckKind, enabled: &[&str], result: CheckResult) -> CheckRecord {
        record_of(&ob(), id, kind, enabled, result)
    }

    fn record_of(
        obligation: &ObligationId,
        id: CheckId,
        kind: CheckKind,
        enabled: &[&str],
        result: CheckResult,
    ) -> CheckRecord {
        let mut enabled_labels: Vec<ElementId> = enabled.iter().map(|n| el(n)).collect();
        enabled_labels.sort();
        CheckRecord::for_obligation(
            id,
            kind,
            obligation.clone(),
            CheckOutcomeData {
                enabled_labels,
                result,
                resource_limit: None,
                resources_consumed: 0,
                duration_ms: 0,
            },
        )
    }

    fn core(names: &[&str]) -> Core {
        let mut elements: Vec<ElementId> = names.iter().map(|n| el(n)).collect();
        elements.sort();
        Core {
            labels: names.iter().map(|n| lab(n)).collect(),
            elements,
        }
    }

    fn divergence(labeled: &[&str]) -> InitialChecks {
        let initial = check_ids::initial(&ob());
        InitialChecks {
            records: vec![record(
                initial.clone(),
                CheckKind::Initial,
                labeled,
                CheckResult::Unknown,
            )],
            initial_check: initial,
            initial_result: CheckResult::Unknown,
            baseline_cost: None,
            initial_core: None,
            confirmation_result: None,
            divergence: None,
            next: NextStep::Divergence,
        }
    }

    /// An unsat Initial_Check with all of `labeled` enabled and core
    /// `core_names`, then a Confirmation_Check with `confirmation`.
    fn initial(labeled: &[&str], core_names: &[&str], confirmation: CheckResult) -> InitialChecks {
        let initial = check_ids::initial(&ob());
        let conf = check_ids::confirmation(&ob());
        let next = if confirmation.is_unsat() {
            NextStep::Confirmed {
                initial_core: core(core_names),
                baseline_cost: 10,
                confirmation_check: conf.clone(),
            }
        } else {
            NextStep::CoreNotConfirmed
        };
        InitialChecks {
            records: vec![
                record(
                    initial.clone(),
                    CheckKind::Initial,
                    labeled,
                    CheckResult::Unsat,
                ),
                record(conf, CheckKind::Confirmation, core_names, confirmation),
            ],
            initial_check: initial,
            initial_result: CheckResult::Unsat,
            baseline_cost: Some(10),
            initial_core: Some(core(core_names)),
            confirmation_result: Some(confirmation),
            divergence: None,
            next,
        }
    }

    /// What happens to one Initial_Core Label in a hand-built pass.
    #[derive(Clone, Copy)]
    enum Spec {
        Done(CheckResult),
        Stop,
        NotStarted,
        Disabled,
    }

    /// A Shrinking_Pass over `labels` in this order, with records built the
    /// way the pass builds them.
    fn shrink(labels: &[(&str, Spec)]) -> ShrinkOutcome {
        let mut working: LabelSet = labels.iter().map(|(n, _)| lab(n)).collect();
        let mut records = Vec::new();
        let mut outcomes = Vec::new();
        let mut final_core_check = check_ids::confirmation(&ob());
        for (index, (name, spec)) in labels.iter().enumerate() {
            let enabled: Vec<String> = working
                .iter()
                .filter(|l| **l != lab(name))
                .map(|l| l.as_str()["L_".len()..].to_string())
                .collect();
            let enabled: Vec<&str> = enabled.iter().map(String::as_str).collect();
            let check = check_ids::shrink(&ob(), index);
            let shrink = match spec {
                Spec::Done(result) => {
                    records.push(record(check.clone(), CheckKind::Shrink, &enabled, *result));
                    if result.is_unsat() {
                        working.remove(&lab(name));
                        final_core_check = check.clone();
                    }
                    LabelShrink::Completed {
                        result: *result,
                        check,
                    }
                }
                Spec::Stop => {
                    records.push(record(
                        check.clone(),
                        CheckKind::Shrink,
                        &enabled,
                        CheckResult::Stopped,
                    ));
                    LabelShrink::Stopped { check }
                }
                Spec::NotStarted => LabelShrink::NotStarted,
                Spec::Disabled => LabelShrink::ShrinkingDisabled,
            };
            outcomes.push(LabelOutcome {
                label: lab(name),
                element: el(name),
                shrink,
            });
        }
        let names: Vec<String> = working
            .iter()
            .map(|l| l.as_str()["L_".len()..].to_string())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        ShrinkOutcome {
            records,
            labels: outcomes,
            final_core: core(&names),
            final_core_check,
        }
    }

    fn run(
        h: &HypothesisMap,
        checks: ObligationChecks<'_>,
    ) -> Result<Vec<ObligationStatusEntry>, StatusError> {
        assign_obligation_statuses(&StatusInput {
            obligation: &ob(),
            hypotheses: h,
            checks,
        })
    }

    fn ran<'a>(i: &'a InitialChecks, s: Option<&'a ShrinkOutcome>) -> ObligationChecks<'a> {
        ObligationChecks::Ran {
            initial: i,
            shrink: s,
        }
    }

    /// The (element, status, supporting check) triples, by element.
    fn triples(
        entries: &[ObligationStatusEntry],
    ) -> Vec<(String, ObligationStatus, Option<String>)> {
        entries
            .iter()
            .map(|e| {
                (
                    e.element.as_str().to_string(),
                    e.status,
                    e.supporting_check.as_ref().map(|c| c.as_str().to_string()),
                )
            })
            .collect()
    }

    fn a(reason: StatusReason) -> ObligationStatus {
        assumed(reason)
    }

    fn conf_id() -> Option<String> {
        Some(check_ids::confirmation(&ob()).as_str().to_string())
    }

    fn shrink_id(i: usize) -> Option<String> {
        Some(check_ids::shrink(&ob(), i).as_str().to_string())
    }

    #[test]
    fn a_unsupported_owner_wins_over_everything() {
        // Unlabelable and unattributed hypotheses do not change it (10.4).
        let h = hyps(&["x", "y"], &["u"], 2);
        let got = run(&h, ObligationChecks::Unsupported).unwrap();
        let un = a(StatusReason::UnsupportedFeature);
        assert_eq!(
            triples(&got),
            vec![
                ("u".into(), un, None),
                ("x".into(), un, None),
                ("y".into(), un, None)
            ]
        );
    }

    #[test]
    fn b_unlabelable_wins_over_check_results() {
        let h = hyps(&["x", "y"], &["u"], 0);
        let i = initial(&["x", "y"], &["y"], CheckResult::Unsat);
        let s = shrink(&[("y", Spec::Done(CheckResult::Unsat))]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        assert_eq!(got[0].element, el("u"));
        assert_eq!(got[0].status, a(StatusReason::Unlabelable));
        assert_eq!(got[0].supporting_check, None);

        // Also under divergence, where (c) would otherwise apply.
        let d = divergence(&["x"]);
        let got = run(&hyps(&["x"], &["u"], 0), ran(&d, None)).unwrap();
        assert_eq!(got[0].status, a(StatusReason::Unlabelable));
    }

    #[test]
    fn b_unlabelable_with_a_label_too() {
        // Not well formed, but 10.4 covers it: one status, unlabelable, even
        // though the Label's Shrink_Check returned unsat.
        let mut h = hyps(&["x"], &[], 0);
        h.unlabelable.insert(el("x"), "construct".into());
        let i = initial(&["x"], &["x"], CheckResult::Unsat);
        let s = shrink(&[("x", Spec::Done(CheckResult::Unsat))]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        assert_eq!(
            triples(&got),
            vec![("x".into(), a(StatusReason::Unlabelable), None)]
        );
    }

    #[test]
    fn c_divergence_points_at_the_initial_check() {
        let h = hyps(&["x", "y"], &[], 1);
        let d = divergence(&["x", "y"]);
        let got = run(&h, ran(&d, None)).unwrap();
        let init = Some(check_ids::initial(&ob()).as_str().to_string());
        let dv = a(StatusReason::InstrumentationDivergence);
        assert_eq!(
            triples(&got),
            vec![("x".into(), dv, init.clone()), ("y".into(), dv, init)]
        );
    }

    #[test]
    fn d_core_not_confirmed_points_at_the_confirmation_check() {
        let h = hyps(&["x", "y"], &[], 0);
        for result in [
            CheckResult::Sat,
            CheckResult::Unknown,
            CheckResult::ResourceLimitExceeded,
            CheckResult::SolverError,
        ] {
            let i = initial(&["x", "y"], &["x"], result);
            let got = run(&h, ran(&i, None)).unwrap();
            // Even y, outside the Initial_Core: (d) precedes (e).
            let nc = a(StatusReason::CoreNotConfirmed);
            assert_eq!(
                triples(&got),
                vec![("x".into(), nc, conf_id()), ("y".into(), nc, conf_id())]
            );
        }
    }

    #[test]
    fn e_outside_the_core_is_unused_backed_by_the_confirmation_check() {
        let h = hyps(&["x", "y", "z"], &[], 0);
        let i = initial(&["x", "y", "z"], &["y"], CheckResult::Unsat);
        let s = shrink(&[("y", Spec::Done(CheckResult::Sat))]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        assert_eq!(
            triples(&got),
            vec![
                ("x".into(), ObligationStatus::Unused, conf_id()),
                ("y".into(), ObligationStatus::Necessary, shrink_id(0)),
                ("z".into(), ObligationStatus::Unused, conf_id()),
            ]
        );
    }

    #[test]
    fn e_empty_core_makes_every_labeled_element_unused() {
        let h = hyps(&["x", "y"], &[], 0);
        let i = initial(&["x", "y"], &[], CheckResult::Unsat);
        let s = shrink(&[]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        assert!(got.iter().all(|e| e.status == ObligationStatus::Unused));
    }

    #[test]
    fn f_shrinking_disabled_after_e() {
        let h = hyps(&["x", "y"], &[], 0);
        let i = initial(&["x", "y"], &["x"], CheckResult::Unsat);
        let s = shrink(&[("x", Spec::Disabled)]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        assert_eq!(
            triples(&got),
            vec![
                ("x".into(), a(StatusReason::ShrinkingDisabled), None),
                ("y".into(), ObligationStatus::Unused, conf_id()),
            ]
        );
    }

    #[test]
    fn g_completed_shrink_checks() {
        let names = ["p", "q", "r", "s", "t"];
        let h = hyps(&names, &[], 0);
        let i = initial(&names, &names, CheckResult::Unsat);
        let s = shrink(&[
            ("p", Spec::Done(CheckResult::Unsat)),
            ("q", Spec::Done(CheckResult::Sat)),
            ("r", Spec::Done(CheckResult::Unknown)),
            ("s", Spec::Done(CheckResult::ResourceLimitExceeded)),
            ("t", Spec::Done(CheckResult::SolverError)),
        ]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        assert_eq!(
            triples(&got),
            vec![
                ("p".into(), ObligationStatus::Redundant, shrink_id(0)),
                ("q".into(), ObligationStatus::Necessary, shrink_id(1)),
                ("r".into(), a(StatusReason::Unknown), shrink_id(2)),
                (
                    "s".into(),
                    a(StatusReason::ResourceLimitExceeded),
                    shrink_id(3)
                ),
                ("t".into(), a(StatusReason::SolverError), shrink_id(4)),
            ]
        );
    }

    #[test]
    fn h_budget_cut_stopped_and_not_started() {
        let h = hyps(&["x", "y", "z"], &[], 0);
        let i = initial(&["x", "y", "z"], &["x", "y", "z"], CheckResult::Unsat);
        let s = shrink(&[
            ("x", Spec::Done(CheckResult::Unsat)),
            ("y", Spec::Stop),
            ("z", Spec::NotStarted),
        ]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        let be = a(StatusReason::BudgetExhausted);
        assert_eq!(
            triples(&got),
            vec![
                ("x".into(), ObligationStatus::Redundant, shrink_id(0)),
                ("y".into(), be, None),
                ("z".into(), be, None),
            ]
        );
    }

    #[test]
    fn unattributed_hypothesis_replaces_only_redundant_and_unused() {
        let h = hyps(&["n", "r", "u", "k"], &["w"], 1);
        let i = initial(&["n", "r", "u", "k"], &["n", "r", "k"], CheckResult::Unsat);
        let s = shrink(&[
            ("r", Spec::Done(CheckResult::Unsat)),
            ("n", Spec::Done(CheckResult::Sat)),
            ("k", Spec::Done(CheckResult::Unknown)),
        ]);
        let got = run(&h, ran(&i, Some(&s))).unwrap();
        let uh = a(StatusReason::UnattributedHypothesis);
        assert_eq!(
            triples(&got),
            vec![
                ("k".into(), a(StatusReason::Unknown), shrink_id(2)),
                ("n".into(), ObligationStatus::Necessary, shrink_id(1)),
                // The Check 10.7 would have recorded stays (10.9).
                ("r".into(), uh, shrink_id(0)),
                ("u".into(), uh, conf_id()),
                ("w".into(), a(StatusReason::Unlabelable), None),
            ]
        );
    }

    #[test]
    fn every_assumed_status_has_one_reason_and_others_none() {
        let h = hyps(&["x", "y", "z"], &["u"], 0);
        let i = initial(&["x", "y", "z"], &["x", "y"], CheckResult::Unsat);
        let s = shrink(&[("x", Spec::Done(CheckResult::Unsat)), ("y", Spec::Stop)]);
        for e in run(&h, ran(&i, Some(&s))).unwrap() {
            assert_eq!(
                e.status.reason().is_some(),
                e.status.kind() == StatusKind::AssumedNecessary
            );
            assert_eq!(
                e.status.has_supporting_check(),
                e.supporting_check.is_some()
            );
        }
    }

    /// 8.15: after an unconfirmed core, the Fallback_Pass gives every Label
    /// the status of its own Shrink_Check; nothing is Unused, since no
    /// confirmed check left the non-core Labels out. Without the pass, (d).
    #[test]
    fn a_fallback_pass_gives_every_label_its_shrink_status() {
        let h = hyps(&["x", "y", "z"], &[], 0);
        let i = initial(&["x", "y", "z"], &["x"], CheckResult::Incomplete);
        let s = shrink(&[
            ("x", Spec::Done(CheckResult::Unsat)),
            ("y", Spec::Done(CheckResult::Incomplete)),
            ("z", Spec::Stop),
        ]);
        let shrink_id = |n| Some(check_ids::shrink(&ob(), n).as_str().to_string());
        assert_eq!(
            triples(&run(&h, ran(&i, Some(&s))).unwrap()),
            vec![
                ("x".into(), ObligationStatus::Redundant, shrink_id(0)),
                ("y".into(), ObligationStatus::Necessary, shrink_id(1)),
                ("z".into(), a(StatusReason::BudgetExhausted), None),
            ]
        );
        let conf = conf_id();
        for (_, status, check) in triples(&run(&h, ran(&i, None)).unwrap()) {
            assert_eq!(status, a(StatusReason::CoreNotConfirmed));
            assert_eq!(check, conf);
        }
    }

    #[test]
    fn inconsistent_check_inputs_are_internal_errors() {
        let h = hyps(&["x"], &[], 0);
        let ok = initial(&["x"], &["x"], CheckResult::Unsat);
        let s = shrink(&[("x", Spec::Done(CheckResult::Sat))]);

        // Confirmed without a Shrinking_Pass outcome.
        let e = run(&h, ran(&ok, None)).unwrap_err();
        assert!(matches!(e, StatusError::InconsistentChecks { .. }), "{e}");

        // A Shrinking_Pass after a divergence or an unconfirmed core.
        let d = divergence(&["x"]);
        assert!(matches!(
            run(&h, ran(&d, Some(&s))),
            Err(StatusError::InconsistentChecks { .. })
        ));
        // A Fallback_Pass that did not start from every Label (8.15).
        let h2 = hyps(&["x", "y"], &[], 0);
        let nc = initial(&["x", "y"], &["x"], CheckResult::Sat);
        assert!(matches!(
            run(&h2, ran(&nc, Some(&s))),
            Err(StatusError::InconsistentChecks { .. })
        ));

        // Results that disagree with the next step.
        let mut bad = ok.clone();
        bad.next = NextStep::Divergence;
        assert!(matches!(
            run(&h, ran(&bad, Some(&s))),
            Err(StatusError::InconsistentChecks { .. })
        ));
        let mut bad = ok.clone();
        bad.confirmation_result = None;
        assert!(matches!(
            run(&h, ran(&bad, Some(&s))),
            Err(StatusError::InconsistentChecks { .. })
        ));

        // An Initial_Core Label with no outcome.
        let empty = shrink(&[]);
        assert!(matches!(
            run(&h, ran(&ok, Some(&empty))),
            Err(StatusError::LabelOutcome { .. })
        ));
    }

    #[test]
    fn guard_stopped_recorded_as_completed() {
        let h = hyps(&["x"], &[], 0);
        let i = initial(&["x"], &["x"], CheckResult::Unsat);
        let mut s = shrink(&[("x", Spec::Stop)]);
        s.labels[0].shrink = LabelShrink::Completed {
            result: CheckResult::Stopped,
            check: check_ids::shrink(&ob(), 0),
        };
        let e = run(&h, ran(&i, Some(&s))).unwrap_err();
        assert!(matches!(e, StatusError::StoppedEvidence { .. }), "{e}");
    }

    #[test]
    fn guard_unsat_backing_through_the_assignment() {
        let h = hyps(&["x", "y"], &[], 0);
        let i = initial(&["x", "y"], &["x", "y"], CheckResult::Unsat);
        let good = shrink(&[("x", Spec::Done(CheckResult::Unsat))]);
        let mut good_y = good.clone();
        good_y.labels.push(LabelOutcome {
            label: lab("y"),
            element: el("y"),
            shrink: LabelShrink::Completed {
                result: CheckResult::Sat,
                check: check_ids::shrink(&ob(), 1),
            },
        });
        good_y.records.push(record(
            check_ids::shrink(&ob(), 1),
            CheckKind::Shrink,
            &[],
            CheckResult::Sat,
        ));
        assert!(run(&h, ran(&i, Some(&good_y))).is_ok());

        // The outcome says unsat, the record says sat.
        let mut s = good_y.clone();
        s.records[0].result = CheckResult::Sat;
        let e = run(&h, ran(&i, Some(&s))).unwrap_err();
        assert!(matches!(e, StatusError::UnsatBacking { .. }), "{e}");

        // The record enabled the element's Label.
        let mut s = good_y.clone();
        s.records[0].enabled_labels.push(el("x"));
        assert!(matches!(
            run(&h, ran(&i, Some(&s))),
            Err(StatusError::UnsatBacking { .. })
        ));

        // The record is missing.
        let mut s = good_y.clone();
        s.records.remove(0);
        assert!(matches!(
            run(&h, ran(&i, Some(&s))),
            Err(StatusError::UnsatBacking { .. })
        ));

        // The record was stopped.
        let mut s = good_y.clone();
        s.records[0].result = CheckResult::Stopped;
        assert!(matches!(
            run(&h, ran(&i, Some(&s))),
            Err(StatusError::StoppedEvidence { .. })
        ));
    }

    #[test]
    fn guard_unused_needs_an_unsat_confirmation_record() {
        let h = hyps(&["x", "y"], &[], 0);
        let s = shrink(&[("x", Spec::Done(CheckResult::Sat))]);
        // The Confirmation_Check record says sat although the result field
        // says unsat.
        let mut i = initial(&["x", "y"], &["x"], CheckResult::Unsat);
        i.records[1].result = CheckResult::Sat;
        assert!(matches!(
            run(&h, ran(&i, Some(&s))),
            Err(StatusError::UnsatBacking { .. })
        ));
        // ... or enabled y.
        let mut i = initial(&["x", "y"], &["x"], CheckResult::Unsat);
        i.records[1].enabled_labels.push(el("y"));
        assert!(matches!(
            run(&h, ran(&i, Some(&s))),
            Err(StatusError::UnsatBacking { .. })
        ));
    }

    fn entry(n: &str, status: ObligationStatus, check: Option<CheckId>) -> ObligationStatusEntry {
        ObligationStatusEntry::new(el(n), ob(), status, check).unwrap()
    }

    #[test]
    fn guard_unsat_backing_direct() {
        let h = hyps(&["x"], &[], 0);
        let c = check_ids::shrink(&ob(), 0);
        let unsat = record(c.clone(), CheckKind::Shrink, &[], CheckResult::Unsat);
        let e = [entry("x", ObligationStatus::Redundant, Some(c.clone()))];
        assert!(check_status_invariants(&ob(), &h, [&unsat], &e).is_ok());

        // A record of another obligation, even with the same id.
        let other = record_of(
            &ObligationId::new("p"),
            c.clone(),
            CheckKind::Shrink,
            &[],
            CheckResult::Unsat,
        );
        let err = check_status_invariants(&ob(), &h, [&other], &e).unwrap_err();
        assert!(matches!(err, StatusError::UnsatBacking { .. }), "{err}");

        // No supporting Check: built by hand, since the constructor refuses it.
        let bare = [ObligationStatusEntry {
            element: el("x"),
            obligation: ob(),
            status: ObligationStatus::Unused,
            supporting_check: None,
        }];
        assert!(matches!(
            check_status_invariants(&ob(), &h, [&unsat], &bare),
            Err(StatusError::UnsatBacking { check: None, .. })
        ));

        // A stopped record.
        let stopped = record(c.clone(), CheckKind::Shrink, &[], CheckResult::Stopped);
        assert!(matches!(
            check_status_invariants(&ob(), &h, [&stopped], &e),
            Err(StatusError::StoppedEvidence { .. })
        ));
    }

    #[test]
    fn guard_complete_disabling() {
        let c = check_ids::shrink(&ob(), 0);
        let unsat = record(c.clone(), CheckKind::Shrink, &[], CheckResult::Unsat);
        for status in [ObligationStatus::Redundant, ObligationStatus::Unused] {
            let e = [entry("x", status, Some(c.clone()))];

            let unattributed = hyps(&["x"], &[], 1);
            let err = check_status_invariants(&ob(), &unattributed, [&unsat], &e).unwrap_err();
            assert!(
                matches!(err, StatusError::CompleteDisabling { .. }),
                "{err}"
            );

            let unlabelable = hyps(&[], &["x"], 0);
            assert!(matches!(
                check_status_invariants(&ob(), &unlabelable, [&unsat], &e),
                Err(StatusError::CompleteDisabling { .. })
            ));
        }
        // Covered statuses are not subject to it.
        let h = hyps(&[], &["x"], 1);
        let e = [entry("x", a(StatusReason::Unlabelable), None)];
        assert!(check_status_invariants(&ob(), &h, [], &e).is_ok());
    }

    #[test]
    fn guard_one_status_per_pair() {
        let h = hyps(&["x", "y"], &[], 0);
        let be = a(StatusReason::BudgetExhausted);
        let pair = |r: Result<(), StatusError>| matches!(r, Err(StatusError::PairInvariant { .. }));

        // Missing y.
        assert!(pair(check_status_invariants(
            &ob(),
            &h,
            [],
            &[entry("x", be, None)]
        )));
        // Two for x.
        assert!(pair(check_status_invariants(
            &ob(),
            &h,
            [],
            &[
                entry("x", be, None),
                entry("x", be, None),
                entry("y", be, None)
            ]
        )));
        // An element outside the query.
        assert!(pair(check_status_invariants(
            &ob(),
            &h,
            [],
            &[
                entry("x", be, None),
                entry("y", be, None),
                entry("z", be, None)
            ]
        )));
        // Another obligation.
        let foreign =
            ObligationStatusEntry::new(el("x"), ObligationId::new("p"), be, None).unwrap();
        assert!(pair(check_status_invariants(
            &ob(),
            &h,
            [],
            &[foreign, entry("y", be, None)]
        )));
        assert!(
            check_status_invariants(&ob(), &h, [], &[entry("x", be, None), entry("y", be, None)])
                .is_ok()
        );
    }

    #[test]
    fn errors_display_as_internal_errors() {
        let errors = [
            StatusError::InconsistentChecks {
                obligation: ob(),
                detail: "d",
            },
            StatusError::LabelOutcome {
                obligation: ob(),
                label: lab("x"),
                element: el("x"),
            },
            StatusError::MalformedEntry {
                obligation: ob(),
                element: el("x"),
                status: ObligationStatus::Unused,
            },
            StatusError::PairInvariant {
                obligation: ob(),
                element: el("x"),
                detail: "d",
            },
            StatusError::UnsatBacking {
                obligation: ob(),
                element: el("x"),
                check: None,
                detail: "d",
            },
            StatusError::CompleteDisabling {
                obligation: ob(),
                element: el("x"),
                detail: "d",
            },
            StatusError::StoppedEvidence {
                obligation: ob(),
                element: el("x"),
                check: check_ids::shrink(&ob(), 0),
            },
        ];
        for e in errors {
            assert!(e.to_string().starts_with("internal error"), "{e}");
        }
    }
}
