//! Unit tests for the Overhead_Ratio harness (task 26.2, Requirement 22.1):
//! the median, the run order, the undefined-ratio rule and the threshold,
//! plus the config parser and the Z3 lookup.
//!
//! They use only the library's public API and a fake [`Runner`], so no
//! process starts. `find_z3` takes the environment values as arguments, so no
//! test changes the process environment and none needs to run alone.
//!
//! What "median" means: the Overhead_Ratio (requirements glossary) takes the
//! median of 5 runs, an odd count, so it is the middle value. For an even
//! count the requirements say nothing; the harness takes the mean of the two
//! middle values, the usual statistical definition, and these tests pin that.

use proptest::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use verus_cov_overhead::{
    BenchmarkSet, CrateMeasurement, CrateSpec, MEASURED_RUNS, Ratio, RunOutcome, RunRecord, Runner,
    Side, Step, THRESHOLD, Verdict, find_on_path, find_z3, measure_crate, median, overhead_ratio,
    schedule, verdict,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn krate(name: &str) -> CrateSpec {
    CrateSpec {
        name: name.into(),
        dir: PathBuf::from("/nonexistent").join(name),
        verus_args: vec!["src/lib.rs".into(), "--crate-type=lib".into()],
    }
}

/// A runner that answers each call from a script and records the calls.
struct FakeRunner {
    calls: Vec<(Side, String)>,
    /// The outcome of the n-th call, by call number.
    answer: Box<dyn FnMut(usize, Side) -> RunOutcome>,
}

impl FakeRunner {
    fn new(answer: impl FnMut(usize, Side) -> RunOutcome + 'static) -> Self {
        Self {
            calls: Vec::new(),
            answer: Box::new(answer),
        }
    }
}

impl Runner for FakeRunner {
    fn run(&mut self, side: Side, krate: &CrateSpec) -> RunOutcome {
        let n = self.calls.len();
        self.calls.push((side, krate.name.clone()));
        (self.answer)(n, side)
    }
}

fn ok(ms: u64) -> RunOutcome {
    RunOutcome {
        exit_code: Some(0),
        wall: Duration::from_millis(ms),
        stderr_tail: None,
    }
}

fn record(side: Side, measured: bool, index: usize, wall_ms: f64, exit: Option<i32>) -> RunRecord {
    RunRecord {
        side,
        measured,
        index,
        wall_ms,
        exit_code: exit,
        stderr_tail: None,
    }
}

/// A measurement in the schedule's order: warm-ups (100 s each, so a ratio
/// that counted them would be far off), then the measured runs alternating.
fn measurement(cli: &[(f64, Option<i32>)], verus: &[(f64, Option<i32>)]) -> CrateMeasurement {
    let mut runs = vec![
        record(Side::Cli, false, 0, 100_000.0, Some(0)),
        record(Side::Verus, false, 0, 100_000.0, Some(0)),
    ];
    for i in 0..cli.len().max(verus.len()) {
        if let Some(&(w, e)) = cli.get(i) {
            runs.push(record(Side::Cli, true, i, w, e));
        }
        if let Some(&(w, e)) = verus.get(i) {
            runs.push(record(Side::Verus, true, i, w, e));
        }
    }
    CrateMeasurement {
        name: "c".into(),
        verus_args: vec![],
        runs,
    }
}

fn all_ok(walls: &[f64]) -> Vec<(f64, Option<i32>)> {
    walls.iter().map(|&w| (w, Some(0))).collect()
}

fn defined(value: f64) -> Ratio {
    Ratio::Defined {
        value,
        cli_median_ms: value,
        verus_median_ms: 1.0,
    }
}

fn undefined() -> Ratio {
    Ratio::Undefined { reason: "x".into() }
}

/// A fresh, empty directory under the system temp directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let p = std::env::temp_dir().join(format!(
            "verus-cov-overhead-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }

    fn dir(&self, name: &str) -> PathBuf {
        let d = self.0.join(name);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file(path: &Path, executable: bool) -> PathBuf {
    std::fs::write(path, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if executable { 0o755 } else { 0o644 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }
    path.to_path_buf()
}

// ---------------------------------------------------------------------------
// The median
// ---------------------------------------------------------------------------

#[test]
fn median_of_an_odd_count_is_the_middle_value() {
    assert_eq!(median(&[7.0]), Some(7.0));
    assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
    // Five values, the count the Overhead_Ratio uses, unsorted.
    assert_eq!(median(&[50.0, 10.0, 40.0, 20.0, 30.0]), Some(30.0));
    // An outlier does not move it.
    assert_eq!(median(&[1.0, 2.0, 3.0, 4.0, 1e9]), Some(3.0));
}

#[test]
fn median_of_an_even_count_is_the_mean_of_the_two_middle_values() {
    assert_eq!(median(&[1.0, 2.0]), Some(1.5));
    assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
    assert_eq!(median(&[10.0, 40.0, 30.0, 20.0, 60.0, 50.0]), Some(35.0));
}

#[test]
fn median_of_equal_values_and_of_nothing() {
    assert_eq!(median(&[5.0, 5.0, 5.0, 5.0, 5.0]), Some(5.0));
    assert_eq!(median(&[5.0, 5.0, 5.0, 5.0]), Some(5.0));
    assert_eq!(median(&[2.0, 2.0, 9.0]), Some(2.0));
    assert_eq!(median(&[]), None);
}

#[test]
fn median_leaves_its_input_unsorted() {
    let v = [3.0, 1.0, 2.0];
    assert_eq!(median(&v), Some(2.0));
    assert_eq!(v, [3.0, 1.0, 2.0]);
}

// ---------------------------------------------------------------------------
// The run order
// ---------------------------------------------------------------------------

fn step(side: Side, measured: bool, index: usize) -> Step {
    Step {
        side,
        measured,
        index,
    }
}

#[test]
fn the_schedule_warms_up_each_side_then_alternates_cli_first() {
    use Side::*;
    let want = vec![
        step(Cli, false, 0),
        step(Verus, false, 0),
        step(Cli, true, 0),
        step(Verus, true, 0),
        step(Cli, true, 1),
        step(Verus, true, 1),
        step(Cli, true, 2),
        step(Verus, true, 2),
        step(Cli, true, 3),
        step(Verus, true, 3),
        step(Cli, true, 4),
        step(Verus, true, 4),
    ];
    assert_eq!(schedule(MEASURED_RUNS), want);
    assert_eq!(
        MEASURED_RUNS, 5,
        "the Overhead_Ratio uses 5 measured runs per side"
    );
}

#[test]
fn a_schedule_with_no_measured_runs_is_the_warm_ups() {
    assert_eq!(
        schedule(0),
        vec![step(Side::Cli, false, 0), step(Side::Verus, false, 0)]
    );
    assert_eq!(schedule(1).len(), 4);
}

#[test]
fn measure_crate_runs_the_schedule_and_records_each_outcome() {
    // Call n takes 10 * (n + 1) ms; Verus calls exit 1 with a message, CLI
    // calls exit with their call number.
    let mut runner = FakeRunner::new(|n, side| RunOutcome {
        exit_code: match side {
            Side::Cli => Some(n as i32),
            Side::Verus => Some(1),
        },
        wall: Duration::from_millis(10 * (n as u64 + 1)),
        stderr_tail: (side == Side::Verus).then(|| format!("err {n}")),
    });
    let k = krate("one");
    let m = measure_crate(&mut runner, &k, 3);

    let plan = schedule(3);
    let sides: Vec<Side> = runner.calls.iter().map(|c| c.0).collect();
    assert_eq!(sides, plan.iter().map(|s| s.side).collect::<Vec<_>>());
    assert!(runner.calls.iter().all(|c| c.1 == "one"));

    assert_eq!(m.name, "one");
    assert_eq!(m.verus_args, k.verus_args);
    assert_eq!(m.runs.len(), plan.len());
    for (n, (r, s)) in m.runs.iter().zip(&plan).enumerate() {
        assert_eq!(
            (r.side, r.measured, r.index),
            (s.side, s.measured, s.index),
            "run {n}"
        );
        assert_eq!(r.wall_ms, 10.0 * (n as f64 + 1.0), "run {n}");
        match r.side {
            Side::Cli => {
                assert_eq!(r.exit_code, Some(n as i32));
                assert_eq!(r.stderr_tail, None);
            }
            Side::Verus => {
                assert_eq!(r.exit_code, Some(1));
                assert_eq!(r.stderr_tail.as_deref(), Some(format!("err {n}").as_str()));
            }
        }
    }
}

#[test]
fn walls_are_recorded_in_milliseconds_with_sub_millisecond_precision() {
    let mut runner = FakeRunner::new(|_, _| RunOutcome {
        exit_code: Some(0),
        wall: Duration::from_micros(1_234_567),
        stderr_tail: None,
    });
    let m = measure_crate(&mut runner, &krate("k"), 1);
    assert!(m.runs.iter().all(|r| (r.wall_ms - 1234.567).abs() < 1e-9));
}

// ---------------------------------------------------------------------------
// The ratio
// ---------------------------------------------------------------------------

#[test]
fn the_ratio_is_the_median_cli_time_over_the_median_verus_time() {
    let m = measurement(
        &all_ok(&[100.0, 300.0, 200.0, 500.0, 400.0]),
        &all_ok(&[10.0, 30.0, 20.0, 50.0, 40.0]),
    );
    assert_eq!(
        overhead_ratio(&m),
        Ratio::Defined {
            value: 10.0,
            cli_median_ms: 300.0,
            verus_median_ms: 30.0,
        }
    );
}

#[test]
fn warm_up_runs_do_not_count_even_when_they_fail() {
    let mut m = measurement(&all_ok(&[40.0; 5]), &all_ok(&[10.0; 5]));
    // The warm-up CLI run fails and both warm-ups are slow.
    m.runs[0].exit_code = Some(4);
    m.runs[0].wall_ms = 1e9;
    m.runs[1].exit_code = None;
    assert_eq!(overhead_ratio(&m).value(), Some(4.0));
}

#[test]
fn a_failed_verus_run_leaves_the_ratio_defined() {
    // Only a CLI run's Exit_Status makes the ratio undefined.
    let verus = [
        (10.0, Some(0)),
        (10.0, Some(1)),
        (10.0, None),
        (10.0, Some(0)),
        (10.0, Some(0)),
    ];
    let m = measurement(&all_ok(&[30.0; 5]), &verus);
    assert_eq!(overhead_ratio(&m).value(), Some(3.0));
}

#[test]
fn any_measured_cli_run_other_than_success_makes_it_undefined() {
    for (code, says) in [
        (Some(1), "code 1"),
        (Some(4), "code 4"),
        (Some(-1), "code -1"),
        (None, "without an exit code"),
    ] {
        let mut cli = all_ok(&[30.0; 5]);
        cli[2].1 = code;
        let m = measurement(&cli, &all_ok(&[10.0; 5]));
        match overhead_ratio(&m) {
            Ratio::Undefined { reason } => {
                assert!(reason.contains("run 2"), "{reason}");
                assert!(reason.contains(says), "{reason}");
            }
            r => panic!("{code:?}: {r:?}"),
        }
    }
}

#[test]
fn the_reason_names_the_first_bad_cli_run() {
    let mut cli = all_ok(&[30.0; 5]);
    cli[1].1 = None;
    cli[3].1 = Some(4);
    let m = measurement(&cli, &all_ok(&[10.0; 5]));
    let Ratio::Undefined { reason } = overhead_ratio(&m) else {
        panic!()
    };
    assert!(
        reason.contains("run 1") && reason.contains("without an exit code"),
        "{reason}"
    );
    assert!(!reason.contains("run 3"), "{reason}");
}

#[test]
fn no_measured_run_or_no_positive_verus_median_is_undefined() {
    let mut runner = FakeRunner::new(|_, _| ok(10));
    let m = measure_crate(&mut runner, &krate("k"), 0);
    assert!(matches!(overhead_ratio(&m), Ratio::Undefined { .. }));

    let only_cli = measurement(&all_ok(&[30.0; 5]), &[]);
    assert!(matches!(overhead_ratio(&only_cli), Ratio::Undefined { .. }));
    let only_verus = measurement(&[], &all_ok(&[30.0; 5]));
    assert!(matches!(
        overhead_ratio(&only_verus),
        Ratio::Undefined { .. }
    ));

    let zero = measurement(&all_ok(&[30.0; 5]), &all_ok(&[0.0, 0.0, 0.0, 5.0, 5.0]));
    let Ratio::Undefined { reason } = overhead_ratio(&zero) else {
        panic!()
    };
    assert!(reason.contains("not positive"), "{reason}");
}

#[test]
fn measure_then_ratio_end_to_end_with_a_fake_runner() {
    // CLI 4x slower than Verus, warm-ups 100x slower than either.
    let mut runner = FakeRunner::new(|n, side| match (n < 2, side) {
        (true, _) => ok(10_000),
        (false, Side::Cli) => ok(400),
        (false, Side::Verus) => ok(100),
    });
    let m = measure_crate(&mut runner, &krate("k"), MEASURED_RUNS);
    assert_eq!(overhead_ratio(&m).value(), Some(4.0));
}

// ---------------------------------------------------------------------------
// The verdict and the threshold
// ---------------------------------------------------------------------------

#[test]
fn a_ratio_below_ten_passes_and_ten_or_more_fails() {
    assert_eq!(THRESHOLD, 10.0);
    assert_eq!(verdict(&[defined(9.99)]), Verdict::Pass);
    assert_eq!(verdict(&[defined(9.999_999)]), Verdict::Pass);
    assert_eq!(verdict(&[defined(10.0)]), Verdict::OverThreshold);
    assert_eq!(verdict(&[defined(10.000_001)]), Verdict::OverThreshold);
    assert_eq!(
        verdict(&[defined(1.0), defined(2.0), defined(9.0)]),
        Verdict::Pass
    );
    assert_eq!(
        verdict(&[defined(1.0), defined(25.0)]),
        Verdict::OverThreshold
    );
}

#[test]
fn an_undefined_ratio_fails_unless_one_is_over_the_threshold() {
    assert_eq!(verdict(&[undefined()]), Verdict::Undefined);
    assert_eq!(verdict(&[defined(2.0), undefined()]), Verdict::Undefined);
    assert_eq!(
        verdict(&[undefined(), defined(12.0)]),
        Verdict::OverThreshold
    );
    assert_eq!(
        verdict(&[defined(12.0), undefined()]),
        Verdict::OverThreshold
    );
    // No crates: a pass (the config refuses an empty set).
    assert_eq!(verdict(&[]), Verdict::Pass);
}

#[test]
fn verdict_exit_codes() {
    assert_eq!(Verdict::Pass.exit_code(), 0);
    assert_eq!(Verdict::OverThreshold.exit_code(), 1);
    assert_eq!(Verdict::Undefined.exit_code(), 2);
    assert_eq!(verdict(&[undefined()]).exit_code(), 2);
    assert_eq!(verdict(&[undefined(), defined(10.0)]).exit_code(), 1);
}

// ---------------------------------------------------------------------------
// The config
// ---------------------------------------------------------------------------

#[test]
fn relative_dirs_resolve_against_the_config_directory() {
    let text = r#"{
        "comment": "anything",
        "crates": [
            { "name": "a", "dir": "../fixtures/a", "verus_args": ["src/lib.rs"] },
            { "name": "b", "dir": "/abs/b", "verus_args": [] }
        ]
    }"#;
    let base = Path::new("/cfg/dir");
    let set = BenchmarkSet::parse(text, base).unwrap();
    assert_eq!(set.comment.as_deref(), Some("anything"));
    assert_eq!(set.crates.len(), 2);
    assert_eq!(set.crates[0].dir, base.join("../fixtures/a"));
    assert_eq!(set.crates[0].verus_args, ["src/lib.rs"]);
    assert_eq!(set.crates[1].dir, PathBuf::from("/abs/b"));

    let no_comment = r#"{ "crates": [ { "name": "a", "dir": "a", "verus_args": [] } ] }"#;
    assert_eq!(BenchmarkSet::parse(no_comment, base).unwrap().comment, None);
}

#[test]
fn unusable_configs_are_refused() {
    let base = Path::new("/cfg");
    let a = r#"{ "name": "a", "dir": "a", "verus_args": [] }"#;
    for (text, says) in [
        ("", "EOF"),
        ("{", "EOF"),
        ("[]", "invalid length"),
        ("1", "invalid type"),
        (r#"{ "crates": [] }"#, "no crates"),
        (r#"{}"#, "missing field `crates`"),
        (
            &format!(r#"{{ "crates": [{a}], "extra": 1 }}"#),
            "unknown field",
        ),
        (
            r#"{ "crates": [ { "name": "a", "dir": "a", "verus_args": [], "x": 1 } ] }"#,
            "unknown field",
        ),
        (
            r#"{ "crates": [ { "name": "a", "dir": "a" } ] }"#,
            "missing field `verus_args`",
        ),
        (
            r#"{ "crates": [ { "name": "a", "verus_args": [] } ] }"#,
            "missing field `dir`",
        ),
        (
            r#"{ "crates": [ { "dir": "a", "verus_args": [] } ] }"#,
            "missing field `name`",
        ),
        (
            r#"{ "crates": [ { "name": "a", "dir": "a", "verus_args": "x" } ] }"#,
            "invalid type",
        ),
        (
            r#"{ "crates": [ { "name": "", "dir": "a", "verus_args": [] } ] }"#,
            "empty name",
        ),
        (
            &format!(r#"{{ "crates": [{a}, {a}] }}"#),
            "`a` listed twice",
        ),
    ] {
        let e = BenchmarkSet::parse(text, base).expect_err(text);
        assert!(e.0.contains(says), "{text}: {e}");
        assert!(e.to_string().starts_with("benchmark set: "), "{e}");
    }
}

#[test]
fn the_committed_benchmark_set_parses_and_names_existing_crates() {
    let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("benchmark_set.json");
    let text = std::fs::read_to_string(&config).unwrap();
    let set = BenchmarkSet::parse(&text, config.parent().unwrap()).unwrap();
    assert!(!set.crates.is_empty());
    for c in &set.crates {
        assert!(
            c.dir.join("src").is_dir(),
            "{}: {}",
            c.name,
            c.dir.display()
        );
    }
}

// ---------------------------------------------------------------------------
// Finding Z3
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn z3_comes_from_the_variable_then_beside_verus_then_the_search_path() {
    let t = TempDir::new();
    let verus_dir = t.dir("verus");
    let path_dir = t.dir("path");
    let verus = file(&verus_dir.join("verus"), true);
    let on_path = file(&path_dir.join("z3"), true);
    let path = std::env::join_paths([t.dir("empty"), path_dir.clone()]).unwrap();

    // Nothing beside Verus: the search path.
    assert_eq!(find_z3(&verus, None, Some(&path)), Some(on_path.clone()));
    // A non-executable z3 beside Verus is skipped.
    let beside = file(&verus_dir.join("z3"), false);
    assert_eq!(find_z3(&verus, None, Some(&path)), Some(on_path.clone()));
    // An executable one wins over the search path.
    file(&beside, true);
    assert_eq!(find_z3(&verus, None, Some(&path)), Some(beside.clone()));
    // The variable wins over both, taken as given even if it names nothing.
    let given = t.0.join("nowhere/z3");
    assert_eq!(
        find_z3(&verus, Some(given.as_os_str()), Some(&path)),
        Some(given)
    );
    // No search path and nothing beside: none.
    std::fs::remove_file(&beside).unwrap();
    assert_eq!(find_z3(&verus, None, None), None);
    assert_eq!(
        find_z3(&verus, None, Some(t.dir("empty").as_os_str())),
        None
    );
}

#[cfg(unix)]
#[test]
fn the_first_executable_on_the_search_path_is_found() {
    let t = TempDir::new();
    let (a, b, c) = (t.dir("a"), t.dir("b"), t.dir("c"));
    file(&a.join("tool"), false);
    let in_b = file(&b.join("tool"), true);
    file(&c.join("tool"), true);
    std::fs::create_dir_all(t.0.join("d/tool")).unwrap();
    let path = std::env::join_paths([t.0.join("d"), a, b, c]).unwrap();
    assert_eq!(find_on_path("tool", Some(&path)), Some(in_b));
    assert_eq!(find_on_path("other", Some(&path)), None);
    assert_eq!(find_on_path("tool", None), None);
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

fn walls(n: impl Into<proptest::sample::SizeRange>) -> impl Strategy<Value = Vec<f64>> {
    // Millisecond times with a fractional part; ties are likely.
    prop::collection::vec(
        (0u32..2000, 0u32..4).prop_map(|(a, b)| f64::from(a) + f64::from(b) / 4.0),
        n,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// The median splits the values: at least half are at or below it and
    /// at least half at or above it; for an odd count it is one of them, for
    /// an even count it lies between the two middle ones; and the order of
    /// the values does not matter.
    #[test]
    fn median_is_the_middle_of_the_sorted_values(
        (v, shuffled) in walls(1..12).prop_flat_map(|v| (Just(v.clone()), Just(v).prop_shuffle()))
    ) {
        let m = median(&v).unwrap();
        let below = v.iter().filter(|&&x| x <= m).count();
        let above = v.iter().filter(|&&x| x >= m).count();
        prop_assert!(2 * below >= v.len() && 2 * above >= v.len(), "{v:?} {m}");
        let mut s = v.clone();
        s.sort_by(f64::total_cmp);
        let n = s.len();
        if n % 2 == 1 {
            prop_assert_eq!(m, s[n / 2]);
        } else {
            prop_assert!(s[n / 2 - 1] <= m && m <= s[n / 2]);
            prop_assert_eq!(m * 2.0, s[n / 2 - 1] + s[n / 2]);
        }
        prop_assert_eq!(median(&shuffled), Some(m));
    }

    /// The ratio depends only on the measured times of each side: shuffling
    /// the records, warm-ups included, and changing the warm-ups' times and
    /// exit codes leaves it unchanged.
    #[test]
    fn the_ratio_does_not_depend_on_the_order_of_runs(
        cli in walls(MEASURED_RUNS),
        verus in walls(MEASURED_RUNS).prop_map(|v| v.into_iter().map(|x| x + 1.0).collect::<Vec<_>>()),
        perm in Just((0..2 + 2 * MEASURED_RUNS).collect::<Vec<usize>>()).prop_shuffle(),
        warm in (0u32..100_000, prop::option::of(-1i32..10)),
    ) {
        let m = measurement(&all_ok(&cli), &all_ok(&verus));
        let r = overhead_ratio(&m);
        let (c, v) = (median(&cli).unwrap(), median(&verus).unwrap());
        prop_assert_eq!(&r, &Ratio::Defined { value: c / v, cli_median_ms: c, verus_median_ms: v });

        let mut shuffled = m.clone();
        shuffled.runs = perm.iter().map(|&i| m.runs[i].clone()).collect();
        for w in shuffled.runs.iter_mut().filter(|r| !r.measured) {
            w.wall_ms = f64::from(warm.0);
            w.exit_code = warm.1;
        }
        prop_assert_eq!(overhead_ratio(&shuffled), r);
    }
}
