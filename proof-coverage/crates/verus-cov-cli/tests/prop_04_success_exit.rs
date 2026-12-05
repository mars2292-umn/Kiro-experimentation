// Feature: verus-cov, Property 4: A verified, written run yields Success regardless of report contents
//
// For all completed analyses of a verifying crate whose report was written,
// the CLI returns the Success Exit_Status no matter how many Diagnostics,
// Vacuity_Warnings, Instrumentation_Divergences, or Assumed_Necessary
// statuses occur, the Coverage_Ratio values, or whether the Time_Budget was
// exhausted.
// Validates: Requirements 1.6
//
// Each case runs the whole pipeline (`pipeline::run`) on a temporary crate
// directory with the test kit's mock Verus_Driver and mock solver. The
// generator varies what the report will hold, never whether Verus verified
// or whether the report can be written:
//
// - a G-source SourceModel (modules, functions of every mode and form,
//   attributes, assume sites, trait links, unowned elements, span candidates
//   inside, outside and beyond the Source_Files), whose files are written
//   with random lengths, so some spans resolve and others give Diagnostics;
// - 0 to 7 obligations of every kind, owned by a model function or by none,
//   with random Labels, unlabelable elements and Unattributed_Hypotheses,
//   some whose hypotheses or session are unavailable, and a scripted solver
//   whose Initial, Confirmation and Shrink_Checks return every Check result
//   (unsat with any core, sat, unknown, resource limit exceeded, solver
//   error, stopped) with random consumption and durations;
// - unsupported constructs (Requirement 11.7), trait-inherited requires,
//   function resource limits, Precondition_Check results;
// - every valid Verus_Cov_Option value or its default (a Verus time of 0
//   gives a zero D-2 Time_Budget, a tiny supplied budget runs out mid-pass),
//   output paths, and Verus function filters that make functions
//   Not_Verified.
//
// A self-test counts how often the report features the property names occur
// over a fixed-seed sample, so the property is not satisfied by a generator
// that never produces them, and a contrast test shows the other statuses do
// occur when their cause is present.

use proptest::prelude::*;
use proptest::sample::Index;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_cli::pipeline::{self, Context, Prepared, Tools};
use verus_cov_core::budget::SimulatedClock;
use verus_cov_core::driver_api::{
    DriverConfig, HypothesisMap, PreflightError, QueryAccess, RawFailedObligation, RawObligation,
    SolverVersions, UnsupportedConstruct, VerifiedRun, VerusDriver, VerusResult,
};
use verus_cov_core::solver_api::{Label, LabelSet, QueryError, SolverProvider};
use verus_cov_model::check::CheckResult;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::ObligationKind;
use verus_cov_model::report::{CoverageReport, RecordedArgument, ResultStatus};
use verus_cov_model::source::{SourceModel, SpanCandidates};
use verus_cov_model::status::ElementStatus;
use verus_cov_report::parser::parse_report;
use verus_cov_report::schema::{SCHEMA_VERSION, validator};
use verus_cov_testkit::gen_source::{
    CandidatesSeed, OUTSIDE_FILES, any_source_model, candidates_seed,
};
use verus_cov_testkit::mock_driver::{MockQueryAccess, pinned_versions};
use verus_cov_testkit::mock_solver::{MockSolver, QueryKey, Scripted, SessionScript};
use verus_cov_verus::preflight::PreflightFailure;
use verus_cov_verus::runner::CaptureDir;

// ---------------------------------------------------------------------------
// Tools
// ---------------------------------------------------------------------------

/// A Verus_Driver that returns one result, after moving the clock by the
/// Verus time.
struct CaseDriver {
    added: Vec<RecordedArgument>,
    result: Mutex<Option<VerusResult>>,
    clock: SimulatedClock,
    verus_time: Duration,
}

impl CaseDriver {
    fn new(result: VerusResult, clock: &SimulatedClock, verus_time: Duration) -> Self {
        Self {
            added: Vec::new(),
            result: Mutex::new(Some(result)),
            clock: clock.clone(),
            verus_time,
        }
    }
}

