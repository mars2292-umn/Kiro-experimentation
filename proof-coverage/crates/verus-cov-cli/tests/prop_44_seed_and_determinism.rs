// Feature: verus-cov, Property 44: One seed to every Check, and deterministic reports modulo timing
//
// For all synthetic runs with a fixed seed and a deterministic oracle, every
// Check receives the configured Solver_Seed, and running the pipeline twice
// over the same input produces Coverage_Reports that are equal as JSON after
// all Timing_Fields are removed; the schema marks every Timing_Field and
// marks no resource-limit or resources-consumed field.
// Validates: Requirements 19.1, 19.5, 19.6
//
// Each case is a small generated crate (its SourceModel built by the real
// extraction), a scripted mock Verus_Driver and a mock solver whose every
// outcome is a fixed function of the enabled Label set, and a set of
// Verus_Cov_Options. The case runs through `pipeline::run` twice, in the same
// directory, with different clock behaviour: a different Verus time (so the
// D-2 default Time_Budget in effect differs), a different preflight time,
// different Check durations and a different number of Jobs (1, 2 or 4: the
// obligations run on that many workers). Everything else, the scripted
// resources included, is the same, as Requirement 19.5 assumes.
//
// The Timing_Fields removed before the comparison are listed in
// `TIMING_FIELDS` from the requirements (glossary Timing_Field: "a field that
// holds a wall-clock duration or timestamp"; 19.8, 22.2, 22.3 and the
// glossary Check_Record), not from the writer. `the_schema_marks_exactly_the_
// timing_fields` checks the schema marks exactly those (19.6).
//
// Requirement 19.5 holds only when neither report records that the
// Time_Budget was exhausted, since the budget's stop depends on wall-clock
// time. Most cases keep the Shrink_Checks far inside the budget; a "tight"
// tenth may exhaust it, and those pairs are compared only when neither run
// was stopped. The self-test counts how many pairs were compared.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_cli::pipeline::{self, Context, Prepared, Tools};
use verus_cov_core::budget::SimulatedClock;
use verus_cov_core::driver_api::{
    DriverConfig, HypothesisMap, PreflightError, QueryAccess, RawFailedObligation, RawObligation,
    SolverVersions, VerifiedRun, VerusDriver, VerusResult,
};
use verus_cov_core::solver_api::{Label, LabelSet, SolverProvider};
use verus_cov_model::defaults::SOLVER_SEED;
use verus_cov_model::ids::{ElementId, FunctionId, ObligationId};
use verus_cov_model::obligation::ObligationKind;
use verus_cov_model::report::RecordedArgument;
use verus_cov_model::source::{SourceModel, SpanCandidates};
use verus_cov_report::schema::{SCHEMA_VERSION, schema_value};
use verus_cov_testkit::mock_driver::{MockQueryAccess, MockVerusDriver};
use verus_cov_testkit::mock_solver::{CallKind, MockSolver, QueryKey, Scripted, SessionScript};
use verus_cov_verus::preflight::PreflightFailure;
use verus_cov_verus::runner::CaptureDir;
use verus_cov_verus::source_model::{ExtractConfig, FsReader, extract};

// ---------------------------------------------------------------------------
// The Timing_Fields, from the requirements
// ---------------------------------------------------------------------------

/// Where a Timing_Field sits in the report: an object of the report and a
/// field of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum At {
    /// `run_metadata` (schema `$defs/RunMetadata`).
    RunMetadata,
    /// Each element of `check_records` (schema `$defs/CheckRecord`).
    CheckRecord,
}

