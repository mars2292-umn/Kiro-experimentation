//! The pipeline of one `verus-cov` run (task 23.6; Requirements 1.5, 1.6,
//! 1.8 to 1.10, 1.12, 1.13, 2.1, 2.2, 2.8, 2.9, 18.1, 18.6, 19.3, 20.7, 22.2;
//! design, Data flow and Error Handling).
//!
//! [`run`] goes through the stages in this order and stops at the first that
//! ends the run:
//!
//! 1. Separate and check the arguments ([`crate::args::split_arguments`]): an
//!    invalid Verus_Cov_Option is Usage_Error.
//! 2. Preflight: the deny-list of Verus_Arguments, then [`Tools::prepare`]
//!    (locate Verus, check the Verus and Z3 versions and the build, choose the
//!    Verus_Driver): Unsupported_Configuration, or Verus_Error when Verus
//!    cannot be started.
//! 3. Run Verus through the driver: once, or twice when the run with the
//!    coverage Labels fails (Requirement 2.9; the driver takes the verdict
//!    from the run without them, and a line on standard error says how many
//!    goals failed only with Labels). A Verus error, or Verus not starting,
//!    is Verus_Error; Verus's error output goes to standard error
//!    untruncated.
//! 4. Verification failure (Requirement 2): the Trust_Mapper, the
//!    verification_failed report, the Terminal_Summary; no Check. Exit
//!    Verification_Failure, also when the report cannot be written.
//! 5. Verified: the Trust_Mapper, the Core_Analyzer over the driver's labeled
//!    queries (Checks, statuses, Vacuity_Checker), the report, written
//!    atomically, then the Terminal_Summary. Exit Success, or
//!    Report_Write_Failure when the report cannot be written.
//!
//! The Exit_Statuses follow the design's Error Handling table: Usage_Error,
//! Verus_Error, Unsupported_Configuration, Report_Write_Failure and
//! Internal_Error print no Terminal_Summary (Requirement 18.6), and only the
//! report writes a file: an output path that names a Source_File is refused,
//! and the write is atomic, so a run that ends early leaves the output path
//! as it was (Requirements 1.8, 1.13, 20.7). Nothing else is written to
//! standard output, so the summary comes last there (Requirement 18.1).
//!
//! The Verus_Driver and the solver come from [`Tools`] and the clock and file
//! reading from [`Context`], so tests run the whole pipeline with the test
//! kit's mocks; `main.rs` passes [`crate::tools::SystemTools`] and
//! [`Context::system`].
//!
//! # Times (Requirements 9, 19.8, 22.2)
//!
//! All times are read from the [`Context`] clock. The Verus time of the
//! report is the preflight's Verus invocation plus the driver's run; the run
//! measured is the driver's whole `run`, which includes reading what Verus
//! wrote. The D-2 default Time_Budget is derived from the driver's run alone,
//! the verification invocation. The total run time is measured from the start
//! of [`run`] to the moment the report is built.
//!
//! # Decisions where the requirements are silent
//!
//! - A verified run whose Verus_Arguments name no crate root file (`*.rs`), or
//!   whose `--verify-*` filter matches no function of the SourceModel, cannot
//!   be reported: Internal_Error, since Verus accepted the same arguments.
//! - A report that cannot be built (`BuildError`) is a producer bug:
//!   Internal_Error, in the verification-failure path too, so that run prints
//!   no summary.
//! - A Verus_Error ends with one line of Verus_Cov's own after Verus's error
//!   output, saying that no coverage was computed.

