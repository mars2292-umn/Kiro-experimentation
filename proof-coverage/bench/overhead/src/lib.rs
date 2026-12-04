//! The Overhead_Ratio harness (task 26.1, Requirement 22.1).
//!
//! For each crate of the Benchmark_Set (a JSON config, [`BenchmarkSet`]) the
//! harness runs one unmeasured warm-up of each side, then 5 measured
//! `verus-cov` runs with the Default_Settings and 5 measured Normal_Verus_Runs,
//! alternating ([`schedule`]), each timed from process start to process exit.
//! The Overhead_Ratio is the median CLI time over the median Verus time
//! ([`overhead_ratio`]), undefined when any measured CLI run does not exit
//! with Success. The harness fails ([`verdict`]) when a defined ratio is
//! [`THRESHOLD`] or more.
//!
//! The decisions are pure functions over an injectable [`Runner`], so they
//! are tested without starting processes; [`ProcessRunner`] is the real one.

use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Measured runs per side (the Overhead_Ratio definition).
pub const MEASURED_RUNS: usize = 5;

/// Requirement 22.1: a defined Overhead_Ratio below this passes.
pub const THRESHOLD: f64 = 10.0;

/// The Success Exit_Status of `verus-cov`.
pub const SUCCESS_EXIT: i32 = 0;

// ---------------------------------------------------------------------------
// The Benchmark_Set
// ---------------------------------------------------------------------------

/// The config file: the crates to measure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkSet {
    /// Free text; ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    pub crates: Vec<CrateSpec>,
}

/// One crate of the Benchmark_Set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrateSpec {
    /// A unique name for the results.
    pub name: String,
    /// The crate directory; relative paths are relative to the config file.
    pub dir: PathBuf,
    /// The Verus_Arguments, given unchanged to both sides, which run in a
    /// copy of `dir`.
    pub verus_args: Vec<String>,
}

/// A config that cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "benchmark set: {}", self.0)
    }
}

impl std::error::Error for ConfigError {}

impl BenchmarkSet {
    /// Parses a config and resolves each relative `dir` against `base`, the
    /// directory of the config file.
    pub fn parse(text: &str, base: &Path) -> Result<Self, ConfigError> {
        let mut set: BenchmarkSet =
            serde_json::from_str(text).map_err(|e| ConfigError(e.to_string()))?;
        if set.crates.is_empty() {
            return Err(ConfigError("no crates".into()));
        }
        let mut names = std::collections::BTreeSet::new();
        for c in &mut set.crates {
            if c.name.is_empty() {
                return Err(ConfigError("a crate with an empty name".into()));
            }
            if !names.insert(c.name.clone()) {
                return Err(ConfigError(format!("crate `{}` listed twice", c.name)));
            }
            if c.dir.is_relative() {
                c.dir = base.join(&c.dir);
            }
        }
        Ok(set)
    }
}

// ---------------------------------------------------------------------------
// The run order
// ---------------------------------------------------------------------------

/// Which program a run starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// `verus-cov` with the Default_Settings (no Verus_Cov_Options).
    Cli,
    /// A Normal_Verus_Run.
    Verus,
}

/// One run of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub side: Side,
    /// False for the warm-up run.
    pub measured: bool,
    /// The run's number within its side and kind, from 0.
    pub index: usize,
}

/// The run order for one crate: the warm-up CLI run, the warm-up Verus run,
/// then `measured` runs per side alternating, CLI first.
pub fn schedule(measured: usize) -> Vec<Step> {
    let mut steps = vec![
        Step {
            side: Side::Cli,
            measured: false,
            index: 0,
        },
        Step {
            side: Side::Verus,
            measured: false,
            index: 0,
        },
    ];
    for index in 0..measured {
        for side in [Side::Cli, Side::Verus] {
            steps.push(Step {
                side,
                measured: true,
                index,
            });
        }
    }
    steps
}

// ---------------------------------------------------------------------------
// Running
// ---------------------------------------------------------------------------