impl VerusDriver for CaseDriver {
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError> {
        Ok(pinned_versions())
    }
    fn added_arguments(&self, _verus_args: &[OsString]) -> Vec<RecordedArgument> {
        self.added.clone()
    }
    fn run(&self, _verus_args: &[OsString], _cfg: &DriverConfig) -> VerusResult {
        self.clock.advance(self.verus_time);
        self.result.lock().unwrap().take().expect("Verus runs once")
    }
}

/// Forwards to the borrowed driver.
struct Fwd<'a>(&'a CaseDriver);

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

/// A preflight that passes, the case's driver and the mock solver.
struct CaseTools {
    driver: CaseDriver,
    solver: MockSolver,
}

impl Tools for CaseTools {
    fn prepare(&self, _verus_args: &[OsString]) -> Result<Prepared<'_>, PreflightFailure> {
        let versions = self
            .driver
            .detect_versions()
            .map_err(PreflightFailure::Detection)?;
        Ok(Prepared {
            versions,
            driver: Box::new(Fwd(&self.driver)),
            verus_time: Duration::from_millis(3),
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

/// Run the pipeline with `argv` in `dir`; the status and the outputs.
fn run_pipeline(
    dir: &Path,
    tools: &CaseTools,
    clock: &SimulatedClock,
    argv: &[OsString],
) -> (ExitStatus, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = pipeline::run(argv, tools, &context(dir, clock), &mut out, &mut err);
    (
        status,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

// ---------------------------------------------------------------------------
// The generated case
// ---------------------------------------------------------------------------

/// One Check's scripted outcome.
#[derive(Debug, Clone)]
struct OutcomeSeed {
    result: CheckResult,
    resources: u64,
    millis: u64,
}

impl OutcomeSeed {
    fn scripted(&self, core: Option<LabelSet>) -> Scripted {
        let s = Scripted::new(self.result)
            .resources(self.resources)
            .duration(Duration::from_millis(self.millis));
        match core {
            Some(c) => s.core(c),
            None => s,
        }
    }
}

/// Outcomes with every Check result; `unsat_weight` biases toward unsat.
fn outcome_seed(unsat_weight: u32) -> impl Strategy<Value = OutcomeSeed> {
    (
        prop_oneof![
            unsat_weight => Just(CheckResult::Unsat),
            3 => Just(CheckResult::Sat),
            2 => Just(CheckResult::Unknown),
            2 => Just(CheckResult::Incomplete),
            1 => Just(CheckResult::ResourceLimitExceeded),
            1 => Just(CheckResult::SolverError),
            1 => Just(CheckResult::Stopped),
        ],
        prop_oneof![3 => 1u64..10_000, 1 => 1u64..5_000_000],
        prop_oneof![3 => 0u64..5, 1 => 0u64..3_000],
    )
        .prop_map(|(result, resources, millis)| OutcomeSeed {
            result,
            resources,
            millis,
        })
}

/// How the obligation's query is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Access {
    Normal,
    /// The driver cannot give its HypothesisMap.
    NoHypotheses,
    /// The solver cannot open its session.
    NoSession,
}

#[derive(Debug, Clone)]
struct ObSeed {
    owner: Option<Index>,
    kind: ObligationKind,
    note: Index,
    goal: CandidatesSeed,
    rlimit: Option<u64>,
    pointer_width: Option<u8>,
    labeled: Vec<Index>,
    unlabelable: Vec<Index>,
    unattributed: usize,
    access: Access,
    initial: OutcomeSeed,
    core_mask: Vec<bool>,
    confirmation: OutcomeSeed,
    shrinks: Vec<(Vec<bool>, OutcomeSeed)>,
    fallback: OutcomeSeed,
}

const NOTES: [&str; 6] = [
    "postcondition not satisfied",
    "assertion failed",
    "invariant not satisfied at end of loop body",
    "precondition not satisfied",
    "possible arithmetic underflow/overflow",
    "decreases not satisfied at call",
];

const CONSTRUCTS: [&str; 3] = [
    "inline assembly",
    "an opaque proc macro",
    "a bit-vector body",
];

fn ob_seed() -> impl Strategy<Value = ObSeed> {
    let ids = (
        prop::option::weighted(0.85, any::<Index>()),
        prop::sample::select(ObligationKind::ALL.to_vec()),
        any::<Index>(),
        candidates_seed(),
        prop::option::weighted(0.7, 1u64..50_000_000),
        prop_oneof![2 => Just(None), 1 => Just(Some(32u8)), 1 => Just(Some(64u8))],
    );
    let attribution = (
        prop::collection::vec(any::<Index>(), 0..6),
        prop_oneof![4 => Just(vec![]), 1 => prop::collection::vec(any::<Index>(), 1..3)],
        prop_oneof![5 => Just(0usize), 1 => 1usize..3],
        prop_oneof![
            18 => Just(Access::Normal),
            1 => Just(Access::NoHypotheses),
            1 => Just(Access::NoSession),
        ],
    );
    let checks = (
        outcome_seed(10),
        prop::collection::vec(any::<bool>(), 6),
        outcome_seed(8),
        prop::collection::vec(
            (prop::collection::vec(any::<bool>(), 6), outcome_seed(3)),
            0..4,
        ),
        outcome_seed(3),
    );
    (ids, attribution, checks).prop_map(
        |(
            (owner, kind, note, goal, rlimit, pointer_width),
            (labeled, unlabelable, unattributed, access),
            (initial, core_mask, confirmation, shrinks, fallback),
        )| ObSeed {
            owner,
            kind,
            note,
            goal,
            rlimit,
            pointer_width,
            labeled,
            unlabelable,
            unattributed,
            access,
            initial,
            core_mask,
            confirmation,
            shrinks,
            fallback,
        },
    )
}

/// A Verus function filter (Requirement 6.10): the functions it leaves out
/// are Not_Verified.
#[derive(Debug, Clone, Copy)]
enum FilterSeed {
    None,
    NoVerify,
    Root,
    Module(Index),
    RootFunction(Index),
}

#[derive(Debug, Clone)]
struct Options {
    shrinking: Option<&'static str>,
    cost: Option<&'static str>,
    budget: Option<&'static str>,
    seed: Option<u32>,
    /// 0: the default path; 1: `out.json`; 2: `reports/r.json`.
    output: u8,
}

fn options() -> impl Strategy<Value = Options> {
    (
        prop::option::of(prop::sample::select(vec!["enabled", "disabled"])),
        prop::option::of(prop::sample::select(vec!["0.5", "1", "3", "10.25"])),
        prop_oneof![
            3 => Just(None),
            1 => prop::sample::select(vec!["0.001s", "0.05s", "1s", "90s", "2m", "1h"]).prop_map(Some),
        ],
        prop::option::of(prop_oneof![
            Just(0u32),
            Just(2_147_483_647u32),
            0u32..=2_147_483_647
        ]),
        0u8..3,
    )
        .prop_map(|(shrinking, cost, budget, seed, output)| Options {
            shrinking,
            cost,
            budget,
            seed,
            output,
        })
}

#[derive(Debug, Clone)]
struct Case {
    model: SourceModel,
    obligations: Vec<ObSeed>,
    unsupported: Vec<(Index, Index, CandidatesSeed)>,
    outside_requires: Vec<(Index, usize)>,
    rlimits: Vec<(Index, u64)>,
    precondition: OutcomeSeed,
    /// The Verus run's simulated time; 0 gives a zero D-2 Time_Budget.
    verus_ms: u64,
    options: Options,
    filter: FilterSeed,
    /// Lines in each Source_File, in `source_files` order; `None` leaves a
    /// file other than the crate root unwritten.
    file_lines: Vec<Option<u32>>,
    adds_arguments: bool,
}

fn case() -> impl Strategy<Value = Case> {
    (
        any_source_model(),
        prop::collection::vec(ob_seed(), 0..8),
        prop_oneof![
            3 => Just(vec![]),
            1 => prop::collection::vec((any::<Index>(), any::<Index>(), candidates_seed()), 1..3),
        ],
        prop::collection::vec((any::<Index>(), 1usize..3), 0..2),
        prop::collection::vec((any::<Index>(), 1u64..50_000_000), 0..4),
        outcome_seed(9),
    )
        .prop_flat_map(
            |(model, obligations, unsupported, outside_requires, rlimits, precondition)| {
                let files = model.source_files.len();
                (
                    Just((
                        model,
                        obligations,
                        unsupported,
                        outside_requires,
                        rlimits,
                        precondition,
                    )),
                    prop_oneof![1 => Just(0u64), 4 => 1u64..30_000],
                    options(),
                    prop_oneof![
                        5 => Just(FilterSeed::None),
                        1 => Just(FilterSeed::NoVerify),
                        1 => Just(FilterSeed::Root),
                        1 => any::<Index>().prop_map(FilterSeed::Module),
                        1 => any::<Index>().prop_map(FilterSeed::RootFunction),
                    ],
                    prop::collection::vec(prop::option::weighted(0.9, 0u32..260), files..=files),
                    any::<bool>(),
                )
            },
        )
        .prop_map(
            |(
                (model, obligations, unsupported, outside_requires, rlimits, precondition),
                verus_ms,
                options,
                filter,
                file_lines,
                adds_arguments,
            )| Case {
                model,
                obligations,
                unsupported,
                outside_requires,
                rlimits,
                precondition,
                verus_ms,
                options,
                filter,
                file_lines,
                adds_arguments,
            },
        )
}

// ---------------------------------------------------------------------------
// Building and running a case
// ---------------------------------------------------------------------------

fn pick<'a, T>(items: &'a [T], i: &Index) -> Option<&'a T> {
    (!items.is_empty()).then(|| &items[i.index(items.len())])
}

/// The function's name relative to its module, as Verus's filter reads it.
fn relative_name(rust_path: &str, module_path: &str) -> String {
    rust_path
        .strip_prefix(module_path)
        .and_then(|r| r.strip_prefix("::"))
        .unwrap_or(rust_path)
        .to_owned()
}

fn crate_relative(module_path: &str) -> Option<&str> {
    module_path.strip_prefix("crate::")
}

/// The command line: options, the crate root, the filter.
fn command_line(c: &Case) -> (Vec<OsString>, String) {
    let o = &c.options;
    let mut v: Vec<String> = Vec::new();
    if let Some(s) = o.shrinking {
        v.push(format!("--verus-cov-shrinking={s}"));
    }
    if let Some(m) = o.cost {
        v.push(format!("--verus-cov-cost-multiplier={m}"));
    }
    if let Some(b) = o.budget {
        v.push(format!("--verus-cov-time-budget={b}"));
    }
    if let Some(s) = o.seed {
        v.push(format!("--verus-cov-seed={s}"));
    }
    let output = match o.output {
        0 => "verus-cov-report.json".to_owned(),
        1 => {
            v.push("--verus-cov-output=out.json".into());
            "out.json".to_owned()
        }
        _ => {
            v.push("--verus-cov-output=reports/r.json".into());
            "reports/r.json".to_owned()
        }
    };
    v.push("src/lib.rs".into());
    v.push("--crate-type=lib".into());
    let functions = &c.model.functions;
    match c.filter {
        FilterSeed::None => {}
        FilterSeed::NoVerify => v.push("--no-verify".into()),
        FilterSeed::Root => v.push("--verify-root".into()),
        FilterSeed::Module(i) => {
            let modules: Vec<&str> = c
                .model
                .modules
                .iter()
                .filter_map(|m| crate_relative(&m.path))
                .collect();
            if let Some(m) = pick(&modules, &i) {
                v.push(format!("--verify-module={m}"));
            }
        }
        FilterSeed::RootFunction(i) => {
            let root: Vec<String> = functions
                .iter()
                .filter(|f| f.module_path == "crate")
                .map(|f| relative_name(&f.rust_path, &f.module_path))
                .collect();
            if let Some(name) = pick(&root, &i) {
                v.push("--verify-root".into());
                v.push(format!("--verify-function={name}"));
            }
        }
    }
    (v.into_iter().map(OsString::from).collect(), output)
}

/// The driver's verified run and the solver's scripts.
fn build(c: &Case) -> (VerifiedRun, MockSolver) {
    let model = &c.model;
    let elements: Vec<&ElementId> = model.elements.iter().map(|e| &e.id).collect();
    let functions: Vec<&FunctionId> = model.functions.iter().map(|f| &f.id).collect();

    let mut access = MockQueryAccess::new();
    let mut solver = MockSolver::new();
    let mut obligations = Vec::new();
    for (i, s) in c.obligations.iter().enumerate() {
        let id = ObligationId::new(format!("o{i}/{:?}/0/0", s.kind));
        let owner = s
            .owner
            .as_ref()
            .and_then(|x| pick(&functions, x))
            .cloned()
            .cloned();
        let files: Vec<String> = model
            .source_files
            .iter()
            .cloned()
            .chain(OUTSIDE_FILES.iter().map(|f| f.to_string()))
            .collect();
        obligations.push(RawObligation {
            id: id.clone(),
            goal_note: NOTES[s.note.index(NOTES.len())].to_owned(),
            callee: None,
            kind: s.kind,
            owning_function: owner,
            goal_span: s.goal.build(&files),
            pointer_width: s.pointer_width,
            normal_rlimit: s.rlimit,
        });

        // Distinct labeled elements, then unlabelable ones not labeled.
        let mut labels: BTreeMap<ElementId, Label> = BTreeMap::new();
        for x in &s.labeled {
            if let Some(e) = pick(&elements, x) {
                let n = labels.len();
                labels
                    .entry((*e).clone())
                    .or_insert_with(|| Label::new(format!("cov%{i}_{n}")));
            }
        }
        let mut unlabelable = BTreeMap::new();
        for x in &s.unlabelable {
            if let Some(e) = pick(&elements, x)
                && !labels.contains_key(*e)
            {
                unlabelable.insert((*e).clone(), "an opaque closure".to_owned());
            }
        }
        let all: LabelSet = labels.values().cloned().collect();
        let ordered: Vec<&Label> = labels.values().collect();
        let subset = |mask: &[bool]| -> LabelSet {
            ordered
                .iter()
                .zip(mask.iter().chain(std::iter::repeat(&false)))
                .filter(|(_, keep)| **keep)
                .map(|(l, _)| (*l).clone())
                .collect()
        };
        let core = subset(&s.core_mask);
        let mut script = SessionScript::new(all.clone());
        for (mask, outcome) in &s.shrinks {
            script = script.on(subset(mask), outcome.scripted(None));
        }
        // The Initial_Check's outcome wins when its enabled set equals the
        // core's.
        script = script
            .on(core.clone(), s.confirmation.scripted(None))
            .on(all, s.initial.scripted(Some(core)))
            .otherwise(s.fallback.scripted(None));
        solver.script(QueryKey::Obligation(id.clone()), script);

        let map = HypothesisMap {
            labels,
            unlabelable,
            unattributed_hypotheses: s.unattributed,
        };
        let unavailable = || QueryError::Unavailable {
            reason: "generated: unavailable".into(),
        };
        match s.access {
            Access::Normal => access = access.hypotheses(id, map),
            Access::NoHypotheses => access = access.fail_hypotheses(id, unavailable()),
            Access::NoSession => {
                access = access.hypotheses(id.clone(), map);
                solver.fail_open(QueryKey::Obligation(id), unavailable());
            }
        }
    }
    // Every Precondition_Check.
    solver.default_script(
        SessionScript::new(LabelSet::new()).otherwise(c.precondition.scripted(None)),
    );

    let files: Vec<String> = model
        .source_files
        .iter()
        .cloned()
        .chain(OUTSIDE_FILES.iter().map(|f| f.to_string()))
        .collect();
    let unsupported_constructs = c
        .unsupported
        .iter()
        .filter_map(|(f, k, span)| {
            Some(UnsupportedConstruct {
                function: (*pick(&functions, f)?).clone(),
                kind: CONSTRUCTS[k.index(CONSTRUCTS.len())].to_owned(),
                span: span.build(&files),
            })
        })
        .collect();
    let outside_trait_requires = c
        .outside_requires
        .iter()
        .filter_map(|(f, n)| Some(((*pick(&functions, f)?).clone(), *n)))
        .collect();
    let function_rlimits = c
        .rlimits
        .iter()
        .filter_map(|(f, n)| Some(((*pick(&functions, f)?).clone(), *n)))
        .collect();
    (
        VerifiedRun {
            source_model: model.clone(),
            obligations,
            function_rlimits,
            outside_trait_requires,
            unsupported_constructs,
            label_only_failures: Vec::new(),
            query_access: Box::new(access),
        },
        solver,
    )
}

/// A temporary crate directory holding the case's Source_Files.
fn crate_dir(c: &Case) -> CaptureDir {
    let dir = CaptureDir::new().unwrap();
    let line = "x".repeat(130);
    for (file, lines) in c.model.source_files.iter().zip(&c.file_lines) {
        let lines = match lines {
            Some(n) => *n,
            None if file != "src/lib.rs" => continue,
            None => 0,
        };
        let path = dir.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text: String = (0..lines).map(|_| format!("{line}\n")).collect();
        std::fs::write(path, text).unwrap();
    }
    if c.options.output == 2 {
        std::fs::create_dir(dir.path().join("reports")).unwrap();
    }
    dir
}

fn context(dir: &Path, clock: &SimulatedClock) -> Context {
    Context {
        cwd: dir.to_path_buf(),
        clock: Arc::new(clock.clone()),
        read_source: Arc::new(|p: &str| std::fs::read_to_string(p).ok()),
        platform_os: "testos".into(),
        platform_arch: "testarch".into(),
    }
}

struct Outcome {
    status: ExitStatus,
    stdout: String,
    stderr: String,
    /// The written report, schema-checked and parsed; `None` when no file.
    report: Option<CoverageReport>,
    output: String,
}

/// The report at `path`, which must validate against the schema and parse.
fn read_report(path: &Path) -> Option<CoverageReport> {
    let bytes = std::fs::read(path).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).expect("the report is JSON");
    let v = validator(SCHEMA_VERSION).unwrap();
    let errors: Vec<String> = v.iter_errors(&value).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "schema: {errors:?}");
    Some(parse_report(&bytes).expect("the Report_Parser reads the report"))
}