use crate::args::{UsageError, VerusCovOptions, split_arguments};
use crate::exit::ExitStatus;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use verus_cov_core::analyzer::{AnalyzerInput, AnalyzerSettings, CoreAnalyzer, SpanAccess};
use verus_cov_core::budget::{Clock, SystemClock, TimeBudget};
use verus_cov_core::driver_api::{
    DriverConfig, PreflightError, QueryAccess, RawFailedObligation, SolverVersions, VerifiedRun,
    VerusDriver, VerusResult,
};
use verus_cov_core::obligations::PickedSpan;
use verus_cov_core::solver_api::SolverProvider;
use verus_cov_model::defaults::COLUMN_UNIT;
use verus_cov_model::external::{EXTERNAL_USES_VERSION, external_uses_path};
use verus_cov_model::ids::{ElementId, FunctionId};
use verus_cov_model::replace::{REPLACEMENT_VERSION, ReplacementFile, replacement_path};
use verus_cov_model::report::RecordedArgument;
use verus_cov_model::source::{ExclusionSet, SourceModel, SpanCandidates, TrustMap};
use verus_cov_model::span::SourceSpan;
use verus_cov_report::atomic::{refuse_source_file, write_atomic, write_report};
use verus_cov_report::spans::{SelectedSpan, SpanSelector, Subject, target_crate_root};
use verus_cov_report::summary::terminal_summary;
use verus_cov_report::writer::{ReportInput, RunFacts, RunOutcome, VerifiedInput, build_report};
use verus_cov_trust::mapper::{SyntaxTrustMapper, TrustMapper};
use verus_cov_verus::fallback::CrateArgs;
use verus_cov_verus::preflight::PreflightFailure;
use verus_cov_verus::runner::exclusion_set;
use verus_cov_verus::unsupported_args::find_denied_arguments;

/// The prefix of every line Verus_Cov writes to standard error.
const PREFIX: &str = "verus-cov";

// ---------------------------------------------------------------------------
// What the pipeline is given
// ---------------------------------------------------------------------------

/// What a passed preflight hands the rest of the run.
pub struct Prepared<'a> {
    /// The Verus and Z3 versions, the Z3 executable and its hash.
    pub versions: SolverVersions,
    /// The Verus_Driver of the integration approach of this Verus.
    pub driver: Box<dyn VerusDriver + 'a>,
    /// The wall-clock time of the Verus invocations the preflight made (the
    /// version query), for the report's Verus time (Requirement 22.2).
    pub verus_time: Duration,
}

impl fmt::Debug for Prepared<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prepared")
            .field("versions", &self.versions)
            .field("verus_time", &self.verus_time)
            .finish_non_exhaustive()
    }
}

/// The external tools of a run: Verus through a Verus_Driver, and the solver.
pub trait Tools {
    /// Locate Verus, determine and check the Verus and Z3 versions and the
    /// Verus build, and build the Verus_Driver of the integration approach
    /// (Requirements 20.1, 20.5, 20.6, 1.12). The deny-list check of the
    /// Verus_Arguments (20.2) has run already.
    fn prepare(&self, verus_args: &[OsString]) -> Result<Prepared<'_>, PreflightFailure>;

    /// The solver of the run's Checks, for the labeled queries of a verified
    /// run: the Z3 the preflight checked (Requirement 19.3).
    fn solver<'q>(
        &self,
        versions: &SolverVersions,
        queries: &'q (dyn QueryAccess + Sync),
    ) -> Box<dyn SolverProvider + 'q>;
}

/// Reads the text of a source file by its normalized absolute path, for span
/// selection; `None` when it cannot be read as UTF-8 text.
pub type ReadSource = dyn Fn(&str) -> Option<String> + Send + Sync;

/// The process environment of a run.
#[derive(Clone)]
pub struct Context {
    /// The directory Verus runs in, against which relative paths are read.
    pub cwd: PathBuf,
    /// The clock of every time the run measures and of the Time_Budget.
    pub clock: Arc<dyn Clock>,
    pub read_source: Arc<ReadSource>,
    /// The operating system and processor architecture (Requirement 19.3).
    pub platform_os: String,
    pub platform_arch: String,
}

