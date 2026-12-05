//! The primary Verus_Driver (task 22.6; design, Verus_Driver; Spikes 1, 4,
//! 5 and 6; Requirements 2.9, 5.2 to 5.8, 5.10, 6.1, 14.1, 14.6).
//!
//! It runs the patched Verus that `primary-patch/build.sh` builds from the
//! pinned commit, as a child process, with the sidecar directory set
//! ([`SIDECAR_DIR_ENV`]); nothing of Verus is linked. The patch
//! (`primary-patch/verus.patch`, extending Spike 1's prototype) labels every
//! Source_Element's Hypotheses inside Verus and writes the sidecar described
//! in `verus_cov_model::sidecar`: the elements found in VIR, and per AIR
//! context the SMT text sent to Z3 with each query's goals and the
//! attribution of each assertion.
//!
//! The driver then:
//!
//! - maps the VIR elements and functions to the SourceModel (task 22.4) by
//!   span ([`elements`]); the patch's Labels are renamed to the core
//!   Labeler's names (`labeler::label_for`) and Labels of unmapped elements
//!   are dropped, which leaves their Hypotheses unguarded and
//!   unattributed;
//! - enumerates the Proof_Obligations from the sidecar's query records by
//!   task 22.5's rules;
//! - attributes each obligation's assertions with the core Labeler
//!   ([`access::PrimaryQueries::labeled`]): Prelude and control-flow
//!   assertions unguarded, guarded Hypotheses to their mapped owners,
//!   undecided assertions as Unattributed_Hypotheses;
//! - builds each Obligation_Query as the query Verus first checked with the
//!   other goal labels of that query disabled (Spike 4), and each
//!   Precondition_Check query as the function's main body query without the
//!   negated goal, every Label enabled (Spike 6; Requirement 14.1). A
//!   function with no main body query has no Precondition_Check query
//!   (Requirement 14.6).
//!
//! The run adds only the capture arguments of `runner.rs`; the sidecar
//! directory is passed in the environment.
//!
//! The Labels change the SMT text Verus sends to Z3, and on a large crate
//! that can change Verus's verdict on a goal (DECISIONS.md, 2026-12-04).
//! So when the labelled run reports Failed_Obligations, the driver runs the
//! same Verus again without the sidecar directory, which turns the patch
//! off, and takes the verdict from that run (Requirement 2.9). If it
//! verifies, the result is built from the labelled run's sidecar, which
//! Verus writes for a failing run too, and the goals that failed only with
//! Labels are handed on as `label_only_failures`.

pub mod access;
pub mod elements;
mod paths;
mod smt;

use crate::pinned::IntegrationApproach;
use crate::preflight::{self, ToolEnv};
use crate::runner::{self, CaptureDir, RunOutcome, VerusInvocation, VerusRun};
use crate::source_model::{self, ExtractConfig, FsReader};
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Instant;
use verus_cov_core::driver_api::{
    DriverConfig, PreflightError, SolverVersions, VerifiedRun, VerusDriver, VerusResult,
};
use verus_cov_model::report::RecordedArgument;
use verus_cov_model::sidecar::{
    ELEMENTS_FILE, ElementsFile, QUERY_FILE_PREFIX, QueryFile, SIDECAR_DIR_ENV, SidecarError,
};
use verus_cov_model::source::SourceModel;

pub use access::PrimaryQueries;

/// Everything the patched Verus wrote for one run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sidecar {
    pub elements: ElementsFile,
    /// In file-name order.
    pub files: Vec<QueryFile>,
}

/// Why the sidecar could not be used.
#[derive(Debug)]
pub enum PrimaryError {
    Io {
        path: PathBuf,
        error: std::io::Error,
    },
    Json {
        path: PathBuf,
        error: serde_json::Error,
    },
    Format {
        path: PathBuf,
        error: SidecarError,
    },
    Enumeration(crate::obligations::EnumerationError),
    /// The sidecar's queries and the enumeration disagree: a driver bug.
    Inconsistent(String),
}

