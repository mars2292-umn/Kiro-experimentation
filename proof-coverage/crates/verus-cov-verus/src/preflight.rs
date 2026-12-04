//! Preflight checks (task 22.2; Requirements 20.1, 20.2, 20.5, 20.6; Spike 7).
//!
//! Before Verus runs, the preflight:
//!
//! 1. rejects every Verus_Argument on the deny-list
//!    ([`crate::unsupported_args`]);
//! 2. locates Verus on the search path and reads its version and commit from
//!    `verus --version --output-json`;
//! 3. locates Z3 in Verus's order ([`pinned::Z3_LOOKUP_ORDER`]), reads its
//!    version by sending `(get-info :version)` to it, as Verus does, and
//!    computes the SHA-256 of the executable;
//! 4. rejects a Verus or Z3 version that is not in [`pinned`]'s lists, and
//!    a build of a supported Verus that its integration approach cannot use
//!    ([`pinned::supported_build`]): the release build where the patched one
//!    is needed, or a modified build whose `PATCH_SHA256` file (written by
//!    `primary-patch/build.sh` beside the executable) is missing or names
//!    another patch than the committed one.
//!
//! The parsing steps are pure functions; the process steps take the
//! environment as a [`ToolEnv`] value, so tests can point them at fake
//! executables.

use crate::pinned::{
    self, BuildRefusal, PATCH_SHA256_FILE, SUPPORTED_VERUS, SUPPORTED_Z3_VERSIONS, SupportedVerus,
    VERUS_PATCH_SHA256, VerusBuild, Z3_ARGS, Z3_EXECUTABLE, Z3_LOOKUP_ORDER, Z3_PATH_ENV,
    Z3_VERSION_COMMAND, Z3Location,
};
use crate::unsupported_args::{FoundDeniedArgument, find_denied_arguments};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use verus_cov_core::driver_api::{PreflightError, SolverVersions};
use verus_cov_model::defaults::VERUS_EXECUTABLE;

// ---------------------------------------------------------------------------
// Environment
// ---------------------------------------------------------------------------

/// The parts of the process environment the preflight reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolEnv {
    /// The search path (`PATH`).
    pub path: Option<OsString>,
    /// [`Z3_PATH_ENV`] (`VERUS_Z3_PATH`), when set, even to an empty value.
    pub z3_path: Option<OsString>,
}

impl ToolEnv {
    /// The environment of this process.
    pub fn from_process() -> Self {
        Self {
            path: std::env::var_os("PATH"),
            z3_path: std::env::var_os(Z3_PATH_ENV),
        }
    }
}

/// The first executable file named `name` in the directories of
/// `search_path`, in order.
pub fn find_on_path(name: &str, search_path: Option<&OsString>) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    std::env::split_paths(search_path?)
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(&file))
        .find(|p| is_executable_file(p))
}

fn is_executable_file(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// The Verus executable: [`VERUS_EXECUTABLE`] on the search path (D-9).
pub fn locate_verus(env: &ToolEnv) -> Result<PathBuf, PreflightError> {
    find_on_path(VERUS_EXECUTABLE, env.path.as_ref()).ok_or_else(|| {
        PreflightError::CannotStartVerus {
            os_error: format!("`{VERUS_EXECUTABLE}` was not found on the search path (PATH)"),
        }
    })
}

/// The Z3 executable Verus would use, and where it was found, in Verus's
/// order: [`Z3_PATH_ENV`] when set (taken as given, as Verus does), then `z3`
/// in the directory of the Verus executable (its real path, after symbolic
/// links), then `z3` on the search path.
pub fn locate_z3(env: &ToolEnv, verus: &Path) -> Result<(PathBuf, Z3Location), PreflightError> {
    for location in Z3_LOOKUP_ORDER {
        let found = match location {
            Z3Location::EnvironmentVariable => env.z3_path.as_ref().map(PathBuf::from),
            Z3Location::BesideVerus => std::fs::canonicalize(verus)
                .ok()
                .and_then(|real| real.parent().map(Path::to_path_buf))
                .map(|dir| dir.join(format!("{Z3_EXECUTABLE}{}", std::env::consts::EXE_SUFFIX)))
                .filter(|p| is_executable_file(p)),
            Z3Location::SearchPath => find_on_path(Z3_EXECUTABLE, env.path.as_ref()),
        };
        if let Some(p) = found {
            return Ok((p, location));
        }
    }
    Err(PreflightError::Z3VersionUnknown {
        reason: format!(
            "no Z3 executable found: {Z3_PATH_ENV} is not set, there is no `{Z3_EXECUTABLE}` \
             beside `{}`, and none on the search path",
            verus.display()
        ),
    })
}

// ---------------------------------------------------------------------------
// Version parsing (pure)
// ---------------------------------------------------------------------------

/// The `verus.version` and `verus.commit` fields of the output of
/// `verus --version --output-json` (Spike 7, 5.2).
pub fn parse_verus_version(stdout: &[u8]) -> Result<(String, String), String> {
    let value: serde_json::Value = serde_json::from_slice(stdout)
        .map_err(|e| format!("the output of `verus --version --output-json` is not JSON: {e}"))?;
    let field = |name: &str| {
        value
            .get("verus")
            .and_then(|v| v.get(name))
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| {
                format!("the output of `verus --version --output-json` has no verus.{name}")
            })
    };
    Ok((field("version")?, field("commit")?))
}

