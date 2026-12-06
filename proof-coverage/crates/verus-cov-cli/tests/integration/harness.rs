//! The integration harness (task 25.1): find the tools, copy a fixture crate
//! into a temporary directory, run the `verus-cov` binary there, and read
//! what it produced.
//!
//! - [`tools`] decides whether the tests run: `VERUS_COV_INTEGRATION=1`, a
//!   patched Verus build (`VERUS_COV_PATCHED_VERUS`, else a `verus` on the
//!   search path with a `PATCH_SHA256` file beside it), and a Z3
//!   (`VERUS_Z3_PATH`, else `z3` beside that Verus, else on the search path),
//!   the order the preflight uses. [`require_tools!`] skips a test without
//!   them.
//! - [`Fixture::copy`] copies `tests/fixtures/<name>` into a fresh temporary
//!   directory, removed when dropped; the binary runs with that directory as
//!   its current directory, so relative report paths land there.
//! - [`Fixture::run`] starts a [`Run`]: Verus_Cov_Options, Verus_Arguments,
//!   extra environment variables, directories put first on the search path
//!   (for shim executables, see [`ShimDir`]), and a log of what Verus_Cov
//!   sends to Z3 ([`Run::log_z3`]). [`Run::output`] runs the binary and
//!   returns a [`RunOutput`]: exit code, standard output and error, the
//!   report path, and the logged Z3 sessions.
//! - [`RunOutput::report`] validates the report against the schema and reads
//!   it with the Report_Parser; [`Snapshot`] records every file of the copy,
//!   to check afterwards that no Source_File changed.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::report::CoverageReport;
use verus_cov_report::parser::parse_report;
use verus_cov_report::schema::{SCHEMA_VERSION, validator};
use verus_cov_verus::pinned::{PATCH_SHA256_FILE, Z3_EXECUTABLE, Z3_PATH_ENV};
use verus_cov_verus::preflight::find_on_path;
use verus_cov_verus::runner::CaptureDir;

/// The variable that turns the integration tests on.
pub const ENABLE_ENV: &str = "VERUS_COV_INTEGRATION";

/// The patched Verus that `.tools/env.sh` exports.
pub const PATCHED_VERUS_ENV: &str = "VERUS_COV_PATCHED_VERUS";

/// The Verus_Arguments that verify a fixture crate: its root file as a
/// library.
pub const LIB_ARGS: [&str; 2] = ["src/lib.rs", "--crate-type=lib"];

/// The tools a run uses.
#[derive(Debug, Clone)]
pub struct Tools {
    /// The patched Verus executable; its directory goes first on the search
    /// path of every run, where the preflight looks for `verus`.
    pub verus: PathBuf,
    /// The Z3 every run is given through `VERUS_Z3_PATH`.
    pub z3: PathBuf,
}

/// The tools, or why the integration tests do not run.
pub fn tools() -> Result<Tools, String> {
    if std::env::var_os(ENABLE_ENV).as_deref() != Some("1".as_ref()) {
        return Err(format!("{ENABLE_ENV} is not 1"));
    }
    let path = std::env::var_os("PATH");
    let verus = match std::env::var_os(PATCHED_VERUS_ENV) {
        Some(p) => PathBuf::from(p),
        None => find_on_path("verus", path.as_ref())
            .filter(|v| v.with_file_name(PATCH_SHA256_FILE).is_file())
            .ok_or_else(|| {
                format!(
                    "no patched Verus: {PATCHED_VERUS_ENV} is unset and no verus on the \
                     search path has a {PATCH_SHA256_FILE} file beside it (build one with \
                     crates/verus-cov-verus/primary-patch/build.sh)"
                )
            })?,
    };
    if !verus.is_file() {
        return Err(format!("{} is not a file", verus.display()));
    }
    let z3 = std::env::var_os(Z3_PATH_ENV)
        .map(PathBuf::from)
        .or_else(|| Some(verus.with_file_name(Z3_EXECUTABLE)).filter(|p| p.is_file()))
        .or_else(|| find_on_path(Z3_EXECUTABLE, path.as_ref()))
        .ok_or_else(|| format!("no Z3: {Z3_PATH_ENV} is unset and no z3 was found"))?;
    Ok(Tools { verus, z3 })
}

/// The tools, or return from the test after saying why it skipped.
macro_rules! require_tools {
    () => {
        match $crate::harness::tools() {
            Ok(t) => t,
            Err(why) => {
                eprintln!("skipped: {why}");
                return;
            }
        }
    };
}
pub(crate) use require_tools;