/// Every Timing_Field, with the requirement that makes it one.
const TIMING_FIELDS: [(At, &str, &str); 8] = [
    // 19.8: the Time_Budget in effect, in seconds, as a Timing_Field.
    (At::RunMetadata, "time_budget_in_effect_seconds", "19.8"),
    // 22.2: the wall-clock time of the Verus invocations, and of the run.
    (At::RunMetadata, "verus_wall_ms", "22.2"),
    (At::RunMetadata, "total_run_ms", "22.2"),
    // 22.3: the sums of the Check_Records' wall-clock durations, per kind.
    (At::RunMetadata, "sum_initial_ms", "22.3"),
    (At::RunMetadata, "sum_confirmation_ms", "22.3"),
    (At::RunMetadata, "sum_shrink_ms", "22.3"),
    (At::RunMetadata, "sum_precondition_ms", "22.3"),
    // Glossary Check_Record: each record's wall-clock duration.
    (At::CheckRecord, "duration_ms", "glossary Check_Record"),
];

/// Fields 19.6 names as not Timing_Fields.
const NOT_TIMING: [(At, &str); 3] = [
    (At::RunMetadata, "time_budget_setting"),
    (At::CheckRecord, "resource_limit"),
    (At::CheckRecord, "resources_consumed"),
];

/// The report with every Timing_Field removed. Panics when one is missing,
/// so a renamed field cannot slip through unremoved.
fn without_timing(mut report: serde_json::Value) -> serde_json::Value {
    let obj = report.as_object_mut().expect("a report is an object");
    for (at, field, _) in TIMING_FIELDS {
        match at {
            At::RunMetadata => {
                let m = obj["run_metadata"].as_object_mut().expect("run_metadata");
                assert!(m.remove(field).is_some(), "run_metadata.{field} missing");
            }
            At::CheckRecord => {
                // A verification_failed report has no Check_Records.
                if let Some(records) = obj
                    .get_mut("check_records")
                    .and_then(serde_json::Value::as_array_mut)
                {
                    for r in records {
                        let r = r.as_object_mut().expect("a Check_Record");
                        assert!(r.remove(field).is_some(), "check record {field} missing");
                    }
                }
            }
        }
    }
    report
}

/// The summary with the report path, which may differ (19.5), replaced.
fn summary_without_path(summary: &str, path: &str) -> String {
    summary.replace(path, "<report>")
}

// ---------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------

/// One function of the generated crate.
#[derive(Debug, Clone)]
struct FnSpec {
    /// 0, 1 or 2 requires clauses.
    requires: usize,
    extra_assert: bool,
}

/// How a Check whose enabled set lacks a needed Label ends.
#[derive(Debug, Clone, Copy)]
enum Fail {
    Sat,
    Unknown,
    Incomplete,
    ResourceLimit,
}

#[derive(Debug, Clone)]
struct OblSpec {
    function: usize,
    kind: ObligationKind,
    /// Which of the function's elements (up to the first five) are labeled.
    label_mask: u8,
    /// Which of the labeled elements the goal needs.
    needed_mask: u8,
    fail: Fail,
    /// The Initial_Check is not unsat (an Instrumentation_Divergence).
    diverges: bool,
    unattributed: usize,
    normal_rlimit: Option<u64>,
}

/// The clock behaviour of one run.
#[derive(Debug, Clone, Copy)]
struct Timing {
    verus_ms: u64,
    preflight_ms: u64,
    /// Every scripted Check duration is multiplied by this.
    scale: u32,
    /// The `--verus-cov-jobs` value: the report must not depend on it.
    jobs: usize,
}

#[derive(Debug, Clone)]
struct Case {
    functions: Vec<FnSpec>,
    obligations: Vec<OblSpec>,
    /// The Precondition_Check result per function, by index.
    preconditions: Vec<Fail>,
    /// Salt of the scripted resources and durations.
    salt: u64,
    seed: Option<u32>,
    shrinking: bool,
    cost_multiplier: &'static str,
    time_budget: Option<&'static str>,
    tight: bool,
    failed: bool,
    a: Timing,
    b: Timing,
}

const KINDS: [ObligationKind; 4] = [
    ObligationKind::Postcondition,
    ObligationKind::Assertion,
    ObligationKind::ArithmeticOverflow,
    ObligationKind::Unclassified,
];