impl Context {
    /// The context of this process: its current directory, the system clock,
    /// the file system.
    pub fn system() -> std::io::Result<Self> {
        Ok(Self {
            cwd: std::env::current_dir()?,
            clock: Arc::new(SystemClock::new()),
            read_source: Arc::new(|p: &str| std::fs::read_to_string(p).ok()),
            platform_os: std::env::consts::OS.to_owned(),
            platform_arch: std::env::consts::ARCH.to_owned(),
        })
    }
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context")
            .field("cwd", &self.cwd)
            .field("platform_os", &self.platform_os)
            .field("platform_arch", &self.platform_arch)
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// The run
// ---------------------------------------------------------------------------

/// Run `verus-cov` with `argv` (without the program name), writing the
/// Terminal_Summary to `out` and every message to `err`, and return the
/// Exit_Status (module documentation).
pub fn run(
    argv: &[OsString],
    tools: &dyn Tools,
    ctx: &Context,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> ExitStatus {
    let mut run = Run {
        ctx,
        start: ctx.clock.now(),
        err,
    };
    let ended = run.go(argv, tools);
    match ended {
        Ok(Ended { status, summary }) => {
            if let Some(summary) = summary {
                // Nothing else goes to standard output (Requirement 18.1). A
                // closed standard output cannot change the outcome.
                let _ = out.write_all(summary.as_bytes());
                let _ = out.flush();
            }
            status
        }
        Err(status) => status,
    }
}

/// How a run ended without an error status: its status and the summary to
/// print.
struct Ended {
    status: ExitStatus,
    summary: Option<String>,
}

struct Run<'a> {
    ctx: &'a Context,
    start: Duration,
    err: &'a mut dyn Write,
}

/// The settings and measurements shared by the two report paths.
struct Common<'a> {
    options: &'a VerusCovOptions,
    verus_args: &'a [OsString],
    versions: &'a SolverVersions,
    added: Vec<RecordedArgument>,
    /// The driver's run (D-2).
    run_time: Duration,
    /// Every Verus invocation (Requirement 22.2).
    verus_time: Duration,
}

/// The crate-level facts both report paths need.
struct Target {
    crate_name: String,
    root: String,
    exclusions: ExclusionSet,
    trust: TrustMap,
}

