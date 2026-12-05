//! The Verus process runner (task 22.1; Requirements 1.1, 1.5, 1.12, 2.1,
//! 2.3, 3.11, 22.2; Spikes 4, 5 and 7).
//!
//! - [`VerusInvocation::command`] passes every Verus_Argument once,
//!   byte-identical and in order, as its own argument with no shell, and adds
//!   the capture arguments of [`added_arguments`] (recorded apart by
//!   [`recorded_added_arguments`]). They go before the first bare `--`, so
//!   Verus, not rustc, reads them.
//! - [`run_verus`] runs Verus with `VERUS_Z3_PATH` set to the checked Z3 and
//!   measures its wall-clock time.
//! - [`classify`] turns the exit status, `--output-json` and the
//!   `--error-format=json` diagnostics into a [`RunOutcome`] (Spike 4):
//!   Verified (exit 0, the JSON says no error, no error diagnostic); a
//!   verification failure (exit 1, the JSON says no VIR error, every stderr
//!   line is a diagnostic, and every error is a goal note or an rlimit
//!   failure); anything else a Verus error.
//! - [`exclusion_set`] computes the ExclusionSet from the Verus_Arguments by
//!   the rules of `rust_verify/src/user_filter.rs` (Spike 7, 4).
//!
//! The SourceModel is task 22.4's (`source_model.rs`). The runner takes it
//! through [`VerusRun::finish_unverified`], whose closure receives the
//! dep-info path that the run wrote.

use crate::pinned::{
    self, EMIT_DEP_INFO_ARG_PREFIX, ERROR_FORMAT_ARG, IntegrationApproach, LOG_DIR_ARG,
    LOG_SMT_ARGS, OUTPUT_JSON_ARG, Z3_PATH_ENV,
};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use verus_cov_core::driver_api::{RawFailedObligation, VerusResult};
use verus_cov_model::ids::FunctionId;
use verus_cov_model::report::{RecordedArgument, TEMPORARY_PATH_PLACEHOLDER};
use verus_cov_model::source::{ExclusionSet, MacroInvocation, SourceModel, SpanCandidates};
use verus_cov_model::span::SourceSpan;

// ---------------------------------------------------------------------------
// The capture directory
// ---------------------------------------------------------------------------

/// A private temporary directory for the files a run writes: the dep-info
/// file and, for the fallback driver, the SMT log directory. Removed when
/// dropped.
#[derive(Debug)]
pub struct CaptureDir {
    path: PathBuf,
}

impl CaptureDir {
    /// A new, empty directory under the system temporary directory, readable
    /// only by this user on Unix.
    pub fn new() -> io::Result<Self> {
        Self::new_in(&std::env::temp_dir())
    }

    /// A new, empty directory under `parent`.
    pub fn new_in(parent: &Path) -> io::Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        loop {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!("verus-cov-{}-{nanos:x}-{n}", std::process::id()));
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Where Verus writes the rustc dep-info: the Source_File set (Spike 7).
    pub fn dep_info_path(&self) -> PathBuf {
        self.path.join("crate.d")
    }

    /// The fallback driver's SMT log directory (Spike 5).
    pub fn log_dir(&self) -> PathBuf {
        self.path.join("verus-log")
    }
}

impl Drop for CaptureDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// ---------------------------------------------------------------------------
// Added arguments (D-9; Spikes 4, 5, 7)
// ---------------------------------------------------------------------------

/// One added argument: fixed text, or fixed text followed by a temporary
/// path in the same token, or a temporary path alone.
enum Added<'a> {
    Text(&'static str),
    PrefixedPath(&'static str, &'a Path),
    Path(&'a Path),
}

/// The tokens Verus reads as options: those before the first bare `--`.
fn option_tokens(verus_args: &[OsString]) -> impl Iterator<Item = &OsString> {
    verus_args
        .iter()
        .take_while(|a| a.as_os_str() != OsStr::new("--"))
}

fn added<'a>(
    verus_args: &[OsString],
    approach: IntegrationApproach,
    dep_info: &'a Path,
    log_dir: &'a Path,
) -> Vec<Added<'a>> {
    let mut v = Vec::new();
    // Verus rejects a duplicate --output-json (Spike 5).
    if !option_tokens(verus_args).any(|a| a.as_os_str() == OsStr::new(OUTPUT_JSON_ARG)) {
        v.push(Added::Text(OUTPUT_JSON_ARG));
    }
    v.push(Added::Text(ERROR_FORMAT_ARG));
    v.push(Added::PrefixedPath(EMIT_DEP_INFO_ARG_PREFIX, dep_info));
    if approach == IntegrationApproach::SmtTextCapture {
        v.extend(LOG_SMT_ARGS.map(Added::Text));
        v.push(Added::Text(LOG_DIR_ARG));
        v.push(Added::Path(log_dir));
    }
    v
}

