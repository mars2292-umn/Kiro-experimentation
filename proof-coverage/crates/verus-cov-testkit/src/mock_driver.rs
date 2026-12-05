//! A scripted Verus driver for the pipeline's tests (task 5.2; design,
//! Testing Strategy).
//!
//! [`MockVerusDriver`] implements [`VerusDriver`] without running Verus. Its
//! versions, the arguments it adds and the [`VerusResult`] of each run are
//! scripted, and every call is recorded. A verified run carries a
//! [`MockQueryAccess`], which serves scripted Hypothesis maps and SMT queries
//! and records every request; clones share the record, so a test keeps one
//! clone and boxes the other into the result.
//!
//! ```
//! use std::ffi::OsString;
//! use std::path::PathBuf;
//! use verus_cov_core::driver_api::{DriverConfig, HypothesisMap, VerusDriver, VerusResult};
//! use verus_cov_core::solver_api::{QueryRef, SmtQuery};
//! use verus_cov_model::ids::ObligationId;
//! use verus_cov_testkit::mock_driver::{verified, MockQueryAccess, MockVerusDriver};
//! use verus_cov_testkit::mock_solver::{labels, QueryKey};
//!
//! let o1 = ObligationId::new("o1");
//! let access = MockQueryAccess::new()
//!     .hypotheses(o1.clone(), HypothesisMap::default())
//!     .query(
//!         QueryKey::Obligation(o1.clone()),
//!         SmtQuery { script: "(declare-const a Bool)".into(), labels: labels(["a"]) },
//!     );
//! let seen = access.clone();
//! let mut driver = MockVerusDriver::new();
//! driver.adds(["--no-auto-recommends-check"]).result(verified(Vec::new(), access));
//!
//! let cfg = DriverConfig { z3_path: PathBuf::from("z3") };
//! let VerusResult::Verified(run) = driver.run(&[OsString::from("src/lib.rs")], &cfg) else {
//!     panic!("scripted as verified");
//! };
//! let q = run.query_access.query(QueryRef::Obligation(&o1)).unwrap();
//! assert_eq!(q.labels, labels(["a"]));
//! assert_eq!(seen.calls().len(), 1);
//! assert_eq!(driver.runs()[0].args, [OsString::from("src/lib.rs")]);
//! ```

use crate::mock_solver::QueryKey;
use std::collections::{BTreeMap, VecDeque};
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use verus_cov_core::driver_api::{
    DriverConfig, HypothesisMap, PreflightError, QueryAccess, RawObligation, SolverVersions,
    VerifiedRun, VerusDriver, VerusResult,
};
use verus_cov_core::solver_api::{QueryError, QueryRef, SmtQuery};
use verus_cov_model::ids::ObligationId;
use verus_cov_model::report::RecordedArgument;
use verus_cov_model::source::SourceModel;

// ---------------------------------------------------------------------------
// Query access
// ---------------------------------------------------------------------------

/// One request made to a [`MockQueryAccess`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryAccessCall {
    Hypotheses(ObligationId),
    Query(QueryKey),
}

/// Scripted access to the labeled queries of a verified run.
///
/// A request with nothing scripted gives `QueryError::Unavailable`, as a
/// query the driver could not build does.
#[derive(Debug, Clone, Default)]
pub struct MockQueryAccess {
    hypotheses: BTreeMap<ObligationId, Result<HypothesisMap, QueryError>>,
    queries: BTreeMap<QueryKey, Result<SmtQuery, QueryError>>,
    log: Arc<Mutex<Vec<QueryAccessCall>>>,
}

impl MockQueryAccess {
    pub fn new() -> Self {
        Self::default()
    }

    /// The Hypothesis map of an Obligation_Query.
    ///
    /// # Panics
    /// If the map is not well formed (a Label used twice, or an element both
    /// labeled and unlabelable): the script is wrong.
    pub fn hypotheses(mut self, obligation: ObligationId, map: HypothesisMap) -> Self {
        assert!(
            map.is_well_formed(),
            "MockQueryAccess: the Hypothesis map of {obligation:?} is not well formed"
        );
        self.hypotheses.insert(obligation, Ok(map));
        self
    }