impl Run<'_> {
    fn say(&mut self, message: impl fmt::Display) {
        let _ = writeln!(self.err, "{PREFIX}: {message}");
    }

    /// Report an Internal_Error (Requirement 1.10).
    fn internal(&mut self, message: impl fmt::Display) -> ExitStatus {
        let text = message.to_string();
        if text.starts_with("internal error") {
            self.say(text);
        } else {
            self.say(format_args!("internal error: {text}"));
        }
        ExitStatus::InternalError
    }

    fn since(&self, earlier: Duration) -> Duration {
        self.ctx.clock.now().saturating_sub(earlier)
    }

    fn go(&mut self, argv: &[OsString], tools: &dyn Tools) -> Result<Ended, ExitStatus> {
        // 1. Arguments (Requirements 1.2 to 1.4).
        let (options, verus_args) = split_arguments(argv).map_err(|e| self.usage(&e))?;

        // 2. Preflight (Requirement 20), before Verus runs.
        let denied = find_denied_arguments(&verus_args);
        if !denied.is_empty() {
            return Err(self.preflight_failed(PreflightFailure::UnsupportedArguments(denied)));
        }
        let prepared = tools
            .prepare(&verus_args)
            .map_err(|f| self.preflight_failed(f))?;

        // 3. Verus: once, or twice for the verdict (Requirement 2.9).
        let cfg = DriverConfig {
            z3_path: prepared.versions.z3_path.clone(),
        };
        let added = prepared.driver.added_arguments(&verus_args);
        let before = self.ctx.clock.now();
        let result = prepared.driver.run(&verus_args, &cfg);
        let run_time = self.since(before);
        let common = Common {
            options: &options,
            verus_args: &verus_args,
            versions: &prepared.versions,
            added,
            run_time,
            verus_time: prepared.verus_time + run_time,
        };
        match result {
            VerusResult::VerusError { stderr } => {
                // Untruncated and unchanged, byte for byte (Requirement 1.5).
                let _ = self.err.write_all(&stderr);
                if !stderr.is_empty() && !stderr.ends_with(b"\n") {
                    let _ = writeln!(self.err);
                }
                self.say("Verus ended with an error; no coverage was computed");
                Err(ExitStatus::VerusError)
            }
            VerusResult::CannotStartVerus { os_error } => {
                self.say(format_args!("cannot start Verus: {os_error}"));
                Err(ExitStatus::VerusError)
            }
            VerusResult::VerificationFailed {
                failed,
                source_model,
            } => self.verification_failed(&common, &failed, &source_model),
            VerusResult::Verified(run) => {
                let n = run.label_only_failures.len();
                if n > 0 {
                    self.say(format_args!(
                        "with the coverage Labels in place Verus failed {n} goal{} that Verus \
                         without them proves; the verdict is from the run without them, and \
                         those goals are analyzed like the others",
                        if n == 1 { "" } else { "s" }
                    ));
                }
                self.verified(&common, tools, &run)
            }
        }
    }

    fn usage(&mut self, e: &UsageError) -> ExitStatus {
        for line in e.to_string().lines() {
            self.say(line);
        }
        ExitStatus::UsageError
    }

    fn preflight_failed(&mut self, f: PreflightFailure) -> ExitStatus {
        let status = match f {
            PreflightFailure::Detection(PreflightError::CannotStartVerus { .. }) => {
                ExitStatus::VerusError
            }
            _ => ExitStatus::UnsupportedConfiguration,
        };
        for line in f.to_string().lines() {
            self.say(line);
        }
        status
    }

    /// The crate name, Target_Crate_Root, ExclusionSet and TrustMap.
    fn target(&mut self, c: &Common<'_>, source: &SourceModel) -> Result<Target, ExitStatus> {
        let args = CrateArgs::from_verus_args(c.verus_args);
        let (Some(root_file), Some(crate_name)) = (args.root_file, args.crate_name) else {
            return Err(self.internal(
                "the Verus_Arguments name no crate root file (an argument ending in .rs)",
            ));
        };
        let Some(root) = target_crate_root(&root_file, &self.ctx.cwd) else {
            return Err(self.internal(format_args!(
                "no Target_Crate_Root for the crate root file {}",
                root_file.display()
            )));
        };
        let exclusions = exclusion_set(c.verus_args, source).map_err(|e| {
            self.internal(format_args!("the Verus_Arguments' function filter: {e}"))
        })?;
        let trust = SyntaxTrustMapper.classify(source, &exclusions);
        Ok(Target {
            crate_name,
            root,
            exclusions,
            trust,
        })
    }

    fn selector(
        &self,
        target: &Target,
        source: &SourceModel,
    ) -> SpanSelector<impl Fn(&str) -> Option<String> + use<>> {
        let read = Arc::clone(&self.ctx.read_source);
        SpanSelector::new(
            &target.root,
            &self.ctx.cwd,
            source.source_files.iter().map(String::as_str),
            COLUMN_UNIT,
            move |p: &str| read(p),
        )
    }

    /// The run metadata; the total run time is measured now (Requirement
    /// 22.2: up to the start of the report).
    fn facts(&self, c: &Common<'_>) -> RunFacts {
        let o = c.options;
        RunFacts {
            verus_version: c.versions.verus_version.clone(),
            z3_version: c.versions.z3_version.clone(),
            z3_sha256: c.versions.z3_sha256.clone(),
            platform_os: self.ctx.platform_os.clone(),
            platform_arch: self.ctx.platform_arch.clone(),
            verus_arguments: c
                .verus_args
                .iter()
                .map(|a| RecordedArgument::from_os_str(a))
                .collect(),
            added_verus_arguments: c.added.clone(),
            solver_seed: o.solver_seed,
            cost_multiplier: o.cost_multiplier,
            shrinking_enabled: o.shrinking_enabled,
            time_budget_setting: o.time_budget,
            time_budget_in_effect_seconds: time_budget_seconds(o, c.run_time),
            verus_wall_ms: millis(c.verus_time),
            total_run_ms: millis(self.since(self.start)),
        }
    }

    /// The report output path, as given (for messages and the summary) and as
    /// written (against the run's directory).
    fn output_paths<'o>(&self, c: &'o Common<'_>) -> (&'o Path, PathBuf) {
        let given = c.options.report_output_path.as_path();
        (given, self.ctx.cwd.join(given))
    }

    /// Requirement 2: the verification_failed report and summary, no Check.
    fn verification_failed(
        &mut self,
        c: &Common<'_>,
        failed: &[RawFailedObligation],
        source: &SourceModel,
    ) -> Result<Ended, ExitStatus> {
        let target = self.target(c, source)?;
        let selector = self.selector(&target, source);
        let facts = self.facts(c);
        let report = build_report(
            &ReportInput {
                crate_name: &target.crate_name,
                target_crate_root: &target.root,
                facts: &facts,
                source,
                trust: &target.trust,
                diagnostics: &[],
                outcome: RunOutcome::VerificationFailed { failed },
            },
            selector,
        )
        .map_err(|e| self.internal(format_args!("the Coverage_Report: {e}")))?;
        let (given, path) = self.output_paths(c);
        if let Err(e) = write_report(&report, &path, &source.source_files, &self.ctx.cwd) {
            // Requirement 2.8: the summary, the path and the reason; the
            // status stays Verification_Failure.
            self.say(write_failure(&e, given));
        }
        Ok(Ended {
            status: ExitStatus::VerificationFailure,
            summary: Some(terminal_summary(&report, given)),
        })
    }

    /// The verified path: analysis, report, summary.
    fn verified(
        &mut self,
        c: &Common<'_>,
        tools: &dyn Tools,
        run: &VerifiedRun,
    ) -> Result<Ended, ExitStatus> {
        let source = &run.source_model;
        let target = self.target(c, source)?;
        let selector = Mutex::new(self.selector(&target, source));

        let analysis = {
            let spans = SelectedSpans::new(&selector, run, &target.exclusions);
            let select = |cands: &SpanCandidates| spans.select(cands);
            let element = |id: &ElementId| spans.elements.get(id).cloned().flatten();
            let function = |id: &FunctionId| spans.functions.get(id).cloned().flatten();
            let input = AnalyzerInput::of_run(
                run,
                &target.trust,
                &target.exclusions,
                SpanAccess {
                    select: &select,
                    element: &element,
                    function: &function,
                },
            );
            let budget_limit = budget_duration(time_budget_seconds(c.options, c.run_time));
            let budget = TimeBudget::new(budget_limit, Arc::clone(&self.ctx.clock));
            let mut solver = tools.solver(c.versions, run.query_access.as_ref());
            let settings = AnalyzerSettings {
                seed: c.options.solver_seed,
                cost_multiplier: c.options.cost_multiplier,
                shrinking_enabled: c.options.shrinking_enabled,
                jobs: c.options.jobs,
                replaceable: c.options.replaceable,
            };
            CoreAnalyzer::new(settings).analyze(&input, solver.as_mut(), &budget)
        }
        .map_err(|e| self.internal(e))?;

        let facts = self.facts(c);
        let report = build_report(
            &ReportInput {
                crate_name: &target.crate_name,
                target_crate_root: &target.root,
                facts: &facts,
                source,
                trust: &target.trust,
                diagnostics: &[],
                outcome: RunOutcome::Verified(VerifiedInput {
                    analysis: &analysis.result,
                    vacuity_warnings: &analysis.vacuity_warnings,
                    preconditions: &analysis.preconditions,
                    precondition_checks: &analysis.precondition_checks,
                }),
            },
            selector.into_inner().unwrap(),
        )
        .map_err(|e| self.internal(format_args!("the Coverage_Report: {e}")))?;
        let (given, path) = self.output_paths(c);
        if let Err(e) = write_report(&report, &path, &source.source_files, &self.ctx.cwd) {
            self.say(write_failure(&e, given));
            return Err(ExitStatus::ReportWriteFailure);
        }
        // Requirement 27: the External_Uses file, beside the report.
        if let Some(mut external) = analysis.external {
            let given = external_uses_path(given);
            let written = external_uses_path(&path);
            external.schema_version = EXTERNAL_USES_VERSION.to_owned();
            external.target_crate = target.crate_name.clone();
            let result = verus_cov_verus::preflight::sha256_file(&path)
                .map_err(|e| format!("cannot read the Coverage_Report back: {e}"))
                .and_then(|hash| {
                    external.report_sha256 = hash;
                    let mut bytes = serde_json::to_vec_pretty(&external)
                        .map_err(|e| format!("cannot serialize: {e}"))?;
                    bytes.push(b'\n');
                    refuse_source_file(&written, &source.source_files, &self.ctx.cwd)
                        .and_then(|()| write_atomic(&written, &bytes))
                        .map_err(|e| write_failure(&e, &given))
                });
            if let Err(e) = result {
                self.say(format_args!(
                    "the External_Uses file {}: {e}",
                    given.display()
                ));
                return Err(ExitStatus::ReportWriteFailure);
            }
        }
        // Requirement 28: the Replacement file, beside the report.
        let mut summary = terminal_summary(&report, given);
        if let Some(mut replacement) = analysis.replacement {
            let given = replacement_path(given);
            let written = replacement_path(&path);
            replacement.schema_version = REPLACEMENT_VERSION.to_owned();
            replacement.target_crate = target.crate_name.clone();
            let result = verus_cov_verus::preflight::sha256_file(&path)
                .map_err(|e| format!("cannot read the Coverage_Report back: {e}"))
                .and_then(|hash| {
                    replacement.report_sha256 = hash;
                    let mut bytes = serde_json::to_vec_pretty(&replacement)
                        .map_err(|e| format!("cannot serialize: {e}"))?;
                    bytes.push(b'\n');
                    refuse_source_file(&written, &source.source_files, &self.ctx.cwd)
                        .and_then(|()| write_atomic(&written, &bytes))
                        .map_err(|e| write_failure(&e, &given))
                });
            if let Err(e) = result {
                self.say(format_args!(
                    "the Replacement file {}: {e}",
                    given.display()
                ));
                return Err(ExitStatus::ReportWriteFailure);
            }
            summary.push_str(&replacement_summary(&replacement, &given));
        }
        Ok(Ended {
            status: ExitStatus::Success,
            summary: Some(summary),
        })
    }
}

