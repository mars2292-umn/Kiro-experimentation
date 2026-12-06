//! The Verus runner and preflight (tasks 22.1, 22.2) against:
//!
//! - outputs of the pinned Verus 0.2026.10.04.426d8b0 and its Z3 4.16.0,
//!   captured into `tests/data/` (`pass`, `fail`, `usage`, `mode_error`:
//!   the crate source as `<case>.lib.rs`, then `<case>.stdout.json`,
//!   `<case>.stderr`, `<case>.exit` of `verus <case>/lib.rs --crate-type=lib
//!   --output-json --error-format=json`; `usage` adds `--no-such-flag`);
//! - fake `verus` and `z3` shell scripts written by the tests;
//! - the real tools, only when `VERUS` and `VERUS_Z3_PATH` name existing
//!   executables (as `.tools/env.sh` sets them); otherwise those tests pass
//!   without running anything.

#![cfg(unix)]

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use verus_cov_core::driver_api::{PreflightError, VerusResult};
use verus_cov_model::source::SourceModel;
use verus_cov_verus::pinned::{
    IntegrationApproach, PATCH_SHA256_FILE, PATCHED_VERSION_SUFFIX, SUPPORTED_VERUS,
    VERUS_PATCH_SHA256, VerusBuild, Z3Location,
};
use verus_cov_verus::preflight::{
    self, PreflightFailure, ToolEnv, locate_z3, parse_verus_version, parse_z3_version,
};
use verus_cov_verus::runner::{CaptureDir, RunOutcome, VerusInvocation, classify, run_verus};

/// Writing an executable and running it from several test threads can fail
/// with "text file busy" on Linux; the tests that do so run one at a time.
static SERIAL: Mutex<()> = Mutex::new(());

fn data(name: &str) -> Vec<u8> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn data_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn exit_code(case: &str) -> Option<i32> {
    String::from_utf8(data(&format!("{case}.exit")))
        .unwrap()
        .trim()
        .parse()
        .ok()
}

fn classify_case(case: &str) -> RunOutcome {
    classify(
        exit_code(case),
        &data(&format!("{case}.stdout.json")),
        &data(&format!("{case}.stderr")),
    )
}

// ---------------------------------------------------------------------------
// Canned outputs of the pinned Verus
// ---------------------------------------------------------------------------

#[test]
fn canned_verifying_crate_is_verified() {
    let RunOutcome::Verified { output, stderr } = classify_case("pass") else {
        panic!("{:?}", classify_case("pass"));
    };
    assert!(stderr.is_empty());
    let info = output.verus.unwrap();
    assert_eq!(info.version, SUPPORTED_VERUS[0].version);
    assert_eq!(info.commit, SUPPORTED_VERUS[0].commit);
}

#[test]
fn canned_failing_crate_lists_its_four_goals_in_order() {
    let RunOutcome::VerificationFailed { failed } = classify_case("fail") else {
        panic!("{:?}", classify_case("fail"));
    };
    /// Message, Verus order, and the start of the span.
    type Row<'a> = (&'a str, u32, Option<(u32, u32)>);
    let got: Vec<Row> = failed
        .iter()
        .map(|f| {
            (
                f.message.as_str(),
                f.verus_order,
                f.span
                    .span
                    .as_ref()
                    .map(|s| (s.start_line(), s.start_col())),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("postcondition not satisfied", 0, Some((7, 13))),
            ("possible arithmetic underflow/overflow", 1, Some((4, 20))),
            ("assertion failed", 2, Some((17, 12))),
            (
                "function body check: Resource limit (rlimit) exceeded; consider rerunning with --profile for more details",
                3,
                Some((20, 7))
            ),
        ]
    );
    // The overflow is inside a macro_rules expansion: its own span is in the
    // definition, and the chain holds the invocation `add_one!(x)`.
    let chain = &failed[1].span.invocation_chain;
    assert_eq!(chain.len(), 1);
    assert_eq!(chain[0].macro_name, "add_one");
    assert!(chain[0].is_macro_rules);
    let site = chain[0].span.as_ref().unwrap();
    assert_eq!((site.file(), site.start_line()), ("fail/lib.rs", 12));
    // The others are written directly.
    for f in [&failed[0], &failed[2], &failed[3]] {
        assert!(f.span.invocation_chain.is_empty());
        assert_eq!(f.span.span.as_ref().unwrap().file(), "fail/lib.rs");
    }
}