/// The arguments Verus_Cov adds for this run, as passed to Verus.
pub fn added_arguments(
    verus_args: &[OsString],
    approach: IntegrationApproach,
    capture: &CaptureDir,
) -> Vec<OsString> {
    let (dep_info, log_dir) = (capture.dep_info_path(), capture.log_dir());
    added(verus_args, approach, &dep_info, &log_dir)
        .into_iter()
        .map(|a| match a {
            Added::Text(t) => OsString::from(t),
            Added::PrefixedPath(prefix, p) => {
                let mut s = OsString::from(prefix);
                s.push(p.as_os_str());
                s
            }
            Added::Path(p) => p.as_os_str().to_owned(),
        })
        .collect()
}

/// The added arguments as the Coverage_Report records them, with every
/// temporary path written as [`TEMPORARY_PATH_PLACEHOLDER`] (checkpoint 3).
pub fn recorded_added_arguments(
    verus_args: &[OsString],
    approach: IntegrationApproach,
) -> Vec<RecordedArgument> {
    let placeholder = Path::new(TEMPORARY_PATH_PLACEHOLDER);
    added(verus_args, approach, placeholder, placeholder)
        .into_iter()
        .map(|a| {
            RecordedArgument::Text(match a {
                Added::Text(t) => t.to_owned(),
                Added::PrefixedPath(prefix, _) => format!("{prefix}{TEMPORARY_PATH_PLACEHOLDER}"),
                Added::Path(_) => TEMPORARY_PATH_PLACEHOLDER.to_owned(),
            })
        })
        .collect()
}

/// The full argument list: the Verus_Arguments in order, with the added
/// arguments inserted before the first bare `--` (or at the end).
pub fn full_arguments(verus_args: &[OsString], added: Vec<OsString>) -> Vec<OsString> {
    let split = option_tokens(verus_args).count();
    let mut v = Vec::with_capacity(verus_args.len() + added.len());
    v.extend_from_slice(&verus_args[..split]);
    v.extend(added);
    v.extend_from_slice(&verus_args[split..]);
    v
}

// ---------------------------------------------------------------------------
// Running Verus
// ---------------------------------------------------------------------------

/// One Verus run to make.
#[derive(Debug, Clone, Copy)]
pub struct VerusInvocation<'a> {
    /// The Verus executable, from the preflight.
    pub verus: &'a Path,
    pub verus_args: &'a [OsString],
    /// The Z3 executable the preflight checked; passed as `VERUS_Z3_PATH`.
    pub z3_path: &'a Path,
    pub approach: IntegrationApproach,
}

impl VerusInvocation<'_> {
    /// The command: no shell, each argument its own `OsString`.
    pub fn command(&self, capture: &CaptureDir) -> Command {
        let added = added_arguments(self.verus_args, self.approach, capture);
        let mut cmd = Command::new(self.verus);
        cmd.args(full_arguments(self.verus_args, added))
            .env(Z3_PATH_ENV, self.z3_path)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }
}

/// The parsed `--output-json` document: the fields the runner reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VerusOutput {
    #[serde(rename = "verification-results")]
    pub verification_results: VerificationResults,
    /// The Verus that ran, to compare with the preflight's.
    pub verus: Option<VerusInfo>,
}

/// `verification-results`. `success` and the counts are absent in filtered
/// runs, and "entire crate" is unreliable there (Spike 7, 4.2), so only the
/// two error flags are read.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VerificationResults {
    #[serde(rename = "encountered-error")]
    pub encountered_error: bool,
    #[serde(rename = "encountered-vir-error")]
    pub encountered_vir_error: bool,
}