/// `proof-coverage/tests/fixtures`.
pub fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

/// A copy of one fixture crate in a temporary directory.
pub struct Fixture {
    dir: CaptureDir,
}

impl Fixture {
    /// A fresh copy of `tests/fixtures/<name>`.
    pub fn copy(name: &str) -> Fixture {
        let from = fixtures_dir().join(name);
        assert!(from.is_dir(), "no fixture {}", from.display());
        let dir = CaptureDir::new().expect("a temporary directory");
        copy_tree(&from, dir.path());
        Fixture { dir }
    }

    /// The copy's root, the run's current directory.
    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn join(&self, rel: impl AsRef<Path>) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// Every file of the copy, as it is now.
    pub fn snapshot(&self) -> Snapshot {
        let mut files = BTreeMap::new();
        collect_files(self.path(), self.path(), &mut files);
        Snapshot { files }
    }

    /// A run of the binary in this copy.
    pub fn run<'a>(&'a self, tools: &'a Tools) -> Run<'a> {
        Run {
            tools,
            fixture: self,
            options: Vec::new(),
            verus_args: LIB_ARGS.iter().map(OsString::from).collect(),
            env: Vec::new(),
            path_first: Vec::new(),
            log_z3: false,
        }
    }
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).expect("a fixture directory") {
        let entry = entry.expect("a directory entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a file type").is_dir() {
            std::fs::create_dir(&target).expect("a directory");
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("a copied file");
        }
    }
}

fn collect_files(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for entry in std::fs::read_dir(dir).expect("a directory") {
        let entry = entry.expect("a directory entry");
        let path = entry.path();
        if entry.file_type().expect("a file type").is_dir() {
            collect_files(root, &path, out);
        } else {
            let rel = path
                .strip_prefix(root)
                .expect("under the root")
                .to_path_buf();
            out.insert(rel, std::fs::read(&path).expect("a readable file"));
        }
    }
}

/// The files of a fixture copy at one moment, by path relative to the copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Snapshot {
    /// Panics unless every file of `self` is still in `now` with the same
    /// bytes, and `now` has no file besides those and `allowed_new`.
    pub fn assert_unchanged(&self, now: &Snapshot, allowed_new: &[&Path]) {
        for (path, bytes) in &self.files {
            match now.files.get(path) {
                None => panic!("{} was removed", path.display()),
                Some(b) => assert!(b == bytes, "{} changed", path.display()),
            }
        }
        for path in now.files.keys() {
            assert!(
                self.files.contains_key(path) || allowed_new.contains(&path.as_path()),
                "{} was created",
                path.display()
            );
        }
    }
}

/// A directory of shim executables to put first on a run's search path, or
/// to name in a run's environment. Removed when dropped.
pub struct ShimDir {
    dir: CaptureDir,
}

impl ShimDir {
    pub fn new() -> ShimDir {
        ShimDir {
            dir: CaptureDir::new().expect("a temporary directory"),
        }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    /// Writes an executable `/bin/sh` script named `name` and returns its
    /// path.
    pub fn script(&self, name: &str, body: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}")).expect("a script");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("an executable script");
        }
        path
    }
}

/// One run of the binary, set up before [`Run::output`].
pub struct Run<'a> {
    tools: &'a Tools,
    fixture: &'a Fixture,
    options: Vec<OsString>,
    verus_args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    path_first: Vec<PathBuf>,
    log_z3: bool,
}

