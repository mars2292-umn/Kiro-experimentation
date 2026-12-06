//! The real tools of a run (task 23.6): Verus and Z3 found as the preflight
//! finds them, and the Verus_Driver of the integration approach
//! (`verus_cov_verus::pinned::SUPPORTED_VERUS`).
//!
//! The Verus executable is `verus` on the search path (D-9). For the pinned
//! version the approach is the patched Verus, so the `verus` found must be
//! the build of `crates/verus-cov-verus/primary-patch/build.sh`, with the
//! committed patch's hash beside it; the preflight refuses the release build
//! and any other modified build (Unsupported_Configuration). Put the
//! patched build's directory first on the search path:
//!
//! ```text
//! PATH="$VERUS_COV_PATCHED_DIR:$PATH" verus-cov src/lib.rs --crate-type=lib
//! ```
//!
//! **The Check solver.** When [`Z3_FORK_ENV`] (`VERUS_COV_Z3_FORK`) names the
//! `z3fork` helper (`crates/verus-cov-solver/fork-helper/`), the Checks run
//! on it in fork mode, which parses each query once instead of once per
//! Check. Verus still runs its own Z3. The helper must report the same Z3
//! version, and the report's `z3_sha256` is then the helper's hash, since
//! the helper's resource counts differ slightly from the executable's.

use crate::pipeline::{Prepared, Tools};
use std::ffi::OsString;
use std::path::PathBuf;
use verus_cov_core::driver_api::{PreflightError, QueryAccess, SolverVersions, VerusDriver};
use verus_cov_core::solver_api::SolverProvider;
use verus_cov_solver::z3_session::Z3Provider;
use verus_cov_verus::fallback::{CrateArgs, FallbackDriver};
use verus_cov_verus::pinned::{IntegrationApproach, VerusBuild};
use verus_cov_verus::preflight::{self, PreflightFailure, ToolEnv};
use verus_cov_verus::primary::PrimaryDriver;
use verus_cov_verus::source_model::ExtractConfig;

/// Verus and Z3 from the process environment.
#[derive(Debug, Clone, Default)]
pub struct SystemTools {
    pub env: ToolEnv,
    /// [`Z3_FORK_ENV`], when set and not empty.
    pub z3_fork: Option<PathBuf>,
}

/// Names the `z3fork` helper that runs the Checks (module documentation).
pub const Z3_FORK_ENV: &str = "VERUS_COV_Z3_FORK";

impl SystemTools {
    pub fn from_process() -> Self {
        Self {
            env: ToolEnv::from_process(),
            z3_fork: std::env::var_os(Z3_FORK_ENV)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
        }
    }
}

/// The SourceModel extraction settings the Verus_Arguments give: the crate
/// root file and the `--cfg` values.
pub fn extract_config(verus_args: &[OsString]) -> ExtractConfig {
    let args = CrateArgs::from_verus_args(verus_args);
    ExtractConfig {
        crate_root_file: args.root_file.unwrap_or_default(),
        cfgs: args.cfgs,
        dep_info_files: None,
    }
}

impl Tools for SystemTools {
    fn prepare(&self, verus_args: &[OsString]) -> Result<Prepared<'_>, PreflightFailure> {
        let mut p = preflight::preflight(verus_args, &self.env)?;
        if let Some(helper) = &self.z3_fork {
            let version =
                preflight::detect_z3_version(helper).map_err(PreflightFailure::Detection)?;
            if version != p.versions.z3_version {
                return Err(PreflightFailure::UnsupportedZ3 {
                    version,
                    z3_path: helper.clone(),
                });
            }
            p.versions.z3_sha256 = preflight::sha256_file(helper).map_err(|e| {
                PreflightFailure::Detection(PreflightError::Z3VersionUnknown {
                    reason: format!("could not read {}: {e}", helper.display()),
                })
            })?;
        }
        let driver: Box<dyn VerusDriver> = match (p.supported.approach, p.build) {
            (IntegrationApproach::PatchedVerus, VerusBuild::Patched) => Box::new(PrimaryDriver {
                verus: p.verus.clone(),
                extract: extract_config(verus_args),
            }),
            (IntegrationApproach::SmtTextCapture, _) => {
                Box::new(FallbackDriver::new(p.verus.clone(), self.env.clone()))
            }
            // `check_versions` refuses this pair; kept as a refusal so that
            // a change there cannot run the release build as the patched one.
            (IntegrationApproach::PatchedVerus, VerusBuild::Release) => {
                return Err(PreflightFailure::ReleaseNeedsPatch {
                    version: p.versions.verus_version,
                    commit: p.versions.verus_commit,
                    verus: p.verus,
                });
            }
        };
        Ok(Prepared {
            versions: p.versions,
            driver,
            verus_time: p.verus_time,
        })
    }

    fn solver<'q>(
        &self,
        versions: &SolverVersions,
        queries: &'q (dyn QueryAccess + Sync),
    ) -> Box<dyn SolverProvider + 'q> {
        match &self.z3_fork {
            Some(helper) => Box::new(Z3Provider::forking(helper.clone(), queries)),
            None => Box::new(Z3Provider::new(versions.z3_path.clone(), queries)),
        }
    }
}
