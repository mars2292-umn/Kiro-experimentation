//! The pipeline (task 23.6) with the test kit's mock Verus_Driver and mock
//! solver: one test per row of the design's Exit_Status table, plus the
//! stage order, the times and the D-2 Time_Budget. Task 23.9 adds the
//! detailed CLI outcome tests.
//!
//! Each test runs in its own temporary directory, which holds a small crate
//! (`src/lib.rs`) whose SourceModel the real extraction builds, and is the
//! run's current directory, so relative report paths land there.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_cli::pipeline::{self, Context, Prepared, Tools};
use verus_cov_core::budget::SimulatedClock;
use verus_cov_core::driver_api::{
    DriverConfig, HypothesisMap, PreflightError, QueryAccess, RawFailedObligation, RawObligation,
    SolverVersions, VerusDriver, VerusResult,
};
use verus_cov_core::solver_api::{Label, LabelSet, SolverProvider};
use verus_cov_model::defaults::TimeBudgetSetting;
use verus_cov_model::ids::{FunctionId, ObligationId};
use verus_cov_model::obligation::ObligationKind;
use verus_cov_model::report::{CoverageReport, RecordedArgument, ResultStatus};
use verus_cov_model::source::{MacroInvocation, SourceModel, SpanCandidates};
use verus_cov_model::span::{SourceSpan, SpanMark};
use verus_cov_report::parser::parse_report;
use verus_cov_report::schema::{SCHEMA_VERSION, validator};
use verus_cov_testkit::mock_driver::{MockQueryAccess, MockVerusDriver};
use verus_cov_testkit::mock_solver::{MockSolver, Scripted, SessionScript};
use verus_cov_verus::preflight::PreflightFailure;
use verus_cov_verus::runner::CaptureDir;
use verus_cov_verus::source_model::{ExtractConfig, FsReader, extract};

const LIB_RS: &str = "\
use vstd::prelude::*;

verus! {

fn add_one(x: u8) -> (r: u8)
    requires
        x < 10,
    ensures
        r == x + 1,
{
    let y = x + 1;
    assert(y > x);
    y
}

} // verus!
";

// ---------------------------------------------------------------------------
// Harness
// ---------------------------------------------------------------------------

/// Forwards to a borrowed mock, so the test keeps the mock to inspect.
struct Fwd<'a>(&'a MockVerusDriver);

impl VerusDriver for Fwd<'_> {
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError> {
        self.0.detect_versions()
    }
    fn added_arguments(&self, verus_args: &[OsString]) -> Vec<RecordedArgument> {
        self.0.added_arguments(verus_args)
    }
    fn run(&self, verus_args: &[OsString], cfg: &DriverConfig) -> VerusResult {
        self.0.run(verus_args, cfg)
    }
}

/// The mock tools: a scripted preflight, the mock driver and the mock solver.
struct MockTools {
    refuse: Option<PreflightFailure>,
    driver: MockVerusDriver,
    solver: MockSolver,
    prepared: std::cell::Cell<usize>,
}

impl MockTools {
    fn new(driver: MockVerusDriver, solver: MockSolver) -> Self {
        Self {
            refuse: None,
            driver,
            solver,
            prepared: std::cell::Cell::new(0),
        }
    }
}

impl Tools for MockTools {
    fn prepare(&self, _verus_args: &[OsString]) -> Result<Prepared<'_>, PreflightFailure> {
        self.prepared.set(self.prepared.get() + 1);
        if let Some(f) = &self.refuse {
            return Err(f.clone());
        }
        let versions = self
            .driver
            .detect_versions()
            .map_err(PreflightFailure::Detection)?;
        Ok(Prepared {
            versions,
            driver: Box::new(Fwd(&self.driver)),
            verus_time: Duration::from_millis(5),
        })
    }

    fn solver<'q>(
        &self,
        _versions: &SolverVersions,
        _queries: &'q (dyn QueryAccess + Sync),
    ) -> Box<dyn SolverProvider + 'q> {
        Box::new(self.solver.clone())
    }
}

/// A temporary crate directory, the run's current directory.
struct Crate {
    dir: CaptureDir,
    clock: SimulatedClock,
}