fn fail_mode() -> impl Strategy<Value = Fail> {
    prop_oneof![
        Just(Fail::Sat),
        Just(Fail::Unknown),
        Just(Fail::Incomplete),
        Just(Fail::ResourceLimit)
    ]
}

fn timing(tight: bool) -> impl Strategy<Value = Timing> {
    let verus = if tight { 50u64..400 } else { 2_000u64..20_000 };
    (
        verus,
        0u64..60,
        1u32..=7,
        prop::sample::select(vec![1usize, 2, 4]),
    )
        .prop_map(|(verus_ms, preflight_ms, scale, jobs)| Timing {
            verus_ms,
            preflight_ms,
            scale,
            jobs,
        })
}

fn case() -> impl Strategy<Value = Case> {
    let functions = prop::collection::vec(
        (0usize..=2, any::<bool>()).prop_map(|(requires, extra_assert)| FnSpec {
            requires,
            extra_assert,
        }),
        1..=3,
    );
    (functions, any::<u64>(), 0u32..10).prop_flat_map(|(functions, salt, mode)| {
        let n = functions.len();
        let obligation = (
            0..n,
            prop::sample::select(KINDS.to_vec()),
            1u8..32,
            any::<u8>(),
            fail_mode(),
            prop::bool::weighted(0.1),
            prop_oneof![6 => Just(0usize), 1 => 1usize..=2],
            prop_oneof![Just(None), (100_000u64..2_000_000).prop_map(Some)],
        )
            .prop_map(
                |(function, kind, label_mask, needed_mask, fail, diverges, unattributed, rl)| {
                    OblSpec {
                        function,
                        kind,
                        label_mask,
                        needed_mask,
                        fail,
                        diverges,
                        unattributed,
                        normal_rlimit: rl,
                    }
                },
            );
        let tight = mode == 0;
        (
            Just(functions),
            prop::collection::vec(obligation, 1..=4),
            prop::collection::vec(fail_mode(), n),
            Just(salt),
            prop_oneof![Just(None), (0u32..=2_147_483_647).prop_map(Some)],
            prop::bool::weighted(0.8),
            prop::sample::select(vec!["3", "1", "0.5", "2.5"]),
            prop_oneof![3 => Just(None), 1 => prop::sample::select(vec!["1h", "30m"]).prop_map(Some)],
            Just(tight),
            Just(mode == 1 || mode == 2),
            timing(tight),
            timing(tight),
        )
            .prop_map(
                |(
                    functions,
                    obligations,
                    preconditions,
                    salt,
                    seed,
                    shrinking,
                    cost_multiplier,
                    time_budget,
                    tight,
                    failed,
                    a,
                    b,
                )| Case {
                    functions,
                    obligations,
                    preconditions,
                    salt,
                    seed,
                    shrinking,
                    cost_multiplier,
                    // A tight case keeps the default, derived from its short
                    // Verus time.
                    time_budget: if tight { None } else { time_budget },
                    tight,
                    failed,
                    a,
                    b,
                },
            )
    })
}

/// The crate's `src/lib.rs`.
fn lib_rs(functions: &[FnSpec]) -> String {
    let mut s = String::from("use vstd::prelude::*;\n\nverus! {\n\n");
    for (i, f) in functions.iter().enumerate() {
        s.push_str(&format!("fn f{i}(x: u8) -> (r: u8)\n"));
        if f.requires > 0 {
            s.push_str("    requires\n        x < 10,\n");
            if f.requires > 1 {
                s.push_str("        x < 20,\n");
            }
        }
        s.push_str("    ensures\n        r == x + 1,\n{\n    let y = x + 1;\n");
        s.push_str("    assert(y > x);\n");
        if f.extra_assert {
            s.push_str("    assert(y >= 1);\n");
        }
        s.push_str("    y\n}\n\n");
    }
    s.push_str("} // verus!\n");
    s
}

