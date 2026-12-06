//! CLI outcome tests (task 23.9; Requirements 1.3, 1.4, 1.5, 2.2, 18.6,
//! 20.7): the Default_Settings filled in for absent options, the
//! malformed-option table, Verus's error output passed through untruncated,
//! no Check after a verification failure, no Terminal_Summary for an error
//! status, and an existing report file left as it was when the run ends
//! early. `tests/pipeline.rs` (task 23.6) has one test per Exit_Status row;
//! these go through the cases of each row.
//!
//! The pipeline runs with the test kit's mock Verus_Driver and mock solver
//! in a temporary crate directory, which is the run's current directory. The
//! usage-error rows also run the real `verus-cov` binary, so that its process
//! exit codes are checked.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};
use verus_cov_cli::args::OptionName;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_cli::pipeline::{self, Context, Prepared, Tools};
use verus_cov_core::budget::SimulatedClock;
use verus_cov_core::driver_api::{
    DriverConfig, HypothesisMap, PreflightError, QueryAccess, RawFailedObligation, RawObligation,
    SolverVersions, VerusDriver, VerusResult,
};
use verus_cov_core::solver_api::{
    Label, LabelSet, QueryError, QueryRef, SolverProvider, SolverSession,
};
use verus_cov_model::check::CheckKind;
use verus_cov_model::defaults::{
    COST_MULTIPLIER, MINIMUM_RESOURCE_LIMIT, REPORT_OUTPUT_PATH, SHRINKING_ENABLED, SOLVER_SEED,
    TIME_BUDGET, TimeBudgetSetting,
};
use verus_cov_model::ids::ObligationId;
use verus_cov_model::obligation::ObligationKind;
use verus_cov_model::report::{CoverageReport, RecordedArgument, ResultStatus};
use verus_cov_model::source::{SourceModel, SpanCandidates};
use verus_cov_report::parser::parse_report;
use verus_cov_report::schema::{SCHEMA_VERSION, validator};
use verus_cov_testkit::mock_driver::{MockQueryAccess, MockVerusDriver};
use verus_cov_testkit::mock_solver::{MockSolver, Scripted, SessionScript};
use verus_cov_verus::preflight::PreflightFailure;
use verus_cov_verus::runner::{CaptureDir, RunOutcome, classify};
use verus_cov_verus::source_model::{ExtractConfig, FsReader, extract};
use verus_cov_verus::unsupported_args::find_denied_arguments;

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

/// The Initial_Check's resources in the verified scripts: the Baseline_Cost.
const BASELINE: u64 = 50_000;

/// The Verus run of the verified scripts: the D-2 default budget is 6 × this.
const VERUS_RUN: Duration = Duration::from_secs(10);

/// A pre-existing report file's content: not JSON, not UTF-8.
const PREVIOUS: &[u8] = b"previous report \xff\xfe\n";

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

/// A solver that must never be asked for a session.
struct NoSolver;

impl SolverProvider for NoSolver {
    fn open(&mut self, query: QueryRef<'_>) -> Result<Box<dyn SolverSession>, QueryError> {
        panic!("a Check was started: {query:?}");
    }
}

/// The mock tools: a scripted preflight, the mock driver, and either the
/// mock solver or [`NoSolver`].
struct MockTools {
    refuse: Option<PreflightFailure>,
    driver: MockVerusDriver,
    solver: Option<MockSolver>,
    prepared: AtomicUsize,
    solvers: AtomicUsize,
}

impl MockTools {
    fn new(driver: MockVerusDriver, solver: MockSolver) -> Self {
        Self {
            refuse: None,
            driver,
            solver: Some(solver),
            prepared: AtomicUsize::new(0),
            solvers: AtomicUsize::new(0),
        }
    }

    /// Tools whose solver panics on the first Check.
    fn without_solver(driver: MockVerusDriver) -> Self {
        Self {
            solver: None,
            ..Self::new(driver, MockSolver::new())
        }
    }

    fn refusing(f: PreflightFailure) -> Self {
        Self {
            refuse: Some(f),
            ..Self::new(MockVerusDriver::new(), MockSolver::new())
        }
    }

    fn calls(&self) -> usize {
        self.solver.as_ref().map_or(0, |s| s.calls().len())
    }

    /// Neither Verus nor the solver ran.
    fn nothing_ran(&self) -> bool {
        self.driver.runs().is_empty()
            && self.calls() == 0
            && self.solvers.load(Ordering::SeqCst) == 0
    }
}

impl Tools for MockTools {
    fn prepare(&self, _verus_args: &[OsString]) -> Result<Prepared<'_>, PreflightFailure> {
        self.prepared.fetch_add(1, Ordering::SeqCst);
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
        self.solvers.fetch_add(1, Ordering::SeqCst);
        match &self.solver {
            Some(s) => Box::new(s.clone()),
            None => Box::new(NoSolver),
        }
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

    fn model(&self) -> SourceModel {
        let mut cfg = ExtractConfig::new(self.path("src/lib.rs"));
        cfg.dep_info_files = Some(vec![self.path("src/lib.rs")]);
        extract(&cfg, &FsReader).model
    }