impl Crate {
    fn new() -> Self {
        let dir = CaptureDir::new().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), LIB_RS).unwrap();
        Self {
            dir,
            clock: SimulatedClock::new(),
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn ctx(&self) -> Context {
        Context {
            cwd: self.dir.path().to_path_buf(),
            clock: Arc::new(self.clock.clone()),
            read_source: Arc::new(|p: &str| std::fs::read_to_string(p).ok()),
            platform_os: "testos".into(),
            platform_arch: "testarch".into(),
        }
    }

    /// The SourceModel of `src/lib.rs`, as the real extraction builds it.
    fn model(&self) -> SourceModel {
        let mut cfg = ExtractConfig::new(self.path("src/lib.rs"));
        cfg.dep_info_files = Some(vec![self.path("src/lib.rs")]);
        extract(&cfg, &FsReader).model
    }
}

struct Outcome {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

fn run(c: &Crate, tools: &MockTools, argv: &[&str]) -> Outcome {
    let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = pipeline::run(&argv, tools, &c.ctx(), &mut out, &mut err);
    Outcome {
        status,
        stdout: String::from_utf8(out).unwrap(),
        stderr: String::from_utf8(err).unwrap(),
    }
}

fn read_report(path: &Path) -> CoverageReport {
    let bytes = std::fs::read(path).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let v = validator(SCHEMA_VERSION).unwrap();
    let errors: Vec<String> = v.iter_errors(&value).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "schema: {errors:?}");
    parse_report(&bytes).unwrap()
}

/// `add_one`'s postcondition goal, with every element of the function
/// labeled.
fn verified_driver(c: &Crate, clock_advance: Duration) -> (MockVerusDriver, MockSolver) {
    verified_driver_with(c, clock_advance, SpanCandidates::default())
}

/// [`verified_driver`] with the goal's span candidates.
fn verified_driver_with(
    c: &Crate,
    clock_advance: Duration,
    goal_span: SpanCandidates,
) -> (MockVerusDriver, MockSolver) {
    let model = c.model();
    let f = model
        .functions
        .iter()
        .find(|f| f.rust_path.ends_with("add_one"))
        .expect("add_one is in the model")
        .id
        .clone();
    let elements: Vec<_> = model
        .elements
        .iter()
        .filter(|e| e.function.as_ref() == Some(&f))
        .map(|e| e.id.clone())
        .collect();
    assert!(elements.len() >= 3, "{elements:?}");
    let labels: BTreeMap<_, _> = elements
        .iter()
        .enumerate()
        .map(|(i, e)| (e.clone(), Label::new(format!("cov%{i}"))))
        .collect();
    let all: LabelSet = labels.values().cloned().collect();
    let first: LabelSet = labels.values().take(1).cloned().collect();
    let o = ObligationId::new("add_one/post/0/0");
    let raw = RawObligation {
        id: o.clone(),
        goal_note: "postcondition not satisfied".into(),
        callee: None,
        kind: ObligationKind::Postcondition,
        owning_function: Some(f.clone()),
        goal_span,
        pointer_width: None,
        normal_rlimit: Some(1_000_000),
    };
    let map = HypothesisMap {
        labels,
        unlabelable: BTreeMap::new(),
        unattributed_hypotheses: 0,
    };

    let mut solver = MockSolver::new();
    // The Initial_Check's core is the first element; without it the goal
    // does not follow.
    solver.default_script(
        SessionScript::new(all.clone())
            .on(all, Scripted::unsat().core(first).resources(500))
            .on(LabelSet::new(), Scripted::sat().resources(10))
            .otherwise(Scripted::unsat().resources(400)),
    );
    solver.with_clock(c.clock.clone());

    let mut driver = MockVerusDriver::new();
    driver.adds(["--output-json"]);
    let clock = c.clock.clone();
    driver.otherwise(move |_, _| {
        clock.advance(clock_advance);
        verus_cov_testkit::mock_driver::verified(
            vec![raw.clone()],
            MockQueryAccess::new().hypotheses(o.clone(), map.clone()),
        )
        .with_model(model.clone(), &f)
    });
    (driver, solver)
}

/// The mock driver's `verified` result carries an empty model; put the
/// crate's in, with a resource limit for the function.
trait WithModel {
    fn with_model(self, model: SourceModel, f: &FunctionId) -> Self;
}