/// A deterministic value in `0..modulus` from the case's salt and a key.
fn mix(salt: u64, a: u64, b: u64, modulus: u64) -> u64 {
    let mut x =
        salt ^ a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x % modulus.max(1)
}

// ---------------------------------------------------------------------------
// The crate, the driver and the solver of a case
// ---------------------------------------------------------------------------

/// The parts of a case that do not depend on the run's timing.
struct Fixture {
    dir: CaptureDir,
    model: SourceModel,
    /// The model's function of each generated function.
    function_ids: Vec<FunctionId>,
    obligations: Vec<RawObligation>,
    maps: Vec<HypothesisMap>,
}

impl Fixture {
    fn new(case: &Case) -> Self {
        let dir = CaptureDir::new().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), lib_rs(&case.functions)).unwrap();
        let mut cfg = ExtractConfig::new(dir.path().join("src/lib.rs"));
        cfg.dep_info_files = Some(vec![dir.path().join("src/lib.rs")]);
        let model = extract(&cfg, &FsReader).model;
        let function_ids: Vec<FunctionId> = (0..case.functions.len())
            .map(|i| {
                model
                    .functions
                    .iter()
                    .find(|f| {
                        f.rust_path.ends_with(&format!("::f{i}")) || f.rust_path == format!("f{i}")
                    })
                    .unwrap_or_else(|| panic!("f{i} is in the model: {:?}", model.functions))
                    .id
                    .clone()
            })
            .collect();

        let mut obligations = Vec::new();
        let mut maps = Vec::new();
        for (k, o) in case.obligations.iter().enumerate() {
            let f = &function_ids[o.function];
            let elements: Vec<&ElementId> = model
                .elements
                .iter()
                .filter(|e| e.function.as_ref() == Some(f))
                .map(|e| &e.id)
                .take(5)
                .collect();
            let labels: BTreeMap<ElementId, Label> = elements
                .iter()
                .enumerate()
                .filter(|(i, _)| o.label_mask & (1 << i) != 0)
                .map(|(i, e)| ((*e).clone(), Label::new(format!("cov%{k}_{i}"))))
                .collect();
            maps.push(HypothesisMap {
                labels,
                unlabelable: BTreeMap::new(),
                unattributed_hypotheses: o.unattributed,
            });
            obligations.push(RawObligation {
                id: ObligationId::new(format!("lib::f{}/{:?}/{k}/0", o.function, o.kind)),
                goal_note: "goal".into(),
                callee: None,
                kind: o.kind,
                owning_function: Some(f.clone()),
                goal_span: SpanCandidates::default(),
                pointer_width: None,
                normal_rlimit: o.normal_rlimit,
            });
        }
        Self {
            dir,
            model,
            function_ids,
            obligations,
            maps,
        }
    }

    fn cwd(&self) -> &Path {
        self.dir.path()
    }
}

/// A Check's outcome by the case's oracle: unsat when every needed Label is
/// enabled, otherwise the obligation's failure mode.
fn obligation_script(case: &Case, k: usize, map: &HypothesisMap, scale: u32) -> SessionScript {
    let o = &case.obligations[k];
    let labels: Vec<Label> = map.labels.values().cloned().collect();
    let all: LabelSet = labels.iter().cloned().collect();
    let needed: LabelSet = labels
        .iter()
        .enumerate()
        .filter(|(i, _)| o.needed_mask & (1 << i) != 0)
        .map(|(_, l)| l.clone())
        .collect();
    let max_ms = if case.tight { 3_000 } else { 50 };
    let mut script = SessionScript::new(all.clone());
    for mask in 0u32..(1 << labels.len()) {
        let enabled: LabelSet = labels
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, l)| l.clone())
            .collect();
        let key = k as u64 * 64 + u64::from(mask);
        let outcome = if enabled == all && o.diverges {
            match o.fail {
                Fail::Sat => Scripted::sat(),
                _ => Scripted::unknown(),
            }
        } else if needed.is_subset(&enabled) {
            Scripted::unsat().core(needed.clone())
        } else {
            match o.fail {
                Fail::Sat => Scripted::sat(),
                Fail::Unknown => Scripted::unknown(),
                Fail::Incomplete => Scripted::incomplete(),
                Fail::ResourceLimit => Scripted::resource_limit_exceeded(),
            }
        };
        let resources = 1 + mix(case.salt, key, 1, 200_000);
        let ms = 1 + mix(case.salt, key, 2, max_ms);
        script = script.on(
            enabled,
            outcome
                .resources(resources)
                .duration(Duration::from_millis(ms * u64::from(scale))),
        );
    }
    script
}