    /// Every file and directory under the crate, with its bytes (`None` for
    /// a directory), relative to the crate directory.
    fn snapshot(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                let rel = p.strip_prefix(root).unwrap().to_path_buf();
                if p.is_dir() {
                    out.insert(rel, None);
                    walk(root, &p, out);
                } else {
                    out.insert(rel, Some(std::fs::read(&p).unwrap()));
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(self.dir.path(), self.dir.path(), &mut out);
        out
    }

    /// A pre-existing report file at `rel`, with an old modification time.
    fn previous_report(&self, rel: &str) -> SystemTime {
        let p = self.path(rel);
        std::fs::write(&p, PREVIOUS).unwrap();
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        std::fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(old)
            .unwrap();
        std::fs::metadata(&p).unwrap().modified().unwrap()
    }

    fn assert_previous_report(&self, rel: &str, modified: SystemTime) {
        let p = self.path(rel);
        assert_eq!(std::fs::read(&p).unwrap(), PREVIOUS, "{rel} changed");
        assert_eq!(
            std::fs::metadata(&p).unwrap().modified().unwrap(),
            modified,
            "{rel} was touched"
        );
    }
}

struct Outcome {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

impl Outcome {
    fn err(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
    fn out(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }
}

fn run_os(c: &Crate, tools: &MockTools, argv: &[OsString]) -> Outcome {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = pipeline::run(argv, tools, &c.ctx(), &mut out, &mut err);
    Outcome {
        status,
        stdout: out,
        stderr: err,
    }
}

fn run(c: &Crate, tools: &MockTools, argv: &[&str]) -> Outcome {
    let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
    run_os(c, tools, &argv)
}

fn read_report(path: &Path) -> CoverageReport {
    let bytes = std::fs::read(path).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let v = validator(SCHEMA_VERSION).unwrap();
    let errors: Vec<String> = v.iter_errors(&value).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "schema: {errors:?}");
    parse_report(&bytes).unwrap()
}

/// `add_one`'s postcondition with every element of the function labeled.
/// The Initial_Check consumes [`BASELINE`] and its core is the first Label;
/// without it the goal does not follow, so the one Shrink_Check is sat.
fn verified_driver(c: &Crate) -> (MockVerusDriver, MockSolver) {
    let model = c.model();
    let f = model
        .functions
        .iter()
        .find(|f| f.rust_path.ends_with("add_one"))
        .expect("add_one is in the model")
        .id
        .clone();
    let labels: BTreeMap<_, _> = model
        .elements
        .iter()
        .filter(|e| e.function.as_ref() == Some(&f))
        .enumerate()
        .map(|(i, e)| (e.id.clone(), Label::new(format!("cov%{i}"))))
        .collect();
    assert!(labels.len() >= 3, "{labels:?}");
    let all: LabelSet = labels.values().cloned().collect();
    let first: LabelSet = labels.values().take(1).cloned().collect();
    let o = ObligationId::new("add_one/post/0/0");
    let raw = RawObligation {
        id: o.clone(),
        goal_note: "postcondition not satisfied".into(),
        callee: None,
        kind: ObligationKind::Postcondition,
        owning_function: Some(f.clone()),
        goal_span: SpanCandidates::default(),
        pointer_width: None,
        normal_rlimit: Some(1_000_000),
    };
    let map = HypothesisMap {
        labels,
        unlabelable: BTreeMap::new(),
        unattributed_hypotheses: 0,
    };

    let mut solver = MockSolver::new();
    solver.default_script(
        SessionScript::new(all.clone())
            .on(all, Scripted::unsat().core(first).resources(BASELINE))
            .on(LabelSet::new(), Scripted::sat().resources(10))
            .otherwise(Scripted::unsat().resources(400)),
    );
    solver.with_clock(c.clock.clone());

    let mut driver = MockVerusDriver::new();
    let clock = c.clock.clone();
    driver.otherwise(move |_, _| {
        clock.advance(VERUS_RUN);
        let VerusResult::Verified(mut run) = verus_cov_testkit::mock_driver::verified(
            vec![raw.clone()],
            MockQueryAccess::new().hypotheses(o.clone(), map.clone()),
        ) else {
            unreachable!()
        };
        run.source_model = model.clone();
        run.function_rlimits.insert(f.clone(), 1_000_000);
        VerusResult::Verified(run)
    });
    (driver, solver)
}

fn failing_driver(c: &Crate) -> MockVerusDriver {
    let mut driver = MockVerusDriver::new();
    driver.result(VerusResult::VerificationFailed {
        failed: vec![RawFailedObligation {
            span: SpanCandidates::default(),
            message: "postcondition not satisfied".into(),
            verus_order: 0,
        }],
        source_model: c.model(),
    });
    driver
}

/// The Resource_Limit of a Confirmation_Check or Shrink_Check for the
/// Baseline_Cost [`BASELINE`] and this Cost_Multiplier (Requirement 8.12).
fn check_limit(multiplier: f64) -> u64 {
    MINIMUM_RESOURCE_LIMIT.max((multiplier * BASELINE as f64).ceil() as u64)
}

// ---------------------------------------------------------------------------
// Default_Settings (Requirement 1.3)
// ---------------------------------------------------------------------------

/// The settings a report shows, and what the run did with them.
#[derive(Debug, PartialEq)]
struct Settings {
    output: PathBuf,
    seed: u32,
    cost_multiplier: f64,
    shrinking: bool,
    time_budget: TimeBudgetSetting,
    in_effect: f64,
    /// The seed of every Check the solver saw.
    seeds: Vec<u32>,
    /// The Resource_Limit of every Confirmation_Check record.
    confirmation_limits: Vec<Option<u64>>,
    shrink_checks: usize,
}

/// Run a verified crate with `options` and read back the settings it used.
fn settings_of(options: &[&str]) -> Settings {
    let c = Crate::new();
    let (driver, solver) = verified_driver(&c);
    let tools = MockTools::new(driver, solver);
    let mut argv = options.to_vec();
    argv.push("src/lib.rs");
    let out = run(&c, &tools, &argv);
    assert_eq!(out.status, ExitStatus::Success, "{}", out.err());
    // The one report the run wrote names the output path.
    let written: Vec<PathBuf> = c
        .snapshot()
        .into_iter()
        .filter_map(|(p, b)| b.is_some().then_some(p))
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    assert_eq!(written.len(), 1, "{written:?}");
    let output = written[0].clone();
    let report = read_report(&c.path(output.to_str().unwrap()));
    let m = &report.run_metadata;
    let records = report.check_records.unwrap_or_default();
    Settings {
        output,
        seed: m.solver_seed,
        cost_multiplier: m.cost_multiplier,
        shrinking: m.shrinking_enabled,
        time_budget: m.time_budget_setting,
        in_effect: m.time_budget_in_effect_seconds,
        seeds: tools
            .solver
            .as_ref()
            .unwrap()
            .calls()
            .iter()
            .map(|c| c.seed)
            .collect(),
        confirmation_limits: records
            .iter()
            .filter(|r| r.kind == CheckKind::Confirmation)
            .map(|r| r.resource_limit)
            .collect(),
        shrink_checks: records
            .iter()
            .filter(|r| r.kind == CheckKind::Shrink)
            .count(),
    }
}

/// A change of the expected [`Settings`].
type Change = fn(&mut Settings);

fn defaults() -> Settings {
    Settings {
        output: PathBuf::from(REPORT_OUTPUT_PATH),
        seed: SOLVER_SEED,
        cost_multiplier: COST_MULTIPLIER,
        shrinking: SHRINKING_ENABLED,
        time_budget: TIME_BUDGET,
        // D-2: 10 × the Verus run, at most 30 minutes.
        in_effect: 10.0 * VERUS_RUN.as_secs_f64(),
        // Initial, Confirmation, one Shrink_Check, and the Precondition_Check
        // of `add_one`, whose requires clause makes it selected (6.1).
        seeds: vec![SOLVER_SEED; 4],
        confirmation_limits: vec![Some(check_limit(COST_MULTIPLIER))],
        shrink_checks: usize::from(SHRINKING_ENABLED),
    }
}

#[test]
fn absent_options_take_every_default_setting() {
    let got = settings_of(&[]);
    assert_eq!(got, defaults());
    // The defaults are the documented ones.
    assert_eq!(got.output, PathBuf::from("verus-cov-report.json"));
    assert_eq!(
        (got.seed, got.cost_multiplier, got.shrinking),
        (0, 3.0, true)
    );
    assert!(matches!(
        got.time_budget,
        TimeBudgetSetting::DerivedFromVerusTime { .. }
    ));
}

#[test]
fn each_supplied_option_replaces_only_its_own_default() {
    let rows: [(&str, Change); 5] = [
        ("--verus-cov-output=custom.json", |s| {
            s.output = PathBuf::from("custom.json")
        }),
        ("--verus-cov-seed=42", |s| {
            s.seed = 42;
            s.seeds = vec![42; 4];
        }),
        ("--verus-cov-cost-multiplier=5.5", |s| {
            s.cost_multiplier = 5.5;
            s.confirmation_limits = vec![Some(check_limit(5.5))];
        }),
        ("--verus-cov-shrinking=disabled", |s| {
            s.shrinking = false;
            s.shrink_checks = 0;
            s.seeds = vec![SOLVER_SEED; 3];
        }),
        ("--verus-cov-time-budget=1.5m", |s| {
            s.time_budget = TimeBudgetSetting::Seconds { seconds: 90.0 };
            s.in_effect = 90.0;
        }),
    ];
    for (option, change) in &rows {
        let mut want = defaults();
        change(&mut want);
        assert_eq!(settings_of(&[option]), want, "{option}");
    }
    // All five at once.
    let mut want = defaults();
    for (_, change) in &rows {
        change(&mut want);
    }
    want.seeds = vec![42; 3];
    let all: Vec<&str> = rows.iter().map(|(o, _)| *o).collect();
    assert_eq!(settings_of(&all), want);
}

// ---------------------------------------------------------------------------
// The malformed-option table (Requirements 1.4, 1.11)
// ---------------------------------------------------------------------------

/// The expected problem of one option in a usage error.
#[derive(Debug, Clone, Copy)]
enum Problem {
    Unrecognized,
    Missing,
    Duplicate,
    Invalid,
}

/// One malformed command line: its Verus_Cov_Options, and each option name
/// the message must name with its problem.
struct Row {
    tokens: Vec<OsString>,
    named: Vec<(&'static str, Problem)>,
}

fn row(tokens: &[&str], named: &[(&'static str, Problem)]) -> Row {
    Row {
        tokens: tokens.iter().map(OsString::from).collect(),
        named: named.to_vec(),
    }
}

fn malformed_rows() -> Vec<Row> {
    use Problem::*;
    let mut rows = vec![
        // Unrecognized names, including near misses.
        row(
            &["--verus-cov-nope=1"],
            &[("--verus-cov-nope", Unrecognized)],
        ),
        row(&["--verus-cov-"], &[("--verus-cov-", Unrecognized)]),
        row(&["--verus-cov-=3"], &[("--verus-cov-", Unrecognized)]),
        row(
            &["--verus-cov-Seed=1"],
            &[("--verus-cov-Seed", Unrecognized)],
        ),
        row(
            &["--verus-cov-seeds=1"],
            &[("--verus-cov-seeds", Unrecognized)],
        ),
        row(
            &["--verus-cov-seed-1"],
            &[("--verus-cov-seed-1", Unrecognized)],
        ),
    ];
    for o in OptionName::ALL {
        let flag: &'static str = o.flag().leak();
        // A missing value, with and without other options.
        rows.push(row(&[flag], &[(flag, Missing)]));
        // Supplied twice, even with the same accepted value.
        let good = match o {
            OptionName::Shrinking => "enabled",
            OptionName::CostMultiplier => "3",
            OptionName::TimeBudget => "10s",
            OptionName::SolverSeed => "1",
            OptionName::Jobs => "2",
            OptionName::Replaceable => "enabled",
            OptionName::Output => "r.json",
        };
        let twice: &'static str = format!("{flag}={good}").leak();
        rows.push(row(&[twice, twice], &[(flag, Duplicate)]));
        // Values outside the accepted values, and an empty value.
        let bad: &[&str] = match o {
            OptionName::Shrinking => &["", "yes", "Enabled", "on", "true", " enabled"],
            OptionName::CostMultiplier => &[
                "", "0", "0.0", "-1", "+2", "inf", "NaN", "1e3", "1.", ".5", "3x", "1_000",
            ],
            OptionName::TimeBudget => &[
                "", "0s", "0.0m", "10", "10x", "-5m", "1.5d", "m", "1h30m", "1.5.0s", " 5s", "5 s",
                "5S", "infs", "1e2s",
            ],
            OptionName::SolverSeed => &[
                "",
                "-1",
                "2147483648",
                "4294967296",
                "99999999999999999999",
                "1.5",
                "+1",
                " 1",
                "0x10",
            ],
            OptionName::Jobs => &["", "0", "-1", "1025", "1.5", "+2", " 2", "two", "0x2"],
            OptionName::Replaceable => &["", "yes", "Enabled", "on", "true", " enabled"],
            OptionName::Output => &[""],
        };
        for v in bad {
            let t: &'static str = format!("{flag}={v}").leak();
            rows.push(row(&[t], &[(flag, Invalid)]));
        }
    }
    // Every kind of problem on one command line: each is reported.
    rows.push(row(
        &[
            "--verus-cov-nope",
            "--verus-cov-seed=x",
            "--verus-cov-shrinking",
            "--verus-cov-output=a",
            "--verus-cov-output=b",
            "--verus-cov-time-budget=0s",
            "--verus-cov-cost-multiplier=-3",
        ],
        &[
            ("--verus-cov-nope", Unrecognized),
            ("--verus-cov-seed", Invalid),
            ("--verus-cov-shrinking", Missing),
            ("--verus-cov-output", Duplicate),
            ("--verus-cov-time-budget", Invalid),
            ("--verus-cov-cost-multiplier", Invalid),
        ],
    ));
    // A value that is not UTF-8 (Unix: any bytes may be an argument).
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        rows.push(Row {
            tokens: vec![OsString::from_vec(b"--verus-cov-seed=1\xff".to_vec())],
            named: vec![("--verus-cov-seed", Invalid)],
        });
    }
    rows
}

/// The message names each problem option with its problem, and the accepted
/// values of each recognized one.
fn assert_usage_message(stderr: &str, r: &Row) {
    for (name, problem) in &r.named {
        let line = stderr
            .lines()
            .map(|l| l.strip_prefix("verus-cov: ").unwrap_or(l))
            .find(|l| l.trim_start().starts_with(&format!("{name}:")))
            .unwrap_or_else(|| panic!("{name} not named in:\n{stderr}"));
        let what = match problem {
            Problem::Unrecognized => "unrecognized option",
            Problem::Missing => "missing value",
            Problem::Duplicate => "given more than once",
            Problem::Invalid => "is not accepted",
        };
        assert!(line.contains(what), "{line}");
        let recognized = name
            .strip_prefix("--verus-cov-")
            .and_then(OptionName::from_name);
        match recognized {
            Some(o) => assert!(
                line.contains(&format!("accepted values: {}", o.accepted_values())),
                "{line}"
            ),
            None => assert!(!line.contains("accepted values"), "{line}"),
        }
    }
    // Every recognized option is listed, so an unrecognized one can be fixed.
    for o in OptionName::ALL {
        assert!(
            stderr.contains(&o.flag()),
            "{} missing:\n{stderr}",
            o.flag()
        );
    }
}

#[test]
fn every_malformed_option_is_a_usage_error_before_anything_runs() {
    let rows = malformed_rows();
    assert!(rows.len() > 60, "{}", rows.len());
    for r in &rows {
        // One crate with a report file, one without: neither is written.
        for existing in [false, true] {
            let c = Crate::new();
            let modified = existing.then(|| c.previous_report(REPORT_OUTPUT_PATH));
            let before = c.snapshot();
            let (driver, solver) = verified_driver(&c);
            let tools = MockTools::new(driver, solver);
            let mut argv = r.tokens.clone();
            argv.push("src/lib.rs".into());
            let out = run_os(&c, &tools, &argv);
            let shown = format!("{:?}", r.tokens);
            assert_eq!(out.status, ExitStatus::UsageError, "{shown}: {}", out.err());
            assert!(out.stdout.is_empty(), "{shown}: summary {}", out.out());
            assert_usage_message(&out.err(), r);
            // No Verus run, no preflight, no Check, no file written.
            assert_eq!(tools.prepared.load(Ordering::SeqCst), 0, "{shown}");
            assert!(tools.nothing_ran(), "{shown}");
            assert_eq!(c.snapshot(), before, "{shown}");
            if let Some(m) = modified {
                c.assert_previous_report(REPORT_OUTPUT_PATH, m);
            }
        }
    }
}

#[test]
fn an_option_after_the_separator_is_not_checked() {
    let c = Crate::new();
    let (driver, solver) = verified_driver(&c);
    let tools = MockTools::new(driver, solver);
    let out = run(
        &c,
        &tools,
        &[
            "src/lib.rs",
            "--",
            "--verus-cov-nope",
            "--verus-cov-seed=-1",
        ],
    );
    assert_eq!(out.status, ExitStatus::Success, "{}", out.err());
    // They went to Verus, unchanged.
    assert_eq!(
        tools.driver.runs()[0].args,
        [
            OsString::from("src/lib.rs"),
            OsString::from("--verus-cov-nope"),
            OsString::from("--verus-cov-seed=-1"),
        ]
    );
}

// ---------------------------------------------------------------------------
// Verus's error output (Requirement 1.5)
// ---------------------------------------------------------------------------

/// Verus's error output, then one line of Verus_Cov's own.
fn assert_passed_through(out: &Outcome, verus_stderr: &[u8]) {
    assert_eq!(out.status, ExitStatus::VerusError);
    assert!(out.stdout.is_empty(), "summary: {}", out.out());
    assert!(
        out.stderr.starts_with(verus_stderr),
        "truncated or changed: {} of {} bytes kept",
        out.stderr
            .iter()
            .zip(verus_stderr)
            .take_while(|(a, b)| a == b)
            .count(),
        verus_stderr.len()
    );
    let rest = String::from_utf8_lossy(&out.stderr[verus_stderr.len()..]).into_owned();
    let rest = rest.strip_prefix('\n').unwrap_or(&rest);
    assert!(
        rest.starts_with("verus-cov: ") && rest.lines().count() == 1,
        "{rest:?}"
    );
}

#[test]
fn a_mebibyte_of_verus_error_output_is_passed_through_whole() {
    // Longer than any pipe or line buffer, multi-byte characters, very long
    // lines, no final newline, and a marker at the very end.
    let mut text = String::new();
    let mut i = 0;
    while text.len() < (1 << 20) + 17 {
        text.push_str(&format!("error[E{i:04}]: ünïcödé ✓ 𝔘 line {i}\n"));
        if i % 1000 == 0 {
            text.push_str(&"x".repeat(70_000));
            text.push('\n');
        }
        i += 1;
    }
    text.push_str("END-OF-VERUS-OUTPUT");
    for stderr in [text.clone(), format!("{text}\n"), String::new()] {
        let c = Crate::new();
        let modified = c.previous_report(REPORT_OUTPUT_PATH);
        let mut driver = MockVerusDriver::new();
        driver.result(VerusResult::VerusError {
            stderr: stderr.clone().into_bytes(),
        });
        let tools = MockTools::new(driver, MockSolver::new());
        let out = run(&c, &tools, &["src/lib.rs", "--bad-flag"]);
        assert_passed_through(&out, stderr.as_bytes());
        assert_eq!(tools.calls(), 0);
        assert_eq!(tools.solvers.load(Ordering::SeqCst), 0);
        c.assert_previous_report(REPORT_OUTPUT_PATH, modified);
    }
}

/// Verus's error output that is not UTF-8, classified by the runner as the
/// real driver does, then through the pipeline: nothing is cut off.
#[test]
fn verus_error_output_that_is_not_utf8_is_not_truncated() {
    let mut bytes = b"error: bad byte here -> \xff\xfe <- and a split char \xe2\x9c".to_vec();
    bytes.extend_from_slice(&[b'z'; 200_000]);
    bytes.extend_from_slice(b"\nEND\x80MARKER");
    let RunOutcome::VerusError { stderr } = classify(Some(1), b"not json", &bytes) else {
        panic!("not a Verus error");
    };
    let c = Crate::new();
    let mut driver = MockVerusDriver::new();
    assert_eq!(stderr, bytes, "the runner keeps Verus's bytes");
    driver.result(VerusResult::VerusError {
        stderr: stderr.clone(),
    });
    let tools = MockTools::new(driver, MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_passed_through(&out, &stderr);
    // Every valid part, the end marker included, is there; nothing is lost
    // after an invalid byte.
    let shown = out.err();
    for part in [
        "error: bad byte here -> ",
        " <- and a split char ",
        "MARKER",
    ] {
        assert!(shown.contains(part), "{part} missing");
    }
    assert!(shown.contains(&"z".repeat(200_000)));
}

/// Requirement 1.5, byte for byte: Verus's error output that is not UTF-8
/// reaches standard error unchanged, from the runner's classification
/// through the pipeline, with no U+FFFD substituted.
#[test]
fn verus_error_output_bytes_are_passed_through_unchanged() {
    let bytes = b"error: \xff\xfe end \xe2\x9c".to_vec();
    let RunOutcome::VerusError { stderr } = classify(Some(1), b"", &bytes) else {
        panic!("not a Verus error");
    };
    assert_eq!(stderr, bytes);
    let c = Crate::new();
    let mut driver = MockVerusDriver::new();
    driver.result(VerusResult::VerusError { stderr });
    let tools = MockTools::new(driver, MockSolver::new());
    let out = run(&c, &tools, &["src/lib.rs"]);
    assert_passed_through(&out, &bytes);
    assert_eq!(&out.stderr[..bytes.len()], &bytes[..]);
}

// ---------------------------------------------------------------------------
// No Check after a verification failure (Requirement 2.2)
// ---------------------------------------------------------------------------

#[test]
fn a_verification_failure_starts_no_check_with_any_options() {
    for options in [
        &[][..],
        &["--verus-cov-shrinking=enabled", "--verus-cov-seed=9"][..],
        &[
            "--verus-cov-shrinking=disabled",
            "--verus-cov-time-budget=1h",
            "--verus-cov-cost-multiplier=0.5",
        ][..],
    ] {
        let c = Crate::new();
        let tools = MockTools::without_solver(failing_driver(&c));
        let mut argv = options.to_vec();
        argv.push("src/lib.rs");
        let out = run(&c, &tools, &argv);
        assert_eq!(
            out.status,
            ExitStatus::VerificationFailure,
            "{options:?}: {}",
            out.err()
        );
        // The solver was never even built, so no Check of any kind ran.
        assert_eq!(tools.solvers.load(Ordering::SeqCst), 0, "{options:?}");
        let report = read_report(&c.path(REPORT_OUTPUT_PATH));
        assert_eq!(report.result_status, ResultStatus::VerificationFailed);
        assert!(report.check_records.is_none());
        assert!(report.obligations.is_none());
        let failed = report.failed_obligations.unwrap();
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].message, "postcondition not satisfied");
        // The summary is printed (2.5): the status, the count, the failure's
        // span (null here, shown as unmapped) and the report path.
        let summary = out.out();
        assert!(
            summary.starts_with("verus-cov: verification_failed"),
            "{summary}"
        );
        assert!(summary.contains("Failed obligations: 1"), "{summary}");
        assert!(summary.lines().any(|l| l.trim() == "unmapped"), "{summary}");
        assert!(summary.contains(REPORT_OUTPUT_PATH), "{summary}");
        assert!(out.stderr.is_empty(), "{}", out.err());
    }
}

// ---------------------------------------------------------------------------
// No summary for an error status (Requirement 18.6)
// ---------------------------------------------------------------------------

#[test]
fn no_error_status_prints_a_summary() {
    type Case = (
        &'static str,
        ExitStatus,
        fn(&Crate) -> (MockTools, Vec<&'static str>),
    );
    let cases: [Case; 9] = [
        ("usage error", ExitStatus::UsageError, |c| {
            let (d, s) = verified_driver(c);
            (
                MockTools::new(d, s),
                vec!["--verus-cov-seed=x", "src/lib.rs"],
            )
        }),
        ("verus error", ExitStatus::VerusError, |_| {
            let mut d = MockVerusDriver::new();
            d.result(VerusResult::VerusError {
                stderr: "error: nope".into(),
            });
            (MockTools::new(d, MockSolver::new()), vec!["src/lib.rs"])
        }),
        ("verus cannot start", ExitStatus::VerusError, |_| {
            let mut d = MockVerusDriver::new();
            d.result(VerusResult::CannotStartVerus {
                os_error: "Permission denied (os error 13)".into(),
            });
            (MockTools::new(d, MockSolver::new()), vec!["src/lib.rs"])
        }),
        (
            "denied argument",
            ExitStatus::UnsupportedConfiguration,
            |c| {
                let (d, s) = verified_driver(c);
                (MockTools::new(d, s), vec!["src/lib.rs", "--no-lifetime"])
            },
        ),
        (
            "unsupported version",
            ExitStatus::UnsupportedConfiguration,
            |_| {
                (
                    MockTools::refusing(PreflightFailure::UnsupportedVerus {
                        version: "0.0.1".into(),
                        commit: "abc".into(),
                    }),
                    vec!["src/lib.rs"],
                )
            },
        ),
        ("internal error", ExitStatus::InternalError, |c| {
            // No crate root file among the Verus_Arguments.
            let (d, s) = verified_driver(c);
            (MockTools::new(d, s), vec!["--crate-type=lib"])
        }),
        (
            "write failure, missing directory",
            ExitStatus::ReportWriteFailure,
            |c| {
                let (d, s) = verified_driver(c);
                (
                    MockTools::new(d, s),
                    vec!["--verus-cov-output=no/such/dir/r.json", "src/lib.rs"],
                )
            },
        ),
        (
            "write failure, source file",
            ExitStatus::ReportWriteFailure,
            |c| {
                let (d, s) = verified_driver(c);
                (
                    MockTools::new(d, s),
                    vec!["--verus-cov-output=src/lib.rs", "src/lib.rs"],
                )
            },
        ),
        (
            "write failure, directory",
            ExitStatus::ReportWriteFailure,
            |c| {
                std::fs::create_dir(c.path("out")).unwrap();
                let (d, s) = verified_driver(c);
                (
                    MockTools::new(d, s),
                    vec!["--verus-cov-output=out", "src/lib.rs"],
                )
            },
        ),
    ];
    for (name, want, setup) in cases {
        let c = Crate::new();
        let (tools, argv) = setup(&c);
        let out = run(&c, &tools, &argv);
        assert_eq!(out.status, want, "{name}: {}", out.err());
        assert!(out.stdout.is_empty(), "{name}: summary {}", out.out());
        assert!(
            out.err().lines().any(|l| l.starts_with("verus-cov: ")),
            "{name}: no reason given: {}",
            out.err()
        );
        assert_eq!(
            std::fs::read_to_string(c.path("src/lib.rs")).unwrap(),
            LIB_RS,
            "{name}"
        );
    }
    // The two statuses that do print one.
    let c = Crate::new();
    let (d, s) = verified_driver(&c);
    let out = run(&c, &MockTools::new(d, s), &["src/lib.rs"]);
    assert_eq!(out.status, ExitStatus::Success);
    assert!(out.out().starts_with("verus-cov: verified"));
    let c = Crate::new();
    let out = run(
        &c,
        &MockTools::without_solver(failing_driver(&c)),
        &["src/lib.rs"],
    );
    assert_eq!(out.status, ExitStatus::VerificationFailure);
    assert!(out.out().starts_with("verus-cov: verification_failed"));
}

// ---------------------------------------------------------------------------
// An existing report file is left as it was (Requirements 1.13, 20.7)
// ---------------------------------------------------------------------------

#[test]
fn unsupported_configurations_leave_an_existing_report_untouched() {
    let refusals = [
        PreflightFailure::UnsupportedVerus {
            version: "0.2025.01.01.0000000".into(),
            commit: "0000000".into(),
        },
        PreflightFailure::ReleaseNeedsPatch {
            version: "0.2026.10.04.426d8b0".into(),
            commit: "426d8b0".into(),
            verus: PathBuf::from("bin/verus"),
        },
        PreflightFailure::PatchMismatch {
            version: "0.2026.10.04.426d8b0.dirty".into(),
            commit: "426d8b0".into(),
            verus: PathBuf::from("bin/verus"),
            found: None,
        },
        PreflightFailure::PatchMismatch {
            version: "0.2026.10.04.426d8b0.dirty".into(),
            commit: "426d8b0".into(),
            verus: PathBuf::from("bin/verus"),
            found: Some("0".repeat(64)),
        },
        PreflightFailure::UnsupportedZ3 {
            version: "4.8.5".into(),
            z3_path: PathBuf::from("bin/z3"),
        },
        PreflightFailure::Detection(PreflightError::Z3VersionUnknown {
            reason: "no answer".into(),
        }),
    ];
    let denied: [&[&str]; 4] = [
        &["src/lib.rs", "--no-lifetime"],
        &["--log-dir", "x", "src/lib.rs"],
        &["src/lib.rs", "--no-erasure-check", "--profile"],
        &[
            "--verus-cov-seed=3",
            "src/lib.rs",
            "--no-external-by-default",
        ],
    ];
    for args in denied {
        let argv: Vec<OsString> = args.iter().map(OsString::from).collect();
        assert!(!find_denied_arguments(&argv).is_empty(), "{args:?}");
    }

    type Setup = Box<dyn Fn(&Crate) -> (MockTools, Vec<&'static str>)>;
    let mut setups: Vec<(String, Setup)> = Vec::new();
    for f in refusals {
        setups.push((
            format!("{f:?}"),
            Box::new(move |_| (MockTools::refusing(f.clone()), vec!["src/lib.rs"])),
        ));
    }
    for args in denied {
        setups.push((
            format!("{args:?}"),
            Box::new(move |c| {
                let (d, s) = verified_driver(c);
                (MockTools::new(d, s), args.to_vec())
            }),
        ));
    }
    for (name, setup) in &setups {
        // The default path and a given one.
        for output in [REPORT_OUTPUT_PATH, "given.json"] {
            let c = Crate::new();
            let modified = c.previous_report(output);
            let before = c.snapshot();
            let (tools, mut argv) = setup(&c);
            let flag: &'static str = format!("--verus-cov-output={output}").leak();
            argv.insert(0, flag);
            let out = run(&c, &tools, &argv);
            assert_eq!(
                out.status,
                ExitStatus::UnsupportedConfiguration,
                "{name}: {}",
                out.err()
            );
            assert!(out.stdout.is_empty(), "{name}");
            assert!(tools.nothing_ran(), "{name}");
            c.assert_previous_report(output, modified);
            assert_eq!(c.snapshot(), before, "{name}: a file was written");
        }
    }
}

// ---------------------------------------------------------------------------
// A failed write leaves nothing behind (Requirements 1.9, 1.13, 2.8)
// ---------------------------------------------------------------------------

/// The names of temporary report files in a directory.
fn temporaries(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp") || n.contains("verus-cov-"))
        .collect()
}

#[test]
fn a_failed_report_write_leaves_no_temporary_file() {
    // The output path is a directory: the temporary file is written and the
    // rename fails, in both report paths.
    for verified in [true, false] {
        let c = Crate::new();
        std::fs::create_dir(c.path("out")).unwrap();
        std::fs::write(c.path("out/keep.txt"), "kept").unwrap();
        let before = c.snapshot();
        let tools = if verified {
            let (d, s) = verified_driver(&c);
            MockTools::new(d, s)
        } else {
            MockTools::without_solver(failing_driver(&c))
        };
        let out = run(&c, &tools, &["--verus-cov-output=out", "src/lib.rs"]);
        let want = if verified {
            ExitStatus::ReportWriteFailure
        } else {
            ExitStatus::VerificationFailure
        };
        assert_eq!(out.status, want, "{}", out.err());
        // The path as given and the operating-system error.
        let err = out.err();
        let line = err
            .lines()
            .find(|l| l.contains("cannot write the report to out"))
            .unwrap_or_else(|| panic!("{err}"));
        assert!(line.contains("os error"), "{line}");
        assert!(temporaries(c.dir.path()).is_empty(), "{:?}", c.snapshot());
        assert!(temporaries(&c.path("out")).is_empty());
        assert_eq!(c.snapshot(), before);
        // The verification failure still prints its summary (2.8).
        assert_eq!(out.stdout.is_empty(), verified);
    }
}

#[cfg(unix)]
#[test]
fn a_report_in_a_read_only_directory_is_left_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let c = Crate::new();
    std::fs::create_dir(c.path("ro")).unwrap();
    let modified = c.previous_report("ro/r.json");
    std::fs::set_permissions(c.path("ro"), std::fs::Permissions::from_mode(0o555)).unwrap();
    // Running as a user the permissions do not stop (root): nothing to test.
    if std::fs::write(c.path("ro/probe"), "").is_ok() {
        std::fs::set_permissions(c.path("ro"), std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!("skipped: the directory is writable despite its mode");
        return;
    }
    let (d, s) = verified_driver(&c);
    let tools = MockTools::new(d, s);
    let out = run(&c, &tools, &["--verus-cov-output=ro/r.json", "src/lib.rs"]);
    let listing = temporaries(&c.path("ro"));
    std::fs::set_permissions(c.path("ro"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(out.status, ExitStatus::ReportWriteFailure, "{}", out.err());
    assert!(out.stdout.is_empty());
    assert!(out.err().contains("ro/r.json"), "{}", out.err());
    assert!(out.err().contains("os error"), "{}", out.err());
    assert!(listing.is_empty(), "{listing:?}");
    c.assert_previous_report("ro/r.json", modified);
}

// ---------------------------------------------------------------------------
// The binary's exit codes (Requirement 1.7 through main.rs)
// ---------------------------------------------------------------------------

/// Runs the `verus-cov` binary in a fresh crate directory with an empty
/// search path, so no Verus can be found.
fn binary(c: &Crate, args: &[OsString]) -> std::process::Output {
    let empty = c.path("empty-path");
    std::fs::create_dir_all(&empty).unwrap();
    Command::new(env!("CARGO_BIN_EXE_verus-cov"))
        .args(args)
        .current_dir(c.dir.path())
        .env("PATH", &empty)
        .env_remove("VERUS_Z3_PATH")
        .output()
        .unwrap()
}

#[test]
fn the_binary_exits_with_the_usage_error_code() {
    for r in malformed_rows() {
        let c = Crate::new();
        let modified = c.previous_report(REPORT_OUTPUT_PATH);
        let mut argv = r.tokens.clone();
        argv.push("src/lib.rs".into());
        let before = c.snapshot();
        let out = binary(&c, &argv);
        let shown = format!("{:?}", r.tokens);
        assert_eq!(
            out.status.code(),
            Some(ExitStatus::UsageError.code()),
            "{shown}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stdout.is_empty(), "{shown}");
        assert_usage_message(&String::from_utf8_lossy(&out.stderr), &r);
        let mut after = c.snapshot();
        after.remove(Path::new("empty-path"));
        assert_eq!(after, before, "{shown}");
        c.assert_previous_report(REPORT_OUTPUT_PATH, modified);
    }
}

#[test]
fn the_binary_exits_with_the_preflight_codes() {
    // A denied argument is refused before Verus is looked for.
    let c = Crate::new();
    let modified = c.previous_report(REPORT_OUTPUT_PATH);
    let out = binary(&c, &["src/lib.rs".into(), "--no-lifetime".into()]);
    assert_eq!(
        out.status.code(),
        Some(ExitStatus::UnsupportedConfiguration.code()),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("--no-lifetime"));
    c.assert_previous_report(REPORT_OUTPUT_PATH, modified);

    // Valid options and no Verus on the search path: Verus_Error.
    let out = binary(
        &c,
        &[
            "--verus-cov-seed=5".into(),
            "src/lib.rs".into(),
            "--".into(),
            "--verus-cov-nope".into(),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(ExitStatus::VerusError.code()),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("PATH"));
    c.assert_previous_report(REPORT_OUTPUT_PATH, modified);
}