impl WithModel for VerusResult {
    fn with_model(self, model: SourceModel, f: &FunctionId) -> Self {
        let VerusResult::Verified(mut run) = self else {
            return self;
        };
        run.source_model = model;
        run.function_rlimits.insert(f.clone(), 1_000_000);
        VerusResult::Verified(run)
    }
}

fn failing_driver(c: &Crate) -> MockVerusDriver {
    failing_driver_with(c, SpanCandidates::default())
}

/// [`failing_driver`] with the failed goal's span candidates.
fn failing_driver_with(c: &Crate, span: SpanCandidates) -> MockVerusDriver {
    let model = c.model();
    let mut driver = MockVerusDriver::new();
    driver.result(VerusResult::VerificationFailed {
        failed: vec![RawFailedObligation {
            span,
            message: "postcondition not satisfied".into(),
            verus_order: 0,
        }],
        source_model: model,
    });
    driver
}

// ---------------------------------------------------------------------------
// Success
// ---------------------------------------------------------------------------

#[test]
fn a_verified_run_writes_the_report_and_prints_the_summary() {
    let c = Crate::new();
    let (driver, solver) = verified_driver(&c, Duration::from_secs(10));
    let tools = MockTools::new(driver, solver);
    let out = run(
        &c,
        &tools,
        &["--verus-cov-seed=7", "src/lib.rs", "--crate-type=lib"],
    );
    assert_eq!(out.status, ExitStatus::Success, "{}", out.stderr);

    let report = read_report(&c.path("verus-cov-report.json"));
    assert_eq!(report.result_status, ResultStatus::Verified);
    let m = &report.run_metadata;
    assert_eq!(m.solver_seed, 7);
    assert_eq!(
        m.verus_arguments,
        [
            RecordedArgument::Text("src/lib.rs".into()),
            RecordedArgument::Text("--crate-type=lib".into())
        ]
    );
    assert_eq!(
        m.added_verus_arguments,
        [RecordedArgument::Text("--output-json".into())]
    );
    assert_eq!(
        (m.platform_os.as_str(), m.platform_arch.as_str()),
        ("testos", "testarch")
    );
    // D-2: 10 × the 10 s Verus run; the preflight's 5 ms count as Verus time.
    assert_eq!(
        m.time_budget_setting,
        verus_cov_model::defaults::TIME_BUDGET
    );
    assert_eq!(m.time_budget_in_effect_seconds, 100.0);
    assert_eq!(m.verus_wall_ms, 10_005);
    assert!(m.total_run_ms >= 10_000, "{}", m.total_run_ms);

    // Every Check got the one seed (Requirement 19.1), and the analysis ran.
    let calls = tools.solver.calls();
    assert!(calls.len() >= 3, "{calls:?}");
    assert!(calls.iter().all(|c| c.seed == 7));
    assert!(report.check_records.as_ref().is_some_and(|r| !r.is_empty()));

    // The summary is the report's, and the only output.
    assert!(
        out.stdout.starts_with("verus-cov: verified"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("verus-cov-report.json"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.lines().count() <= 20);
    // The source file is untouched (Requirement 1.8).
    assert_eq!(
        std::fs::read_to_string(c.path("src/lib.rs")).unwrap(),
        LIB_RS
    );
}

/// Requirement 2.9: goals that failed only with the coverage Labels are
/// named on standard error, and the run goes on as a verified run.
#[test]
fn label_only_failures_are_said_and_the_run_is_verified() {
    let c = Crate::new();
    let (inner, solver) = verified_driver(&c, Duration::from_secs(1));
    let mut r = inner.run(
        &[],
        &DriverConfig {
            z3_path: PathBuf::from("z3"),
        },
    );
    let VerusResult::Verified(v) = &mut r else {
        panic!("verified_driver gives a verified run");
    };
    v.label_only_failures = vec![RawFailedObligation {
        span: SpanCandidates::default(),
        message: "assertion failed".into(),
        verus_order: 0,
    }];
    let mut driver = MockVerusDriver::new();
    driver.adds(["--output-json"]);
    driver.result(r);
    let tools = MockTools::new(driver, solver);
    let out = run(&c, &tools, &["src/lib.rs", "--crate-type=lib"]);
    assert_eq!(out.status, ExitStatus::Success, "{}", out.stderr);
    assert!(
        out.stderr
            .contains("Verus failed 1 goal that Verus without them proves"),
        "{}",
        out.stderr
    );
    let report = read_report(&c.path("verus-cov-report.json"));
    assert_eq!(report.result_status, ResultStatus::Verified);

    // Without them, nothing is said.
    let c = Crate::new();
    let (driver, solver) = verified_driver(&c, Duration::from_secs(1));
    let out = run(
        &c,
        &MockTools::new(driver, solver),
        &["src/lib.rs", "--crate-type=lib"],
    );
    assert_eq!(out.status, ExitStatus::Success, "{}", out.stderr);
    assert!(!out.stderr.contains("coverage Labels"), "{}", out.stderr);
}

#[test]
fn a_supplied_time_budget_is_recorded_as_given() {
    let c = Crate::new();
    let (driver, solver) = verified_driver(&c, Duration::from_secs(10));
    let tools = MockTools::new(driver, solver);
    let out = run(
        &c,
        &tools,
        &[
            "--verus-cov-time-budget=2m",
            "--verus-cov-output=out/r.json",
            "src/lib.rs",
        ],
    );
    // The directory does not exist: Report_Write_Failure, no summary.
    assert_eq!(out.status, ExitStatus::ReportWriteFailure, "{}", out.stderr);
    assert!(out.stdout.is_empty());
    assert!(out.stderr.contains("out/r.json"), "{}", out.stderr);
    std::fs::create_dir(c.path("out")).unwrap();
    let out = run(
        &c,
        &tools,
        &[
            "--verus-cov-time-budget=2m",
            "--verus-cov-output=out/r.json",
            "src/lib.rs",
        ],
    );
    assert_eq!(out.status, ExitStatus::Success, "{}", out.stderr);
    let m = read_report(&c.path("out/r.json")).run_metadata;
    assert_eq!(
        m.time_budget_setting,
        TimeBudgetSetting::Seconds { seconds: 120.0 }
    );
    assert_eq!(m.time_budget_in_effect_seconds, 120.0);
}

#[test]
fn two_runs_give_equal_reports_except_timing() {
    let c = Crate::new();
    let (driver, solver) = verified_driver(&c, Duration::from_secs(3));
    let tools = MockTools::new(driver, solver);
    let a = run(&c, &tools, &["--verus-cov-output=a.json", "src/lib.rs"]);
    let b = run(&c, &tools, &["--verus-cov-output=b.json", "src/lib.rs"]);
    assert_eq!(
        (a.status, b.status),
        (ExitStatus::Success, ExitStatus::Success)
    );
    let strip = |p: &str| {
        let mut r = read_report(&c.path(p));
        let m = &mut r.run_metadata;
        m.time_budget_in_effect_seconds = 0.0;
        m.verus_wall_ms = 0;
        m.total_run_ms = 0;
        m.sum_initial_ms = 0;
        m.sum_confirmation_ms = 0;
        m.sum_shrink_ms = 0;
        m.sum_precondition_ms = 0;
        for c in r.check_records.iter_mut().flatten() {
            c.duration_ms = 0;
        }
        serde_json::to_value(r).unwrap()
    };
    assert_eq!(strip("a.json"), strip("b.json"));
}

// ---------------------------------------------------------------------------
// Verification_Failure
// ---------------------------------------------------------------------------

#[test]
fn a_verification_failure_reports_without_any_check() {
    let c = Crate::new();
    let tools = MockTools::new(failing_driver(&c), MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(
        out.status,
        ExitStatus::VerificationFailure,
        "{}",
        out.stderr
    );
    let report = read_report(&c.path("verus-cov-report.json"));
    assert_eq!(report.result_status, ResultStatus::VerificationFailed);
    assert_eq!(report.failed_obligations.as_ref().map(Vec::len), Some(1));
    assert!(report.check_records.is_none());
    // No Check (Requirement 2.2), the summary printed (2.1).
    assert!(tools.solver.calls().is_empty() && tools.solver.opened().is_empty());
    assert!(out.stdout.contains("verification_failed"), "{}", out.stdout);
}

/// A goal from a macro_rules expansion: its own span (here `r == x + 1`,
/// standing for the span inside the macro definition) and one macro_rules
/// invocation site (`assert(y > x)`, standing for the invocation), both in
/// `src/lib.rs`. The report names the file relative to the
/// Target_Crate_Root, the crate root file's directory.
fn macro_goal(c: &Crate) -> (SpanCandidates, SourceSpan, SourceSpan) {
    let file = c.path("src/lib.rs").to_string_lossy().into_owned();
    let candidates = SpanCandidates {
        span: Some(SourceSpan::new(file.clone(), 9, 9, 9, 19).unwrap()),
        invocation_chain: vec![MacroInvocation {
            macro_name: "check".into(),
            is_macro_rules: true,
            span: Some(SourceSpan::new(file, 12, 5, 12, 18).unwrap()),
        }],
    };
    (
        candidates,
        SourceSpan::new("lib.rs", 12, 5, 12, 18).unwrap(),
        SourceSpan::new("lib.rs", 9, 9, 9, 19).unwrap(),
    )
}

/// A Goal_Element from a macro_rules expansion is reported at the
/// invocation site with its span in the definition kept (Requirement 17.4),
/// for a Proof_Obligation and for a Failed_Obligation.
#[test]
fn a_macro_rules_goal_keeps_its_definition_span() {
    let c = Crate::new();
    let (goal, site, definition) = macro_goal(&c);
    let (driver, solver) = verified_driver_with(&c, Duration::ZERO, goal.clone());
    let tools = MockTools::new(driver, solver);
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::Success, "{}", out.stderr);
    let report = read_report(&c.path("verus-cov-report.json"));
    let obligations = report.obligations.expect("verified");
    assert_eq!(obligations.len(), 1);
    let o = &obligations[0];
    assert_eq!(o.goal_span.as_ref(), Some(&site));
    assert_eq!(o.goal_span_mark, SpanMark::MacroInvocationSite);
    assert_eq!(o.goal_definition_span.as_ref(), Some(&definition));

    let c = Crate::new();
    let (goal, site, definition) = macro_goal(&c);
    let tools = MockTools::new(failing_driver_with(&c, goal), MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(
        out.status,
        ExitStatus::VerificationFailure,
        "{}",
        out.stderr
    );
    let report = read_report(&c.path("verus-cov-report.json"));
    let failed = report.failed_obligations.expect("verification_failed");
    assert_eq!(failed[0].span.as_ref(), Some(&site));
    assert_eq!(failed[0].span_mark, SpanMark::MacroInvocationSite);
    assert_eq!(failed[0].definition_span.as_ref(), Some(&definition));
}

#[test]
fn a_verification_failure_beats_a_write_failure() {
    let c = Crate::new();
    let tools = MockTools::new(failing_driver(&c), MockSolver::new());
    // The output path names the crate's source file (Requirements 1.9, 2.8).
    let out = run(&c, &tools, &["--verus-cov-output=src/lib.rs", "src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::VerificationFailure);
    assert!(out.stdout.contains("verification_failed"), "{}", out.stdout);
    assert!(
        out.stderr.contains("src/lib.rs") && out.stderr.contains("source file"),
        "{}",
        out.stderr
    );
    assert_eq!(
        std::fs::read_to_string(c.path("src/lib.rs")).unwrap(),
        LIB_RS
    );
}

// ---------------------------------------------------------------------------
// Usage_Error, Verus_Error, Unsupported_Configuration
// ---------------------------------------------------------------------------

/// Nothing on standard output, no report, an existing report file
/// unchanged, and Verus not run.
fn assert_nothing_written(c: &Crate, tools: &MockTools, out: &Outcome) {
    assert!(out.stdout.is_empty(), "{}", out.stdout);
    assert_eq!(
        std::fs::read_to_string(c.path("verus-cov-report.json")).unwrap(),
        "previous"
    );
    assert!(tools.solver.calls().is_empty());
    let _ = tools;
}

#[test]
fn an_invalid_option_is_a_usage_error_before_anything_runs() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    let tools = MockTools::new(MockVerusDriver::new(), MockSolver::new());
    let out = run(
        &c,
        &tools,
        &["--verus-cov-seed=-1", "--verus-cov-nope", "src/lib.rs"],
    );
    assert_eq!(out.status, ExitStatus::UsageError);
    assert!(out.stderr.contains("--verus-cov-seed"), "{}", out.stderr);
    assert!(out.stderr.contains("--verus-cov-nope"), "{}", out.stderr);
    assert!(out.stderr.contains("2147483647"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
    assert_eq!(tools.prepared.get(), 0);
    assert!(tools.driver.runs().is_empty());
}

#[test]
fn a_denied_argument_is_unsupported_before_the_preflight() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    let tools = MockTools::new(MockVerusDriver::new(), MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs", "--no-lifetime"]);
    assert_eq!(out.status, ExitStatus::UnsupportedConfiguration);
    assert!(out.stderr.contains("--no-lifetime"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
    assert_eq!(tools.prepared.get(), 0);
}

#[test]
fn an_unsupported_version_is_unsupported_and_writes_nothing() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    let mut tools = MockTools::new(MockVerusDriver::new(), MockSolver::new());
    tools.refuse = Some(PreflightFailure::UnsupportedVerus {
        version: "0.0.1".into(),
        commit: "abc".into(),
    });
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::UnsupportedConfiguration);
    assert!(out.stderr.contains("0.0.1"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
    assert!(tools.driver.runs().is_empty());

    // An undeterminable version (Requirement 20.6).
    let mut driver = MockVerusDriver::new();
    driver.versions(Err(PreflightError::Z3VersionUnknown {
        reason: "no z3".into(),
    }));
    let tools = MockTools::new(driver, MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::UnsupportedConfiguration);
    assert!(out.stderr.contains("Z3 version"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
}

#[test]
fn verus_that_cannot_start_is_a_verus_error() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    // In the preflight (Requirement 1.12).
    let mut driver = MockVerusDriver::new();
    driver.versions(Err(PreflightError::CannotStartVerus {
        os_error: "No such file or directory (os error 2)".into(),
    }));
    let tools = MockTools::new(driver, MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::VerusError);
    assert!(out.stderr.contains("os error 2"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
    // In the run.
    let mut driver = MockVerusDriver::new();
    driver.result(VerusResult::CannotStartVerus {
        os_error: "Permission denied (os error 13)".into(),
    });
    let tools = MockTools::new(driver, MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::VerusError);
    assert!(out.stderr.contains("os error 13"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
}

#[test]
fn a_verus_error_passes_its_output_through_untruncated() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    let long: String = (0..20_000).map(|i| format!("error line {i}\n")).collect();
    let mut driver = MockVerusDriver::new();
    driver.result(VerusResult::VerusError {
        stderr: long.clone().into_bytes(),
    });
    let tools = MockTools::new(driver, MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs", "--bad-verus-flag"]);
    assert_eq!(out.status, ExitStatus::VerusError);
    assert!(out.stderr.starts_with(&long), "truncated");
    assert_nothing_written(&c, &tools, &out);
    // Verus got the arguments, in order.
    assert_eq!(
        tools.driver.runs()[0].args,
        [
            OsString::from("src/lib.rs"),
            OsString::from("--bad-verus-flag")
        ]
    );
}

// ---------------------------------------------------------------------------
// Internal_Error
// ---------------------------------------------------------------------------

#[test]
fn an_inconsistent_driver_result_is_an_internal_error() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    let (_, solver) = verified_driver(&c, Duration::ZERO);
    // Two different goals with one identifier: the analysis refuses them.
    let goal = |note: &str| RawObligation {
        id: ObligationId::new("dup"),
        goal_note: note.into(),
        callee: None,
        kind: ObligationKind::Assertion,
        owning_function: None,
        goal_span: SpanCandidates::default(),
        pointer_width: None,
        normal_rlimit: None,
    };
    let mut driver = MockVerusDriver::new();
    driver.result(verus_cov_testkit::mock_driver::verified(
        vec![
            goal("assertion failed"),
            goal("postcondition not satisfied"),
        ],
        MockQueryAccess::new(),
    ));
    let tools = MockTools::new(driver, solver);
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::InternalError, "{}", out.stderr);
    assert!(out.stderr.contains("internal error"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
}

#[test]
fn a_verified_run_without_a_crate_root_file_is_an_internal_error() {
    let c = Crate::new();
    std::fs::write(c.path("verus-cov-report.json"), "previous").unwrap();
    let (driver, solver) = verified_driver(&c, Duration::ZERO);
    let tools = MockTools::new(driver, solver);
    let out = run(&c, &tools, &["--crate-type=lib"]);
    assert_eq!(out.status, ExitStatus::InternalError);
    assert!(out.stderr.contains("crate root file"), "{}", out.stderr);
    assert_nothing_written(&c, &tools, &out);
}