/// The version in Z3's reply to `(get-info :version)`: `(:version "4.16.0")`.
pub fn parse_z3_version(stdout: &[u8]) -> Result<String, String> {
    let text = String::from_utf8_lossy(stdout);
    text.lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("(:version \"")?
                .strip_suffix("\")")
                .filter(|v| !v.is_empty() && !v.contains('"'))
                .map(str::to_owned)
        })
        .ok_or_else(|| {
            let shown: String = text.trim().chars().take(200).collect();
            format!("Z3 did not answer {Z3_VERSION_COMMAND} with (:version \"...\"); it printed: {shown:?}")
        })
}

/// The SHA-256 of a file, as lower-case hex (Requirement 19.3).
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

// ---------------------------------------------------------------------------
// Version detection (processes)
// ---------------------------------------------------------------------------

/// Runs `verus --version --output-json` and reads the version and commit.
pub fn detect_verus_version(verus: &Path) -> Result<(String, String), PreflightError> {
    let out = Command::new(verus)
        .args(pinned::VERUS_VERSION_ARGS)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| PreflightError::CannotStartVerus {
            os_error: format!("{}: {e}", verus.display()),
        })?;
    parse_verus_version(&out.stdout).map_err(|reason| PreflightError::VerusVersionUnknown {
        reason: format!("{reason} (exit status {})", out.status),
    })
}

/// Sends `(get-info :version)` to Z3, started as Verus starts it, and reads
/// the version.
pub fn detect_z3_version(z3: &Path) -> Result<String, PreflightError> {
    let unknown = |reason: String| PreflightError::Z3VersionUnknown { reason };
    let mut child = Command::new(z3)
        .args(Z3_ARGS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| unknown(format!("could not run {}: {e}", z3.display())))?;
    let script = format!("{Z3_VERSION_COMMAND}\n(exit)\n");
    if let Some(mut stdin) = child.stdin.take() {
        // A Z3 that exits early closes the pipe; its output still tells.
        let _ = stdin.write_all(script.as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| unknown(format!("could not read from {}: {e}", z3.display())))?;
    parse_z3_version(&out.stdout).map_err(|r| unknown(format!("{}: {r}", z3.display())))
}

/// The Verus and Z3 versions, the Z3 executable, and its hash.
pub fn detect_versions(verus: &Path, env: &ToolEnv) -> Result<SolverVersions, PreflightError> {
    detect_versions_timed(verus, env).map(|(v, _)| v)
}

/// [`detect_versions`], with the wall-clock time of the Verus invocation it
/// made (`verus --version --output-json`; Requirement 22.2).
pub fn detect_versions_timed(
    verus: &Path,
    env: &ToolEnv,
) -> Result<(SolverVersions, Duration), PreflightError> {
    let start = Instant::now();
    let (verus_version, verus_commit) = detect_verus_version(verus)?;
    let verus_time = start.elapsed();
    let (z3_path, _) = locate_z3(env, verus)?;
    let z3_version = detect_z3_version(&z3_path)?;
    let z3_sha256 = sha256_file(&z3_path).map_err(|e| PreflightError::Z3VersionUnknown {
        reason: format!("could not read {}: {e}", z3_path.display()),
    })?;
    Ok((
        SolverVersions {
            verus_version,
            verus_commit,
            z3_version,
            z3_path,
            z3_sha256,
        },
        verus_time,
    ))
}

/// The content of the [`PATCH_SHA256_FILE`] beside the Verus executable (its
/// real path, after symbolic links, as for the Z3 lookup), if readable.
pub fn patch_sha256_beside(verus: &Path) -> Option<String> {
    let real = std::fs::canonicalize(verus).ok()?;
    std::fs::read_to_string(real.parent()?.join(PATCH_SHA256_FILE)).ok()
}

// ---------------------------------------------------------------------------
// The preflight
// ---------------------------------------------------------------------------

/// Why the preflight refuses the run. Every variant but
/// [`PreflightFailure::Detection`] with [`PreflightError::CannotStartVerus`]
/// is the Unsupported_Configuration Exit_Status; that one is Verus_Error
/// (Requirement 1.12). The CLI owns the mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreflightFailure {
    /// Requirement 20.2: every denied argument found, with its reason.
    UnsupportedArguments(Vec<FoundDeniedArgument>),
    /// A version could not be determined (20.6), or Verus could not be
    /// started (1.12).
    Detection(PreflightError),
    /// Requirement 20.1.
    UnsupportedVerus { version: String, commit: String },
    /// The release build of a supported version whose integration approach
    /// needs the patched build (Requirement 20.1: only the patched build of
    /// that version is supported).
    ReleaseNeedsPatch {
        version: String,
        commit: String,
        verus: PathBuf,
    },
    /// A modified build of a supported commit that is not the patched build
    /// of the committed patch: its [`PATCH_SHA256_FILE`] is missing
    /// (`found` is `None`) or holds another hash.
    PatchMismatch {
        version: String,
        commit: String,
        verus: PathBuf,
        found: Option<String>,
    },
    /// Requirement 20.5.
    UnsupportedZ3 { version: String, z3_path: PathBuf },
}