fn precondition_script(case: &Case, i: usize, scale: u32) -> SessionScript {
    let key = 10_000 + i as u64;
    let outcome = match case.preconditions[i] {
        Fail::Sat => Scripted::sat(),
        Fail::Unknown => Scripted::unknown(),
        Fail::Incomplete => Scripted::incomplete(),
        Fail::ResourceLimit => Scripted::unsat(),
    };
    let ms = 1 + mix(case.salt, key, 2, 30);
    SessionScript::new(LabelSet::new()).otherwise(
        outcome
            .resources(1 + mix(case.salt, key, 1, 50_000))
            .duration(Duration::from_millis(ms * u64::from(scale))),
    )
}

/// Forwards to a borrowed mock driver.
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

struct MockTools {
    driver: MockVerusDriver,
    solver: MockSolver,
    preflight: Duration,
}

impl Tools for MockTools {
    fn prepare(&self, _verus_args: &[OsString]) -> Result<Prepared<'_>, PreflightFailure> {
        let versions = self
            .driver
            .detect_versions()
            .map_err(PreflightFailure::Detection)?;
        Ok(Prepared {
            versions,
            driver: Box::new(Fwd(&self.driver)),
            verus_time: self.preflight,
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

fn tools(case: &Case, fx: &Fixture, t: Timing, clock: &SimulatedClock) -> MockTools {
    let mut solver = MockSolver::new();
    for (k, o) in fx.obligations.iter().enumerate() {
        solver.script(
            QueryKey::Obligation(o.id.clone()),
            obligation_script(case, k, &fx.maps[k], t.scale),
        );
    }
    for (i, f) in fx.function_ids.iter().enumerate() {
        solver.script(
            QueryKey::Precondition(f.clone()),
            precondition_script(case, i, t.scale),
        );
    }
    solver.default_script(SessionScript::new(LabelSet::new()).otherwise(Scripted::unknown()));
    solver.with_clock(clock.clone());

    let mut driver = MockVerusDriver::new();
    driver.adds(["--output-json"]);
    let clock = clock.clone();
    let verus = Duration::from_millis(t.verus_ms);
    let model = fx.model.clone();
    if case.failed {
        driver.otherwise(move |_, _| {
            clock.advance(verus);
            VerusResult::VerificationFailed {
                failed: vec![RawFailedObligation {
                    span: SpanCandidates::default(),
                    message: "postcondition not satisfied".into(),
                    verus_order: 0,
                }],
                source_model: model.clone(),
            }
        });
    } else {
        let obligations = fx.obligations.clone();
        let maps = fx.maps.clone();
        let rlimits: BTreeMap<FunctionId, u64> = fx
            .function_ids
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 2 == 0)
            .map(|(_, f)| (f.clone(), 1_000_000))
            .collect();
        driver.otherwise(move |_, _| {
            clock.advance(verus);
            let mut access = MockQueryAccess::new();
            for (o, m) in obligations.iter().zip(&maps) {
                access = access.hypotheses(o.id.clone(), m.clone());
            }
            VerusResult::Verified(VerifiedRun {
                source_model: model.clone(),
                obligations: obligations.clone(),
                function_rlimits: rlimits.clone(),
                outside_trait_requires: BTreeMap::new(),
                unsupported_constructs: Vec::new(),
                label_only_failures: Vec::new(),
                query_access: Box::new(access),
            })
        });
    }
    MockTools {
        driver,
        solver,
        preflight: Duration::from_millis(t.preflight_ms),
    }
}

/// What one run produced.
struct RunOut {
    status: ExitStatus,
    stdout: String,
    stderr: String,
    report: serde_json::Value,
    /// (kind, query is a Precondition_Check, seed) of every Check the solver
    /// received.
    calls: Vec<(CallKind, bool, u32)>,
}

fn argv(case: &Case, jobs: usize, output: &str) -> Vec<OsString> {
    let mut v = vec![format!("--verus-cov-jobs={jobs}")];
    if let Some(seed) = case.seed {
        v.push(format!("--verus-cov-seed={seed}"));
    }
    if !case.shrinking {
        v.push("--verus-cov-shrinking=disabled".into());
    }
    v.push(format!(
        "--verus-cov-cost-multiplier={}",
        case.cost_multiplier
    ));
    if let Some(tb) = case.time_budget {
        v.push(format!("--verus-cov-time-budget={tb}"));
    }
    v.push(format!("--verus-cov-output={output}"));
    v.push("src/lib.rs".into());
    v.push("--crate-type=lib".into());
    v.into_iter().map(OsString::from).collect()
}

fn run_once(case: &Case, fx: &Fixture, t: Timing, output: &str) -> RunOut {
    let clock = SimulatedClock::new();
    let tools = tools(case, fx, t, &clock);
    let ctx = Context {
        cwd: fx.cwd().to_path_buf(),
        clock: Arc::new(clock),
        read_source: Arc::new(|p: &str| std::fs::read_to_string(p).ok()),
        platform_os: "testos".into(),
        platform_arch: "testarch".into(),
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = pipeline::run(
        &argv(case, t.jobs, output),
        &tools,
        &ctx,
        &mut out,
        &mut err,
    );
    let path: PathBuf = fx.cwd().join(output);
    let report = std::fs::read(&path)
        .ok()
        .map(|b| serde_json::from_slice(&b).expect("the report is JSON"))
        .unwrap_or(serde_json::Value::Null);
    RunOut {
        status,
        stdout: String::from_utf8(out).unwrap(),
        stderr: String::from_utf8(err).unwrap(),
        report,
        calls: tools
            .solver
            .calls()
            .into_iter()
            .map(|c| (c.kind, matches!(c.query, QueryKey::Precondition(_)), c.seed))
            .collect(),
    }
}

/// The number of Check_Records of each kind.
fn record_kinds(report: &serde_json::Value) -> BTreeMap<String, usize> {
    let mut m = BTreeMap::new();
    for r in report["check_records"].as_array().into_iter().flatten() {
        *m.entry(r["kind"].as_str().unwrap().to_owned()).or_insert(0) += 1;
    }
    m
}

// ---------------------------------------------------------------------------
// The property
// ---------------------------------------------------------------------------

/// What one case showed, for the self-test.
#[derive(Debug, Default)]
struct Seen {
    compared: bool,
    exhausted: bool,
    failed: bool,
    seed_given: bool,
    /// Calls by (kind, precondition) over both runs.
    initial: usize,
    with_labels: usize,
    precondition: usize,
    shrink_records: usize,
    confirmation_records: usize,
    /// The raw reports differed: timing really varied.
    raw_differ: bool,
    budget_in_effect_differs: bool,
}

fn check(case: &Case) -> Result<Seen, TestCaseError> {
    let fx = Fixture::new(case);
    let a = run_once(case, &fx, case.a, "a.json");
    let b = run_once(case, &fx, case.b, "b.json");
    let want_status = if case.failed {
        ExitStatus::VerificationFailure
    } else {
        ExitStatus::Success
    };
    prop_assert_eq!(a.status, want_status, "{}", a.stderr);
    prop_assert_eq!(b.status, want_status, "{}", b.stderr);
    let mut seen = Seen {
        failed: case.failed,
        seed_given: case.seed.is_some(),
        ..Seen::default()
    };

    // 19.1, 19.2: one seed for every Check, the option's or the documented
    // default, and the same in both runs.
    let seed = case.seed.unwrap_or(SOLVER_SEED);
    for (name, r) in [("a", &a), ("b", &b)] {
        for (kind, pre, s) in &r.calls {
            prop_assert_eq!(*s, seed, "run {}: {:?} precondition={}", name, kind, pre);
        }
        // 19.3: the report records the seed, in a verification_failed report
        // too.
        prop_assert_eq!(
            r.report["run_metadata"]["solver_seed"].as_u64(),
            Some(u64::from(seed)),
            "run {}",
            name
        );
        // Every Check the solver received is one Check_Record, by kind.
        let kinds = record_kinds(&r.report);
        let count = |k: &str| kinds.get(k).copied().unwrap_or(0);
        let initial = r
            .calls
            .iter()
            .filter(|c| c.0 == CallKind::InitialCheck)
            .count();
        let pre = r.calls.iter().filter(|c| c.1).count();
        let with_labels = r
            .calls
            .iter()
            .filter(|c| c.0 == CallKind::CheckWithLabels && !c.1)
            .count();
        prop_assert_eq!(count("initial"), initial, "run {}: {:?}", name, kinds);
        prop_assert_eq!(count("precondition"), pre, "run {}: {:?}", name, kinds);
        prop_assert_eq!(
            count("confirmation") + count("shrink"),
            with_labels,
            "run {}: {:?}",
            name,
            kinds
        );
        if case.failed {
            prop_assert!(r.calls.is_empty(), "run {}: a Check after a failure", name);
        }
        seen.initial += initial;
        seen.with_labels += with_labels;
        seen.precondition += pre;
        seen.shrink_records += count("shrink");
        seen.confirmation_records += count("confirmation");
    }

    let exhausted = |r: &RunOut| r.report["run_metadata"]["time_budget_exhausted"] == true;
    seen.exhausted = exhausted(&a) || exhausted(&b);
    seen.raw_differ = a.report != b.report;
    seen.budget_in_effect_differs = a.report["run_metadata"]["time_budget_in_effect_seconds"]
        != b.report["run_metadata"]["time_budget_in_effect_seconds"];
    if !seen.exhausted {
        // 19.5: equal as JSON once the Timing_Fields are removed.
        seen.compared = true;
        let (ra, rb) = (
            without_timing(a.report.clone()),
            without_timing(b.report.clone()),
        );
        if ra != rb {
            let diff = first_difference(&ra, &rb, String::new());
            return Err(TestCaseError::fail(format!(
                "reports differ outside the Timing_Fields at {diff}"
            )));
        }
        // The summary carries no time: equal apart from the report path.
        prop_assert_eq!(
            summary_without_path(&a.stdout, "a.json"),
            summary_without_path(&b.stdout, "b.json")
        );
    }
    Ok(seen)
}

/// The path and values of the first difference between two JSON values.
fn first_difference(a: &serde_json::Value, b: &serde_json::Value, at: String) -> String {
    use serde_json::Value;
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) if p == q => {}
                    (Some(p), Some(q)) => return first_difference(p, q, format!("{at}.{k}")),
                    (p, q) => return format!("{at}.{k}: {p:?} vs {q:?}"),
                }
            }
            format!("{at}: equal")
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                if p != q {
                    return first_difference(p, q, format!("{at}[{i}]"));
                }
            }
            format!("{at}: equal")
        }
        _ => format!("{at}: {a} vs {b}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn one_seed_for_every_check_and_reports_equal_modulo_timing(c in case()) {
        check(&c)?;
    }
}

