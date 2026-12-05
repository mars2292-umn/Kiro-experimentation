//! The fallback driver: SMT-text capture and replay (task 22.7; design,
//! Verus_Driver, fallback; Requirements 5.2 to 5.4, 5.6 to 5.8, 5.10, 6.1).
//!
//! The pinned Verus runs unpatched with the capture arguments of the runner
//! (task 22.1) plus `--log smt --log-dir <private directory>` (Spike 5).
//! For a crate that verifies, the driver
//!
//! 1. builds the SourceModel (task 22.4) from the crate root named in the
//!    Verus_Arguments and the dep-info Verus wrote;
//! 2. reads the query records of the log (task 22.5's `smt_log`) and
//!    enumerates the Proof_Obligations with `obligations::enumerate`,
//!    owners resolved by `PathResolver`;
//! 3. keeps the log text, and on request rebuilds each Obligation_Query as
//!    SMT-LIB text ([`FallbackQueries`]): assertions sorted into Prelude,
//!    attributed Hypotheses and Uncertain ones ([`attribution`]), guarded by
//!    the core Labeler through [`SmtTerm`], the query's other goal labels
//!    disabled (Spike 4).
//!
//! No logged query carries a source location (Spike 1). What the log does
//! tie to a Source_Element is the function's own requires clauses (by their
//! position and their `req%` definition) and the ensures clauses of the
//! crate's functions (by the `ens%` definitions); everything else that is
//! not Prelude, in particular every Hypothesis of a function body, is an
//! Unattributed_Hypothesis (Requirement 5.7), which makes the Core_Analyzer
//! report Assumed_Necessary where it would otherwise report Not_Covered.
//! Sound, less informative (design, Integration approach).
//!
//! The CLI picks this driver when `pinned::SUPPORTED_VERUS` gives the
//! installed Verus the approach `IntegrationApproach::SmtTextCapture`, with
//! [`FallbackDriver::new`].

mod attribution;
mod log;
mod query;
mod sexp;

pub use query::{AttributionCounts, FallbackCapture, FallbackQueries, SmtTerm};

use crate::pinned::IntegrationApproach;
use crate::preflight::{self, ToolEnv};
use crate::runner::{self, CaptureDir, RunOutcome, VerusInvocation, run_verus};
use crate::source_model::{ExtractConfig, FsReader, extract, parse_dep_info};
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use verus_cov_core::driver_api::{
    DriverConfig, PreflightError, RawObligation, SolverVersions, VerifiedRun, VerusDriver,
    VerusResult,
};
use verus_cov_model::report::RecordedArgument;
use verus_cov_model::source::SourceModel;

/// The fallback [`VerusDriver`].
#[derive(Debug, Clone)]
pub struct FallbackDriver {
    verus: PathBuf,
    env: ToolEnv,
}

/// What [`FallbackDriver::run_capture`] read from a verified run.
pub struct FallbackRun {
    pub source_model: SourceModel,
    pub capture: FallbackCapture,
}

impl FallbackRun {
    pub fn obligations(&self) -> &[RawObligation] {
        &self.capture.enumeration.obligations
    }

    pub fn into_verified_run(self) -> VerifiedRun {
        VerifiedRun {
            source_model: self.source_model,
            obligations: self.capture.enumeration.obligations,
            function_rlimits: self.capture.function_rlimits,
            outside_trait_requires: self.capture.outside_trait_requires,
            // The SMT log names no construct of Requirement 11.7.
            unsupported_constructs: Vec::new(),
            label_only_failures: Vec::new(),
            query_access: Box::new(self.capture.queries),
        }
    }
}

impl FallbackDriver {
    /// `verus` is the Verus executable the preflight located; `env` the
    /// environment it searched (for the Z3 lookup of `detect_versions`).
    pub fn new(verus: impl Into<PathBuf>, env: ToolEnv) -> Self {
        Self {
            verus: verus.into(),
            env,
        }
    }

    /// Runs Verus. A verified run gives its captured queries; any other
    /// outcome its [`VerusResult`].
    pub fn run_capture(
        &self,
        verus_args: &[OsString],
        cfg: &DriverConfig,
    ) -> Result<FallbackRun, Box<VerusResult>> {
        let capture = CaptureDir::new().map_err(|e| VerusResult::CannotStartVerus {
            os_error: format!("cannot create a private temporary directory: {e}"),
        })?;
        let run = run_verus(
            &VerusInvocation {
                verus: &self.verus,
                verus_args,
                z3_path: &cfg.z3_path,
                approach: IntegrationApproach::SmtTextCapture,
            },
            capture,
        );
        let args = CrateArgs::from_verus_args(verus_args);
        let run = match run.finish_unverified(|dep_info| source_model(&args, dep_info)) {
            Ok(result) => return Err(Box::new(result)),
            Err(run) => run,
        };
        let stderr = match &run.outcome {
            RunOutcome::Verified { stderr, .. } => stderr.clone(),
            _ => String::new(),
        };
        let error = |reason: String| VerusResult::VerusError {
            stderr: format!("{stderr}verus-cov (fallback driver): {reason}\n").into_bytes(),
        };
        let crate_name = args
            .crate_name
            .clone()
            .ok_or_else(|| error("no crate root file (`*.rs`) among the Verus arguments".into()))?;
        let model = source_model(&args, &run.capture.dep_info_path());
        let capture =
            FallbackCapture::from_log_dir(&run.capture.log_dir(), model.clone(), &crate_name)
                .map_err(|e| error(format!("cannot read Verus's SMT log: {e}")))?;
        Ok(FallbackRun {
            source_model: model,
            capture,
        })
    }
}

