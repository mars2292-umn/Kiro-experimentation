//! The Core_Analyzer (task 12.1; Requirements 7.1, 8.1, 11.1, 11.7, 11.9,
//! 19.1, 19.5; design, Core_Analyzer and Core Algorithms).
//!
//! [`CoreAnalyzer::analyze`] turns the Proof_Obligations of a verified run
//! into an [`Analysis`]:
//!
//! 1. Identify and classify the obligations (`obligations.rs`; Requirement
//!    6) and order them by the D-3 rule: one after another, in ascending
//!    identifier order.
//! 2. Record one Unsupported_Feature Diagnostic per construct of
//!    Requirement 11.7. Every obligation of such a function runs no Check;
//!    its elements get Assumed_Necessary with unsupported_feature, and when
//!    its Hypotheses cannot be determined it counts as having an
//!    Unattributed_Hypothesis (11.9).
//! 3. For every other obligation, open one solver session and run the
//!    Initial_Check and Confirmation_Check (`checks.rs`), then, when both
//!    returned unsat, the Shrinking_Pass (`shrink.rs`) under the run's one
//!    Time_Budget, or with shrinking disabled; then assign its
//!    Obligation_Statuses (`obligation_status.rs`). The analysis continues
//!    with the next obligation whatever the Checks returned (7.9). When the
//!    Confirmation_Check was not unsat and shrinking is enabled, the
//!    obligation waits for a second round, after every other obligation,
//!    in which its Fallback_Pass shrinks from every Label of its query
//!    (8.15).
//! 4. Assign the Element_Statuses of the run (`element_status.rs`).
//! 5. Run the Vacuity_Checker: the body-independence check over every
//!    postcondition (`vacuity/body_independence.rs`) and the
//!    Precondition_Checks (`vacuity/precondition.rs`), which run whatever the
//!    Time_Budget and change no status.
//!
//! Every Check gets the same Solver_Seed (19.1). Collections are ordered by
//! identifier or by the run's fixed order, so equal inputs give equal
//! results (19.5).
//!
//! # Errors
//!
//! A violated invariant of any stage, and driver output that cannot be
//! consistent (two different goals with one identifier, two elements with
//! one Label in a query), is an [`AnalyzerError`], which the CLI reports as
//! an Internal_Error (Requirement 1.10). Check results never are.
//!
//! # Decisions where the requirements are silent
//!
//! - An obligation not subject to 11.7 whose Hypotheses or session cannot be
//!   obtained (`QueryError`) is recorded as an Initial_Check with result
//!   solver_error, resources 0, under the Initial_Check limit: the solver
//!   could not answer. That is an Instrumentation_Divergence (7.6), so its
//!   elements can only be Assumed_Necessary (10.2 (c)); when its Hypotheses
//!   are the part that could not be obtained, Requirement 11.9 counts it as
//!   having an Unattributed_Hypothesis, so its category can only be too.
//!   One Unsupported_Feature Diagnostic gives the reason.
//! - The Diagnostics of Requirement 5.6 come from the Hypothesis map of each
//!   query, as the Labeler words them, for obligations subject to 11.7 too.
//! - The constructs of a function the Verus_Arguments exclude get no
//!   Diagnostic: Verus checks no goal of that function.
//! - Every postcondition goes to the body-independence check, those subject
//!   to 11.7 included: their Final_Core is undefined, which Requirement 15.6
//!   reports.
//! - The Time_Budget counts as exhausted only when the Shrinking_Pass is
//!   enabled.

use crate::budget::TimeBudget;
use crate::check_ids;
use crate::checks::{CheckSettings, Core, InitialChecks, NextStep, run_initial_and_confirmation};
use crate::driver_api::{
    HypothesisMap, QueryAccess, RawObligation, UnsupportedConstruct, VerifiedRun,
};
use crate::element_status::{ElementStatusError, ElementStatusInput, assign_element_statuses};
use crate::external::{ExternalInput, external_element_statuses, run_external_pass};
use crate::obligation_status::{
    ObligationChecks, StatusError, StatusInput, assign_obligation_statuses,
};
use crate::obligations::{IdentifiedObligation, ObligationError, SelectSpan, identify_obligations};
use crate::replace::{ReplaceInput, run_replacement_pass};
use crate::shrink::{ShrinkError, ShrinkInput, ShrinkOutcome, Shrinking, run_shrinking_pass};
use crate::solver_api::{Label, QueryError, QueryRef, SolverProvider};
use crate::vacuity::body_independence::{
    BodyIndependenceError, BodyIndependenceInput, Postcondition, check_body_independence,
};
use crate::vacuity::precondition::{PreconditionInput, run_precondition_checks};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use verus_cov_model::analysis::AnalysisResult;
use verus_cov_model::check::{CheckKind, CheckOutcomeData, CheckRecord, CheckResult};
use verus_cov_model::defaults::{self, OBLIGATION_ORDER, ObligationOrder, initial_check_limit};
use verus_cov_model::diagnostic::{Diagnostic, DiagnosticKind};
use verus_cov_model::external::ExternalUses;
use verus_cov_model::ids::{CheckId, ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::{InstrumentationDivergence, ObligationCategory, ProofObligation};
use verus_cov_model::replace::ReplacementFile;
use verus_cov_model::report::{PreconditionResult, VacuityWarning};
use verus_cov_model::source::{ExclusionSet, SourceModel, TrustMap};
use verus_cov_model::span::SourceSpan;

/// The settings of the analysis (Requirements 1.3, 9.6, 19.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalyzerSettings {
    /// The Solver_Seed, passed to every Check.
    pub seed: u32,
    /// Finite and greater than 0 (Requirement 1.11).
    pub cost_multiplier: f64,
    pub shrinking_enabled: bool,
    /// The number of obligations checked at once. More than 1 takes effect
    /// only when the provider forks ([`SolverProvider::fork`]).
    pub jobs: usize,
    /// Whether the Replacement_Pass runs (Requirement 28). It needs
    /// `shrinking_enabled`.
    pub replaceable: bool,
}

impl Default for AnalyzerSettings {
    /// The Default_Settings.
    fn default() -> Self {
        Self {
            seed: defaults::SOLVER_SEED,
            cost_multiplier: defaults::COST_MULTIPLIER,
            shrinking_enabled: defaults::SHRINKING_ENABLED,
            jobs: 1,
            replaceable: false,
        }
    }
}

/// Span selection, which lives in the report crate (Requirement 17): the
/// caller passes its results in.
#[derive(Clone, Copy)]
pub struct SpanAccess<'a> {
    /// The span selection for driver candidates (goals, constructs).
    pub select: SelectSpan<'a>,
    /// The selected Source_Span of a Source_Element (null when unmapped).
    pub element: &'a (dyn Fn(&ElementId) -> Option<SourceSpan> + Sync),
    /// The selected Source_Span of a function (null when unmapped).
    pub function: &'a (dyn Fn(&FunctionId) -> Option<SourceSpan> + Sync),
}

impl fmt::Debug for SpanAccess<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SpanAccess")
    }
}

/// Everything the analysis reads.
#[derive(Clone, Copy)]
pub struct AnalyzerInput<'a> {
    pub source: &'a SourceModel,
    pub trust: &'a TrustMap,
    /// The functions the Verus_Arguments exclude (Requirement 6.1).
    pub exclusions: &'a ExclusionSet,
    /// The goals the Verus_Driver found.
    pub obligations: &'a [RawObligation],
    pub query_access: &'a (dyn QueryAccess + Sync),
    /// The largest Normal_Verus_Run resource limit of each function's queries
    /// (Requirement 14.2).
    pub function_rlimits: &'a BTreeMap<FunctionId, u64>,
    /// Requires clauses inherited from trait declarations outside the
    /// Target_Crate (Requirements 14.1, 15.7).
    pub outside_trait_requires: &'a BTreeMap<FunctionId, usize>,
    /// The constructs of Requirement 11.7.
    pub unsupported_constructs: &'a [UnsupportedConstruct],
    pub spans: SpanAccess<'a>,
}

impl<'a> AnalyzerInput<'a> {
    /// The input of a verified run.
    pub fn of_run(
        run: &'a VerifiedRun,
        trust: &'a TrustMap,
        exclusions: &'a ExclusionSet,
        spans: SpanAccess<'a>,
    ) -> Self {
        Self {
            source: &run.source_model,
            trust,
            exclusions,
            obligations: &run.obligations,
            query_access: run.query_access.as_ref(),
            function_rlimits: &run.function_rlimits,
            outside_trait_requires: &run.outside_trait_requires,
            unsupported_constructs: &run.unsupported_constructs,
            spans,
        }
    }
}

impl fmt::Debug for AnalyzerInput<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AnalyzerInput")
            .field("obligations", &self.obligations)
            .field("unsupported_constructs", &self.unsupported_constructs)
            .finish_non_exhaustive()
    }
}