/// What one run gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutcome {
    /// The exit code; `None` when the process was killed by a signal or could
    /// not be started.
    pub exit_code: Option<i32>,
    /// From process start to process exit.
    pub wall: Duration,
    /// The end of the run's standard error, kept when the run did not exit
    /// with code 0, to explain it.
    pub stderr_tail: Option<String>,
}

/// Starts the runs. The harness's logic depends only on this.
pub trait Runner {
    fn run(&mut self, side: Side, krate: &CrateSpec) -> RunOutcome;
}

/// One run in the results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    pub side: Side,
    pub measured: bool,
    pub index: usize,
    pub wall_ms: f64,
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stderr_tail: Option<String>,
}

/// Every run of one crate, in the order they ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrateMeasurement {
    pub name: String,
    pub verus_args: Vec<String>,
    pub runs: Vec<RunRecord>,
}

/// Runs the [`schedule`] for one crate.
pub fn measure_crate(
    runner: &mut dyn Runner,
    krate: &CrateSpec,
    measured: usize,
) -> CrateMeasurement {
    let runs = schedule(measured)
        .into_iter()
        .map(|step| {
            let o = runner.run(step.side, krate);
            RunRecord {
                side: step.side,
                measured: step.measured,
                index: step.index,
                wall_ms: millis(o.wall),
                exit_code: o.exit_code,
                stderr_tail: o.stderr_tail,
            }
        })
        .collect();
    CrateMeasurement {
        name: krate.name.clone(),
        verus_args: krate.verus_args.clone(),
        runs,
    }
}

fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

// ---------------------------------------------------------------------------
// The ratio
// ---------------------------------------------------------------------------

/// The median of some times: the middle value, or the mean of the two middle
/// values for an even count; `None` for no values.
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let mid = v.len() / 2;
    Some(if v.len() % 2 == 1 {
        v[mid]
    } else {
        (v[mid - 1] + v[mid]) / 2.0
    })
}

/// The Overhead_Ratio of one crate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ratio {
    Defined {
        value: f64,
        cli_median_ms: f64,
        verus_median_ms: f64,
    },
    Undefined {
        reason: String,
    },
}

impl Ratio {
    pub fn value(&self) -> Option<f64> {
        match self {
            Ratio::Defined { value, .. } => Some(*value),
            Ratio::Undefined { .. } => None,
        }
    }
}

/// The ratio of the medians of the measured runs. Undefined when a measured
/// CLI run did not exit with Success (a signal included), and, since no
/// ratio can be formed then, when a side has no measured run or the Verus
/// median is not positive. Warm-up runs are not considered.
pub fn overhead_ratio(m: &CrateMeasurement) -> Ratio {
    let measured = |side| -> Vec<&RunRecord> {
        m.runs
            .iter()
            .filter(|r| r.measured && r.side == side)
            .collect()
    };
    let cli = measured(Side::Cli);
    let verus = measured(Side::Verus);
    if let Some(bad) = cli.iter().find(|r| r.exit_code != Some(SUCCESS_EXIT)) {
        return Ratio::Undefined {
            reason: match bad.exit_code {
                Some(code) => format!(
                    "measured CLI run {} exited with code {code}, not Success",
                    bad.index
                ),
                None => format!("measured CLI run {} ended without an exit code", bad.index),
            },
        };
    }
    let wall = |runs: &[&RunRecord]| median(&runs.iter().map(|r| r.wall_ms).collect::<Vec<_>>());
    let (Some(cli_median_ms), Some(verus_median_ms)) = (wall(&cli), wall(&verus)) else {
        return Ratio::Undefined {
            reason: "a side has no measured run".into(),
        };
    };
    if verus_median_ms <= 0.0 {
        return Ratio::Undefined {
            reason: "the median Verus time is not positive".into(),
        };
    }
    Ratio::Defined {
        value: cli_median_ms / verus_median_ms,
        cli_median_ms,
        verus_median_ms,
    }
}