// ---------------------------------------------------------------------------
// The schema marks exactly the Timing_Fields (19.6)
// ---------------------------------------------------------------------------

#[test]
fn the_schema_marks_exactly_the_timing_fields() {
    let schema = schema_value(SCHEMA_VERSION).unwrap();
    // The objects the Timing_Fields sit in.
    assert_eq!(
        schema["properties"]["run_metadata"]["$ref"],
        "#/$defs/RunMetadata"
    );
    assert_eq!(
        schema["properties"]["check_records"]["items"]["$ref"],
        "#/$defs/CheckRecord"
    );
    let def = |at: At| match at {
        At::RunMetadata => "RunMetadata",
        At::CheckRecord => "CheckRecord",
    };
    // Every marked field anywhere in the schema.
    let mut marked = BTreeSet::new();
    fn walk(v: &serde_json::Value, path: &mut Vec<String>, out: &mut BTreeSet<Vec<String>>) {
        match v {
            serde_json::Value::Object(m) => {
                for (k, x) in m {
                    path.push(k.clone());
                    if x.get("x-timing-field") == Some(&serde_json::Value::Bool(true)) {
                        out.insert(path.clone());
                    }
                    walk(x, path, out);
                    path.pop();
                }
            }
            serde_json::Value::Array(xs) => {
                for x in xs {
                    walk(x, path, out);
                }
            }
            _ => {}
        }
    }
    walk(&schema, &mut Vec::new(), &mut marked);
    let want: BTreeSet<Vec<String>> = TIMING_FIELDS
        .iter()
        .map(|(at, f, _)| {
            ["$defs", def(*at), "properties", f]
                .iter()
                .map(|s| s.to_string())
                .collect()
        })
        .collect();
    assert_eq!(marked, want);
    for (at, f) in NOT_TIMING {
        let field = &schema["$defs"][def(at)]["properties"][f];
        assert!(!field.is_null(), "{f} is in the schema");
        assert_ne!(
            field.get("x-timing-field"),
            Some(&serde_json::Value::Bool(true)),
            "{f}"
        );
    }
}