#[test]
fn canned_usage_and_mode_errors_are_verus_errors_with_stderr_untruncated() {
    for case in ["usage", "mode_error"] {
        let stderr = String::from_utf8(data(&format!("{case}.stderr"))).unwrap();
        match classify_case(case) {
            RunOutcome::VerusError { stderr: got } => {
                assert_eq!(got, stderr.as_bytes(), "{case}")
            }
            other => panic!("{case}: {other:?}"),
        }
    }
}

#[test]
fn canned_version_replies() {
    let (v, c) = parse_verus_version(&data("version.json")).unwrap();
    assert_eq!(
        (v.as_str(), c.as_str()),
        (SUPPORTED_VERUS[0].version, SUPPORTED_VERUS[0].commit)
    );
    assert_eq!(
        parse_z3_version(&data("z3_get_info_version.txt")).unwrap(),
        "4.16.0"
    );
}

// ---------------------------------------------------------------------------
// Fake executables
// ---------------------------------------------------------------------------

fn sh_quote(p: &Path) -> String {
    let s = p.to_str().expect("test paths are UTF-8");
    assert!(!s.contains('\''));
    format!("'{s}'")
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// A fake `verus` that records its arguments (NUL-separated) and
/// `VERUS_Z3_PATH`, then replays a canned case.
fn fake_verus(dir: &Path, case: &str) -> PathBuf {
    let body = format!(
        "printf '%s\\0' \"$@\" > {args}\nprintf '%s' \"$VERUS_Z3_PATH\" > {env}\n\
         cat {out}\ncat {err} >&2\nexit {code}\n",
        args = sh_quote(&dir.join("args")),
        env = sh_quote(&dir.join("env")),
        out = sh_quote(&data_path(&format!("{case}.stdout.json"))),
        err = sh_quote(&data_path(&format!("{case}.stderr"))),
        code = exit_code(case).unwrap(),
    );
    script(dir, "verus", &body)
}

fn recorded_args(dir: &Path) -> Vec<OsString> {
    let bytes = std::fs::read(dir.join("args")).unwrap();
    let mut v: Vec<OsString> = bytes
        .split(|b| *b == 0)
        .map(|s| OsString::from_vec(s.to_vec()))
        .collect();
    assert_eq!(v.pop().unwrap(), OsString::new(), "NUL-terminated");
    v
}

#[test]
fn every_verus_argument_is_passed_once_byte_identical_and_in_order() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    let verus = fake_verus(tmp.path(), "pass");
    let user: Vec<OsString> = vec![
        "src/lib.rs".into(),
        "--crate-type=lib".into(),
        "a b  c".into(),
        "'quoted' \"double\"".into(),
        "$HOME;$(rm -rf /);`x`|&>*?".into(),
        "line\nbreak".into(),
        "".into(),
        OsString::from_vec(vec![0xff, 0xfe, b'x']),
        "--".into(),
        "--cfg".into(),
        "feature=\"x\"".into(),
    ];
    let z3 = tmp.path().join("my z3");
    let inv = VerusInvocation {
        verus: &verus,
        verus_args: &user,
        z3_path: &z3,
        approach: IntegrationApproach::PatchedVerus,
    };
    let capture = CaptureDir::new().unwrap();
    let dep_info = capture.dep_info_path();
    let run = run_verus(&inv, capture);
    assert!(
        matches!(run.outcome, RunOutcome::Verified { .. }),
        "{:?}",
        run.outcome
    );
    assert!(run.wall_time > std::time::Duration::ZERO);
    let got = recorded_args(tmp.path());
    // The user's arguments in order; the three added ones before `--`.
    let split = user.iter().position(|a| a == "--").unwrap();
    let mut expected = user[..split].to_vec();
    let mut emit = OsString::from("--emit=dep-info=");
    emit.push(&dep_info);
    expected.extend(["--output-json".into(), "--error-format=json".into(), emit]);
    expected.extend_from_slice(&user[split..]);
    assert_eq!(got, expected);
    assert_eq!(
        std::fs::read(tmp.path().join("env")).unwrap(),
        z3.as_os_str().as_bytes()
    );
}