/// Run the pipeline on the case, in a fresh crate directory.
fn run_case(c: &Case) -> Outcome {
    let dir = crate_dir(c);
    let clock = SimulatedClock::new();
    let (run, mut solver) = build(c);
    solver.with_clock(clock.clone());
    let mut driver = CaseDriver::new(
        VerusResult::Verified(run),
        &clock,
        Duration::from_millis(c.verus_ms),
    );
    if c.adds_arguments {
        driver.added = vec![
            RecordedArgument::Text("--output-json".into()),
            RecordedArgument::Text("--error-format=json".into()),
        ];
    }
    let tools = CaseTools { driver, solver };
    let (argv, output) = command_line(c);
    let (status, stdout, stderr) = run_pipeline(dir.path(), &tools, &clock, &argv);
    let report = read_report(&dir.path().join(&output));
    Outcome {
        status,
        stdout,
        stderr,
        report,
        output,
    }
}

// ---------------------------------------------------------------------------
// The property
// ---------------------------------------------------------------------------

/// What Requirement 1.6 names, as the written report shows it.
#[derive(Debug, Default, Clone, Copy)]
struct Features {
    diagnostics: bool,
    vacuity_warnings: bool,
    divergences: bool,
    assumed: bool,
    budget_exhausted: bool,
    ratio_below_one: bool,
    ratio_one: bool,
    ratio_none: bool,
    no_obligations: bool,
    not_verified: bool,
    redundant_or_unused: bool,
}