/// What the analysis of a verified run produces: the report writer's
/// `VerifiedInput`, owned.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Obligations in the D-3 order; the Check_Records of the Initial,
    /// Confirmation and Shrink_Checks in the order they ran;
    /// Obligation_Statuses by obligation, then element; Element_Statuses by
    /// element, then category; Diagnostics of identification, labeling,
    /// Requirement 11.7, the Precondition_Checks and the body-independence
    /// check, sorted.
    pub result: AnalysisResult,
    /// The body_independent_postcondition warnings by obligation, then the
    /// unsatisfiable_preconditions warnings by function.
    pub vacuity_warnings: Vec<VacuityWarning>,
    /// One per function Requirement 14.1 selects, by function.
    pub preconditions: Vec<PreconditionResult>,
    /// The Precondition_Checks' Check_Records, by identifier.
    pub precondition_checks: Vec<CheckRecord>,
    /// The uses of the Tracked_Crates' ensures clauses (Requirement 27);
    /// `None` when no crate is tracked.
    pub external: Option<ExternalUses>,
    /// The results of the Replacement_Pass (Requirement 28); `None` when
    /// it is not enabled.
    pub replacement: Option<ReplacementFile>,
}

/// A violated invariant or inconsistent driver output: an internal error
/// (Requirement 1.10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalyzerError {
    Obligations(ObligationError),
    Shrink(ShrinkError),
    Status(StatusError),
    ElementStatus(ElementStatusError),
    BodyIndependence(BodyIndependenceError),
    /// Two elements share a Label in the query of an obligation.
    DuplicateLabel {
        obligation: ObligationId,
    },
    /// A whole-run invariant (one Initial_Check per eligible obligation,
    /// none for the others, distinct Check identifiers).
    Invariant {
        detail: String,
    },
}

impl fmt::Display for AnalyzerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnalyzerError::Obligations(e) => write!(f, "internal error: {e}"),
            AnalyzerError::Shrink(e) => e.fmt(f),
            AnalyzerError::Status(e) => e.fmt(f),
            AnalyzerError::ElementStatus(e) => e.fmt(f),
            AnalyzerError::BodyIndependence(e) => e.fmt(f),
            AnalyzerError::DuplicateLabel { obligation } => write!(
                f,
                "internal error: two Source_Elements share a Label in the query of {}",
                obligation.as_str()
            ),
            AnalyzerError::Invariant { detail } => write!(f, "internal error: {detail}"),
        }
    }
}

impl std::error::Error for AnalyzerError {}

impl From<ObligationError> for AnalyzerError {
    fn from(e: ObligationError) -> Self {
        AnalyzerError::Obligations(e)
    }
}
impl From<ShrinkError> for AnalyzerError {
    fn from(e: ShrinkError) -> Self {
        AnalyzerError::Shrink(e)
    }
}
impl From<StatusError> for AnalyzerError {
    fn from(e: StatusError) -> Self {
        AnalyzerError::Status(e)
    }
}
impl From<ElementStatusError> for AnalyzerError {
    fn from(e: ElementStatusError) -> Self {
        AnalyzerError::ElementStatus(e)
    }
}
impl From<BodyIndependenceError> for AnalyzerError {
    fn from(e: BodyIndependenceError) -> Self {
        AnalyzerError::BodyIndependence(e)
    }
}

/// The Core_Analyzer of one run.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CoreAnalyzer {
    pub settings: AnalyzerSettings,
}

/// One obligation after its Checks.
struct Analyzed {
    obligation: ProofObligation,
    /// `None` when the Hypotheses could not be determined.
    hypotheses: Option<HypothesisMap>,
    /// The Check behind a defined Final_Core.
    final_core_check: Option<CheckId>,
    unsupported: bool,
}

impl CoreAnalyzer {
    pub fn new(settings: AnalyzerSettings) -> Self {
        Self { settings }
    }

    /// Analyze a verified run (module documentation). `solver` opens one
    /// session per Obligation_Query and per Precondition_Check query;
    /// `budget` is the run's Time_Budget, shared by every Shrinking_Pass.
    pub fn analyze(
        &self,
        input: &AnalyzerInput<'_>,
        solver: &mut dyn SolverProvider,
        budget: &TimeBudget,
    ) -> Result<Analysis, AnalyzerError> {
        let mut result = AnalysisResult::default();

        // 1. Identification, in the D-3 order.
        let identified =
            identify_obligations(input.obligations, input.exclusions, input.spans.select)?;
        result.diagnostics.extend(identified.diagnostics);
        let mut obligations = identified.obligations;
        match OBLIGATION_ORDER {
            ObligationOrder::SequentialAscendingId => {
                obligations.sort_by(|a, b| a.obligation.id.cmp(&b.obligation.id));
            }
        }

        // 2. Requirement 11.7.
        let mut unsupported_functions = BTreeSet::new();
        for c in input.unsupported_constructs {
            if input.exclusions.contains(&c.function) {
                continue;
            }
            unsupported_functions.insert(c.function.clone());
            result.diagnostics.push(construct_diagnostic(input, c));
        }

        // 3. Each obligation.
        let settings = CheckSettings {
            seed: self.settings.seed,
            cost_multiplier: self.settings.cost_multiplier,
        };
        let mut analyzed = Vec::with_capacity(obligations.len());
        let mut undetermined = BTreeSet::new();
        // Each obligation's additions are merged in the D-3 order, so the
        // result does not depend on how many workers ran them (Spike 3: a
        // Check is a function of its query, Labels, limit and seed only).
        let done = self.each_obligation(
            input,
            obligations,
            &unsupported_functions,
            solver,
            budget,
            &settings,
        );
        for d in done {
            let (a, part) = d?;
            merge(&mut result, part);
            // 11.9: Hypotheses that could not be determined.
            if a.hypotheses.is_none() {
                undetermined.insert(a.obligation.id.clone());
            }
            analyzed.push(a);
        }
        result.obligations = analyzed.iter().map(|a| a.obligation.clone()).collect();

        // 3b. The External_Pass (Requirement 27), a third round.
        let external = self.external_pass(input, &analyzed, solver, budget, &settings);

        // 3c. The Replacement_Pass (Requirement 28), after those.
        let replacement = self.replacement_pass(&analyzed, &result, solver, budget, &settings);

        // 4. Element_Statuses.
        result.element_statuses = assign_element_statuses(&ElementStatusInput {
            elements: &input.trust.elements,
            obligations: &result.obligations,
            obligation_statuses: &result.obligation_statuses,
            unsupported_functions: &unsupported_functions,
            undetermined_hypotheses: &undetermined,
        })?;
        result.time_budget_exhausted = self.settings.shrinking_enabled && budget.is_exhausted();

        // 5. The Vacuity_Checker.
        let empty = HypothesisMap::default();
        let postconditions: Vec<Postcondition<'_>> = analyzed
            .iter()
            .map(|a| Postcondition {
                obligation: &a.obligation,
                hypotheses: a.hypotheses.as_ref().unwrap_or(&empty),
                final_core_check: a.final_core_check.as_ref(),
            })
            .collect();
        let body = check_body_independence(
            &BodyIndependenceInput {
                source: input.source,
                element_span: input.spans.element,
            },
            &postconditions,
        )?;
        let pre = run_precondition_checks(
            &PreconditionInput {
                source: input.source,
                trust: input.trust,
                exclusions: input.exclusions,
                outside_trait_requires: input.outside_trait_requires,
                function_rlimits: input.function_rlimits,
                element_span: input.spans.element,
                function_span: input.spans.function,
                seed: self.settings.seed,
            },
            solver,
        );
        result.diagnostics.extend(body.diagnostics);
        result.diagnostics.extend(pre.diagnostics);
        result.diagnostics.sort();
        result.diagnostics.dedup();

        check_run(&analyzed, &result, &pre.check_records)?;

        let mut vacuity_warnings = body.warnings;
        vacuity_warnings.extend(pre.warnings);
        Ok(Analysis {
            result,
            vacuity_warnings,
            preconditions: pre.results,
            precondition_checks: pre.check_records,
            external,
            replacement,
        })
    }

    /// Analyze every obligation: on `jobs` workers, each with a provider
    /// forked from `solver`, when `jobs` is more than 1 and `solver` forks;
    /// otherwise one after another on `solver`. Each obligation's result
    /// comes with what it adds to the run, in the order of `obligations`.
    ///
    /// The Fallback_Passes (Requirement 8.15) run in a second round, after
    /// every other obligation's Checks: they start from every Label of their
    /// query, and so must not take the Time_Budget from the obligations
    /// whose cores were confirmed.
    fn each_obligation(
        &self,
        input: &AnalyzerInput<'_>,
        obligations: Vec<IdentifiedObligation>,
        unsupported_functions: &BTreeSet<FunctionId>,
        solver: &mut dyn SolverProvider,
        budget: &TimeBudget,
        settings: &CheckSettings,
    ) -> Vec<Result<(Analyzed, AnalysisResult), AnalyzerError>> {
        let one = |ob: IdentifiedObligation, solver: &mut dyn SolverProvider| {
            let mut part = AnalysisResult::default();
            let unsupported = ob
                .obligation
                .owning_function
                .as_ref()
                .is_some_and(|f| unsupported_functions.contains(f));
            if unsupported {
                return self
                    .unsupported(input, ob, &mut part)
                    .map(|a| Step::Done(a, part));
            }
            self.checked(input, ob, solver, budget, settings, &mut part)
                .map(|c| match c {
                    Checked::Done(a) => Step::Done(a, part),
                    Checked::Fallback(d) => Step::Fallback(Box::new(Deferred { part, ..*d })),
                })
        };
        let first = self.run_all(obligations, solver, &one);

        let mut done = Vec::with_capacity(first.len());
        let (mut at, mut deferred) = (Vec::new(), Vec::new());
        for (i, step) in first.into_iter().enumerate() {
            match step {
                Ok(Step::Done(a, part)) => done.push(Some(Ok((a, part)))),
                Ok(Step::Fallback(d)) => {
                    done.push(None);
                    at.push(i);
                    deferred.push(*d);
                }
                Err(e) => done.push(Some(Err(e))),
            }
        }
        let fallback = |d: Deferred, solver: &mut dyn SolverProvider| {
            self.fallback(input, d, solver, budget, settings)
        };
        for (i, r) in at
            .into_iter()
            .zip(self.run_all(deferred, solver, &fallback))
        {
            done[i] = Some(r);
        }
        done.into_iter()
            .map(|r| r.expect("every obligation finished"))
            .collect()
    }