impl Run<'_> {
    /// Verus_Cov_Options, such as `--verus-cov-seed=7`, given before the
    /// Verus_Arguments.
    pub fn options<I, S>(mut self, options: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.options.extend(options.into_iter().map(Into::into));
        self
    }

    /// The Verus_Arguments, in place of [`LIB_ARGS`].
    #[allow(dead_code, reason = "for the fixture tests of tasks 25.2 to 25.11")]
    pub fn verus_args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.verus_args = args.into_iter().map(Into::into).collect();
        self
    }

    /// An environment variable for the binary; applied after the harness's
    /// own `PATH` and `VERUS_Z3_PATH`, so it can replace them.
    #[allow(dead_code, reason = "for the fixture tests of tasks 25.2 to 25.11")]
    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// A directory searched before the patched Verus's, for shims.
    #[allow(dead_code, reason = "for the fixture tests of tasks 25.2 to 25.11")]
    pub fn path_first(mut self, dir: impl Into<PathBuf>) -> Self {
        self.path_first.push(dir.into());
        self
    }

    /// Log every Z3 session through a shim that copies its standard input:
    /// [`RunOutput::z3_sessions`] holds the sessions Verus_Cov opened.
    pub fn log_z3(mut self) -> Self {
        self.log_z3 = true;
        self
    }

    /// Runs the binary and waits for it.
    pub fn output(self) -> RunOutput {
        let shims = ShimDir::new();
        let log_dir = shims.path().join("z3-log");
        let z3 = if self.log_z3 {
            std::fs::create_dir(&log_dir).expect("a log directory");
            // Only interactive sessions (`-in`) are copied; `z3 --version`
            // and the like run as they are.
            shims.script(
                "z3",
                &format!(
                    "case \" $* \" in\n  \
                     *\" -in \"*) tee {log}/z3-$$.smt2 | {z3} \"$@\"; exit $? ;;\n\
                     esac\n\
                     exec {z3} \"$@\"\n",
                    log = sh_quote(&log_dir),
                    z3 = sh_quote(&self.tools.z3),
                ),
            )
        } else {
            self.tools.z3.clone()
        };
        let verus_dir = self
            .tools
            .verus
            .parent()
            .expect("a directory")
            .to_path_buf();
        let mut dirs = self.path_first.clone();
        dirs.push(verus_dir);
        dirs.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        let path = std::env::join_paths(dirs).expect("a search path");

        let mut cmd = Command::new(env!("CARGO_BIN_EXE_verus-cov"));
        cmd.current_dir(self.fixture.path())
            .args(&self.options)
            .args(&self.verus_args)
            .env("PATH", path)
            .env(Z3_PATH_ENV, &z3)
            // the Checks run on Z3 itself unless a test asks for the helper
            .env_remove("VERUS_COV_Z3_FORK")
            .stdin(Stdio::null());
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        let out = cmd.output().expect("the verus-cov binary starts");

        let given = self
            .options
            .iter()
            .filter_map(|o| o.to_str()?.strip_prefix("--verus-cov-output="))
            .next_back()
            .unwrap_or(REPORT_OUTPUT_PATH);
        RunOutput {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            report_given: given.to_owned(),
            report_path: self.fixture.join(given),
            z3_sessions: if self.log_z3 {
                verus_cov_sessions(&log_dir)
            } else {
                Vec::new()
            },
        }
    }
}

fn sh_quote(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', r"'\''"))
}

/// The logged sessions Verus_Cov opened, which begin with `(reset)`; the
/// Verus run's own session does not, and is left out. In file name order.
fn verus_cov_sessions(log_dir: &Path) -> Vec<String> {
    let mut names: Vec<PathBuf> = std::fs::read_dir(log_dir)
        .expect("the log directory")
        .map(|e| e.expect("a directory entry").path())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|p| std::fs::read_to_string(p).expect("a readable log"))
        .filter(|s| s.starts_with("(reset)"))
        .collect()
}

/// What one run produced.
#[derive(Debug)]
pub struct RunOutput {
    /// The exit code; `None` when a signal ended the process.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    /// The report path as the run was given it (or the default).
    pub report_given: String,
    /// That path in the fixture copy.
    pub report_path: PathBuf,
    /// With [`Run::log_z3`], the text Verus_Cov sent to each Z3 session.
    pub z3_sessions: Vec<String>,
}

impl RunOutput {
    /// Panics with the run's output unless it exited with `status`.
    pub fn assert_exit(&self, status: ExitStatus) {
        assert_eq!(
            self.code,
            Some(status.code()),
            "expected {status:?}\n--- stdout\n{}\n--- stderr\n{}",
            self.stdout,
            self.stderr
        );
    }

    /// The report file's bytes, if the run left one.
    pub fn report_bytes(&self) -> Option<Vec<u8>> {
        std::fs::read(&self.report_path).ok()
    }

    /// The report as JSON, after checking it against the schema of its
    /// version.
    pub fn report_json(&self) -> serde_json::Value {
        let bytes = self.report_bytes().expect("a report file");
        let value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
        let v = validator(SCHEMA_VERSION).expect("the schema");
        let errors: Vec<String> = v.iter_errors(&value).map(|e| e.to_string()).collect();
        assert!(
            errors.is_empty(),
            "the report is not schema-valid: {errors:#?}"
        );
        value
    }

    /// The report, schema-checked and read with the Report_Parser.
    pub fn report(&self) -> CoverageReport {
        self.report_json();
        parse_report(&self.report_bytes().expect("a report file"))
            .unwrap_or_else(|e| panic!("the Report_Parser refuses the report: {e}"))
    }
}