/// The lines the terminal summary gets from the Replacement_Pass.
fn replacement_summary(file: &ReplacementFile, path: &Path) -> String {
    let mut out = String::from(
        "Necessary elements, with every other element available (needed / replaceable / \
         undecided):\n",
    );
    for (category, c) in &file.per_category {
        let name = serde_json::to_value(category)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        out.push_str(&format!(
            "  {name}: {} / {} / {}\n",
            c.needed, c.replaceable, c.undecided
        ));
    }
    out.push_str(&format!("Replacement file: {}\n", path.display()));
    out
}

/// The Time_Budget in effect, in seconds (Requirement 19.8, D-2).
fn time_budget_seconds(options: &VerusCovOptions, run_time: Duration) -> f64 {
    options
        .time_budget
        .in_effect_seconds(run_time.as_secs_f64())
}

/// The Time_Budget in effect as a `Duration`: one past the largest
/// `Duration` is the largest, so a budget of 1e30 seconds is no limit
/// instead of a panic.
fn budget_duration(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// The Requirement 1.9 message: the output path as given and the reason,
/// with the operating-system error.
fn write_failure(e: &verus_cov_report::atomic::ReportWriteError, given: &Path) -> String {
    use verus_cov_report::atomic::ReportWriteError as E;
    match e {
        E::NamesSourceFile { .. } => format!(
            "cannot write the report to {}: the path names a source file of the Target_Crate",
            given.display()
        ),
        E::Io { error, .. } => {
            format!("cannot write the report to {}: {error}", given.display())
        }
        E::Serialize { error, .. } => format!(
            "cannot write the report to {}: serialization failed: {error}",
            given.display()
        ),
    }
}

// ---------------------------------------------------------------------------
// Span selection for the analysis
// ---------------------------------------------------------------------------

/// The spans the Core_Analyzer asks for, selected up front so each records
/// its Diagnostics under the right subject (Requirements 17.6, 17.9): the
/// Goal_Element of each obligation Verus checked, each construct of
/// Requirement 11.7, each Source_Element and each function. The analysis
/// asks for driver candidates without saying whose they are; the selection's
/// result depends on the candidates only, so equal candidates share it.
struct SelectedSpans<'s, R> {
    selector: &'s Mutex<SpanSelector<R>>,
    /// By the candidates' own span, then by equality.
    candidates: BTreeMap<Option<SourceSpan>, Vec<(SpanCandidates, PickedSpan)>>,
    elements: BTreeMap<ElementId, Option<SourceSpan>>,
    functions: BTreeMap<FunctionId, Option<SourceSpan>>,
}