    /// The External_Pass of every obligation whose query holds a Hypothesis
    /// of an External_Element (Requirement 27), after every other Check of
    /// the obligations, and the External_Elements' statuses.
    fn external_pass(
        &self,
        input: &AnalyzerInput<'_>,
        analyzed: &[Analyzed],
        solver: &mut dyn SolverProvider,
        budget: &TimeBudget,
        settings: &CheckSettings,
    ) -> Option<ExternalUses> {
        let (tracked_crates, mut elements) = input.query_access.external_elements()?;
        elements.sort();
        let items: Vec<(&Analyzed, BTreeMap<Label, ElementId>)> = analyzed
            .iter()
            .filter_map(|a| {
                let x = input.query_access.externals(&a.obligation.id);
                (!x.is_empty()).then_some((a, x))
            })
            .collect();
        let shrinking_enabled = self.settings.shrinking_enabled;
        let one = |(a, externals): (&Analyzed, BTreeMap<Label, ElementId>),
                   solver: &mut dyn SolverProvider| {
            run_external_pass(
                solver,
                &ExternalInput {
                    obligation: &a.obligation,
                    hypotheses: a.hypotheses.as_ref(),
                    unsupported: a.unsupported,
                    externals: &externals,
                    settings,
                    shrinking_enabled,
                },
                budget,
            )
        };
        let mut uses = ExternalUses {
            tracked_crates,
            ..ExternalUses::default()
        };
        for out in self.run_all(items, solver, &one) {
            uses.check_records.extend(out.records);
            uses.obligation_statuses.extend(out.statuses);
        }
        // An obligation with a Hypothesis nobody owns may use any of them.
        let unattributed: BTreeSet<ObligationCategory> = analyzed
            .iter()
            .filter(|a| a.hypotheses.is_none() || a.obligation.unattributed_hypotheses > 0)
            .map(|a| a.obligation.category)
            .collect();
        let obligations: Vec<ProofObligation> =
            analyzed.iter().map(|a| a.obligation.clone()).collect();
        uses.element_statuses = external_element_statuses(
            &elements,
            &obligations,
            &uses.obligation_statuses,
            &unattributed,
        );
        uses.elements = elements;
        // The file lists the uses: an External_Element in a query whose
        // proof does without it is most of the pairs, and is left out.
        uses.obligation_statuses
            .retain(|s| s.status != verus_cov_model::status::ObligationStatus::Unused);
        Some(uses)
    }

    /// The Replacement_Pass of every obligation with a Necessary
    /// Source_Element (Requirement 28), after every other Check.
    fn replacement_pass(
        &self,
        analyzed: &[Analyzed],
        result: &AnalysisResult,
        solver: &mut dyn SolverProvider,
        budget: &TimeBudget,
        settings: &CheckSettings,
    ) -> Option<ReplacementFile> {
        if !(self.settings.replaceable && self.settings.shrinking_enabled) {
            return None;
        }
        let mut necessary: BTreeMap<&ObligationId, Vec<(&ElementId, Option<&CheckId>)>> =
            BTreeMap::new();
        for s in &result.obligation_statuses {
            if s.status == verus_cov_model::status::ObligationStatus::Necessary {
                necessary
                    .entry(&s.obligation)
                    .or_default()
                    .push((&s.element, s.supporting_check.as_ref()));
            }
        }
        type Item<'a> = (
            &'a Analyzed,
            &'a HypothesisMap,
            Vec<(&'a ElementId, Option<&'a CheckId>)>,
        );
        let items: Vec<Item<'_>> = analyzed
            .iter()
            .filter_map(|a| {
                let h = a.hypotheses.as_ref()?;
                // Only what has a Label of its own in the query.
                let mut n: Vec<_> = necessary
                    .remove(&a.obligation.id)?
                    .into_iter()
                    .filter(|(e, _)| h.labels.contains_key(*e))
                    .collect();
                n.sort();
                (!n.is_empty()).then_some((a, h, n))
            })
            .collect();
        let one = |(a, hypotheses, necessary): Item<'_>, solver: &mut dyn SolverProvider| {
            run_replacement_pass(
                solver,
                &ReplaceInput {
                    obligation: &a.obligation,
                    hypotheses,
                    necessary: &necessary,
                    settings,
                },
                budget,
            )
        };
        let mut file = ReplacementFile::default();
        for out in self.run_all(items, solver, &one) {
            file.check_records.extend(out.records);
            file.obligation_results.extend(out.results);
        }
        let category: BTreeMap<ObligationId, ObligationCategory> = analyzed
            .iter()
            .map(|a| (a.obligation.id.clone(), a.obligation.category))
            .collect();
        file.summarize(&category);
        Some(file)
    }

    /// Run `f` on every item, on `jobs` workers when `solver` forks, else one
    /// after another; the results in the order of `items`.
    fn run_all<I: Send, T: Send>(
        &self,
        items: Vec<I>,
        solver: &mut dyn SolverProvider,
        f: &(dyn Fn(I, &mut dyn SolverProvider) -> T + Sync),
    ) -> Vec<T> {
        let jobs = self.settings.jobs.min(items.len());
        if jobs > 1 {
            let forks: Option<Vec<_>> = (0..jobs).map(|_| solver.fork()).collect();
            if let Some(forks) = forks {
                return on_workers(forks, items, f);
            }
        }
        items.into_iter().map(|item| f(item, solver)).collect()
    }

    /// The Fallback_Pass of an obligation whose Confirmation_Check was not
    /// unsat (Requirement 8.15): a Shrinking_Pass that starts from every
    /// Label of the query, backed by the Initial_Check, which returned unsat
    /// with all of them enabled.
    fn fallback(
        &self,
        input: &AnalyzerInput<'_>,
        d: Deferred,
        solver: &mut dyn SolverProvider,
        budget: &TimeBudget,
        settings: &CheckSettings,
    ) -> Result<(Analyzed, AnalysisResult), AnalyzerError> {
        let Deferred {
            obligation,
            hypotheses,
            initial,
            mut part,
        } = d;
        let id = obligation.id.clone();
        let baseline_cost = initial
            .baseline_cost
            .expect("an unsat Initial_Check has a Baseline_Cost");
        let start = Core {
            labels: hypotheses.labels.values().cloned().collect(),
            elements: hypotheses.labels.keys().cloned().collect(),
        };
        // The query opened for the Initial_Check; if it cannot be opened
        // again, the Confirmation_Check's result stands (10.2 (d)).
        let shrink = match solver.open(QueryRef::Obligation(&id)) {
            Ok(mut session) => Some(run_shrinking_pass(
                session.as_mut(),
                &ShrinkInput {
                    obligation: &id,
                    initial_core: &start,
                    baseline_cost,
                    confirmation_check: &initial.initial_check,
                    hypotheses: &hypotheses,
                    element_span: input.spans.element,
                    settings,
                    // 8.16: the Labels outside Z3's core go first, in groups
                    unconfirmed_core: initial.initial_core.as_ref().map(|c| &c.labels),
                },
                Shrinking::Enabled { budget },
            )?),
            Err(_) => None,
        };
        let a = conclude(obligation, hypotheses, &initial, shrink, &mut part)?;
        Ok((a, part))
    }

    /// An obligation subject to Requirement 11.7: no Check.
    fn unsupported(
        &self,
        input: &AnalyzerInput<'_>,
        ob: IdentifiedObligation,
        result: &mut AnalysisResult,
    ) -> Result<Analyzed, AnalyzerError> {
        let mut obligation = ob.obligation;
        let hypotheses = match input.query_access.hypotheses(&obligation.id) {
            Ok(map) => map,
            // 11.9: no statuses; counted as unattributed by the
            // Element_Status aggregation.
            Err(_) => {
                return Ok(Analyzed {
                    obligation,
                    hypotheses: None,
                    final_core_check: None,
                    unsupported: true,
                });
            }
        };
        check_labels(&obligation.id, &hypotheses)?;
        obligation.unattributed_hypotheses = hypotheses.unattributed_hypotheses;
        let statuses = assign_obligation_statuses(&StatusInput {
            obligation: &obligation.id,
            hypotheses: &hypotheses,
            checks: ObligationChecks::Unsupported,
        })?;
        result.obligation_statuses.extend(statuses);
        record_unlabelable(input, &obligation.id, &hypotheses, result);
        Ok(Analyzed {
            obligation,
            hypotheses: Some(hypotheses),
            final_core_check: None,
            unsupported: true,
        })
    }

    /// An obligation the Core_Analyzer checks.
    fn checked(
        &self,
        input: &AnalyzerInput<'_>,
        ob: IdentifiedObligation,
        solver: &mut dyn SolverProvider,
        budget: &TimeBudget,
        settings: &CheckSettings,
        result: &mut AnalysisResult,
    ) -> Result<Checked, AnalyzerError> {
        let mut obligation = ob.obligation;
        let id = obligation.id.clone();
        let (hypotheses, session, known) = match input.query_access.hypotheses(&id) {
            Ok(map) => {
                check_labels(&id, &map)?;
                let session = solver.open(QueryRef::Obligation(&id));
                (map, session, true)
            }
            Err(e) => (HypothesisMap::default(), Err(e), false),
        };
        obligation.unattributed_hypotheses = hypotheses.unattributed_hypotheses;
        record_unlabelable(input, &id, &hypotheses, result);

        let mut session = match session {
            Ok(s) => s,
            Err(e) => {
                // No answer from the solver: a solver_error Initial_Check.
                let initial = unavailable(&id, &hypotheses, ob.normal_rlimit);
                initial.apply_to(&mut obligation);
                result
                    .diagnostics
                    .push(unavailable_diagnostic(&obligation, &e));
                let statuses = assign_obligation_statuses(&StatusInput {
                    obligation: &id,
                    hypotheses: &hypotheses,
                    checks: ObligationChecks::Ran {
                        initial: &initial,
                        shrink: None,
                    },
                })?;
                result.obligation_statuses.extend(statuses);
                result.check_records.extend(initial.records);
                result.divergences.extend(initial.divergence);
                // Without its Hypotheses no element is known to be in the
                // query: 11.9 counts it as having an Unattributed_Hypothesis.
                return Ok(Checked::Done(Analyzed {
                    obligation,
                    hypotheses: known.then_some(hypotheses),
                    final_core_check: None,
                    unsupported: false,
                }));
            }
        };

        let initial = run_initial_and_confirmation(
            session.as_mut(),
            &id,
            &hypotheses,
            ob.normal_rlimit,
            settings,
        );
        initial.apply_to(&mut obligation);
        let shrink = match &initial.next {
            NextStep::Confirmed {
                initial_core,
                baseline_cost,
                confirmation_check,
            } => {
                let shrinking = if self.settings.shrinking_enabled {
                    Shrinking::Enabled { budget }
                } else {
                    Shrinking::Disabled
                };
                // 7.11: Z3 named no core, so every Label is outside "its
                // core" and is removed in groups (8.16).
                let no_core = crate::solver_api::LabelSet::new();
                let unconfirmed_core = session.core_is_every_label().then_some(&no_core);
                let outcome = run_shrinking_pass(
                    session.as_mut(),
                    &ShrinkInput {
                        obligation: &id,
                        initial_core,
                        baseline_cost: *baseline_cost,
                        confirmation_check,
                        hypotheses: &hypotheses,
                        element_span: input.spans.element,
                        settings,
                        unconfirmed_core,
                    },
                    shrinking,
                )?;
                Some(outcome)
            }
            // 8.15: the Fallback_Pass, in the second round.
            NextStep::CoreNotConfirmed if self.settings.shrinking_enabled => {
                return Ok(Checked::Fallback(Box::new(Deferred {
                    obligation,
                    hypotheses,
                    initial,
                    part: AnalysisResult::default(),
                })));
            }
            NextStep::Divergence | NextStep::CoreNotConfirmed => None,
        };
        conclude(obligation, hypotheses, &initial, shrink, result).map(Checked::Done)
    }
}