    /// The SMT text of a query.
    pub fn query(mut self, key: QueryKey, query: SmtQuery) -> Self {
        self.queries.insert(key, Ok(query));
        self
    }

    /// Make the Hypothesis map of an Obligation_Query fail.
    pub fn fail_hypotheses(mut self, obligation: ObligationId, error: QueryError) -> Self {
        self.hypotheses.insert(obligation, Err(error));
        self
    }

    /// Make a query fail.
    pub fn fail_query(mut self, key: QueryKey, error: QueryError) -> Self {
        self.queries.insert(key, Err(error));
        self
    }

    /// Every request so far, in order, from this value and all its clones.
    pub fn calls(&self) -> Vec<QueryAccessCall> {
        self.log.lock().unwrap().clone()
    }

    fn not_scripted(what: String) -> QueryError {
        QueryError::Unavailable {
            reason: format!("MockQueryAccess: nothing scripted for {what}"),
        }
    }
}

impl QueryAccess for MockQueryAccess {
    fn hypotheses(&self, obligation: &ObligationId) -> Result<HypothesisMap, QueryError> {
        self.log
            .lock()
            .unwrap()
            .push(QueryAccessCall::Hypotheses(obligation.clone()));
        self.hypotheses
            .get(obligation)
            .cloned()
            .unwrap_or_else(|| Err(Self::not_scripted(format!("{obligation:?}"))))
    }

    fn query(&self, query: QueryRef<'_>) -> Result<SmtQuery, QueryError> {
        let key = QueryKey::of(query);
        self.log
            .lock()
            .unwrap()
            .push(QueryAccessCall::Query(key.clone()));
        self.queries
            .get(&key)
            .cloned()
            .unwrap_or_else(|| Err(Self::not_scripted(format!("{key:?}"))))
    }
}

/// A verified result with an empty source model and no function resource
/// limits.
pub fn verified(obligations: Vec<RawObligation>, access: MockQueryAccess) -> VerusResult {
    VerusResult::Verified(VerifiedRun {
        source_model: SourceModel::default(),
        obligations,
        function_rlimits: BTreeMap::new(),
        outside_trait_requires: BTreeMap::new(),
        unsupported_constructs: Vec::new(),
        label_only_failures: Vec::new(),
        query_access: Box::new(access),
    })
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

/// One recorded [`VerusDriver::run`] call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub args: Vec<OsString>,
    pub config: DriverConfig,
}

#[derive(Debug, Default)]
struct DriverLog {
    version_checks: usize,
    added_argument_requests: Vec<Vec<OsString>>,
    runs: Vec<Run>,
}

type RunFn = Box<dyn Fn(&[OsString], &DriverConfig) -> VerusResult + Send + Sync>;

/// A [`VerusDriver`] with scripted answers.
///
/// Runs return the queued results in order; when the queue is empty, the
/// fallback set by [`MockVerusDriver::otherwise`] builds one.
pub struct MockVerusDriver {
    versions: Result<SolverVersions, PreflightError>,
    added: Vec<RecordedArgument>,
    results: Mutex<VecDeque<VerusResult>>,
    fallback: Option<RunFn>,
    log: Mutex<DriverLog>,
}

impl Default for MockVerusDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl MockVerusDriver {
    /// A driver that reports [`pinned_versions`], adds no arguments and has
    /// no results queued.
    pub fn new() -> Self {
        Self {
            versions: Ok(pinned_versions()),
            added: Vec::new(),
            results: Mutex::new(VecDeque::new()),
            fallback: None,
            log: Mutex::new(DriverLog::default()),
        }
    }

    /// What [`VerusDriver::detect_versions`] returns.
    pub fn versions(&mut self, versions: Result<SolverVersions, PreflightError>) -> &mut Self {
        self.versions = versions;
        self
    }

