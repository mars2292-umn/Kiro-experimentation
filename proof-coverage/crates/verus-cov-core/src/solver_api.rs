//! The solver abstraction (task 5.1; design, Solver_Driver).
//!
//! The Core_Analyzer and the Vacuity_Checker run every Check through these
//! traits, so they are tested with the mock solver of the test kit and need
//! no Z3. The Z3 implementation is `verus-cov-solver` (task 21).

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{FunctionId, ObligationId};

/// A Label: the name of a fresh Boolean SMT constant that guards the
/// Hypotheses of one Source_Element in one Obligation_Query (glossary Label).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Label(String);

impl Label {
    /// # Panics
    /// If `name` is empty.
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        assert!(!name.is_empty(), "a Label name must not be empty");
        Self(name)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A set of Labels in a fixed order, so the assumptions of a Check are sent
/// in the same order in every run (Requirement 19.5).
pub type LabelSet = BTreeSet<Label>;

/// What one Check returned (design, Solver_Driver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutcome {
    pub result: CheckResult,
    /// The Unsat_Core: present exactly when the result is unsat and the Check
    /// asked for a core (the Initial_Check, Requirement 7.1). A subset of the
    /// enabled Labels.
    pub core: Option<LabelSet>,
    /// The `rlimit-count` difference across the check command, in Z3
    /// resource units (Requirement 19.4). A Check that hit its limit has
    /// consumed exactly the limit.
    pub resources_consumed: u64,
    /// Wall-clock duration; recorded only as a Timing_Field.
    pub duration: Duration,
}

impl CheckOutcome {
    /// Whether the outcome is consistent with the Check that produced it:
    /// a core only for an unsat result where one was requested, and only of
    /// enabled Labels.
    pub fn is_consistent(&self, core_requested: bool, enabled: &LabelSet) -> bool {
        match &self.core {
            None => !(core_requested && self.result.is_unsat()),
            Some(core) => core_requested && self.result.is_unsat() && core.is_subset(enabled),
        }
    }
}

/// A cooperative stop for an in-flight Check (Requirement 9.2): the session
/// returns [`CheckResult::Stopped`] within the stop latency of
/// `defaults::TIME_BUDGET_STOP_LATENCY` once the handle is used. Cloning
/// shares the handle; it is `Send` and `Sync`, so a timer thread can hold it.
#[derive(Clone)]
pub struct InterruptHandle {
    flag: Arc<AtomicBool>,
    action: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl InterruptHandle {
    /// A handle that only sets a flag, which the session polls.
    pub fn new() -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            action: None,
        }
    }

    /// A handle that also runs `action` (for example, stopping the solver
    /// process) when interrupted.
    pub fn with_action(action: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            flag: Arc::new(AtomicBool::new(false)),
            action: Some(Arc::new(action)),
        }
    }

    /// Request the stop. Idempotent: the action runs on the first call only.
    pub fn interrupt(&self) {
        if !self.flag.swap(true, Ordering::SeqCst)
            && let Some(action) = &self.action
        {
            action();
        }
    }

    pub fn is_interrupted(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

impl Default for InterruptHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for InterruptHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InterruptHandle")
            .field("interrupted", &self.is_interrupted())
            .field("has_action", &self.action.is_some())
            .finish()
    }
}

/// One solver session over one query: an Obligation_Query with its Labels,
/// or the query of a Precondition_Check (which has no Labels).
///
/// Every Check runs in a fresh solver context (`(reset)` and the query sent
/// again, Spike 3) with the given seed (Requirement 19.1). A Resource_Limit
/// of `None` means no limit; a computed limit is never 0, which Z3 reads as
/// unlimited (Spike 2).
pub trait SolverSession {
    /// The Initial_Check: every Label enabled, Unsat_Core requested
    /// (Requirements 7.1, 7.3).
    fn initial_check(&mut self, rlimit: Option<u64>, seed: u32) -> CheckOutcome;

    /// A Check with exactly `enabled` enabled and every other Label disabled,
    /// no core requested: the Confirmation_Check, each Shrink_Check, and the
    /// Precondition_Check with an empty set (Requirements 7.4, 8.3, 14.2).
    fn check_with_labels(
        &mut self,
        enabled: &LabelSet,
        rlimit: Option<u64>,
        seed: u32,
    ) -> CheckOutcome;