impl<'s, R: verus_cov_report::spans::SourceReader> SelectedSpans<'s, R> {
    fn new(
        selector: &'s Mutex<SpanSelector<R>>,
        run: &VerifiedRun,
        exclusions: &ExclusionSet,
    ) -> Self {
        let mut s = Self {
            selector,
            candidates: BTreeMap::new(),
            elements: BTreeMap::new(),
            functions: BTreeMap::new(),
        };
        // Goals of excluded functions are no Proof_Obligations: selecting
        // them would record Diagnostics for goals the report does not have.
        for o in &run.obligations {
            if o.owning_function
                .as_ref()
                .is_some_and(|f| exclusions.contains(f))
            {
                continue;
            }
            s.remember(Subject::Goal(o.id.as_str()), &o.goal_span);
        }
        for c in &run.unsupported_constructs {
            s.remember(Subject::Function(c.function.as_str()), &c.span);
        }
        let mut sel = selector.lock().unwrap();
        for e in &run.source_model.elements {
            let span = sel.select(Subject::Element(e.id.as_str()), &e.span).span;
            s.elements.insert(e.id.clone(), span);
        }
        for f in &run.source_model.functions {
            let span = sel.select(Subject::Function(f.id.as_str()), &f.span).span;
            s.functions.insert(f.id.clone(), span);
        }
        drop(sel);
        s
    }