impl fmt::Display for PrimaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrimaryError::Io { path, error } => {
                write!(
                    f,
                    "cannot read the sidecar file {}: {error}",
                    path.display()
                )
            }
            PrimaryError::Json { path, error } => {
                write!(
                    f,
                    "the sidecar file {} is not valid: {error}",
                    path.display()
                )
            }
            PrimaryError::Format { path, error } => {
                write!(f, "the sidecar file {}: {error}", path.display())
            }
            PrimaryError::Enumeration(e) => write!(f, "the sidecar's queries: {e}"),
            PrimaryError::Inconsistent(m) => write!(f, "the sidecar's queries: {m}"),
        }
    }
}

impl std::error::Error for PrimaryError {}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, PrimaryError> {
    let text = std::fs::read_to_string(path).map_err(|error| PrimaryError::Io {
        path: path.to_owned(),
        error,
    })?;
    serde_json::from_str(&text).map_err(|error| PrimaryError::Json {
        path: path.to_owned(),
        error,
    })
}

/// Reads and checks the sidecar in `dir`.
pub fn read_sidecar(dir: &Path) -> Result<Sidecar, PrimaryError> {
    let path = dir.join(ELEMENTS_FILE);
    let elements: ElementsFile = read_json(&path)?;
    elements
        .validate()
        .map_err(|error| PrimaryError::Format { path, error })?;
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map_err(|error| PrimaryError::Io {
            path: dir.to_owned(),
            error,
        })?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(QUERY_FILE_PREFIX) && n.ends_with(".json"))
        .collect();
    names.sort();
    let mut files = Vec::with_capacity(names.len());
    for n in names {
        let path = dir.join(&n);
        let file: QueryFile = read_json(&path)?;
        file.validate()
            .map_err(|error| PrimaryError::Format { path, error })?;
        files.push(file);
    }
    Ok(Sidecar { elements, files })
}

/// The [`VerifiedRun`] of a sidecar and the SourceModel of the same crate.
pub fn verified_run(
    sidecar: Sidecar,
    source_model: SourceModel,
) -> Result<VerifiedRun, PrimaryError> {
    let queries = PrimaryQueries::new(sidecar, &source_model)?;
    Ok(VerifiedRun {
        obligations: queries.enumeration().obligations.clone(),
        function_rlimits: queries.function_rlimits(),
        outside_trait_requires: queries.outside_trait_requires(),
        // The sidecar names no construct of Requirement 11.7.
        unsupported_constructs: Vec::new(),
        label_only_failures: Vec::new(),
        source_model,
        query_access: Box::new(queries),
    })
}

/// The sidecar directory inside a run's capture directory.
pub fn sidecar_dir(capture: &CaptureDir) -> PathBuf {
    capture.path().join("sidecar")
}

/// Runs the patched Verus once, with the sidecar directory set.
pub fn run_patched(
    verus: &Path,
    verus_args: &[OsString],
    z3_path: &Path,
    capture: CaptureDir,
) -> VerusRun {
    run_child(verus, verus_args, z3_path, capture, true)
}

/// Runs the patched Verus once without the sidecar directory: Verus with no
/// Labels and no sidecar, as an unpatched Verus runs (the verdict run).
pub fn run_unlabelled(
    verus: &Path,
    verus_args: &[OsString],
    z3_path: &Path,
    capture: CaptureDir,
) -> VerusRun {
    run_child(verus, verus_args, z3_path, capture, false)
}