#[test]
fn a_failing_run_gets_its_source_model_from_the_dep_info_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    let verus = fake_verus(tmp.path(), "fail");
    let args: Vec<OsString> = vec!["fail/lib.rs".into()];
    let z3 = PathBuf::from("/z3");
    let inv = VerusInvocation {
        verus: &verus,
        verus_args: &args,
        z3_path: &z3,
        approach: IntegrationApproach::SmtTextCapture,
    };
    let capture = CaptureDir::new().unwrap();
    let expected_dep = capture.dep_info_path();
    let run = run_verus(&inv, capture);
    let mut seen = None;
    let result = run
        .finish_unverified(|dep| {
            seen = Some(dep.to_path_buf());
            SourceModel::default()
        })
        .unwrap();
    assert_eq!(seen.unwrap(), expected_dep);
    let VerusResult::VerificationFailed { failed, .. } = result else {
        panic!("{result:?}");
    };
    assert_eq!(failed.len(), 4);
    // The fallback adds the log arguments.
    let got = recorded_args(tmp.path());
    assert!(got.iter().any(|a| a == "smt"));
    assert!(got.iter().any(|a| a == "--log-dir"));
}

#[test]
fn a_verified_run_is_handed_back_and_a_missing_verus_cannot_start() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    let verus = fake_verus(tmp.path(), "pass");
    let z3 = PathBuf::from("/z3");
    let inv = VerusInvocation {
        verus: &verus,
        verus_args: &[],
        z3_path: &z3,
        approach: IntegrationApproach::PatchedVerus,
    };
    let run = run_verus(&inv, CaptureDir::new().unwrap());
    assert!(run.finish_unverified(|_| unreachable!()).is_err());

    let missing = tmp.path().join("no-such-verus");
    let inv = VerusInvocation {
        verus: &missing,
        ..inv
    };
    let run = run_verus(&inv, CaptureDir::new().unwrap());
    let RunOutcome::CannotStartVerus { os_error } = &run.outcome else {
        panic!("{:?}", run.outcome);
    };
    assert!(os_error.contains("no-such-verus"), "{os_error}");
    assert!(matches!(
        run.finish_unverified(|_| unreachable!()).unwrap(),
        VerusResult::CannotStartVerus { .. }
    ));
}

/// A tools directory with a fake patched `verus` (the canned version with
/// [`PATCHED_VERSION_SUFFIX`], and the committed patch's hash in
/// [`PATCH_SHA256_FILE`] beside it) and, when `z3_version` is given, a fake
/// `z3` that answers `(get-info :version)` only when started as Verus starts
/// it.
fn fake_tools(dir: &Path, z3_version: Option<&str>) -> PathBuf {
    version_verus(dir, PATCHED_VERSION_SUFFIX);
    std::fs::write(
        dir.join(PATCH_SHA256_FILE),
        format!("{VERUS_PATCH_SHA256}\n"),
    )
    .unwrap();

    if let Some(v) = z3_version {
        script(
            dir,
            "z3",
            &format!(
                "[ \"$1 $2\" = '-smt2 -in' ] || exit 9\nwhile read -r line; do\n  \
                 case \"$line\" in\n    '(get-info :version)') echo '(:version \"{v}\")' ;;\n    \
                 '(exit)') exit 0 ;;\n  esac\ndone\n"
            ),
        );
    }
    dir.to_path_buf()
}

/// A fake `verus` printing the canned version with `suffix` appended.
fn version_verus(dir: &Path, suffix: &str) {
    let release = SUPPORTED_VERUS[0].version;
    let json = String::from_utf8(data("version.json"))
        .unwrap()
        .replace(&format!("\"{release}\""), &format!("\"{release}{suffix}\""));
    let file = dir.join("version.json");
    std::fs::write(&file, json).unwrap();
    script(
        dir,
        "verus",
        &format!(
            "[ \"$1 $2\" = '--version --output-json' ] || exit 9\ncat {}\n",
            sh_quote(&file)
        ),
    );
}

