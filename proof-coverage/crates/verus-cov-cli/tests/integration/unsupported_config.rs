//! Task 25.4: unsupported configurations end in Unsupported_Configuration,
//! with no report and an existing report file left as it was (Requirements
//! 20.1, 20.2, 20.5, 20.6, 20.7).
//!
//! Each case runs the binary on a copy of `verified_basic` that already
//! holds a report file at the output path, and checks: exit code 4, nothing
//! on standard output (no Terminal_Summary), a reason on standard error, the
//! existing report's bytes and modification time unchanged, and no file
//! created or changed in the copy.
//!
//! The Verus versions come from shim `verus` executables put first on the
//! search path: they answer `--version --output-json` with a chosen version
//! and record every other invocation, so a test can check that Verus never
//! ran a verification. The release Verus of `.tools/env.sh` (`VERUS`) is
//! also tried as itself, when set.

use crate::harness::{Fixture, ShimDir, Tools, require_tools};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_verus::pinned::{
    PATCH_SHA256_FILE, PATCHED_VERSION_SUFFIX, SUPPORTED_VERUS, VERUS_PATCH_SHA256,
};

/// The bytes of the report file each case puts at the output path first.
const OLD_REPORT: &[u8] = b"{\"an\": \"earlier report\"}\n";

/// The output paths tried: the default and a given one in a subdirectory.
const OUTPUTS: [Option<&str>; 2] = [None, Some("out/given-report.json")];

/// A shim `verus` that reports `version` and `commit` for
/// `--version --output-json`, and otherwise appends its arguments to a
/// `verus-ran` file beside it and fails, so that a verification it was asked
/// for shows up.
fn verus_shim(shims: &ShimDir, version: &str, commit: &str) -> PathBuf {
    let ran = shims.path().join("verus-ran");
    shims.script(
        "verus",
        &format!(
            "if [ \"$1\" = --version ] && [ \"$2\" = --output-json ]; then\n  \
             printf '%s\\n' '{{\"verus\": {{\"version\": \"{version}\", \"commit\": \"{commit}\", \
             \"profile\": \"release\", \"platform\": {{\"os\": \"macos\", \"arch\": \"aarch64\"}}}}}}'\n  \
             exit 0\n\
             fi\n\
             echo \"$@\" >> '{ran}'\n\
             exit 1\n",
            ran = ran.display(),
        ),
    )
}

/// Whether the shim was asked for anything but its version.
fn verus_ran(shims: &ShimDir) -> bool {
    shims.path().join("verus-ran").exists()
}

fn modified(path: &Path) -> SystemTime {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .expect("a modification time")
}

/// Runs one unsupported configuration at each output path and checks the
/// outcome common to every case; `stderr_has` must occur in standard error.
fn assert_refused(
    tools: &Tools,
    what: &str,
    shims: Option<&ShimDir>,
    verus_args: &[&str],
    stderr_has: &[&str],
) {
    for output in OUTPUTS {
        let fixture = Fixture::copy("verified_basic");
        let rel = output.unwrap_or(REPORT_OUTPUT_PATH);
        let report = fixture.join(rel);
        std::fs::create_dir_all(report.parent().expect("a parent")).expect("a directory");
        std::fs::write(&report, OLD_REPORT).expect("the earlier report");
        let mtime = modified(&report);
        let before = fixture.snapshot();

        let mut run = fixture.run(tools).verus_args(verus_args.iter().copied());
        if let Some(o) = output {
            run = run.options([format!("--verus-cov-output={o}")]);
        }
        if let Some(s) = shims {
            run = run.path_first(s.path());
        }
        let out = run.output();

        out.assert_exit(ExitStatus::UnsupportedConfiguration);
        assert_eq!(out.stdout, "", "{what}: a summary was printed");
        for s in stderr_has {
            assert!(
                out.stderr.contains(s),
                "{what}: standard error lacks {s:?}:\n{}",
                out.stderr
            );
        }
        assert_eq!(
            out.report_bytes().as_deref(),
            Some(OLD_REPORT),
            "{what}: the earlier report changed"
        );
        assert_eq!(
            modified(&report),
            mtime,
            "{what}: the earlier report was rewritten"
        );
        before.assert_unchanged(&fixture.snapshot(), &[]);
    }
}

fn pinned() -> (&'static str, &'static str) {
    let v = &SUPPORTED_VERUS[0];
    (v.version, v.commit)
}