    fn remember(&mut self, subject: Subject<'_>, cands: &SpanCandidates) {
        let picked = self.selector.lock().unwrap().select(subject, cands);
        let group = self.candidates.entry(cands.span.clone()).or_default();
        if !group.iter().any(|(c, _)| c == cands) {
            group.push((cands.clone(), picked_span(picked)));
        }
    }

    fn select(&self, cands: &SpanCandidates) -> PickedSpan {
        if let Some((_, picked)) = self
            .candidates
            .get(&cands.span)
            .and_then(|g| g.iter().find(|(c, _)| c == cands))
        {
            return picked.clone();
        }
        // Not reached: the analysis asks only for the candidates above.
        let picked = self
            .selector
            .lock()
            .unwrap()
            .select(Subject::Function(""), cands);
        picked_span(picked)
    }
}

/// The selector's result in the form the analysis takes.
fn picked_span(s: SelectedSpan) -> PickedSpan {
    PickedSpan {
        span: s.span,
        mark: s.mark,
        definition_span: s.definition_span,
    }
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    #[test]
    fn a_budget_past_the_largest_duration_is_the_largest() {
        assert_eq!(budget_duration(1.5), Duration::from_millis(1_500));
        assert_eq!(budget_duration(1e30), Duration::MAX);
        assert_eq!(budget_duration(f64::INFINITY), Duration::MAX);
    }
}
