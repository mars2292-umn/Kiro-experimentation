//! The Verus_Driver abstraction (task 5.1; design, Verus_Driver).
//!
//! The driver runs Verus and yields the verification result and, for a crate
//! that verifies, the Proof_Obligations with access to their labeled queries.
//! The primary (patched Verus) and fallback (SMT-text capture) drivers both
//! implement [`VerusDriver`] (task 22); the test kit has a scripted mock
//! (task 5.2).

use crate::solver_api::{Label, QueryError, QueryRef, SmtQuery};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;
use verus_cov_model::external::ExternalElement;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::ObligationKind;
use verus_cov_model::report::RecordedArgument;
use verus_cov_model::source::{SourceModel, SpanCandidates};

/// The versions found before Verus runs (Requirements 20.1, 20.5, 20.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolverVersions {
    pub verus_version: String,
    pub verus_commit: String,
    pub z3_version: String,
    /// The Z3 executable Verus will use, found in Verus's order (Spike 7).
    pub z3_path: PathBuf,
    /// SHA-256 of that executable, lower-case hex (Requirement 19.3).
    pub z3_sha256: String,
}

/// Why the versions could not be found (Requirement 20.6). Whether a found
/// version is supported is checked against `pinned.rs` by the preflight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreflightError {
    VerusVersionUnknown {
        reason: String,
    },
    Z3VersionUnknown {
        reason: String,
    },
    /// Verus could not be started at all (Requirement 1.12).
    CannotStartVerus {
        os_error: String,
    },
}

impl fmt::Display for PreflightError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PreflightError::VerusVersionUnknown { reason } => {
                write!(f, "could not determine the Verus version: {reason}")
            }
            PreflightError::Z3VersionUnknown { reason } => {
                write!(f, "could not determine the Z3 version: {reason}")
            }
            PreflightError::CannotStartVerus { os_error } => {
                write!(f, "could not start Verus: {os_error}")
            }
        }
    }
}

impl std::error::Error for PreflightError {}

/// One goal Verus checked, before analysis (Requirements 2.3, 6.1, 6.2, 7.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawObligation {
    pub id: ObligationId,
    /// The goal's error note, unchanged; the classifier's input.
    pub goal_note: String,
    /// The callee of a callee-precondition goal, for the index rule (D-6).
    pub callee: Option<String>,
    /// The kind from the pinned classifier table; `Unclassified` when the
    /// note matches no row (the Core_Analyzer then records Requirement 6.5's
    /// Diagnostic).
    pub kind: ObligationKind,
    /// Null when unknown (Requirement 17.6).
    pub owning_function: Option<FunctionId>,
    /// Candidates for the Goal_Element's Source_Span (Requirement 17).
    pub goal_span: SpanCandidates,
    /// 32 or 64 for a goal checked once per pointer width (Requirement 6.1).
    pub pointer_width: Option<u8>,
    /// The `rlimit` Verus set for the goal's query in the Normal_Verus_Run;
    /// `None` when it ran without one (Requirement 7.2).
    pub normal_rlimit: Option<u64>,
}

/// A goal Verus reported as not verified, before span selection
/// (Requirement 2.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFailedObligation {
    /// Candidates for the Goal_Element's span; for a whole-query failure,
    /// the function whose query failed.
    pub span: SpanCandidates,
    /// Verus's error text, unchanged.
    pub message: String,
    /// The position, from 0, in Verus's report.
    pub verus_order: u32,
}

/// How the Hypotheses of one Obligation_Query are attributed and labeled
/// (Requirements 5.2, 5.6, 5.7).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HypothesisMap {
    /// Each labeled Source_Element and its Label; Labels are distinct
    /// within the query (Requirement 5.2).
    pub labels: BTreeMap<ElementId, Label>,
    /// Source_Elements with a Hypothesis the Labeler could not guard, with
    /// the construct kind for the Requirement 5.6 Diagnostic.
    pub unlabelable: BTreeMap<ElementId, String>,
    /// The number of Unattributed_Hypotheses (Requirement 5.7).
    pub unattributed_hypotheses: usize,
}

impl HypothesisMap {
    /// The element of a Label, if the Label belongs to this query.
    pub fn element_of(&self, label: &Label) -> Option<&ElementId> {
        self.labels
            .iter()
            .find_map(|(e, l)| (l == label).then_some(e))
    }

    /// Whether the map is well formed: Labels distinct, and no element both
    /// labeled and unlabelable.
    pub fn is_well_formed(&self) -> bool {
        let distinct: BTreeSet<&Label> = self.labels.values().collect();
        distinct.len() == self.labels.len()
            && self
                .unlabelable
                .keys()
                .all(|e| !self.labels.contains_key(e))
    }
}

/// Access to the labeled queries of a verified run.
pub trait QueryAccess {
    /// The attribution of the Hypotheses of an Obligation_Query.
    fn hypotheses(&self, obligation: &ObligationId) -> Result<HypothesisMap, QueryError>;