    /// A handle that stops the Check in flight, or the next one.
    fn interrupt_handle(&self) -> InterruptHandle;

    /// Whether the Initial_Check of this query was unsat only as a plain
    /// Check (Requirement 7.11), so that its Initial_Core is every Label
    /// because Z3 named none. The Shrinking_Pass then removes the Labels in
    /// groups (Requirement 8.16), as most of them are not needed.
    fn core_is_every_label(&self) -> bool {
        false
    }
}

/// Which query a session is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QueryRef<'a> {
    /// The Obligation_Query of a Proof_Obligation.
    Obligation(&'a ObligationId),
    /// The query of the Precondition_Check of a function (Requirement 14.1).
    Precondition(&'a FunctionId),
    /// The Obligation_Query of a Proof_Obligation with the Labels of the
    /// External_Elements declared too, not enabled (Requirement 27).
    ExternalUse(&'a ObligationId),
}

/// Why a query or a session could not be produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    /// The query cannot be built, for example a Precondition_Check query for
    /// a function whose main body query is missing (Requirement 14.6).
    Unavailable { reason: String },
    /// The solver could not be started or failed before any Check.
    SolverStart { reason: String },
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QueryError::Unavailable { reason } => write!(f, "query not available: {reason}"),
            QueryError::SolverStart { reason } => write!(f, "solver did not start: {reason}"),
        }
    }
}

impl std::error::Error for QueryError {}

/// A labeled query as SMT-LIB text, which the Z3 provider sends before each
/// Check (design, Verus_Driver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmtQuery {
    /// Declarations and assertions: Prelude, guarded Hypotheses, the negated
    /// goal, with every other goal label of the Verus query disabled
    /// (Spike 4). No `check-sat` command.
    pub script: String,
    /// Every Label the script declares.
    pub labels: LabelSet,
}

/// Opens one solver session per query (design, Core_Analyzer).
pub trait SolverProvider {
    fn open(&mut self, query: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError>;

    /// A provider for another worker of the run, whose sessions give the
    /// same results as this one's, or `None` when this provider cannot be
    /// shared: the Core_Analyzer then checks on one worker.
    fn fork(&self) -> Option<Box<dyn SolverProvider + Send + '_>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn labels(names: &[&str]) -> LabelSet {
        names.iter().map(|n| Label::new(*n)).collect()
    }

    #[test]
    fn outcome_consistency() {
        let enabled = labels(&["a", "b"]);
        let out = |result, core: Option<&[&str]>| CheckOutcome {
            result,
            core: core.map(labels),
            resources_consumed: 1,
            duration: Duration::ZERO,
        };
        assert!(out(CheckResult::Unsat, Some(&["a"])).is_consistent(true, &enabled));
        assert!(!out(CheckResult::Unsat, Some(&["c"])).is_consistent(true, &enabled));
        assert!(!out(CheckResult::Unsat, None).is_consistent(true, &enabled));
        assert!(out(CheckResult::Unsat, None).is_consistent(false, &enabled));
        assert!(!out(CheckResult::Unsat, Some(&["a"])).is_consistent(false, &enabled));
        assert!(!out(CheckResult::Sat, Some(&[])).is_consistent(true, &enabled));
        assert!(out(CheckResult::Stopped, None).is_consistent(true, &enabled));
    }

    #[test]
    fn interrupt_runs_its_action_once_and_is_shared_by_clones() {
        let runs = Arc::new(AtomicUsize::new(0));
        let r = Arc::clone(&runs);
        let h = InterruptHandle::with_action(move || {
            r.fetch_add(1, Ordering::SeqCst);
        });
        let clone = h.clone();
        assert!(!h.is_interrupted());
        clone.interrupt();
        clone.interrupt();
        assert!(h.is_interrupted());
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        let t = std::thread::spawn(move || h.interrupt());
        t.join().unwrap();
        assert_eq!(runs.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn labels_order_by_name() {
        let set = labels(&["b", "a", "c", "a"]);
        let names: Vec<&str> = set.iter().map(Label::as_str).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    #[should_panic(expected = "must not be empty")]
    fn empty_label_panics() {
        Label::new("");
    }
}