/// What [`CoreAnalyzer::checked`] leaves to do. One value per obligation,
/// moved once, so the size difference does not matter.
#[allow(clippy::large_enum_variant)]
enum Checked {
    Done(Analyzed),
    /// The Confirmation_Check was not unsat and shrinking is enabled.
    Fallback(Box<Deferred>),
}

/// One obligation's result after the first round.
#[allow(clippy::large_enum_variant)]
enum Step {
    Done(Analyzed, AnalysisResult),
    Fallback(Box<Deferred>),
}

/// An obligation waiting for its Fallback_Pass, with what it has recorded.
struct Deferred {
    obligation: ProofObligation,
    hypotheses: HypothesisMap,
    initial: InitialChecks,
    part: AnalysisResult,
}

/// Assign the Obligation_Statuses of an obligation whose Checks are done,
/// and record them, its Check_Records and its divergence in `result`.
fn conclude(
    mut obligation: ProofObligation,
    hypotheses: HypothesisMap,
    initial: &InitialChecks,
    shrink: Option<ShrinkOutcome>,
    result: &mut AnalysisResult,
) -> Result<Analyzed, AnalyzerError> {
    if let Some(s) = &shrink {
        s.apply_to(&mut obligation);
    }
    let statuses = assign_obligation_statuses(&StatusInput {
        obligation: &obligation.id,
        hypotheses: &hypotheses,
        checks: ObligationChecks::Ran {
            initial,
            shrink: shrink.as_ref(),
        },
    })?;
    result.obligation_statuses.extend(statuses);
    result.check_records.extend(initial.records.iter().cloned());
    result.divergences.extend(initial.divergence.clone());
    let final_core_check = shrink.map(|s| {
        result.check_records.extend(s.records);
        s.final_core_check
    });
    Ok(Analyzed {
        obligation,
        hypotheses: Some(hypotheses),
        final_core_check,
        unsupported: false,
    })
}

/// Distinct Labels: otherwise a Label's element is ambiguous.
fn check_labels(obligation: &ObligationId, map: &HypothesisMap) -> Result<(), AnalyzerError> {
    let distinct: BTreeSet<_> = map.labels.values().collect();
    if distinct.len() == map.labels.len() {
        Ok(())
    } else {
        Err(AnalyzerError::DuplicateLabel {
            obligation: obligation.clone(),
        })
    }
}

/// Run `one` on every item, one worker per provider in `forks`, each taking
/// the next item not yet taken; the results in the order of `items`.
fn on_workers<I: Send, T: Send>(
    forks: Vec<Box<dyn SolverProvider + Send + '_>>,
    items: Vec<I>,
    one: &(dyn Fn(I, &mut dyn SolverProvider) -> T + Sync),
) -> Vec<T> {
    let n = items.len();
    let queue: Vec<Mutex<Option<I>>> = items.into_iter().map(|o| Mutex::new(Some(o))).collect();
    let slots: Vec<Mutex<Option<T>>> = (0..n).map(|_| Mutex::new(None)).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for mut fork in forks {
            let (queue, slots, next) = (&queue, &slots, &next);
            s.spawn(move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let ob = queue[i].lock().unwrap().take().expect("taken once");
                    let r = one(ob, fork.as_mut());
                    *slots[i].lock().unwrap() = Some(r);
                }
            });
        }
    });
    slots
        .into_iter()
        .map(|m| m.into_inner().unwrap().expect("every obligation ran"))
        .collect()
}

/// Add what one obligation's analysis recorded to the run's result.
fn merge(result: &mut AnalysisResult, part: AnalysisResult) {
    let AnalysisResult {
        obligations,
        check_records,
        obligation_statuses,
        element_statuses,
        divergences,
        unlabelable,
        diagnostics,
        time_budget_exhausted: _,
    } = part;
    debug_assert!(obligations.is_empty() && element_statuses.is_empty());
    result.check_records.extend(check_records);
    result.obligation_statuses.extend(obligation_statuses);
    result.divergences.extend(divergences);
    result.unlabelable.extend(unlabelable);
    result.diagnostics.extend(diagnostics);
}

/// The unlabelable elements of a query and their Requirement 5.6
/// Diagnostics, worded as the Labeler words them.
fn record_unlabelable(
    input: &AnalyzerInput<'_>,
    obligation: &ObligationId,
    map: &HypothesisMap,
    result: &mut AnalysisResult,
) {
    if map.unlabelable.is_empty() {
        return;
    }
    result.unlabelable.insert(
        obligation.clone(),
        map.unlabelable.keys().cloned().collect(),
    );
    for (e, construct) in &map.unlabelable {
        result.diagnostics.push(
            Diagnostic::new(
                DiagnosticKind::UnsupportedFeature,
                format!(
                    "cannot guard a Hypothesis of Source_Element {} in the query of \
                     Proof_Obligation {} ({construct}); the element is unlabelable there",
                    e.as_str(),
                    obligation.as_str()
                ),
                (input.spans.element)(e),
            )
            .expect("non-empty message"),
        );
    }
}

/// The Requirement 11.7 Diagnostic of one construct.
fn construct_diagnostic(input: &AnalyzerInput<'_>, c: &UnsupportedConstruct) -> Diagnostic {
    let span = (input.spans.select)(&c.span).span;
    Diagnostic::new(
        DiagnosticKind::UnsupportedFeature,
        format!(
            "function {} contains {}, for which no per-obligation Checks can be produced; \
             its Proof_Obligations run no Check, and every Source_Element with a Hypothesis \
             in their queries is Assumed_Necessary (unsupported_feature)",
            c.function.as_str(),
            c.kind
        ),
        span,
    )
    .expect("non-empty message")
}

/// The Initial_Check of an obligation whose query or session could not be
/// obtained: solver_error, nothing consumed (module documentation).
fn unavailable(
    obligation: &ObligationId,
    map: &HypothesisMap,
    normal_rlimit: Option<u64>,
) -> InitialChecks {
    let id = check_ids::initial(obligation);
    let mut enabled: Vec<ElementId> = map.labels.keys().cloned().collect();
    enabled.sort();
    InitialChecks {
        records: vec![CheckRecord::for_obligation(
            id.clone(),
            CheckKind::Initial,
            obligation.clone(),
            CheckOutcomeData {
                enabled_labels: enabled,
                result: CheckResult::SolverError,
                resource_limit: initial_check_limit(normal_rlimit),
                resources_consumed: 0,
                duration_ms: 0,
            },
        )],
        initial_check: id.clone(),
        initial_result: CheckResult::SolverError,
        baseline_cost: None,
        initial_core: None,
        confirmation_result: None,
        divergence: Some(InstrumentationDivergence {
            obligation: obligation.clone(),
            initial_check_result: CheckResult::SolverError,
            initial_check: id,
        }),
        next: NextStep::Divergence,
    }
}