    /// The SMT text of a query: an Obligation_Query with its Labels, or a
    /// Precondition_Check query without Labels.
    fn query(&self, query: QueryRef<'_>) -> Result<SmtQuery, QueryError>;

    /// The Tracked_Crates and every External_Element of the run
    /// (Requirement 27); `None` when no crate is tracked.
    fn external_elements(&self) -> Option<(Vec<String>, Vec<ExternalElement>)> {
        None
    }

    /// The External_Elements with a Hypothesis in the query of `obligation`,
    /// by Label. In the Obligation_Query these Labels are enabled; the
    /// [`QueryRef::ExternalUse`] query declares them.
    fn externals(&self, _obligation: &ObligationId) -> BTreeMap<Label, ElementId> {
        BTreeMap::new()
    }
}

/// What Verus produced for a crate that verifies.
pub struct VerifiedRun {
    pub source_model: SourceModel,
    pub obligations: Vec<RawObligation>,
    /// For each function, the largest resource limit of the
    /// Normal_Verus_Run's queries of that function; absent when they ran
    /// without one (Requirement 14.2).
    pub function_rlimits: BTreeMap<FunctionId, u64>,
    /// For each function implementing a trait method declared outside the
    /// Target_Crate, the number of requires clauses it inherits from that
    /// declaration; absent when none (Requirements 14.1, 15.7). They are not
    /// Source_Elements.
    pub outside_trait_requires: BTreeMap<FunctionId, usize>,
    /// The constructs for which no per-obligation Checks can be produced
    /// (Requirement 11.7); every Proof_Obligation of their functions gets
    /// Assumed_Necessary with unsupported_feature. Both drivers leave it
    /// empty: in the pinned Verus every goal sent to Z3 can be checked per
    /// obligation, and goals proven without Z3 are not Proof_Obligations
    /// (DECISIONS.md, 2026-12-04).
    pub unsupported_constructs: Vec<UnsupportedConstruct>,
    /// The goals Verus failed with the coverage Labels in place, in a run
    /// whose verdict came from a second run without them that verified the
    /// crate (Requirement 2.9); empty otherwise. They are reported, and
    /// each is a Proof_Obligation like any other: an Initial_Check that does
    /// not return unsat makes it an Instrumentation_Divergence (7.6).
    pub label_only_failures: Vec<RawFailedObligation>,
    pub query_access: Box<dyn QueryAccess + Send + Sync>,
}

/// A Verus construct in a function for which the Core_Analyzer cannot
/// produce per-obligation Checks (Requirement 11.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedConstruct {
    pub function: FunctionId,
    /// The construct kind, for the Unsupported_Feature Diagnostic.
    pub kind: String,
    /// Candidates for the construct's Source_Span (Requirement 17).
    pub span: SpanCandidates,
}

impl fmt::Debug for VerifiedRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifiedRun")
            .field("source_model", &self.source_model)
            .field("obligations", &self.obligations)
            .field("function_rlimits", &self.function_rlimits)
            .field("outside_trait_requires", &self.outside_trait_requires)
            .field("unsupported_constructs", &self.unsupported_constructs)
            .field("label_only_failures", &self.label_only_failures)
            .finish_non_exhaustive()
    }
}

/// The result of running Verus (design, Verus_Driver; Spike 4's result
/// classification).
#[derive(Debug)]
pub enum VerusResult {
    Verified(VerifiedRun),
    /// The design's enum carries only the failures; the source model is
    /// added because a verification_failed report includes the syntax-only
    /// data (Requirement 16.6).
    VerificationFailed {
        failed: Vec<RawFailedObligation>,
        source_model: SourceModel,
    },
    /// Verus rejected its arguments or failed otherwise; its error output,
    /// untruncated and byte for byte, UTF-8 or not (Requirement 1.5). A
    /// driver's own message, when it adds one, is UTF-8 text.
    VerusError {
        stderr: Vec<u8>,
    },
    /// Verus could not be started (Requirement 1.12).
    CannotStartVerus {
        os_error: String,
    },
}

/// Settings the driver needs for one Verus invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverConfig {
    /// Passed to Verus as `VERUS_Z3_PATH` (Spike 7).
    pub z3_path: PathBuf,
}

/// Runs Verus. One implementation per integration approach.
pub trait VerusDriver {
    /// Find the Verus and Z3 versions before Verus runs.
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError>;

    /// The arguments this driver adds to `verus_args`, as the report records
    /// them, with temporary paths written as
    /// `report::TEMPORARY_PATH_PLACEHOLDER` (checkpoint 3).
    fn added_arguments(&self, verus_args: &[OsString]) -> Vec<RecordedArgument>;

    /// Run Verus with the user's arguments plus the added ones.
    fn run(&self, verus_args: &[OsString], cfg: &DriverConfig) -> VerusResult;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hypothesis_map_well_formedness_and_lookup() {
        let e = |s: &str| ElementId::new(s);
        let mut m = HypothesisMap {
            labels: [(e("e1"), Label::new("L1")), (e("e2"), Label::new("L2"))]
                .into_iter()
                .collect(),
            unlabelable: [(e("e3"), "quantifier trigger".to_owned())]
                .into_iter()
                .collect(),
            unattributed_hypotheses: 0,
        };
        assert!(m.is_well_formed());
        assert_eq!(m.element_of(&Label::new("L2")), Some(&e("e2")));
        assert_eq!(m.element_of(&Label::new("L9")), None);
        m.labels.insert(e("e4"), Label::new("L1"));
        assert!(!m.is_well_formed(), "duplicate Label");
        m.labels.remove(&e("e4"));
        m.unlabelable.insert(e("e1"), "x".into());
        assert!(!m.is_well_formed(), "labeled and unlabelable");
    }

    #[test]
    fn preflight_errors_name_the_version() {
        let v = PreflightError::VerusVersionUnknown {
            reason: "no output".into(),
        };
        assert!(v.to_string().contains("Verus version"));
        let z = PreflightError::Z3VersionUnknown {
            reason: "no output".into(),
        };
        assert!(z.to_string().contains("Z3 version"));
    }
}