impl VerusDriver for FallbackDriver {
    fn detect_versions(&self) -> Result<SolverVersions, PreflightError> {
        preflight::detect_versions(&self.verus, &self.env)
    }

    fn added_arguments(&self, verus_args: &[OsString]) -> Vec<RecordedArgument> {
        runner::recorded_added_arguments(verus_args, IntegrationApproach::SmtTextCapture)
    }

    fn run(&self, verus_args: &[OsString], cfg: &DriverConfig) -> VerusResult {
        match self.run_capture(verus_args, cfg) {
            Ok(run) => VerusResult::Verified(run.into_verified_run()),
            Err(result) => *result,
        }
    }
}

/// What the Verus_Arguments say about the Target_Crate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CrateArgs {
    /// The first argument, before any bare `--`, that ends in `.rs`.
    pub root_file: Option<PathBuf>,
    /// `--crate-name`, else the root file's stem with `-` as `_` (rustc's
    /// rule): the first segment of Verus's paths.
    pub crate_name: Option<String>,
    /// Every `--cfg` value.
    pub cfgs: BTreeSet<String>,
}

impl CrateArgs {
    pub fn from_verus_args(verus_args: &[OsString]) -> Self {
        let tokens: Vec<&OsStr> = verus_args
            .iter()
            .map(OsString::as_os_str)
            .take_while(|a| *a != OsStr::new("--"))
            .collect();
        let mut out = CrateArgs::default();
        let mut name = None;
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i].to_string_lossy();
            let mut value = |option: &str| -> Option<String> {
                let rest = t.strip_prefix(option)?;
                if rest.is_empty() {
                    i += 1;
                    tokens.get(i).map(|v| v.to_string_lossy().into_owned())
                } else {
                    rest.strip_prefix('=').map(str::to_owned)
                }
            };
            if let Some(v) = value("--crate-name") {
                name.get_or_insert(v);
            } else if let Some(v) = value("--cfg") {
                out.cfgs.insert(v);
            } else if !t.starts_with('-') && t.ends_with(".rs") && out.root_file.is_none() {
                out.root_file = Some(PathBuf::from(tokens[i]));
            }
            i += 1;
        }
        out.crate_name = name.or_else(|| {
            out.root_file
                .as_ref()?
                .file_stem()
                .map(|s| s.to_string_lossy().replace('-', "_"))
        });
        out
    }
}

/// The SourceModel of the crate the arguments name; empty when they name no
/// root file.
fn source_model(args: &CrateArgs, dep_info: &Path) -> SourceModel {
    let Some(root) = &args.root_file else {
        return SourceModel::default();
    };
    let base = std::env::current_dir().unwrap_or_default();
    let dep_info_files = std::fs::read_to_string(dep_info)
        .ok()
        .map(|t| parse_dep_info(&t, &base));
    let config = ExtractConfig {
        crate_root_file: root.clone(),
        cfgs: args.cfgs.clone(),
        dep_info_files,
    };
    extract(&config, &FsReader).model
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn crate_arguments() {
        let a = CrateArgs::from_verus_args(&os(&[
            "--crate-type=lib",
            "src/my-crate.rs",
            "--cfg",
            "feature=\"x\"",
            "--cfg=y",
            "other.rs",
            "--",
            "--cfg",
            "z",
        ]));
        assert_eq!(a.root_file, Some(PathBuf::from("src/my-crate.rs")));
        assert_eq!(a.crate_name.as_deref(), Some("my_crate"));
        assert_eq!(
            a.cfgs.iter().map(String::as_str).collect::<Vec<_>>(),
            ["feature=\"x\"", "y"]
        );
        let b = CrateArgs::from_verus_args(&os(&["--crate-name", "k", "lib.rs"]));
        assert_eq!(b.crate_name.as_deref(), Some("k"));
        let c = CrateArgs::from_verus_args(&os(&["--crate-name=k2", "lib.rs"]));
        assert_eq!(c.crate_name.as_deref(), Some("k2"));
        assert_eq!(
            CrateArgs::from_verus_args(&os(&["--", "a.rs"])),
            CrateArgs::default()
        );
    }

    #[test]
    fn added_arguments_are_the_capture_arguments() {
        let d = FallbackDriver::new("verus", ToolEnv::default());
        let got: Vec<String> = d
            .added_arguments(&os(&["lib.rs"]))
            .into_iter()
            .map(|a| match a {
                RecordedArgument::Text(t) => t,
                RecordedArgument::NonUtf8 { .. } => panic!(),
            })
            .collect();
        assert_eq!(
            got,
            [
                "--output-json",
                "--error-format=json",
                "--emit=dep-info=<temporary path>",
                "--log",
                "smt",
                "--log-dir",
                "<temporary path>"
            ]
        );
    }
}