impl fmt::Display for PreflightFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PreflightFailure::UnsupportedArguments(found) => {
                writeln!(f, "unsupported Verus arguments:")?;
                for (k, a) in found.iter().enumerate() {
                    if k > 0 {
                        writeln!(f)?;
                    }
                    write!(f, "  {a}")?;
                }
                Ok(())
            }
            PreflightFailure::Detection(e) => write!(f, "{e}"),
            PreflightFailure::UnsupportedVerus { version, commit } => write!(
                f,
                "unsupported Verus version {version} (commit {commit}); supported: {}",
                supported_list()
            ),
            PreflightFailure::ReleaseNeedsPatch {
                version,
                commit,
                verus,
            } => write!(
                f,
                "Verus {version} (commit {commit}) at {} is the release build; Verus_Cov needs \
                 the patched build of this commit (crates/verus-cov-verus/primary-patch/build.sh) \
                 first on the search path. Supported: {}",
                verus.display(),
                supported_list()
            ),
            PreflightFailure::PatchMismatch {
                version,
                commit,
                verus,
                found,
            } => {
                write!(
                    f,
                    "Verus {version} (commit {commit}) at {} is a modified build, but not the \
                     patched build Verus_Cov supports: ",
                    verus.display()
                )?;
                match found {
                    None => write!(f, "there is no {PATCH_SHA256_FILE} file beside it")?,
                    Some(h) => write!(
                        f,
                        "its {PATCH_SHA256_FILE} is {h:?}, not {VERUS_PATCH_SHA256} \
                         (rebuild it with crates/verus-cov-verus/primary-patch/build.sh)"
                    )?,
                }
                write!(f, ". Supported: {}", supported_list())
            }
            PreflightFailure::UnsupportedZ3 { version, z3_path } => write!(
                f,
                "unsupported Z3 version {version} at {}; supported: {}",
                z3_path.display(),
                SUPPORTED_Z3_VERSIONS.join(", ")
            ),
        }
    }
}

impl std::error::Error for PreflightFailure {}