/// The `verus` block of `--output-json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct VerusInfo {
    pub version: String,
    pub commit: String,
}

/// What a run of Verus came to (Spike 4's classification).
#[derive(Debug, Clone, PartialEq)]
pub enum RunOutcome {
    /// The crate verifies. `stderr` holds Verus's warnings and notes.
    Verified { output: VerusOutput, stderr: String },
    /// Verus reported Failed_Obligations, in its order.
    VerificationFailed { failed: Vec<RawFailedObligation> },
    /// Any other end: Verus's standard error, untruncated and unchanged
    /// (Requirement 1.5).
    VerusError { stderr: Vec<u8> },
    /// Verus could not be started (Requirement 1.12).
    CannotStartVerus { os_error: String },
}

/// A finished run: its outcome, its wall-clock time (Requirement 22.2), and
/// the directory holding what it wrote.
#[derive(Debug)]
pub struct VerusRun {
    pub outcome: RunOutcome,
    pub wall_time: Duration,
    pub capture: CaptureDir,
}

impl VerusRun {
    /// The [`VerusResult`] of a run that did not verify, with the SourceModel
    /// from `source_model` (given the dep-info path) for a verification
    /// failure (Requirement 16.6). A verified run is handed back: the driver
    /// builds its [`verus_cov_core::driver_api::VerifiedRun`].
    pub fn finish_unverified(
        self,
        source_model: impl FnOnce(&Path) -> SourceModel,
    ) -> Result<VerusResult, VerusRun> {
        match self.outcome {
            RunOutcome::Verified { .. } => Err(self),
            RunOutcome::VerificationFailed { failed } => Ok(VerusResult::VerificationFailed {
                failed,
                source_model: source_model(&self.capture.dep_info_path()),
            }),
            RunOutcome::VerusError { stderr } => Ok(VerusResult::VerusError { stderr }),
            RunOutcome::CannotStartVerus { os_error } => {
                Ok(VerusResult::CannotStartVerus { os_error })
            }
        }
    }
}

/// Runs Verus once and classifies the result.
pub fn run_verus(invocation: &VerusInvocation<'_>, capture: CaptureDir) -> VerusRun {
    let mut cmd = invocation.command(&capture);
    let start = Instant::now();
    let output = cmd.output();
    let wall_time = start.elapsed();
    let outcome = match output {
        Ok(out) => classify(out.status.code(), &out.stdout, &out.stderr),
        Err(e) => RunOutcome::CannotStartVerus {
            os_error: format!("{}: {e}", invocation.verus.display()),
        },
    };
    VerusRun {
        outcome,
        wall_time,
        capture,
    }
}

// ---------------------------------------------------------------------------
// Classification (pure)
// ---------------------------------------------------------------------------

/// One rustc JSON diagnostic, as `--error-format=json` writes it.
#[derive(Debug, Deserialize)]
struct Diagnostic {
    #[serde(rename = "$message_type")]
    message_type: Option<String>,
    message: String,
    level: String,
    #[serde(default)]
    spans: Vec<DiagSpan>,
}

#[derive(Debug, Deserialize)]
struct DiagSpan {
    file_name: String,
    line_start: u32,
    line_end: u32,
    column_start: u32,
    column_end: u32,
    is_primary: bool,
    expansion: Option<Box<DiagExpansion>>,
    #[serde(default)]
    text: Vec<DiagText>,
}

#[derive(Debug, Deserialize)]
struct DiagExpansion {
    span: DiagSpan,
    macro_decl_name: String,
    def_site_span: Option<DiagSpan>,
}

#[derive(Debug, Deserialize)]
struct DiagText {
    text: String,
}

impl Diagnostic {
    fn is_error(&self) -> bool {
        // `error`, and `error: internal compiler error`.
        self.level.starts_with("error")
    }

    /// rustc's closing `aborting due to N previous errors`.
    fn is_abort_summary(&self) -> bool {
        self.spans.is_empty() && self.message.starts_with("aborting due to ")
    }

    /// Whether the error is a goal Verus checked (Spike 4, Decision 3).
    fn is_goal_failure(&self) -> bool {
        let m = self.message.as_str();
        pinned::is_goal_note(m) || pinned::is_rlimit_failure_message(m)
    }
}