fn features(r: &CoverageReport) -> Features {
    let statuses = r.element_statuses.as_deref().unwrap_or(&[]);
    let ratios: Vec<Option<f64>> = r
        .rollups
        .iter()
        .flat_map(|ro| ro.target_crate.counts.per_category.values())
        .map(|c| c.coverage_ratio)
        .collect();
    Features {
        diagnostics: !r.diagnostics.is_empty(),
        vacuity_warnings: r.vacuity_warnings.as_ref().is_some_and(|v| !v.is_empty()),
        divergences: r
            .instrumentation_divergences
            .as_ref()
            .is_some_and(|v| !v.is_empty()),
        assumed: statuses
            .iter()
            .any(|s| matches!(s.status, ElementStatus::Assumed { .. })),
        budget_exhausted: r.run_metadata.time_budget_exhausted,
        ratio_below_one: ratios.iter().any(|x| x.is_some_and(|x| x < 1.0)),
        ratio_one: ratios.contains(&Some(1.0)),
        ratio_none: ratios.contains(&None),
        no_obligations: r.obligations.as_ref().is_some_and(Vec::is_empty),
        not_verified: statuses
            .iter()
            .any(|s| matches!(s.status, ElementStatus::NotVerified { .. })),
        redundant_or_unused: statuses.iter().any(|s| {
            matches!(
                s.status,
                ElementStatus::Redundant | ElementStatus::Unused { .. }
            )
        }),
    }
}