fn unavailable_diagnostic(obligation: &ProofObligation, e: &QueryError) -> Diagnostic {
    Diagnostic::new(
        DiagnosticKind::UnsupportedFeature,
        format!(
            "the solver could not check Proof_Obligation {} ({e}); its Initial_Check is \
             recorded as solver_error",
            obligation.id.as_str()
        ),
        obligation.goal_span.clone(),
    )
    .expect("non-empty message")
}

/// Whole-run invariants: one Initial_Check per obligation not subject to
/// 11.7 and none for the others (7.1), no other Check for those, and
/// distinct Check_Record identifiers (16.9).
fn check_run(
    analyzed: &[Analyzed],
    result: &AnalysisResult,
    precondition_checks: &[CheckRecord],
) -> Result<(), AnalyzerError> {
    let invariant = |detail: String| Err(AnalyzerError::Invariant { detail });
    let mut ids = BTreeSet::new();
    for r in result.check_records.iter().chain(precondition_checks) {
        if !ids.insert(&r.id) {
            return invariant(format!(
                "two Check_Records have the identifier {}",
                r.id.as_str()
            ));
        }
    }
    let mut initials: BTreeMap<&ObligationId, usize> = BTreeMap::new();
    let mut any: BTreeSet<&ObligationId> = BTreeSet::new();
    for r in &result.check_records {
        let Some(o) = r.obligation.as_ref() else {
            return invariant(format!(
                "Check_Record {} names no obligation",
                r.id.as_str()
            ));
        };
        any.insert(o);
        if r.kind == CheckKind::Initial {
            *initials.entry(o).or_insert(0) += 1;
        }
    }
    for a in analyzed {
        let id = &a.obligation.id;
        let n = initials.get(id).copied().unwrap_or(0);
        if a.unsupported {
            if any.contains(id) || a.obligation.initial_check.is_some() {
                return invariant(format!(
                    "{} is subject to Requirement 11.7 but has a Check",
                    id.as_str()
                ));
            }
        } else if n != 1 || a.obligation.initial_check.is_none() {
            return invariant(format!("{} has {n} Initial_Checks, not 1", id.as_str()));
        }
    }
    let run: BTreeSet<&ObligationId> = analyzed.iter().map(|a| &a.obligation.id).collect();
    if let Some(stray) = any.iter().find(|o| !run.contains(*o)) {
        return invariant(format!(
            "a Check_Record names {}, which is not an obligation of the run",
            stray.as_str()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::budget::{SimulatedClock, SystemClock};
    use crate::obligations::PickedSpan;
    use crate::solver_api::{
        CheckOutcome, InterruptHandle, Label, LabelSet, SmtQuery, SolverSession,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use verus_cov_model::obligation::ObligationKind;
    use verus_cov_model::report::{BodyIndependenceDetail, PreconditionSatisfiability};
    use verus_cov_model::source::{
        DeclarationForm, ElementKind, ElementTrust, FunctionClass, FunctionMode, FunctionTrust,
        SourceFunction, SourceModelElement, SpanCandidates, TrustClass,
    };
    use verus_cov_model::span::SpanMark;
    use verus_cov_model::status::{ElementStatus, ObligationStatus, StatusReason};

    // -- a scripted solver ------------------------------------------------

    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Call {
        query: String,
        initial: bool,
        enabled: LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    }

    #[derive(Debug, Clone)]
    struct Answer {
        result: CheckResult,
        core: Option<LabelSet>,
        duration: Duration,
    }

    fn answer(result: CheckResult) -> Answer {
        Answer {
            result,
            core: None,
            duration: Duration::ZERO,
        }
    }

    type Script = Rc<dyn Fn(bool, &LabelSet) -> Answer>;

    /// Unsat exactly when `needed` is enabled; the Initial_Check returns
    /// `core` (default `needed`).
    fn needs(needed: &[&str], core: Option<&[&str]>) -> Script {
        let needed = labels(needed);
        let core = core.map(labels).unwrap_or_else(|| needed.clone());
        Rc::new(move |initial, enabled| {
            if needed.is_subset(enabled) {
                Answer {
                    result: CheckResult::Unsat,
                    core: initial.then(|| core.clone()),
                    duration: Duration::ZERO,
                }
            } else {
                answer(CheckResult::Sat)
            }
        })
    }

    #[derive(Default)]
    struct Solver {
        scripts: BTreeMap<String, (LabelSet, Script)>,
        fail_open: BTreeSet<String>,
        calls: Rc<RefCell<Vec<Call>>>,
        opened: Rc<RefCell<Vec<String>>>,
        clock: Option<SimulatedClock>,
    }

    fn key(q: QueryRef<'_>) -> String {
        match q {
            QueryRef::Obligation(o) => o.as_str().to_owned(),
            QueryRef::Precondition(f) => format!("pre:{}", f.as_str()),
            QueryRef::ExternalUse(o) => format!("ext:{}", o.as_str()),
        }
    }

    impl Solver {
        fn script(&mut self, query: &str, all: &[&str], s: Script) -> &mut Self {
            self.scripts.insert(query.to_owned(), (labels(all), s));
            self
        }
        fn calls(&self) -> Vec<Call> {
            self.calls.borrow().clone()
        }
        /// The Obligation_Query sessions opened, in order.
        fn obligation_sessions(&self) -> Vec<String> {
            let opened = self.opened.borrow();
            opened
                .iter()
                .filter(|k| !k.starts_with("pre:"))
                .cloned()
                .collect()
        }
        fn calls_for(&self, q: &str) -> Vec<Call> {
            self.calls().into_iter().filter(|c| c.query == q).collect()
        }
    }

    impl SolverProvider for Solver {
        fn open(&mut self, q: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
            let k = key(q);
            self.opened.borrow_mut().push(k.clone());
            if self.fail_open.contains(&k) {
                return Err(QueryError::SolverStart {
                    reason: "no solver".into(),
                });
            }
            let (all, script) = self
                .scripts
                .get(&k)
                .cloned()
                .unwrap_or_else(|| (LabelSet::new(), Rc::new(|_, _| answer(CheckResult::Sat))));
            Ok(Box::new(Session {
                key: k,
                all,
                script,
                calls: Rc::clone(&self.calls),
                clock: self.clock.clone(),
                stop: Arc::new(AtomicBool::new(false)),
            }))
        }
    }

    struct Session {
        key: String,
        all: LabelSet,
        script: Script,
        calls: Rc<RefCell<Vec<Call>>>,
        clock: Option<SimulatedClock>,
        stop: Arc<AtomicBool>,
    }

    impl Session {
        fn run(
            &mut self,
            initial: bool,
            enabled: LabelSet,
            rlimit: Option<u64>,
            seed: u32,
        ) -> CheckOutcome {
            self.calls.borrow_mut().push(Call {
                query: self.key.clone(),
                initial,
                enabled: enabled.clone(),
                rlimit,
                seed,
            });
            let a = (self.script)(initial, &enabled);
            let stopped = |duration| CheckOutcome {
                result: CheckResult::Stopped,
                core: None,
                resources_consumed: 0,
                duration,
            };
            if self.stop.swap(false, Ordering::SeqCst) {
                return stopped(Duration::ZERO);
            }
            let duration = match &self.clock {
                Some(c) => {
                    let moved = c.advance_until(a.duration, || self.stop.load(Ordering::SeqCst));
                    if self.stop.swap(false, Ordering::SeqCst) && moved < a.duration {
                        return stopped(moved);
                    }
                    moved
                }
                None => a.duration,
            };
            CheckOutcome {
                result: a.result,
                core: a.core,
                resources_consumed: 100,
                duration,
            }
        }
    }

    impl SolverSession for Session {
        fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome {
            let all = self.all.clone();
            self.run(true, all, rlimit, seed)
        }
        fn check_with_labels(
            &mut self,
            enabled: &LabelSet,
            rlimit: Option<u64>,
            seed: u32,
        ) -> CheckOutcome {
            self.run(false, enabled.clone(), rlimit, seed)
        }
        fn interrupt_handle(&self) -> InterruptHandle {
            let stop = Arc::clone(&self.stop);
            InterruptHandle::with_action(move || stop.store(true, Ordering::SeqCst))
        }
    }

    // -- the run's data ---------------------------------------------------

    #[derive(Default)]
    struct Access(BTreeMap<ObligationId, Result<HypothesisMap, QueryError>>);

    impl QueryAccess for Access {
        fn hypotheses(&self, o: &ObligationId) -> Result<HypothesisMap, QueryError> {
            self.0
                .get(o)
                .cloned()
                .unwrap_or(Err(QueryError::Unavailable {
                    reason: "unknown".into(),
                }))
        }
        fn query(&self, _: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
            Err(QueryError::Unavailable {
                reason: "not used".into(),
            })
        }
    }

    fn labels(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(format!("L{n}"))).collect()
    }

    fn e(id: &str) -> ElementId {
        ElementId::new(id)
    }

    fn o(id: &str) -> ObligationId {
        ObligationId::new(id)
    }

    fn map(labeled: &[&str], unlabelable: &[&str], unattributed: usize) -> HypothesisMap {
        HypothesisMap {
            labels: labeled
                .iter()
                .map(|n| (e(n), Label::new(format!("L{n}"))))
                .collect(),
            unlabelable: unlabelable
                .iter()
                .map(|n| (e(n), "an opaque construct".to_owned()))
                .collect(),
            unattributed_hypotheses: unattributed,
        }
    }

    fn raw(id: &str, kind: ObligationKind, owner: &str) -> RawObligation {
        RawObligation {
            id: o(id),
            goal_note: "note".into(),
            callee: None,
            kind,
            owning_function: Some(FunctionId::new(owner)),
            goal_span: SpanCandidates::default(),
            pointer_width: None,
            normal_rlimit: Some(1_000),
        }
    }

    /// Functions `f` (requires clause `r`, statements `a` `b` `c` `d`) and
    /// `g` (statement `x`), all Verified and Checked.
    struct World {
        source: SourceModel,
        trust: TrustMap,
        exclusions: ExclusionSet,
        access: Access,
        raw: Vec<RawObligation>,
        rlimits: BTreeMap<FunctionId, u64>,
        outside: BTreeMap<FunctionId, usize>,
        constructs: Vec<UnsupportedConstruct>,
    }

    fn function(id: &str, elements: &[&str]) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: FunctionId::new(id),
            rust_path: format!("crate::{id}"),
            module_path: "crate".into(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::FnItem,
            in_verus_macro: true,
            attributes: vec![],
            has_body: true,
            body_span: None,
            span: SpanCandidates::default(),
            parent_function: None,
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: false,
            default_ensures_clauses: 0,
            elements: elements.iter().map(|n| e(n)).collect(),
            assume_sites: vec![],
            uninspected: vec![],
        }
    }

    fn world() -> World {
        let mut source = SourceModel {
            functions: vec![
                function("f", &["a", "b", "c", "d", "r"]),
                function("g", &["x"]),
            ],
            ..SourceModel::default()
        };
        for (id, owner, kind) in [
            ("a", "f", ElementKind::ExecStatement),
            ("b", "f", ElementKind::ExecStatement),
            ("c", "f", ElementKind::ExecStatement),
            ("d", "f", ElementKind::ExecStatement),
            ("r", "f", ElementKind::RequiresClause),
            ("x", "g", ElementKind::ExecStatement),
        ] {
            source.elements.push(SourceModelElement {
                id: e(id),
                kind,
                function: Some(FunctionId::new(owner)),
                span: SpanCandidates::default(),
                in_body: false,
            });
        }
        let mut trust = TrustMap::default();
        for f in ["f", "g"] {
            trust.functions.insert(
                FunctionId::new(f),
                FunctionTrust {
                    class: FunctionClass::Verified,
                    missing_ensures: None,
                    trusted_base_reasons: vec![],
                    assuming_attributes: vec![],
                },
            );
        }
        for el in &source.elements {
            trust.elements.insert(
                el.id.clone(),
                ElementTrust {
                    class: TrustClass::Checked,
                    excluded_by_arguments: false,
                },
            );
        }
        World {
            source,
            trust,
            exclusions: ExclusionSet::new(),
            access: Access::default(),
            raw: vec![],
            rlimits: BTreeMap::new(),
            outside: BTreeMap::new(),
            constructs: vec![],
        }
    }

    impl World {
        fn obligation(&mut self, r: RawObligation, m: Result<HypothesisMap, QueryError>) {
            self.access.0.insert(r.id.clone(), m);
            self.raw.push(r);
        }

        fn unsupported(&mut self, function: &str, kind: &str) {
            self.constructs.push(UnsupportedConstruct {
                function: FunctionId::new(function),
                kind: kind.into(),
                span: SpanCandidates::default(),
            });
        }

        fn analyze(
            &self,
            settings: AnalyzerSettings,
            solver: &mut Solver,
            budget: &mut TimeBudget,
        ) -> Result<Analysis, AnalyzerError> {
            let select = |c: &SpanCandidates| PickedSpan {
                span: c.span.clone(),
                mark: SpanMark::Unmapped,
                definition_span: None,
            };
            let none_e = |_: &ElementId| None;
            let none_f = |_: &FunctionId| None;
            let input = AnalyzerInput {
                source: &self.source,
                trust: &self.trust,
                exclusions: &self.exclusions,
                obligations: &self.raw,
                query_access: &self.access,
                function_rlimits: &self.rlimits,
                outside_trait_requires: &self.outside,
                unsupported_constructs: &self.constructs,
                spans: SpanAccess {
                    select: &select,
                    element: &none_e,
                    function: &none_f,
                },
            };
            CoreAnalyzer::new(settings).analyze(&input, solver, budget)
        }
    }

    fn big_budget() -> TimeBudget {
        TimeBudget::new(Duration::from_secs(3600), Arc::new(SystemClock::new()))
    }

    fn status_of(a: &Analysis, ob: &str, el: &str) -> (ObligationStatus, Option<CheckId>) {
        let s = a
            .result
            .obligation_statuses
            .iter()
            .find(|s| s.obligation == o(ob) && s.element == e(el))
            .unwrap_or_else(|| panic!("no status for ({ob}, {el})"));
        (s.status, s.supporting_check.clone())
    }

    fn element_status(a: &Analysis, el: &str, kind: ObligationKind) -> ElementStatus {
        let category = verus_cov_model::obligation::category_of(kind);
        a.result
            .element_statuses
            .iter()
            .find(|s| s.element == e(el) && s.category == category)
            .unwrap()
            .status
    }

    fn assumed(reason: StatusReason) -> ObligationStatus {
        ObligationStatus::assumed(reason).unwrap()
    }

    fn ob<'a>(a: &'a Analysis, id: &str) -> &'a ProofObligation {
        a.result.obligations.iter().find(|x| x.id == o(id)).unwrap()
    }

    // -- the tests --------------------------------------------------------

    #[test]
    fn a_normal_run_shrinks_and_assigns_every_status() {
        let mut w = world();
        // Needs a; the Initial_Core is {a, b}; c is outside it.
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b", "c"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o1", &["a", "b", "c"], needs(&["a"], Some(&["a", "b"])));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();

        let calls = solver.calls_for("o1");
        assert_eq!(calls.len(), 4, "Initial, Confirmation, two Shrink_Checks");
        assert!(calls[0].initial && calls[0].rlimit == Some(101_000));
        assert_eq!(calls[1].enabled, labels(&["a", "b"]));
        assert_eq!(calls[2].enabled, labels(&["b"]), "a processed first");
        assert_eq!(calls[3].enabled, labels(&["a"]));

        assert_eq!(status_of(&a, "o1", "a").0, ObligationStatus::Necessary);
        assert_eq!(status_of(&a, "o1", "b").0, ObligationStatus::Redundant);
        let (unused, check) = status_of(&a, "o1", "c");
        assert_eq!(unused, ObligationStatus::Unused);
        assert_eq!(check, Some(check_ids::confirmation(&o("o1"))));

        let obl = ob(&a, "o1");
        assert_eq!(obl.initial_check, Some(CheckResult::Unsat));
        assert_eq!(obl.initial_core, Some(vec![e("a"), e("b")]));
        assert_eq!(obl.final_core, Some(vec![e("a")]));
        assert_eq!(a.result.check_records.len(), 4);
        assert!(!a.result.time_budget_exhausted);

        // Element_Statuses: three per element; d occurs in no query.
        assert_eq!(a.result.element_statuses.len(), 3 * 6);
        assert_eq!(
            element_status(&a, "a", ObligationKind::Assertion),
            ElementStatus::Necessary
        );
        assert_eq!(
            element_status(&a, "b", ObligationKind::Assertion),
            ElementStatus::Redundant
        );
        assert_eq!(
            element_status(&a, "d", ObligationKind::Assertion),
            ElementStatus::Unused {
                reason: Some(StatusReason::NoHypothesisOccurrence)
            }
        );
    }

    #[test]
    fn a_divergence_runs_nothing_more_and_the_run_continues() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b"], &["c"], 0)),
        );
        w.obligation(
            raw("o2", ObligationKind::Assertion, "f"),
            Ok(map(&["a"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script(
            "o1",
            &["a", "b"],
            Rc::new(|_, _| answer(CheckResult::Unknown)),
        );
        solver.script("o2", &["a"], needs(&["a"], None));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();
        assert_eq!(solver.calls_for("o1").len(), 1);
        for el in ["a", "b"] {
            assert_eq!(
                status_of(&a, "o1", el),
                (
                    assumed(StatusReason::InstrumentationDivergence),
                    Some(check_ids::initial(&o("o1")))
                )
            );
        }
        assert_eq!(
            status_of(&a, "o1", "c").0,
            assumed(StatusReason::Unlabelable)
        );
        assert_eq!(a.result.divergences.len(), 1);
        assert_eq!(
            a.result.divergences[0].initial_check_result,
            CheckResult::Unknown
        );
        // The unlabelable element and its Requirement 5.6 Diagnostic.
        assert!(a.result.is_unlabelable(&o("o1"), &e("c")));
        assert!(
            a.result
                .diagnostics
                .iter()
                .any(|d| d.message().contains("unlabelable"))
        );
        // o2 still ran in full.
        assert_eq!(solver.calls_for("o2").len(), 3);
        assert_eq!(status_of(&a, "o2", "a").0, ObligationStatus::Necessary);
        // The divergence promotes nothing outside its own query: d has a
        // Hypothesis in neither.
        assert_eq!(
            element_status(&a, "d", ObligationKind::Assertion),
            ElementStatus::Unused {
                reason: Some(StatusReason::NoHypothesisOccurrence)
            }
        );
    }

    /// An unconfirmed core with shrinking disabled: no Shrink_Check, every
    /// element core_not_confirmed (7.5, 7.8).
    #[test]
    fn an_unconfirmed_core_without_shrinking_runs_no_shrink_check() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b"], &[], 0)),
        );
        let mut solver = Solver::default();
        // The core names only a, which alone is not enough.
        solver.script("o1", &["a", "b"], needs(&["a", "b"], Some(&["a"])));
        let settings = AnalyzerSettings {
            shrinking_enabled: false,
            ..AnalyzerSettings::default()
        };
        let a = w.analyze(settings, &mut solver, &mut big_budget()).unwrap();
        assert_eq!(solver.calls_for("o1").len(), 2);
        assert_eq!(ob(&a, "o1").final_core, None);
        for el in ["a", "b"] {
            assert_eq!(
                status_of(&a, "o1", el).0,
                assumed(StatusReason::CoreNotConfirmed)
            );
        }
    }

    /// An unconfirmed core runs the Fallback_Pass from every Label of the
    /// query (8.15), after every other obligation's Checks.
    #[test]
    fn an_unconfirmed_core_shrinks_from_every_label_last() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b", "c"], &[], 0)),
        );
        w.obligation(
            raw("o2", ObligationKind::Assertion, "f"),
            Ok(map(&["a"], &[], 0)),
        );
        let mut solver = Solver::default();
        // o1 needs a and c, but its core names only a, which alone is not
        // enough.
        solver.script("o1", &["a", "b", "c"], needs(&["a", "c"], Some(&["a"])));
        solver.script("o2", &["a"], needs(&["a"], Some(&["a"])));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();
        // Initial, Confirmation, then the Fallback_Pass: b and c, outside
        // Z3's core, before a (8.16); the first round's o2 Checks before
        // them.
        let calls = solver.calls();
        let queries: Vec<&str> = calls
            .iter()
            .map(|c| c.query.as_str())
            .filter(|q| !q.starts_with("pre:"))
            .collect();
        assert_eq!(queries, ["o1", "o1", "o2", "o2", "o2", "o1", "o1", "o1"]);
        let shrinks: Vec<LabelSet> = solver.calls_for("o1")[2..]
            .iter()
            .map(|c| c.enabled.clone())
            .collect();
        assert_eq!(
            shrinks,
            [labels(&["a", "c"]), labels(&["a"]), labels(&["c"])]
        );
        assert_eq!(status_of(&a, "o1", "a").0, ObligationStatus::Necessary);
        assert_eq!(status_of(&a, "o1", "b").0, ObligationStatus::Redundant);
        assert_eq!(status_of(&a, "o1", "c").0, ObligationStatus::Necessary);
        assert_eq!(ob(&a, "o1").final_core, Some(vec![e("a"), e("c")]));
        assert_eq!(
            ob(&a, "o1").initial_core,
            Some(vec![e("a")]),
            "the Initial_Core is still Z3's"
        );
    }

    #[test]
    fn an_unsupported_function_runs_no_check_and_the_rest_continues() {
        let mut w = world();
        w.unsupported("g", "an opaque block");
        w.unsupported("g", "another opaque block");
        w.obligation(
            raw("o1", ObligationKind::Postcondition, "g"),
            Ok(map(&["x", "a"], &["b"], 0)),
        );
        w.obligation(
            raw("o2", ObligationKind::Assertion, "f"),
            Ok(map(&["a"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o2", &["a"], needs(&["a"], None));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();
        assert_eq!(solver.obligation_sessions(), ["o2"], "no session for o1");
        for el in ["x", "a", "b"] {
            assert_eq!(
                status_of(&a, "o1", el),
                (assumed(StatusReason::UnsupportedFeature), None)
            );
        }
        let constructs = a
            .result
            .diagnostics
            .iter()
            .filter(|d| d.message().contains("no per-obligation Checks"))
            .count();
        assert_eq!(constructs, 2, "one Diagnostic per construct");
        assert_eq!(ob(&a, "o1").initial_check, None);
        // 15.6 for the unsupported postcondition: its Final_Core is undefined.
        assert!(a.result.diagnostics.iter().any(|d| d.kind()
            == DiagnosticKind::BodyIndependenceCheckNotPossible
            && d.message().contains("o1")));
        assert_eq!(status_of(&a, "o2", "a").0, ObligationStatus::Necessary);
        // 11.11: the Spec category holds an unsupported obligation.
        assert_eq!(
            element_status(&a, "d", ObligationKind::Postcondition),
            ElementStatus::Assumed {
                reason: StatusReason::UnsupportedFeature
            }
        );
    }

    #[test]
    fn undetermined_hypotheses_count_as_unattributed() {
        let mut w = world();
        w.unsupported("g", "an opaque block");
        w.obligation(
            raw("o1", ObligationKind::Assertion, "g"),
            Err(QueryError::Unavailable {
                reason: "no query".into(),
            }),
        );
        // b is Redundant in o2; 11.9 makes it Assumed unattributed_hypothesis.
        w.obligation(
            raw("o2", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o2", &["a", "b"], needs(&["a"], Some(&["a", "b"])));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();
        assert!(
            a.result
                .obligation_statuses
                .iter()
                .all(|s| s.obligation != o("o1"))
        );
        assert_eq!(status_of(&a, "o2", "b").0, ObligationStatus::Redundant);
        assert_eq!(
            element_status(&a, "b", ObligationKind::Assertion),
            ElementStatus::Assumed {
                reason: StatusReason::UnattributedHypothesis
            }
        );
    }

    #[test]
    fn a_zero_time_budget_still_runs_initial_and_confirmation() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o1", &["a", "b"], needs(&["a"], Some(&["a", "b"])));
        let mut budget = TimeBudget::new(Duration::ZERO, Arc::new(SimulatedClock::new()));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut budget)
            .unwrap();
        assert_eq!(solver.calls_for("o1").len(), 2);
        for el in ["a", "b"] {
            assert_eq!(
                status_of(&a, "o1", el).0,
                assumed(StatusReason::BudgetExhausted)
            );
        }
        assert_eq!(ob(&a, "o1").final_core, Some(vec![e("a"), e("b")]));
        assert!(a.result.time_budget_exhausted);
        assert_eq!(a.result.budget_exhausted_status_count(), 2);
    }

    #[test]
    fn the_replacement_pass_tells_needed_from_replaceable() {
        use verus_cov_model::replace::Replacement;
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b", "c"], &[], 0)),
        );
        // Two proofs: a with b, or a with c.
        let either: Script = Rc::new(|initial, enabled: &LabelSet| {
            let has = |n: &str| labels(&[n]).is_subset(enabled);
            if has("a") && (has("b") || has("c")) {
                Answer {
                    result: CheckResult::Unsat,
                    core: initial.then(|| labels(&["a", "b", "c"])),
                    duration: Duration::ZERO,
                }
            } else {
                answer(CheckResult::Sat)
            }
        });
        let run = |replaceable: bool| {
            let mut solver = Solver::default();
            solver.script("o1", &["a", "b", "c"], either.clone());
            let settings = AnalyzerSettings {
                replaceable,
                ..AnalyzerSettings::default()
            };
            w.analyze(settings, &mut solver, &mut big_budget()).unwrap()
        };
        let off = run(false);
        assert!(off.replacement.is_none());
        let on = run(true);
        // The statuses are those of a run without the pass.
        assert_eq!(on.result, off.result);
        assert_eq!(status_of(&on, "o1", "a").0, ObligationStatus::Necessary);
        assert_eq!(status_of(&on, "o1", "b").0, ObligationStatus::Redundant);
        assert_eq!(status_of(&on, "o1", "c").0, ObligationStatus::Necessary);
        let file = on.replacement.expect("the pass ran");
        let results: Vec<(&str, Replacement)> = file
            .obligation_results
            .iter()
            .map(|r| (r.element.as_str(), r.result))
            .collect();
        assert_eq!(
            results,
            [("a", Replacement::Needed), ("c", Replacement::Replaceable)]
        );
        assert_eq!(file.check_records.len(), 2);
        assert_eq!(file.element_results.len(), 2);
        let counts = file.per_category.values().next().expect("a category");
        assert_eq!(
            (counts.needed, counts.replaceable, counts.undecided),
            (1, 1, 0)
        );
    }

    #[test]
    fn shrinking_disabled_runs_no_shrink_check() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o1", &["a", "b"], needs(&["a"], Some(&["a"])));
        let settings = AnalyzerSettings {
            shrinking_enabled: false,
            ..AnalyzerSettings::default()
        };
        let mut budget = TimeBudget::new(Duration::ZERO, Arc::new(SimulatedClock::new()));
        let a = w.analyze(settings, &mut solver, &mut budget).unwrap();
        assert_eq!(solver.calls_for("o1").len(), 2);
        assert_eq!(
            status_of(&a, "o1", "a").0,
            assumed(StatusReason::ShrinkingDisabled)
        );
        assert_eq!(status_of(&a, "o1", "b").0, ObligationStatus::Unused);
        assert!(!a.result.time_budget_exhausted);
    }

    #[test]
    fn the_budget_stops_a_shrink_check_mid_run_and_later_obligations_still_run() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "b", "c", "d"], &[], 0)),
        );
        w.obligation(
            raw("o2", ObligationKind::Assertion, "f"),
            Ok(map(&["a"], &[], 0)),
        );
        let clock = SimulatedClock::new();
        let mut solver = Solver {
            clock: Some(clock.clone()),
            ..Solver::default()
        };
        // Each Shrink_Check takes 4 s; the budget is 10 s.
        let slow: Script = Rc::new(|initial, enabled: &LabelSet| {
            let mut a = needs(&[], Some(&["a", "b", "c", "d"]))(initial, enabled);
            if !initial && enabled.len() < 4 {
                a.duration = Duration::from_secs(4);
            }
            a
        });
        solver.script("o1", &["a", "b", "c", "d"], slow);
        solver.script("o2", &["a"], needs(&["a"], None));
        let mut budget = TimeBudget::new(Duration::from_secs(10), Arc::new(clock));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut budget)
            .unwrap();
        assert_eq!(status_of(&a, "o1", "a").0, ObligationStatus::Redundant);
        assert_eq!(status_of(&a, "o1", "b").0, ObligationStatus::Redundant);
        assert_eq!(
            status_of(&a, "o1", "c").0,
            assumed(StatusReason::BudgetExhausted)
        );
        assert_eq!(
            status_of(&a, "o1", "d").0,
            assumed(StatusReason::BudgetExhausted)
        );
        let stopped: Vec<&CheckRecord> = a
            .result
            .check_records
            .iter()
            .filter(|r| r.result == CheckResult::Stopped)
            .collect();
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0].id, check_ids::shrink(&o("o1"), 2));
        assert!(a.result.time_budget_exhausted);
        // o2's Initial and Confirmation_Checks run; its Shrink_Check does not.
        assert_eq!(solver.calls_for("o2").len(), 2);
        assert_eq!(
            status_of(&a, "o2", "a").0,
            assumed(StatusReason::BudgetExhausted)
        );
    }

    #[test]
    fn invariant_violations_are_internal_errors() {
        let mut w = world();
        let mut dup = map(&["a", "b"], &[], 0);
        dup.labels.insert(e("b"), Label::new("La"));
        w.obligation(raw("o1", ObligationKind::Assertion, "f"), Ok(dup));
        let e1 = w
            .analyze(
                AnalyzerSettings::default(),
                &mut Solver::default(),
                &mut big_budget(),
            )
            .unwrap_err();
        assert!(matches!(e1, AnalyzerError::DuplicateLabel { .. }));
        assert!(e1.to_string().starts_with("internal error"));

        // A Label on an element the run does not know.
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a", "zz"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o1", &["a", "zz"], needs(&["a"], None));
        let e2 = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap_err();
        assert!(matches!(e2, AnalyzerError::ElementStatus(_)), "{e2}");
        assert!(e2.to_string().starts_with("internal error"));

        // Two different goals with one identifier.
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&[], &[], 0)),
        );
        w.raw.push(raw("o1", ObligationKind::Bounds, "f"));
        let e3 = w
            .analyze(
                AnalyzerSettings::default(),
                &mut Solver::default(),
                &mut big_budget(),
            )
            .unwrap_err();
        assert!(matches!(e3, AnalyzerError::Obligations(_)));
        assert!(e3.to_string().starts_with("internal error"));
    }

    #[test]
    fn every_check_gets_the_seed_and_obligations_run_in_id_order() {
        let mut w = world();
        for id in ["o3", "o1", "o2"] {
            w.obligation(
                raw(id, ObligationKind::Assertion, "f"),
                Ok(map(&["a", "b"], &[], 0)),
            );
        }
        // f has a requires clause, so it gets a Precondition_Check.
        w.rlimits.insert(FunctionId::new("f"), 5_000);
        let mut solver = Solver::default();
        for id in ["o1", "o2", "o3"] {
            solver.script(id, &["a", "b"], needs(&["a"], Some(&["a", "b"])));
        }
        let settings = AnalyzerSettings {
            seed: 77,
            ..AnalyzerSettings::default()
        };
        let a = w.analyze(settings, &mut solver, &mut big_budget()).unwrap();
        let calls = solver.calls();
        assert!(calls.iter().any(|c| c.query == "pre:f"));
        assert!(calls.iter().all(|c| c.seed == 77), "{calls:?}");
        assert_eq!(*solver.opened.borrow(), ["o1", "o2", "o3", "pre:f"]);
        let ids: Vec<&str> = a.result.obligations.iter().map(|x| x.id.as_str()).collect();
        assert_eq!(ids, ["o1", "o2", "o3"]);
        // The Precondition_Check's limit is the function's largest limit.
        let pre = calls.iter().find(|c| c.query == "pre:f").unwrap();
        assert_eq!(pre.rlimit, Some(5_000));
        assert_eq!(a.precondition_checks.len(), 1);
        assert_eq!(a.preconditions.len(), 1);
        assert_eq!(
            a.preconditions[0].satisfiability(),
            PreconditionSatisfiability::Satisfiable
        );
    }

    #[test]
    fn precondition_results_change_no_status() {
        let run = |pre: CheckResult| {
            let mut w = world();
            w.obligation(
                raw("o1", ObligationKind::Assertion, "f"),
                Ok(map(&["a", "b"], &[], 0)),
            );
            let mut solver = Solver::default();
            solver.script("o1", &["a", "b"], needs(&["a"], Some(&["a", "b"])));
            solver.script("pre:f", &[], Rc::new(move |_, _| answer(pre)));
            w.analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
                .unwrap()
        };
        let sat = run(CheckResult::Sat);
        let unsat = run(CheckResult::Unsat);
        assert_eq!(
            sat.result.obligation_statuses,
            unsat.result.obligation_statuses
        );
        assert_eq!(sat.result.element_statuses, unsat.result.element_statuses);
        assert!(sat.vacuity_warnings.is_empty());
        assert!(matches!(
            unsat.vacuity_warnings.as_slice(),
            [VacuityWarning::UnsatisfiablePreconditions { .. }]
        ));
    }

    #[test]
    fn a_session_that_cannot_open_is_a_solver_error_initial_check() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Assertion, "f"),
            Ok(map(&["a"], &[], 0)),
        );
        w.obligation(
            raw("o2", ObligationKind::Assertion, "f"),
            Err(QueryError::Unavailable {
                reason: "missing".into(),
            }),
        );
        let mut solver = Solver::default();
        solver.fail_open.insert("o1".into());
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();
        for id in ["o1", "o2"] {
            assert_eq!(ob(&a, id).initial_check, Some(CheckResult::SolverError));
        }
        assert_eq!(
            status_of(&a, "o1", "a").0,
            assumed(StatusReason::InstrumentationDivergence)
        );
        assert_eq!(a.result.divergences.len(), 2);
        assert_eq!(a.result.check_records.len(), 2);
        assert_eq!(a.result.check_records[0].resource_limit, Some(101_000));
        let notes = a
            .result
            .diagnostics
            .iter()
            .filter(|d| d.message().contains("could not check"))
            .count();
        assert_eq!(notes, 2);
        assert_eq!(
            solver.obligation_sessions(),
            ["o1"],
            "o2 has no query to open"
        );
        // o2's Hypotheses are unknown (11.9): no element of the category is
        // Redundant or Unused.
        assert_eq!(
            element_status(&a, "d", ObligationKind::Assertion),
            ElementStatus::Assumed {
                reason: StatusReason::UnattributedHypothesis
            }
        );
    }

    #[test]
    fn a_postcondition_proved_by_its_requires_clause_is_warned_about() {
        let mut w = world();
        w.obligation(
            raw("o1", ObligationKind::Postcondition, "f"),
            Ok(map(&["a", "r"], &[], 0)),
        );
        let mut solver = Solver::default();
        solver.script("o1", &["a", "r"], needs(&["r"], Some(&["a", "r"])));
        let a = w
            .analyze(AnalyzerSettings::default(), &mut solver, &mut big_budget())
            .unwrap();
        assert_eq!(ob(&a, "o1").final_core, Some(vec![e("r")]));
        let body: Vec<&VacuityWarning> = a
            .vacuity_warnings
            .iter()
            .filter(|v| matches!(v, VacuityWarning::BodyIndependentPostcondition { .. }))
            .collect();
        match body.as_slice() {
            [VacuityWarning::BodyIndependentPostcondition { detail, check, .. }] => {
                assert_eq!(*detail, BodyIndependenceDetail::RequiresOnly);
                assert_eq!(*check, check_ids::shrink(&o("o1"), 0));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn excluded_functions_are_dropped_with_their_constructs() {
        let mut w = world();
        w.exclusions.insert(FunctionId::new("g"));
        w.unsupported("g", "an opaque block");
        w.obligation(
            raw("o1", ObligationKind::Assertion, "g"),
            Ok(map(&["x"], &[], 0)),
        );
        let a = w
            .analyze(
                AnalyzerSettings::default(),
                &mut Solver::default(),
                &mut big_budget(),
            )
            .unwrap();
        assert!(a.result.obligations.is_empty());
        assert!(
            a.result.diagnostics.is_empty(),
            "{:?}",
            a.result.diagnostics
        );
    }
}