fn run_child(
    verus: &Path,
    verus_args: &[OsString],
    z3_path: &Path,
    capture: CaptureDir,
    labelled: bool,
) -> VerusRun {
    let invocation = VerusInvocation {
        verus,
        verus_args,
        z3_path,
        approach: IntegrationApproach::PatchedVerus,
    };
    let dir = sidecar_dir(&capture);
    let mut cmd = invocation.command(&capture);
    let ready = if labelled {
        cmd.env(SIDECAR_DIR_ENV, &dir);
        std::fs::create_dir_all(&dir)
    } else {
        cmd.env_remove(SIDECAR_DIR_ENV);
        Ok(())
    };
    let start = Instant::now();
    let output = ready.and_then(|()| cmd.output());
    let wall_time = start.elapsed();
    let outcome = match output {
        Ok(out) => runner::classify(out.status.code(), &out.stdout, &out.stderr),
        Err(e) => runner::RunOutcome::CannotStartVerus {
            os_error: format!("{}: {e}", verus.display()),
        },
    };
    VerusRun {
        outcome,
        wall_time,
        capture,
    }
}

/// The primary Verus_Driver.
#[derive(Debug, Clone)]
pub struct PrimaryDriver {
    /// The patched Verus executable (`.tools/verus-cov-patched/verus` after
    /// `primary-patch/build.sh`).
    pub verus: PathBuf,
    /// The SourceModel extraction settings; the dep-info files of each run
    /// are added to them.
    pub extract: ExtractConfig,
}

impl PrimaryDriver {
    fn source_model(&self, dep_info: &Path) -> SourceModel {
        let mut config = self.extract.clone();
        if let Ok(text) = std::fs::read_to_string(dep_info) {
            let cwd = std::env::current_dir().unwrap_or_default();
            config.dep_info_files = Some(source_model::parse_dep_info(&text, &cwd));
        }
        source_model::extract(&config, &FsReader).model
    }
}

impl VerusDriver for PrimaryDriver {
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError> {
        preflight::detect_versions(&self.verus, &ToolEnv::from_process())
    }

    fn added_arguments(&self, verus_args: &[OsString]) -> Vec<RecordedArgument> {
        runner::recorded_added_arguments(verus_args, IntegrationApproach::PatchedVerus)
    }

    fn run(&self, verus_args: &[OsString], cfg: &DriverConfig) -> VerusResult {
        let capture = match new_capture() {
            Ok(c) => c,
            Err(e) => return capture_error(e),
        };
        let VerusRun {
            outcome,
            wall_time,
            capture,
        } = run_patched(&self.verus, verus_args, &cfg.z3_path, capture);
        let (capture, label_only_failures) = match outcome {
            RunOutcome::VerificationFailed { failed } => {
                // Requirement 2.9: the verdict is the unlabelled run's.
                let verdict = match new_capture() {
                    Ok(c) => run_unlabelled(&self.verus, verus_args, &cfg.z3_path, c),
                    Err(e) => return capture_error(e),
                };
                if let Ok(result) = verdict.finish_unverified(|dep| self.source_model(dep)) {
                    return result;
                }
                (capture, failed)
            }
            outcome => {
                let run = VerusRun {
                    outcome,
                    wall_time,
                    capture,
                };
                match run.finish_unverified(|dep| self.source_model(dep)) {
                    Ok(result) => return result,
                    Err(run) => (run.capture, Vec::new()),
                }
            }
        };
        let model = self.source_model(&capture.dep_info_path());
        match read_sidecar(&sidecar_dir(&capture)).and_then(|s| verified_run(s, model)) {
            Ok(mut v) => {
                v.label_only_failures = label_only_failures;
                VerusResult::Verified(v)
            }
            Err(e) => VerusResult::VerusError {
                stderr: format!(
                    "Verus verified the crate, but its coverage sidecar is unusable: {e}"
                )
                .into_bytes(),
            },
        }
    }
}

/// A fresh capture directory, or the Verus_Error that reports why not.
fn new_capture() -> Result<CaptureDir, String> {
    CaptureDir::new()
        .map_err(|e| format!("cannot create a temporary directory for Verus's output: {e}"))
}

/// The Verus_Error of a failed [`new_capture`].
fn capture_error(message: String) -> VerusResult {
    VerusResult::VerusError {
        stderr: message.into_bytes(),
    }
}

#[cfg(test)]
mod tests;