/// The property's conclusion for one run whose report was written.
fn check_success(o: &Outcome) -> Result<(), TestCaseError> {
    let report = o
        .report
        .as_ref()
        .ok_or_else(|| TestCaseError::fail(format!("no report written: {}", o.stderr)))?;
    prop_assert_eq!(report.result_status, ResultStatus::Verified);
    prop_assert_eq!(o.status, ExitStatus::Success, "stderr: {}", o.stderr);
    // The summary was printed, and names the report.
    prop_assert!(o.stdout.starts_with("verus-cov: verified"), "{}", o.stdout);
    prop_assert!(o.stdout.contains(&o.output), "{}", o.stdout);
    prop_assert!(!o.stderr.contains("internal error"), "{}", o.stderr);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_verified_written_run_exits_success(c in case()) {
        let o = run_case(&c);
        check_success(&o)?;
    }
}

/// The generator reaches every feature Requirement 1.6 names, many times.
#[test]
fn the_generator_reaches_every_feature() {
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let cases = 256;
    for _ in 0..cases {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        let o = run_case(&c);
        assert_eq!(o.status, ExitStatus::Success, "{}", o.stderr);
        let f = features(o.report.as_ref().unwrap());
        for (name, on) in [
            ("diagnostics", f.diagnostics),
            ("vacuity warnings", f.vacuity_warnings),
            ("instrumentation divergences", f.divergences),
            ("assumed_necessary statuses", f.assumed),
            ("time budget exhausted", f.budget_exhausted),
            ("a coverage ratio below 1", f.ratio_below_one),
            ("a coverage ratio of 1", f.ratio_one),
            ("a null coverage ratio", f.ratio_none),
            ("no obligations", f.no_obligations),
            ("not_verified statuses", f.not_verified),
            ("redundant or unused statuses", f.redundant_or_unused),
            ("every feature at once", {
                f.diagnostics
                    && f.vacuity_warnings
                    && f.divergences
                    && f.assumed
                    && f.budget_exhausted
            }),
        ] {
            *counts.entry(name).or_insert(0) += usize::from(on);
        }
    }
    eprintln!("feature counts over {cases} cases: {counts:#?}");
    for (name, n) in &counts {
        let least = if *name == "every feature at once" {
            1
        } else {
            10
        };
        assert!(*n >= least, "{name}: {n} of {cases}");
    }
}