#[test]
fn preflight_with_fake_tools() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    let bin = fake_tools(tmp.path(), Some("4.16.0"));
    let env = ToolEnv {
        path: Some(bin.clone().into_os_string()),
        z3_path: None,
    };
    let p = preflight::preflight(&[], &env).unwrap();
    assert_eq!(p.verus, bin.join("verus"));
    // whichever supported version the build is of
    assert!(
        SUPPORTED_VERUS.iter().any(|v| v == p.supported),
        "{:?}",
        p.supported
    );
    assert_eq!(p.build, VerusBuild::Patched);
    assert_eq!(p.versions.z3_version, "4.16.0");
    // Found beside Verus, the real path of the directory.
    assert_eq!(
        p.versions.z3_path,
        std::fs::canonicalize(&bin).unwrap().join("z3")
    );
    assert_eq!(
        p.versions.z3_sha256,
        preflight::sha256_file(&bin.join("z3")).unwrap()
    );
    assert_eq!(p.versions.z3_sha256.len(), 64);
}

#[test]
fn preflight_refuses_the_release_build_and_other_modified_builds() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    let bin = fake_tools(tmp.path(), Some("4.16.0"));
    let env = ToolEnv {
        path: Some(bin.clone().into_os_string()),
        z3_path: None,
    };
    // The patch file of another patch revision.
    std::fs::write(bin.join(PATCH_SHA256_FILE), "0000\n").unwrap();
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(&e, PreflightFailure::PatchMismatch { found: Some(h), .. } if h == "0000"),
        "{e:?}"
    );
    // No patch file: a Verus modified some other way.
    std::fs::remove_file(bin.join(PATCH_SHA256_FILE)).unwrap();
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(&e, PreflightFailure::PatchMismatch { found: None, .. }),
        "{e:?}"
    );
    // The release build of the pinned version, even with the patch file.
    std::fs::write(bin.join(PATCH_SHA256_FILE), VERUS_PATCH_SHA256).unwrap();
    version_verus(&bin, "");
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(&e, PreflightFailure::ReleaseNeedsPatch { .. }),
        "{e:?}"
    );
    assert!(e.to_string().contains("release build"), "{e}");
}

#[test]
fn preflight_rejects_an_unsupported_z3_and_honors_verus_z3_path() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    let bin = fake_tools(tmp.path(), Some("4.16.0"));
    let other = tmp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    fake_tools(&other, Some("4.15.9"));
    let env = ToolEnv {
        path: Some(bin.clone().into_os_string()),
        z3_path: Some(other.join("z3").into_os_string()),
    };
    let (z3, at) = locate_z3(&env, &bin.join("verus")).unwrap();
    assert_eq!(
        (z3, at),
        (other.join("z3"), Z3Location::EnvironmentVariable)
    );
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(&e, PreflightFailure::UnsupportedZ3 { version, .. } if version == "4.15.9"),
        "{e:?}"
    );
    assert!(e.to_string().contains("4.16.0"));
}

#[test]
fn preflight_names_the_version_it_could_not_determine() {
    let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = CaptureDir::new().unwrap();
    // A Verus without a Z3 anywhere.
    let bin = fake_tools(tmp.path(), None);
    let env = ToolEnv {
        path: Some(bin.clone().into_os_string()),
        z3_path: None,
    };
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(
            e,
            PreflightFailure::Detection(PreflightError::Z3VersionUnknown { .. })
        ),
        "{e:?}"
    );
    // A Z3 that prints the wrong format.
    let z3 = script(tmp.path(), "badz3", "echo 'Z3 version 4.16.0 - 64 bit'\n");
    let env = ToolEnv {
        z3_path: Some(z3.into_os_string()),
        ..env
    };
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(e.to_string().contains("Z3 version"), "{e}");
    // A Verus whose version output is not JSON.
    script(tmp.path(), "verus", "echo 'Verus: Version: 0.2026'\n");
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(
            e,
            PreflightFailure::Detection(PreflightError::VerusVersionUnknown { .. })
        ),
        "{e:?}"
    );
}