/// The outcome of the whole Benchmark_Set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Every ratio is defined and below [`THRESHOLD`].
    Pass,
    /// Some defined ratio is [`THRESHOLD`] or more.
    OverThreshold,
    /// No defined ratio is over the threshold, but some ratio is undefined,
    /// which Requirement 22.1 (a defined ratio below 10) does not allow.
    Undefined,
}

impl Verdict {
    /// The harness's exit code: 0, 1 and 2 (3 is a harness error).
    pub fn exit_code(self) -> i32 {
        match self {
            Verdict::Pass => 0,
            Verdict::OverThreshold => 1,
            Verdict::Undefined => 2,
        }
    }
}

/// The verdict over every crate's ratio: over the threshold first, then
/// undefined, else pass. No crates is a pass (the config refuses that case).
pub fn verdict(ratios: &[Ratio]) -> Verdict {
    if ratios
        .iter()
        .any(|r| r.value().is_some_and(|v| v >= THRESHOLD))
    {
        Verdict::OverThreshold
    } else if ratios.iter().any(|r| r.value().is_none()) {
        Verdict::Undefined
    } else {
        Verdict::Pass
    }
}

// ---------------------------------------------------------------------------
// The real tools
// ---------------------------------------------------------------------------

/// The first executable named `name` in a search path.
pub fn find_on_path(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    std::env::split_paths(path?)
        .map(|dir| dir.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// The Z3 that Verus and `verus-cov` use: `VERUS_Z3_PATH` when set, else
/// `z3` beside Verus, else `z3` on the search path.
pub fn find_z3(verus: &Path, z3_env: Option<&OsStr>, path: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(p) = z3_env {
        return Some(PathBuf::from(p));
    }
    let beside = verus.with_file_name("z3");
    if is_executable(&beside) {
        return Some(beside);
    }
    find_on_path("z3", path)
}

/// The versions recorded with the results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolVersions {
    pub verus_path: PathBuf,
    /// `verus.version` of `verus --version --output-json`, or its raw output.
    pub verus_version: String,
    pub verus_commit: Option<String>,
    /// Whether a `PATCH_SHA256` file is beside Verus: the patched build of
    /// the primary Verus_Driver.
    pub verus_patched: bool,
    pub z3_path: Option<PathBuf>,
    /// The first line of `z3 --version`.
    pub z3_version: Option<String>,
}

/// Asks Verus and Z3 for their versions.
pub fn tool_versions(verus: &Path, z3: Option<&Path>) -> ToolVersions {
    let stdout = |program: &Path, args: &[&str]| -> Option<String> {
        let out = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    };
    let raw = stdout(verus, &["--version", "--output-json"]).unwrap_or_default();
    let json: Option<serde_json::Value> = serde_json::from_str(&raw).ok();
    let field = |k: &str| {
        json.as_ref()
            .and_then(|j| j.get("verus")?.get(k)?.as_str().map(str::to_owned))
    };
    ToolVersions {
        verus_path: verus.to_path_buf(),
        verus_version: field("version").unwrap_or(raw),
        verus_commit: field("commit"),
        verus_patched: verus.with_file_name("PATCH_SHA256").is_file(),
        z3_path: z3.map(Path::to_path_buf),
        z3_version: z3
            .and_then(|z| stdout(z, &["--version"]))
            .and_then(|s| s.lines().next().map(str::to_owned)),
    }
}

/// Runs both sides as processes in a working copy of each crate, with the
/// harness's own environment, so `verus-cov` finds the same `verus` as the
/// Verus side.
pub struct ProcessRunner {
    pub verus_cov: PathBuf,
    pub verus: PathBuf,
    /// The working copy of each crate, by name ([`ProcessRunner::prepare`]).
    work: std::collections::BTreeMap<String, PathBuf>,
    scratch: PathBuf,
}

/// The most standard error kept per failed run.
const STDERR_TAIL: usize = 2000;

impl ProcessRunner {
    /// `scratch` holds the working copies; it is created if missing.
    pub fn new(verus_cov: PathBuf, verus: PathBuf, scratch: PathBuf) -> Self {
        Self {
            verus_cov,
            verus,
            work: Default::default(),
            scratch,
        }
    }

    /// Copies the crate to a fresh working directory, so neither side writes
    /// into the Benchmark_Set (the CLI writes its report in the working
    /// directory). Build products (`target/`, `.verus-log/`) are not copied.
    pub fn prepare(&mut self, krate: &CrateSpec) -> std::io::Result<()> {
        let dest = self.scratch.join(&krate.name);
        if dest.exists() {
            std::fs::remove_dir_all(&dest)?;
        }
        copy_dir(&krate.dir, &dest)?;
        self.work.insert(krate.name.clone(), dest);
        Ok(())
    }

    fn command(&self, side: Side, krate: &CrateSpec) -> Command {
        let program = match side {
            Side::Cli => &self.verus_cov,
            Side::Verus => &self.verus,
        };
        let mut c = Command::new(program);
        // The Default_Settings: no Verus_Cov_Options, only the Verus_Arguments.
        c.args(&krate.verus_args)
            .current_dir(&self.work[&krate.name])
            .stdin(Stdio::null());
        c
    }
}

impl Runner for ProcessRunner {
    fn run(&mut self, side: Side, krate: &CrateSpec) -> RunOutcome {
        let mut command = self.command(side, krate);
        let start = Instant::now();
        let output = command.output();
        let wall = start.elapsed();
        match output {
            Ok(out) => {
                let exit_code = out.status.code();
                let stderr_tail = (exit_code != Some(0)).then(|| tail(&out.stderr));
                RunOutcome {
                    exit_code,
                    wall,
                    stderr_tail,
                }
            }
            Err(e) => RunOutcome {
                exit_code: None,
                wall,
                stderr_tail: Some(format!("could not start {:?}: {e}", command.get_program())),
            },
        }
    }
}

fn tail(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(STDERR_TAIL);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "target" || name == ".verus-log" {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_dir(&entry.path(), &to.join(&name))?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The results
// ---------------------------------------------------------------------------

/// One crate in the results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrateResult {
    #[serde(flatten)]
    pub measurement: CrateMeasurement,
    pub ratio: Ratio,
}

/// Everything the harness writes with `--out`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Results {
    pub tools: ToolVersions,
    pub verus_cov: PathBuf,
    pub os: String,
    pub arch: String,
    pub logical_cpus: Option<usize>,
    pub measured_runs_per_side: usize,
    pub threshold: f64,
    pub crates: Vec<CrateResult>,
    pub verdict: Verdict,
}

/// Measures every crate and judges the set.
pub fn run_set(
    runner: &mut dyn Runner,
    set: &BenchmarkSet,
    measured: usize,
) -> (Vec<CrateResult>, Verdict) {
    let crates: Vec<CrateResult> = set
        .crates
        .iter()
        .map(|k| {
            let measurement = measure_crate(runner, k, measured);
            let ratio = overhead_ratio(&measurement);
            CrateResult { measurement, ratio }
        })
        .collect();
    let ratios: Vec<Ratio> = crates.iter().map(|c| c.ratio.clone()).collect();
    (crates, verdict(&ratios))
}

/// The table printed on standard output.
pub fn table(crates: &[CrateResult]) -> String {
    let mut s = format!(
        "{:<24} {:>14} {:>16} {:>8}\n",
        "crate", "cli median ms", "verus median ms", "ratio"
    );
    for c in crates {
        match &c.ratio {
            Ratio::Defined {
                value,
                cli_median_ms,
                verus_median_ms,
            } => s.push_str(&format!(
                "{:<24} {:>14.1} {:>16.1} {:>8.2}\n",
                c.measurement.name, cli_median_ms, verus_median_ms, value
            )),
            Ratio::Undefined { reason } => s.push_str(&format!(
                "{:<24} {:>14} {:>16} {:>8}  ({reason})\n",
                c.measurement.name, "-", "-", "undef"
            )),
        }
    }
    s
}