/// Whether a line of standard error is a warning Z3 printed while reading a
/// query, `WARNING: (<line>,<column>): <message>` (such as `'not' cannot be
/// used in patterns`, for a trigger that contains a negation). Z3 writes it
/// to the standard error Verus shares with it; it says nothing about the
/// verdict.
fn is_z3_warning(line: &str) -> bool {
    line.strip_prefix("WARNING: (")
        .and_then(|rest| rest.split_once("): "))
        .and_then(|(at, _)| at.split_once(','))
        .is_some_and(|(l, c)| {
            [l, c]
                .iter()
                .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// The diagnostics of standard error, or `None` if a non-empty line is
/// neither a JSON diagnostic nor a Z3 warning ([`is_z3_warning`]).
fn diagnostics(stderr: &[u8]) -> Option<Vec<Diagnostic>> {
    let text = std::str::from_utf8(stderr).ok()?;
    let mut v = Vec::new();
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !is_z3_warning(l))
    {
        let d: Diagnostic = serde_json::from_str(line).ok()?;
        if d.message_type.as_deref().is_none_or(|t| t == "diagnostic") {
            v.push(d);
        }
    }
    Some(v)
}

/// Classifies one run from its exit code (`None` when a signal ended it),
/// standard output and standard error.
pub fn classify(exit_code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> RunOutcome {
    let verus_error = || RunOutcome::VerusError {
        stderr: stderr.to_vec(),
    };
    let Ok(output) = serde_json::from_slice::<VerusOutput>(stdout) else {
        return verus_error();
    };
    let diags = diagnostics(stderr);
    let errors = || {
        diags
            .iter()
            .flatten()
            .filter(|d| d.is_error() && !d.is_abort_summary())
    };
    match exit_code {
        Some(0)
            if !output.verification_results.encountered_error
                && !output.verification_results.encountered_vir_error
                && errors().next().is_none() =>
        {
            RunOutcome::Verified {
                output,
                stderr: String::from_utf8_lossy(stderr).into_owned(),
            }
        }
        Some(1)
            if diags.is_some()
                && !output.verification_results.encountered_vir_error
                && errors().next().is_some()
                && errors().all(Diagnostic::is_goal_failure) =>
        {
            let failed = errors()
                .zip(0u32..)
                .map(|(d, verus_order)| RawFailedObligation {
                    span: goal_candidates(d),
                    message: d.message.clone(),
                    verus_order,
                })
                .collect();
            RunOutcome::VerificationFailed { failed }
        }
        _ => verus_error(),
    }
}

/// The span candidates of a failed goal: its primary span (the first span
/// when none is primary), with the chain of macro invocation sites.
fn goal_candidates(d: &Diagnostic) -> SpanCandidates {
    let Some(span) = d.spans.iter().find(|s| s.is_primary).or(d.spans.first()) else {
        return SpanCandidates::default();
    };
    SpanCandidates {
        span: source_span(span),
        invocation_chain: invocation_chain(span),
    }
}

fn source_span(s: &DiagSpan) -> Option<SourceSpan> {
    SourceSpan::new(
        s.file_name.as_str(),
        s.line_start,
        s.column_start,
        s.line_end,
        s.column_end,
    )
    .ok()
}

/// The macro invocation sites of `span`, innermost first. Compiler
/// desugarings (`desugaring of ...`) are not macro invocations and are
/// skipped. A macro is taken as macro_rules when its definition span starts
/// with `macro_rules!`; rustc's JSON says nothing more direct.
fn invocation_chain(span: &DiagSpan) -> Vec<MacroInvocation> {
    let mut chain = Vec::new();
    let mut next = span.expansion.as_deref();
    while let Some(e) = next {
        if !e.macro_decl_name.starts_with("desugaring of ") {
            let is_macro_rules = e.def_site_span.as_ref().is_some_and(|d| {
                d.text
                    .first()
                    .is_some_and(|t| t.text.trim_start().starts_with("macro_rules!"))
            });
            chain.push(MacroInvocation {
                macro_name: e
                    .macro_decl_name
                    .strip_suffix('!')
                    .unwrap_or(&e.macro_decl_name)
                    .to_owned(),
                is_macro_rules,
                span: source_span(&e.span),
            });
        }
        next = e.span.expansion.as_deref();
    }
    chain
}

// ---------------------------------------------------------------------------
// ExclusionSet (Requirement 3.11; Spike 7, 4)
// ---------------------------------------------------------------------------

/// Verus's function filter, read from the Verus_Arguments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Filter {
    no_verify: bool,
    root: bool,
    modules: Vec<String>,
    only_modules: Vec<String>,
    function: Option<String>,
}

impl Filter {
    fn from_args(verus_args: &[OsString]) -> Self {
        let tokens: Vec<String> = option_tokens(verus_args)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let mut f = Filter::default();
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i].as_str();
            let mut value = |name: &str| -> Option<String> {
                let rest = t.strip_prefix(name)?;
                if rest.is_empty() {
                    i += 1;
                    tokens.get(i).cloned()
                } else {
                    rest.strip_prefix('=').map(str::to_owned)
                }
            };
            if t == "--no-verify" {
                f.no_verify = true;
            } else if t == "--verify-root" {
                f.root = true;
            } else if let Some(m) = value("--verify-module") {
                f.modules.push(m);
            } else if let Some(m) = value("--verify-only-module") {
                f.only_modules.push(m);
            } else if let Some(p) = value("--verify-function") {
                f.function.get_or_insert(p);
            }
            i += 1;
        }
        f
    }

    fn active(&self) -> bool {
        self.root
            || !self.modules.is_empty()
            || !self.only_modules.is_empty()
            || self.function.is_some()
    }

    /// `module` is crate-relative: `""` for the root, `a::b` otherwise.
    fn module_selected(&self, module: &str) -> bool {
        (self.root && module.is_empty())
            || self.only_modules.iter().any(|o| o == module)
            || self.modules.iter().any(|o| {
                module == o
                    || module
                        .strip_prefix(o.as_str())
                        .is_some_and(|r| r.starts_with("::"))
            })
    }
}