    /// The arguments [`VerusDriver::added_arguments`] returns, whatever the
    /// user's arguments are.
    pub fn adds<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.added = args
            .into_iter()
            .map(|a| RecordedArgument::from_os_str(a.as_ref()))
            .collect();
        self
    }

    /// Queue the result of the next run not yet scripted.
    pub fn result(&mut self, result: VerusResult) -> &mut Self {
        self.results.get_mut().unwrap().push_back(result);
        self
    }

    /// Build the result of every run after the queue is empty.
    pub fn otherwise(
        &mut self,
        f: impl Fn(&[OsString], &DriverConfig) -> VerusResult + Send + Sync + 'static,
    ) -> &mut Self {
        self.fallback = Some(Box::new(f));
        self
    }

    /// Every run so far, in order.
    pub fn runs(&self) -> Vec<Run> {
        self.log.lock().unwrap().runs.clone()
    }

    /// How many times the versions were asked for.
    pub fn version_checks(&self) -> usize {
        self.log.lock().unwrap().version_checks
    }

    /// The user's arguments of every [`VerusDriver::added_arguments`] call.
    pub fn added_argument_requests(&self) -> Vec<Vec<OsString>> {
        self.log.lock().unwrap().added_argument_requests.clone()
    }

    /// Results queued and not yet returned.
    pub fn queued(&self) -> usize {
        self.results.lock().unwrap().len()
    }
}

impl VerusDriver for MockVerusDriver {
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError> {
        self.log.lock().unwrap().version_checks += 1;
        self.versions.clone()
    }

    fn added_arguments(&self, verus_args: &[OsString]) -> Vec<RecordedArgument> {
        self.log
            .lock()
            .unwrap()
            .added_argument_requests
            .push(verus_args.to_vec());
        self.added.clone()
    }

    /// # Panics
    /// If the queue is empty and no fallback is set: the test ran Verus more
    /// often than it scripted.
    fn run(&self, verus_args: &[OsString], cfg: &DriverConfig) -> VerusResult {
        let n = {
            let mut log = self.log.lock().unwrap();
            log.runs.push(Run {
                args: verus_args.to_vec(),
                config: cfg.clone(),
            });
            log.runs.len()
        };
        if let Some(r) = self.results.lock().unwrap().pop_front() {
            return r;
        }
        match &self.fallback {
            Some(f) => f(verus_args, cfg),
            None => panic!("MockVerusDriver: run {n} has no scripted result"),
        }
    }
}