/// The supported versions, one line each.
fn supported_list() -> String {
    SUPPORTED_VERUS
        .iter()
        .map(|v| match v.approach {
            pinned::IntegrationApproach::PatchedVerus => format!(
                "{}{} (commit {}, the patched build)",
                v.version,
                pinned::PATCHED_VERSION_SUFFIX,
                v.commit
            ),
            pinned::IntegrationApproach::SmtTextCapture => {
                format!("{} (commit {})", v.version, v.commit)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The supported Verus entry and build for detected versions, or why they
/// are unsupported (Requirements 20.1, 20.5). `verus` is the executable that
/// reported them and `patch_sha256` the content of the [`PATCH_SHA256_FILE`]
/// beside it ([`patch_sha256_beside`]).
pub fn check_versions(
    v: &SolverVersions,
    verus: &Path,
    patch_sha256: Option<&str>,
) -> Result<(&'static SupportedVerus, VerusBuild), PreflightFailure> {
    let found = pinned::supported_build(&v.verus_version, &v.verus_commit, patch_sha256).map_err(
        |refusal| match refusal {
            BuildRefusal::UnsupportedVersion => PreflightFailure::UnsupportedVerus {
                version: v.verus_version.clone(),
                commit: v.verus_commit.clone(),
            },
            BuildRefusal::ReleaseNeedsPatch(_) => PreflightFailure::ReleaseNeedsPatch {
                version: v.verus_version.clone(),
                commit: v.verus_commit.clone(),
                verus: verus.to_path_buf(),
            },
            BuildRefusal::PatchMismatch { found, .. } => PreflightFailure::PatchMismatch {
                version: v.verus_version.clone(),
                commit: v.verus_commit.clone(),
                verus: verus.to_path_buf(),
                found,
            },
        },
    )?;
    if !pinned::z3_version_supported(&v.z3_version) {
        return Err(PreflightFailure::UnsupportedZ3 {
            version: v.z3_version.clone(),
            z3_path: v.z3_path.clone(),
        });
    }
    Ok(found)
}

/// What a passed preflight found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preflight {
    /// The Verus executable to run.
    pub verus: PathBuf,
    pub versions: SolverVersions,
    /// The pinned entry, with the integration approach for this Verus.
    pub supported: &'static SupportedVerus,
    /// Which build of it is installed: [`VerusBuild::Patched`] exactly when
    /// the approach is [`pinned::IntegrationApproach::PatchedVerus`].
    pub build: VerusBuild,
    /// The wall-clock time of the Verus invocation the preflight made
    /// (Requirement 22.2).
    pub verus_time: Duration,
}

/// The whole preflight, in the order of the module documentation: the
/// argument check needs no process, so it runs first.
pub fn preflight(verus_args: &[OsString], env: &ToolEnv) -> Result<Preflight, PreflightFailure> {
    let denied = find_denied_arguments(verus_args);
    if !denied.is_empty() {
        return Err(PreflightFailure::UnsupportedArguments(denied));
    }
    let verus = locate_verus(env).map_err(PreflightFailure::Detection)?;
    let (versions, verus_time) =
        detect_versions_timed(&verus, env).map_err(PreflightFailure::Detection)?;
    let patch = patch_sha256_beside(&verus);
    let (supported, build) = check_versions(&versions, &verus, patch.as_deref())?;
    Ok(Preflight {
        verus,
        versions,
        supported,
        build,
        verus_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPIKE_7_VERSION: &str = r#"{
  "verus": {
    "profile": "release",
    "version": "0.2026.10.04.426d8b0",
    "platform": {
      "os": "macos",
      "arch": "aarch64"
    },
    "toolchain": "1.98.1-aarch64-apple-darwin (overridden by environment variable RUSTUP_TOOLCHAIN)",
    "commit": "426d8b01e7ffb910a36c15e1f870ff985bb61eef"
  }
}
"#;

    #[test]
    fn verus_version_from_spike_7_output() {
        let (v, c) = parse_verus_version(SPIKE_7_VERSION.as_bytes()).unwrap();
        assert_eq!(v, "0.2026.10.04.426d8b0");
        assert_eq!(c, "426d8b01e7ffb910a36c15e1f870ff985bb61eef");
        assert!(pinned::supported_verus(&v, &c).is_some());
    }

    #[test]
    fn verus_version_failures_name_the_problem() {
        let e = parse_verus_version(b"Verus: Version: 0.2026").unwrap_err();
        assert!(e.contains("not JSON"), "{e}");
        let e = parse_verus_version(br#"{"verus":{"version":"x"}}"#).unwrap_err();
        assert!(e.contains("verus.commit"), "{e}");
        let e = parse_verus_version(br#"{"verus":{"version":"","commit":"c"}}"#).unwrap_err();
        assert!(e.contains("verus.version"), "{e}");
    }

    #[test]
    fn z3_version_from_get_info() {
        assert_eq!(
            parse_z3_version(b"(:version \"4.16.0\")\n").unwrap(),
            "4.16.0"
        );
        assert_eq!(
            parse_z3_version(b"success\n  (:version \"4.15.9\")  \n").unwrap(),
            "4.15.9"
        );
        // `z3 --version` prints a different format, which is not accepted.
        let e = parse_z3_version(b"Z3 version 4.16.0 - 64 bit\n").unwrap_err();
        assert!(e.contains("Z3 version 4.16.0"), "{e}");
        assert!(parse_z3_version(b"").is_err());
    }

    #[test]
    fn version_support_checks() {
        let v = &SUPPORTED_VERUS[0];
        let verus = Path::new("/opt/verus/verus");
        let hash = Some(VERUS_PATCH_SHA256);
        let ok = SolverVersions {
            verus_version: format!("{}{}", v.version, pinned::PATCHED_VERSION_SUFFIX),
            verus_commit: v.commit.into(),
            z3_version: "4.16.0".into(),
            z3_path: "/opt/z3".into(),
            z3_sha256: "00".into(),
        };
        assert_eq!(
            check_versions(&ok, verus, hash).unwrap(),
            (v, VerusBuild::Patched)
        );
        // The release build, and modified builds that are not the patched
        // one, are Unsupported_Configuration with the reason.
        let mut release = ok.clone();
        release.verus_version = v.version.into();
        let e = check_versions(&release, verus, hash).unwrap_err();
        assert!(
            matches!(e, PreflightFailure::ReleaseNeedsPatch { .. }),
            "{e:?}"
        );
        let shown = e.to_string();
        assert!(
            shown.contains("release build") && shown.contains("build.sh"),
            "{shown}"
        );
        let e = check_versions(&ok, verus, None).unwrap_err();
        assert!(e.to_string().contains("no PATCH_SHA256"), "{e}");
        let e = check_versions(&ok, verus, Some("abc\n")).unwrap_err();
        assert_eq!(
            e,
            PreflightFailure::PatchMismatch {
                version: ok.verus_version.clone(),
                commit: v.commit.into(),
                verus: verus.into(),
                found: Some("abc".into()),
            }
        );
        let mut bad = ok.clone();
        bad.verus_commit = "0123".into();
        let e = check_versions(&bad, verus, hash).unwrap_err();
        assert!(matches!(e, PreflightFailure::UnsupportedVerus { .. }));
        let shown = e.to_string();
        assert!(
            shown.contains("0123") && shown.contains(v.commit),
            "{shown}"
        );
        let mut bad = ok.clone();
        bad.z3_version = "4.15.9".into();
        let shown = check_versions(&bad, verus, hash).unwrap_err().to_string();
        assert!(
            shown.contains("4.15.9") && shown.contains("4.16.0"),
            "{shown}"
        );
    }

    #[test]
    fn denied_arguments_are_listed_with_reasons() {
        let args: Vec<OsString> = ["-V", "debug", "--no-lifetime"].map(OsString::from).into();
        let e = preflight(&args, &ToolEnv::default()).unwrap_err();
        let PreflightFailure::UnsupportedArguments(found) = &e else {
            panic!("{e:?}");
        };
        assert_eq!(found.len(), 2);
        let shown = e.to_string();
        for a in found {
            assert!(shown.contains(&a.text) && shown.contains(a.entry.reason));
        }
    }

    #[test]
    fn no_verus_on_the_path_cannot_start_verus() {
        let e = preflight(&[], &ToolEnv::default()).unwrap_err();
        assert!(
            matches!(
                e,
                PreflightFailure::Detection(PreflightError::CannotStartVerus { .. })
            ),
            "{e:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_patch_hash_is_read_beside_the_real_executable() {
        let dir = std::env::temp_dir().join(format!("verus-cov-patch-{}", std::process::id()));
        let (build, bin) = (dir.join("build"), dir.join("bin"));
        std::fs::create_dir_all(&build).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(build.join("verus"), b"").unwrap();
        std::os::unix::fs::symlink(build.join("verus"), bin.join("verus")).unwrap();
        assert_eq!(patch_sha256_beside(&bin.join("verus")), None);
        std::fs::write(build.join(PATCH_SHA256_FILE), "abc\n").unwrap();
        // Through the link, as the Z3 lookup reads `z3` beside the real path.
        assert_eq!(
            patch_sha256_beside(&bin.join("verus")).as_deref(),
            Some("abc\n")
        );
        assert_eq!(patch_sha256_beside(&dir.join("missing")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sha256_of_a_known_file() {
        let dir = std::env::temp_dir().join(format!("verus-cov-sha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("abc");
        std::fs::write(&f, b"abc").unwrap();
        assert_eq!(
            sha256_file(&f).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(sha256_file(&f).is_err());
    }
}