// ---------------------------------------------------------------------------
// Contrast: the other statuses occur when their cause is present
// ---------------------------------------------------------------------------

/// A fixed rich case: obligations with every kind of outcome.
fn rich_case() -> Case {
    let mut runner = TestRunner::deterministic();
    let strategy = case();
    loop {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        if c.obligations.len() >= 3 && c.model.elements.len() >= 3 {
            return c;
        }
    }
}

#[test]
fn other_statuses_occur_when_their_cause_is_present() {
    let base = rich_case();
    let clock = SimulatedClock::new();
    let verified = |c: &Case| {
        let (run, solver) = build(c);
        CaseTools {
            driver: CaseDriver::new(VerusResult::Verified(run), &clock, Duration::ZERO),
            solver,
        }
    };

    // The case itself, written: Success.
    let o = run_case(&base);
    assert_eq!(o.status, ExitStatus::Success, "{}", o.stderr);
    assert!(o.report.is_some());

    // The report's directory does not exist: Report_Write_Failure, no
    // summary, no file.
    let mut unwritable = base.clone();
    unwritable.options.output = 2;
    let dir = crate_dir(&unwritable);
    std::fs::remove_dir(dir.path().join("reports")).unwrap();
    let (argv, output) = command_line(&unwritable);
    let (status, stdout, _) = run_pipeline(dir.path(), &verified(&unwritable), &clock, &argv);
    assert_eq!(status, ExitStatus::ReportWriteFailure);
    assert!(stdout.is_empty());
    assert!(!dir.path().join(output).exists());

    // The output path names a Source_File: Report_Write_Failure, the file
    // unchanged.
    let dir = crate_dir(&base);
    let (mut argv, _) = command_line(&base);
    argv.insert(0, OsString::from("--verus-cov-output=src/lib.rs"));
    let before = std::fs::read(dir.path().join("src/lib.rs")).unwrap();
    let (status, stdout, _) = run_pipeline(dir.path(), &verified(&base), &clock, &argv);
    assert_eq!(status, ExitStatus::ReportWriteFailure);
    assert!(stdout.is_empty());
    assert_eq!(
        std::fs::read(dir.path().join("src/lib.rs")).unwrap(),
        before
    );

    // Verus reports a failure: Verification_Failure, with a report and no
    // Check.
    let dir = crate_dir(&base);
    let failing = CaseTools {
        driver: CaseDriver::new(
            VerusResult::VerificationFailed {
                failed: vec![RawFailedObligation {
                    span: SpanCandidates::default(),
                    message: "postcondition not satisfied".into(),
                    verus_order: 0,
                }],
                source_model: base.model.clone(),
            },
            &clock,
            Duration::ZERO,
        ),
        solver: MockSolver::new(),
    };
    let (argv, output) = command_line(&base);
    let (status, stdout, _) = run_pipeline(dir.path(), &failing, &clock, &argv);
    assert_eq!(status, ExitStatus::VerificationFailure);
    assert!(stdout.contains("verification_failed"), "{stdout}");
    let report = read_report(&dir.path().join(output)).unwrap();
    assert_eq!(report.result_status, ResultStatus::VerificationFailed);
    assert!(failing.solver.calls().is_empty());

    // Two different goals under one identifier: Internal_Error, no report.
    let dir = crate_dir(&base);
    let (mut run, solver) = build(&base);
    let mut twice = run.obligations.first().cloned().unwrap();
    twice.goal_note = "a different goal".into();
    run.obligations.push(twice);
    let tools = CaseTools {
        driver: CaseDriver::new(VerusResult::Verified(run), &clock, Duration::ZERO),
        solver,
    };
    let (argv, output) = command_line(&base);
    let (status, stdout, stderr) = run_pipeline(dir.path(), &tools, &clock, &argv);
    assert_eq!(status, ExitStatus::InternalError, "{stderr}");
    assert!(stdout.is_empty());
    assert!(!dir.path().join(output).exists());
}