// ---------------------------------------------------------------------------
// The real tools, when installed
// ---------------------------------------------------------------------------

/// `VERUS` and `VERUS_Z3_PATH` when both name existing files.
fn real_tools() -> Option<(PathBuf, PathBuf)> {
    let verus = PathBuf::from(std::env::var_os("VERUS")?);
    let z3 = PathBuf::from(std::env::var_os("VERUS_Z3_PATH")?);
    (verus.is_file() && z3.is_file()).then_some((verus, z3))
}

/// A search path with `verus`'s directory first.
fn path_with(verus: &Path) -> OsString {
    let mut path = OsString::from(verus.parent().unwrap());
    if let Some(p) = std::env::var_os("PATH") {
        path.push(":");
        path.push(p);
    }
    path
}

#[test]
fn real_preflight_refuses_the_release_build() {
    let Some((verus, z3)) = real_tools() else {
        eprintln!("skipped: VERUS and VERUS_Z3_PATH are not set to installed tools");
        return;
    };
    let env = ToolEnv {
        path: Some(path_with(&verus)),
        z3_path: Some(z3.into_os_string()),
    };
    let e = preflight::preflight(&[], &env).unwrap_err();
    assert!(
        matches!(&e, PreflightFailure::ReleaseNeedsPatch { version, .. }
            if version == SUPPORTED_VERUS[0].version),
        "{e:?}"
    );
}

#[test]
fn real_preflight_accepts_the_patched_build() {
    let Some((_, z3)) = real_tools() else {
        eprintln!("skipped: VERUS and VERUS_Z3_PATH are not set to installed tools");
        return;
    };
    let Some(patched) = std::env::var_os("VERUS_COV_PATCHED_VERUS").map(PathBuf::from) else {
        eprintln!("skipped: VERUS_COV_PATCHED_VERUS is not set");
        return;
    };
    let env = ToolEnv {
        path: Some(path_with(&patched)),
        z3_path: Some(z3.clone().into_os_string()),
    };
    let p = preflight::preflight(&[], &env).unwrap();
    // whichever supported version the build is of
    assert!(
        SUPPORTED_VERUS.iter().any(|v| v == p.supported),
        "{:?}",
        p.supported
    );
    assert_eq!(p.build, VerusBuild::Patched);
    assert_eq!(p.versions.z3_version, "4.16.0");
    assert_eq!(p.versions.z3_path, z3);
}

#[test]
fn real_verus_classifies_the_pass_and_fail_crates() {
    let Some((verus, z3)) = real_tools() else {
        eprintln!("skipped: VERUS and VERUS_Z3_PATH are not set to installed tools");
        return;
    };
    let src = CaptureDir::new().unwrap();
    for (case, failures) in [("pass", None), ("fail", Some(4))] {
        // As captured: `<case>/lib.rs`, so rustc names the crate `lib`.
        let dir = src.path().join(case);
        std::fs::create_dir(&dir).unwrap();
        let lib = dir.join("lib.rs");
        std::fs::copy(data_path(&format!("{case}.lib.rs")), &lib).unwrap();
        let args: Vec<OsString> = vec![lib.into_os_string(), "--crate-type=lib".into()];
        let inv = VerusInvocation {
            verus: &verus,
            verus_args: &args,
            z3_path: &z3,
            approach: IntegrationApproach::PatchedVerus,
        };
        let capture = CaptureDir::new().unwrap();
        let dep_info = capture.dep_info_path();
        let run = run_verus(&inv, capture);
        match (&run.outcome, failures) {
            (RunOutcome::Verified { .. }, None) => {}
            (RunOutcome::VerificationFailed { failed }, Some(n)) => assert_eq!(failed.len(), n),
            (other, _) => panic!("{case}: {other:?}"),
        }
        // Verus wrote the dep-info file naming the crate source.
        let dep = std::fs::read_to_string(&dep_info).unwrap();
        assert!(dep.contains(&format!("{case}/lib.rs")), "{dep}");
    }
}