/// A module path as Verus names it: without the leading `crate`.
fn crate_relative_module(module_path: &str) -> &str {
    match module_path.strip_prefix("crate") {
        Some("") => "",
        Some(rest) => rest.strip_prefix("::").unwrap_or(module_path),
        None => module_path,
    }
}

/// The functions of `source` that the Verus_Arguments exclude from
/// verification, by `user_filter.rs`'s rules: `--no-verify` excludes all;
/// otherwise, when any of `--verify-root`, `--verify-module`,
/// `--verify-only-module` or `--verify-function` is given, a function is kept
/// when its module is selected and, with `--verify-function`, its
/// module-relative name matches the pattern.
///
/// Returns the reason when Verus would reject the `--verify-function`
/// pattern (no match, or several substring matches); Verus then ends with an
/// error, so the run is a Verus error.
pub fn exclusion_set(
    verus_args: &[OsString],
    source: &SourceModel,
) -> Result<ExclusionSet, String> {
    let filter = Filter::from_args(verus_args);
    if filter.no_verify {
        return Ok(source.functions.iter().map(|f| f.id.clone()).collect());
    }
    if !filter.active() {
        return Ok(ExclusionSet::new());
    }
    let selected: Vec<(&FunctionId, String)> = source
        .functions
        .iter()
        .filter(|f| filter.module_selected(crate_relative_module(&f.module_path)))
        .map(|f| {
            let name = f
                .rust_path
                .strip_prefix(f.module_path.as_str())
                .and_then(|r| r.strip_prefix("::"))
                .unwrap_or(&f.rust_path);
            (&f.id, name.to_owned())
        })
        .collect();
    let kept: BTreeSet<&FunctionId> = match &filter.function {
        None => selected.iter().map(|(id, _)| *id).collect(),
        Some(pattern) => match_functions(pattern, &selected)?,
    };
    Ok(source
        .functions
        .iter()
        .filter(|f| !kept.contains(&f.id))
        .map(|f| f.id.clone())
        .collect())
}