/// Arguments on the deny-list are refused before any Verus is started
/// (Requirements 20.2, 20.7), each one named.
#[test]
fn denied_arguments_are_refused() {
    let tools = require_tools!();
    let (version, commit) = pinned();
    let cases: [(&str, &[&str], &[&str]); 3] = [
        (
            "--profile",
            &["src/lib.rs", "--crate-type=lib", "--profile"],
            &["unsupported Verus arguments", "--profile"],
        ),
        (
            "--log-dir",
            &["src/lib.rs", "--crate-type=lib", "--log-dir", "logs"],
            &["unsupported Verus arguments", "--log-dir"],
        ),
        (
            "two denied arguments",
            &[
                "src/lib.rs",
                "--crate-type=lib",
                "--no-lifetime",
                "--profile-all",
            ],
            &["--no-lifetime", "--profile-all"],
        ),
    ];
    for (what, args, stderr_has) in cases {
        // A shim reporting the patched build, so that only the arguments can
        // be the reason; it must not even be asked for its version.
        let shims = ShimDir::new();
        let shim = verus_shim(
            &shims,
            &format!("{version}{PATCHED_VERSION_SUFFIX}"),
            commit,
        );
        std::fs::write(
            shim.with_file_name(PATCH_SHA256_FILE),
            format!("{VERUS_PATCH_SHA256}\n"),
        )
        .expect("a patch hash");
        assert_refused(&tools, what, Some(&shims), args, stderr_has);
        assert!(!verus_ran(&shims), "{what}: Verus ran");
    }
}

/// A Verus version that is not supported (Requirements 20.1, 20.5, 20.6):
/// another version, the pinned version at another commit, and a modified
/// build of another version.
#[test]
fn an_unsupported_verus_version_is_refused() {
    let tools = require_tools!();
    let (version, commit) = pinned();
    let cases = [
        ("another version", "0.2025.01.01.0000000".to_owned(), commit),
        (
            "another commit",
            version.to_owned(),
            "0000000000000000000000000000000000000000",
        ),
        (
            "a modified build of another version",
            format!("0.2025.01.01.0000000{PATCHED_VERSION_SUFFIX}"),
            commit,
        ),
    ];
    for (what, v, c) in cases {
        let shims = ShimDir::new();
        verus_shim(&shims, &v, c);
        assert_refused(
            &tools,
            what,
            Some(&shims),
            &["src/lib.rs", "--crate-type=lib"],
            &["unsupported Verus version", &v, version],
        );
        assert!(!verus_ran(&shims), "{what}: Verus verified");
    }
}

/// The release build of the pinned commit needs the patched build
/// (task 23.6's acceptance rule), as a shim and as the real release Verus.
#[test]
fn the_release_build_is_refused() {
    let tools = require_tools!();
    let (version, commit) = pinned();
    let shims = ShimDir::new();
    verus_shim(&shims, version, commit);
    assert_refused(
        &tools,
        "a release shim",
        Some(&shims),
        &["src/lib.rs", "--crate-type=lib"],
        &["is the release build", "build.sh"],
    );
    assert!(!verus_ran(&shims), "the release shim verified");

    // The real release Verus, when `.tools/env.sh` names one.
    match std::env::var_os("VERUS").map(PathBuf::from) {
        Some(release) if release.is_file() => {
            let dir = release.parent().expect("a directory").to_path_buf();
            assert!(
                !dir.join(PATCH_SHA256_FILE).exists(),
                "VERUS names a patched build"
            );
            let only_release = ShimDir::new();
            // A directory holding just a link to it, so that no other
            // executable of its directory moves ahead on the search path.
            #[cfg(unix)]
            std::os::unix::fs::symlink(&release, only_release.path().join("verus"))
                .expect("a link");
            assert_refused(
                &tools,
                "the real release Verus",
                Some(&only_release),
                &["src/lib.rs", "--crate-type=lib"],
                &["is the release build"],
            );
        }
        _ => eprintln!("the real release Verus is not tried: VERUS is unset"),
    }
}

/// A modified build of the pinned commit is accepted only with the hash of
/// the committed patch beside it: without the file, or with another hash,
/// it is refused.
#[test]
fn a_modified_build_without_the_patch_hash_is_refused() {
    let tools = require_tools!();
    let (version, commit) = pinned();
    let dirty = format!("{version}{PATCHED_VERSION_SUFFIX}");
    let other_hash = "0".repeat(64);
    let cases: [(&str, Option<&str>, &[&str]); 3] = [
        (
            "no hash file",
            None,
            &["is a modified build", "no PATCH_SHA256 file"],
        ),
        (
            "another hash",
            Some(other_hash.as_str()),
            &["is a modified build", other_hash.as_str()],
        ),
        ("an empty hash file", Some(""), &["is a modified build"]),
    ];
    for (what, hash, stderr_has) in cases {
        let shims = ShimDir::new();
        let shim = verus_shim(&shims, &dirty, commit);
        if let Some(h) = hash {
            std::fs::write(shim.with_file_name(PATCH_SHA256_FILE), format!("{h}\n"))
                .expect("a patch hash");
        }
        assert_refused(
            &tools,
            what,
            Some(&shims),
            &["src/lib.rs", "--crate-type=lib"],
            stderr_has,
        );
        assert!(!verus_ran(&shims), "{what}: Verus verified");
    }
}