// ---------------------------------------------------------------------------
// Self-test: the generator reaches what the property is about
// ---------------------------------------------------------------------------

#[test]
fn the_generator_reaches_every_kind_of_check_and_compares_most_pairs() {
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let strategy = case();
    let mut totals = BTreeMap::<&str, usize>::new();
    let n = 80;
    for _ in 0..n {
        let c = strategy.new_tree(&mut runner).unwrap().current();
        let s = check(&c).unwrap_or_else(|e| panic!("{e}: {c:?}"));
        let mut add = |k: &'static str, v: usize| *totals.entry(k).or_insert(0) += v;
        add("compared", usize::from(s.compared));
        add("exhausted", usize::from(s.exhausted));
        add("failed", usize::from(s.failed));
        add("seed given", usize::from(s.seed_given));
        add("default seed", usize::from(!s.seed_given));
        add("initial checks", s.initial);
        add("labeled checks", s.with_labels);
        add("precondition checks", s.precondition);
        add("shrink records", s.shrink_records);
        add("confirmation records", s.confirmation_records);
        add("raw reports differ", usize::from(s.raw_differ));
        add(
            "budget in effect differs",
            usize::from(s.budget_in_effect_differs),
        );
    }
    eprintln!("{totals:?}");
    let at_least = |k: &str, min: usize| {
        let v = totals.get(k).copied().unwrap_or(0);
        assert!(v >= min, "{k}: {v} < {min}; {totals:?}");
    };
    at_least("compared", n * 3 / 4);
    at_least("failed", 5);
    at_least("seed given", 10);
    at_least("default seed", 10);
    at_least("initial checks", 20);
    at_least("confirmation records", 20);
    at_least("shrink records", 20);
    at_least("precondition checks", 20);
    at_least("raw reports differ", n * 3 / 4);
    at_least("budget in effect differs", 20);
}