/// `--verify-function` matching (`user_filter.rs`, `get_matches`): exact, or
/// with `*` at either end; without `*` and no exact match, a unique
/// substring match.
fn match_functions<'a>(
    pattern: &str,
    names: &[(&'a FunctionId, String)],
) -> Result<BTreeSet<&'a FunctionId>, String> {
    let clean = pattern.trim_matches('*');
    let (left, right) = (pattern.starts_with('*'), pattern.ends_with('*'));
    let strict: BTreeSet<&FunctionId> = names
        .iter()
        .filter(|(_, n)| match (left, right) {
            (true, false) => n.ends_with(clean),
            (false, true) => n.starts_with(clean),
            (true, true) => n.contains(clean),
            (false, false) => n == clean,
        })
        .map(|(id, _)| *id)
        .collect();
    if !strict.is_empty() {
        return Ok(strict);
    }
    let sub: Vec<&FunctionId> = names
        .iter()
        .filter(|(_, n)| n.contains(clean))
        .map(|(id, _)| *id)
        .collect();
    if clean == pattern && sub.len() == 1 {
        return Ok(sub.into_iter().collect());
    }
    Err(format!(
        "--verify-function {pattern}: Verus rejects this pattern ({} substring matches)",
        sub.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use verus_cov_model::source::{DeclarationForm, FunctionMode, SourceFunction};

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    fn text(v: &[RecordedArgument]) -> Vec<&str> {
        v.iter()
            .map(|a| match a {
                RecordedArgument::Text(t) => t.as_str(),
                RecordedArgument::NonUtf8 { .. } => panic!("non-UTF-8"),
            })
            .collect()
    }

    #[test]
    fn added_arguments_and_their_record() {
        let a = os(&["lib.rs"]);
        assert_eq!(
            text(&recorded_added_arguments(
                &a,
                IntegrationApproach::PatchedVerus
            )),
            [
                "--output-json",
                "--error-format=json",
                "--emit=dep-info=<temporary path>"
            ]
        );
        assert_eq!(
            text(&recorded_added_arguments(
                &os(&["--output-json"]),
                IntegrationApproach::SmtTextCapture
            )),
            [
                "--error-format=json",
                "--emit=dep-info=<temporary path>",
                "--log",
                "smt",
                "--log-dir",
                "<temporary path>"
            ]
        );
        // --output-json after `--` is rustc's, so Verus_Cov still adds its own.
        assert_eq!(
            recorded_added_arguments(
                &os(&["--", "--output-json"]),
                IntegrationApproach::PatchedVerus
            )
            .len(),
            3
        );
        let capture = CaptureDir::new().unwrap();
        let real = added_arguments(&a, IntegrationApproach::SmtTextCapture, &capture);
        let recorded = recorded_added_arguments(&a, IntegrationApproach::SmtTextCapture);
        assert_eq!(real.len(), recorded.len());
        let mut dep = OsString::from("--emit=dep-info=");
        dep.push(capture.dep_info_path());
        assert_eq!(real[2], dep);
        assert_eq!(real[6], capture.log_dir().into_os_string());
    }

    #[test]
    fn added_arguments_go_before_the_first_double_dash() {
        let user = os(&["a", "--", "b", "--"]);
        let full = full_arguments(&user, os(&["X", "Y"]));
        assert_eq!(full, os(&["a", "X", "Y", "--", "b", "--"]));
        assert_eq!(full_arguments(&os(&["a"]), os(&["X"])), os(&["a", "X"]));
    }

    #[test]
    fn capture_dirs_are_distinct_private_and_removed() {
        let a = CaptureDir::new().unwrap();
        let b = CaptureDir::new().unwrap();
        assert_ne!(a.path(), b.path());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(a.path()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        let p = a.path().to_path_buf();
        std::fs::write(a.dep_info_path(), "x").unwrap();
        drop(a);
        assert!(!p.exists());
    }

    // -- classification on hand-written diagnostics ------------------------

    const OK_JSON: &str =
        r#"{"verification-results":{"encountered-error":false,"encountered-vir-error":false}}"#;
    const ERR_JSON: &str =
        r#"{"verification-results":{"encountered-error":true,"encountered-vir-error":false}}"#;
    const VIR_JSON: &str =
        r#"{"verification-results":{"encountered-error":true,"encountered-vir-error":true}}"#;

    fn diag(level: &str, message: &str, primary: bool) -> String {
        format!(
            r#"{{"$message_type":"diagnostic","message":{},"level":"{level}","spans":[{{"file_name":"src/lib.rs","line_start":3,"line_end":3,"column_start":5,"column_end":9,"is_primary":{primary},"expansion":null}}],"children":[]}}"#,
            serde_json::to_string(message).unwrap()
        )
    }

    const ABORT: &str = r#"{"$message_type":"diagnostic","message":"aborting due to 2 previous errors","level":"error","spans":[],"children":[]}"#;

    #[test]
    fn classification_rules() {
        let goal = diag("error", "assertion failed", true);
        let note = diag(
            "note",
            "function body check: not all errors may have been reported",
            true,
        );
        let failed = format!("{goal}\n{note}\n{ABORT}\n");
        // Verified: exit 0, no error flag, no error diagnostic (notes fine).
        assert!(matches!(
            classify(Some(0), OK_JSON.as_bytes(), note.as_bytes()),
            RunOutcome::Verified { .. }
        ));
        // A failure needs exit 1.
        assert!(matches!(
            classify(Some(1), ERR_JSON.as_bytes(), failed.as_bytes()),
            RunOutcome::VerificationFailed { .. }
        ));
        for (code, json, err) in [
            (Some(0), ERR_JSON, ""),
            (Some(0), OK_JSON, goal.as_str()),
            (Some(2), ERR_JSON, failed.as_str()),
            (None, ERR_JSON, failed.as_str()),
            (Some(1), VIR_JSON, failed.as_str()),
            (Some(1), ERR_JSON, ABORT),
            (Some(1), "not json", failed.as_str()),
            (Some(1), ERR_JSON, "error: Unrecognized option: 'x'\n"),
        ] {
            let got = classify(code, json.as_bytes(), err.as_bytes());
            assert!(
                matches!(&got, RunOutcome::VerusError { stderr } if stderr == err.as_bytes()),
                "{code:?} {json} {err}: {got:?}"
            );
        }
        // A non-goal error next to a goal makes the run a Verus error.
        let mixed = format!("{goal}\n{}\n", diag("error", "mismatched types", true));
        assert!(matches!(
            classify(Some(1), ERR_JSON.as_bytes(), mixed.as_bytes()),
            RunOutcome::VerusError { .. }
        ));
        // A non-JSON line in a failing run is a Verus error.
        let noisy = format!("{goal}\nsomething else\n");
        assert!(matches!(
            classify(Some(1), ERR_JSON.as_bytes(), noisy.as_bytes()),
            RunOutcome::VerusError { .. }
        ));
        // Z3's warnings about a query's patterns are not Verus output: a
        // failing run that has them is still a verification failure.
        let z3 = format!("WARNING: (21673,11): 'not' cannot be used in patterns.\n{failed}");
        assert!(matches!(
            classify(Some(1), ERR_JSON.as_bytes(), z3.as_bytes()),
            RunOutcome::VerificationFailed { .. }
        ));
        for not_z3 in [
            "WARNING: something",
            "WARNING: (1,x): m",
            "WARNING: (,2): m",
            "WARNING: (1,2) m",
        ] {
            let noisy = format!("{not_z3}\n{failed}");
            assert!(
                matches!(
                    classify(Some(1), ERR_JSON.as_bytes(), noisy.as_bytes()),
                    RunOutcome::VerusError { .. }
                ),
                "{not_z3}"
            );
        }
    }

    #[test]
    fn rlimit_failures_with_and_without_the_hint_are_goals() {
        for m in [
            "function body check: Resource limit (rlimit) exceeded",
            "function body check: Resource limit (rlimit) exceeded; consider rerunning with --profile for more details",
        ] {
            let err = format!("{}\n", diag("error", m, true));
            let RunOutcome::VerificationFailed { failed } =
                classify(Some(1), ERR_JSON.as_bytes(), err.as_bytes())
            else {
                panic!("{m}");
            };
            assert_eq!(failed[0].message, m, "message unchanged");
        }
    }

    #[test]
    fn failed_goals_keep_order_message_and_primary_span() {
        let a = diag("error", "postcondition not satisfied", true);
        let b = diag("error", "possible division by zero", false);
        let err = format!("{a}\n{b}\n{ABORT}\n");
        let RunOutcome::VerificationFailed { failed } =
            classify(Some(1), ERR_JSON.as_bytes(), err.as_bytes())
        else {
            panic!();
        };
        assert_eq!(failed.len(), 2);
        assert_eq!(failed[0].verus_order, 0);
        assert_eq!(failed[1].verus_order, 1);
        assert_eq!(failed[1].message, "possible division by zero");
        // No primary span: the first span is used.
        let s = failed[1].span.span.as_ref().unwrap();
        assert_eq!(
            (s.file(), s.start_line(), s.start_col(), s.end_col()),
            ("src/lib.rs", 3, 5, 9)
        );
    }

    // -- ExclusionSet --------------------------------------------------------

    fn func(module: &str, name: &str) -> SourceFunction {
        SourceFunction {
            bit_vector: false,
            literal_true_ensures: false,
            id: FunctionId::new(format!("{module}::{name}")),
            rust_path: format!("{module}::{name}"),
            module_path: module.into(),
            mode: FunctionMode::Exec,
            form: DeclarationForm::FnItem,
            in_verus_macro: true,
            attributes: vec![],
            has_body: true,
            body_span: None,
            span: SpanCandidates::default(),
            parent_function: None,
            is_trait_method_declaration: false,
            implements: None,
            has_returns_clause: false,
            default_ensures_clauses: 0,
            elements: vec![],
            assume_sites: vec![],
            uninspected: vec![],
        }
    }

    fn model() -> SourceModel {
        let mut m = SourceModel {
            functions: vec![
                func("crate", "loop_assume"),
                func("crate", "closure_assume"),
                func("crate", "plain"),
                func("crate::dir", "dir_fn"),
                func("crate::dir::inner", "inner_lemma"),
                func("crate::modfile", "Shape::size"),
                func("crate::modfile", "Shape::size_spec"),
                func("crate::modfile", "Sq::size"),
            ],
            ..Default::default()
        };
        m.normalize();
        m
    }

    fn kept(args: &[&str]) -> Result<Vec<String>, String> {
        let m = model();
        let ex = exclusion_set(&os(args), &m)?;
        Ok(m.functions
            .iter()
            .filter(|f| !ex.contains(&f.id))
            .map(|f| f.rust_path.clone())
            .collect())
    }

    #[test]
    fn exclusion_follows_user_filter_rules() {
        assert_eq!(kept(&[]).unwrap().len(), 8);
        assert!(kept(&["--no-verify"]).unwrap().is_empty());
        assert_eq!(
            kept(&["--verify-root"]).unwrap(),
            [
                "crate::closure_assume",
                "crate::loop_assume",
                "crate::plain"
            ]
        );
        assert_eq!(
            kept(&["--verify-module", "dir"]).unwrap(),
            ["crate::dir::dir_fn", "crate::dir::inner::inner_lemma"]
        );
        assert_eq!(
            kept(&["--verify-only-module=dir"]).unwrap(),
            ["crate::dir::dir_fn"]
        );
        assert_eq!(
            kept(&["--verify-root", "--verify-function", "loop_assume"]).unwrap(),
            ["crate::loop_assume"]
        );
        assert_eq!(
            kept(&["--verify-root", "--verify-function", "*assume*"]).unwrap(),
            ["crate::closure_assume", "crate::loop_assume"]
        );
        // A unique substring match.
        assert_eq!(
            kept(&["--verify-root", "--verify-function", "pla"]).unwrap(),
            ["crate::plain"]
        );
        // An exact match wins over substring matches.
        assert_eq!(
            kept(&[
                "--verify-only-module",
                "modfile",
                "--verify-function",
                "Sq::size"
            ])
            .unwrap(),
            ["crate::modfile::Sq::size"]
        );
        // Several substring matches: Verus rejects the pattern (Spike 7, 4.2).
        let e = kept(&[
            "--verify-only-module",
            "modfile",
            "--verify-function",
            "size",
        ])
        .unwrap_err();
        assert!(e.contains("3 substring matches"), "{e}");
        // With a wildcard there is no substring fallback.
        let e = kept(&["--verify-root", "--verify-function", "*zzz"]).unwrap_err();
        assert!(e.contains("0 substring matches"), "{e}");
        // Arguments after `--` are not Verus's.
        assert_eq!(kept(&["--", "--no-verify"]).unwrap().len(), 8);
    }
}