/// The supported versions of `verus-cov-verus/src/pinned.rs`, which the test
/// kit does not depend on: the one supported Verus and Z3 4.16.0, with a
/// placeholder Z3 path and digest.
pub fn pinned_versions() -> SolverVersions {
    SolverVersions {
        verus_version: "0.2026.10.04.426d8b0".into(),
        verus_commit: "426d8b01e7ffb910a36c15e1f870ff985bb61eef".into(),
        z3_version: "4.16.0".into(),
        z3_path: PathBuf::from("z3"),
        z3_sha256: "0".repeat(64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_core::driver_api::RawFailedObligation;
    use verus_cov_core::solver_api::{Label, LabelSet};
    use verus_cov_model::ids::{ElementId, FunctionId};
    use verus_cov_model::source::SpanCandidates;

    fn cfg() -> DriverConfig {
        DriverConfig {
            z3_path: PathBuf::from("z3"),
        }
    }

    fn args(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    #[test]
    fn versions_default_to_the_pinned_ones_and_can_fail() {
        let mut d = MockVerusDriver::new();
        assert_eq!(d.detect_versions(), Ok(pinned_versions()));
        let err = PreflightError::Z3VersionUnknown {
            reason: "no output".into(),
        };
        d.versions(Err(err.clone()));
        assert_eq!(d.detect_versions(), Err(err));
        assert_eq!(d.version_checks(), 2);
    }

    #[test]
    fn added_arguments_are_scripted_and_requests_recorded() {
        let mut d = MockVerusDriver::new();
        assert!(d.added_arguments(&args(&["a.rs"])).is_empty());
        d.adds(["--log-dir", "<temporary>"]);
        assert_eq!(
            d.added_arguments(&args(&["b.rs", "--crate-type=lib"])),
            [
                RecordedArgument::Text("--log-dir".into()),
                RecordedArgument::Text("<temporary>".into()),
            ]
        );
        assert_eq!(
            d.added_argument_requests(),
            [args(&["a.rs"]), args(&["b.rs", "--crate-type=lib"])]
        );
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_added_arguments_are_recorded_as_hex() {
        use std::os::unix::ffi::OsStrExt;
        let mut d = MockVerusDriver::new();
        d.adds([OsStr::from_bytes(b"a\xff")]);
        assert_eq!(
            d.added_arguments(&[]),
            [RecordedArgument::NonUtf8 {
                non_utf8_hex: "61ff".into()
            }]
        );
    }

    #[test]
    fn results_come_in_order_then_from_the_fallback() {
        let mut d = MockVerusDriver::new();
        d.result(VerusResult::VerusError {
            stderr: "error: unknown flag".into(),
        })
        .result(VerusResult::VerificationFailed {
            failed: vec![RawFailedObligation {
                span: SpanCandidates::default(),
                message: "postcondition not satisfied".into(),
                verus_order: 0,
            }],
            source_model: SourceModel::default(),
        })
        .otherwise(|a, _| VerusResult::CannotStartVerus {
            os_error: format!("{} arguments", a.len()),
        });
        assert_eq!(d.queued(), 2);
        assert!(matches!(
            d.run(&args(&["x"]), &cfg()),
            VerusResult::VerusError { stderr } if stderr == b"error: unknown flag"
        ));
        assert!(matches!(
            d.run(&args(&["y"]), &cfg()),
            VerusResult::VerificationFailed { failed, .. } if failed.len() == 1
        ));
        assert!(matches!(
            d.run(&args(&["p", "q"]), &cfg()),
            VerusResult::CannotStartVerus { os_error } if os_error == "2 arguments"
        ));
        let runs = d.runs();
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].args, args(&["y"]));
        assert_eq!(runs[2].config, cfg());
        assert_eq!(d.queued(), 0);
    }

    #[test]
    #[should_panic(expected = "run 1 has no scripted result")]
    fn an_unscripted_run_is_a_test_error() {
        MockVerusDriver::new().run(&[], &cfg());
    }

    #[test]
    fn query_access_serves_scripts_and_records_requests() {
        let o1 = ObligationId::new("o1");
        let o2 = ObligationId::new("o2");
        let f = FunctionId::new("crate::f");
        let map = HypothesisMap {
            labels: [(ElementId::new("e1"), Label::new("a"))]
                .into_iter()
                .collect(),
            unlabelable: BTreeMap::new(),
            unattributed_hypotheses: 1,
        };
        let pre = SmtQuery {
            script: "(assert true)".into(),
            labels: LabelSet::new(),
        };
        let gone = QueryError::Unavailable {
            reason: "main body query missing".into(),
        };
        let access = MockQueryAccess::new()
            .hypotheses(o1.clone(), map.clone())
            .query(QueryKey::Precondition(f.clone()), pre.clone())
            .fail_query(QueryKey::Obligation(o1.clone()), gone.clone());
        let seen = access.clone();

        let mut d = MockVerusDriver::new();
        d.result(verified(Vec::new(), access));
        let VerusResult::Verified(run) = d.run(&[], &cfg()) else {
            panic!("scripted as verified")
        };
        let qa = run.query_access;
        assert_eq!(qa.hypotheses(&o1), Ok(map));
        assert!(matches!(
            qa.hypotheses(&o2),
            Err(QueryError::Unavailable { reason }) if reason.contains("nothing scripted")
        ));
        assert_eq!(qa.query(QueryRef::Precondition(&f)), Ok(pre));
        assert_eq!(qa.query(QueryRef::Obligation(&o1)), Err(gone));
        assert_eq!(
            seen.calls(),
            [
                QueryAccessCall::Hypotheses(o1.clone()),
                QueryAccessCall::Hypotheses(o2),
                QueryAccessCall::Query(QueryKey::Precondition(f)),
                QueryAccessCall::Query(QueryKey::Obligation(o1)),
            ]
        );
    }

    #[test]
    #[should_panic(expected = "not well formed")]
    fn an_ill_formed_hypothesis_map_is_a_script_error() {
        let map = HypothesisMap {
            labels: [
                (ElementId::new("e1"), Label::new("a")),
                (ElementId::new("e2"), Label::new("a")),
            ]
            .into_iter()
            .collect(),
            ..HypothesisMap::default()
        };
        let _ = MockQueryAccess::new().hypotheses(ObligationId::new("o"), map);
    }
}
