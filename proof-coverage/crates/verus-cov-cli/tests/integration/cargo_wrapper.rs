//! `cargo verus-cov` on `tests/fixtures/cargo_workspace` (Requirement 24):
//! a workspace whose package `app` uses the verified package `lemmas` with
//! its feature `wide`, the ordinary package `plain`, its own default feature
//! `checked`, and `env!("CARGO_PKG_VERSION")`. `app` verifies only when all
//! of them reach the Verus command line. The package `generated` has a build
//! script that writes code into `OUT_DIR` and sets a cfg and a variable, and
//! a binary `gen-tool` that uses its library; `tool` has a binary and no
//! library.
//!
//! The registry crates of the fixture's `Cargo.lock` (vstd and Verus's macro
//! crates at the pinned versions) must be in Cargo's local cache: the runs
//! are offline. Those crates belong to one Verus version, so the tests skip
//! on a build of another supported version.

use crate::harness::{Fixture, Tools};
use std::path::Path;
use std::process::{Command, Output, Stdio};
use verus_cov_cli::exit::ExitStatus;
use verus_cov_model::defaults::REPORT_OUTPUT_PATH;
use verus_cov_model::report::{CoverageReport, ResultStatus};
use verus_cov_report::parser::parse_report;
use verus_cov_verus::pinned::{SUPPORTED_VERUS, Z3_PATH_ENV};
use verus_cov_verus::runner::CaptureDir;

/// The tools, when the Verus build is of the version whose registry crates
/// the fixture's `Cargo.lock` names.
fn fixture_tools() -> Result<Tools, String> {
    let tools = crate::harness::tools()?;
    let fixture_version = SUPPORTED_VERUS[0].version;
    let version = tools
        .verus
        .parent()
        .and_then(|d| std::fs::read_to_string(d.join("version.txt")).ok())
        .unwrap_or_default();
    if version.starts_with(fixture_version) {
        Ok(tools)
    } else {
        Err(format!(
            "the fixture names the registry crates of Verus {fixture_version}, and this \
             build is {version}"
        ))
    }
}

macro_rules! require_fixture_tools {
    () => {
        match fixture_tools() {
            Ok(t) => t,
            Err(why) => {
                eprintln!("skipped: {why}");
                return;
            }
        }
    };
}

fn wrapper(fixture: &Fixture, tools: &Tools, target_dir: &Path, args: &[&str]) -> Output {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-verus-cov"))
        .arg("verus-cov")
        .args(args)
        .arg("--target-dir")
        .arg(target_dir)
        .current_dir(fixture.path())
        .env("VERUS_COV_ROOT", tools.verus.parent().expect("a directory"))
        .env_remove("VERUS_COV_PATCHED_VERUS")
        .env_remove("VERUS_COV_Z3_FORK")
        .env(Z3_PATH_ENV, &tools.z3)
        .env("CARGO_NET_OFFLINE", "true")
        .stdin(Stdio::null())
        .output()
        .expect("the cargo-verus-cov binary starts");
    eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    out
}

fn report(path: &Path) -> CoverageReport {
    let bytes = std::fs::read(path).expect("a report file");
    parse_report(&bytes).unwrap_or_else(|e| panic!("the Report_Parser refuses the report: {e}"))
}

fn owners(report: &CoverageReport) -> Vec<String> {
    let mut v: Vec<String> = report
        .obligations
        .as_ref()
        .expect("obligations")
        .iter()
        .filter_map(|o| o.owning_function.as_ref().map(|f| f.to_string()))
        .collect();
    v.dedup();
    v
}

/// The package verifies with its features and dependencies, the report is
/// written in the package's directory, and nothing of the workspace changes
/// (24.1, 24.4 to 24.6, 24.9).
#[test]
fn a_package_verifies_with_its_features_and_dependencies() {
    let tools = require_fixture_tools!();
    let fixture = Fixture::copy("cargo_workspace");
    let target = CaptureDir::new().expect("a temporary directory");
    let before = fixture.snapshot();

    let out = wrapper(&fixture, &tools, target.path(), &["-p", "app"]);

    assert_eq!(out.status.code(), Some(ExitStatus::Success.code()));
    let path = Path::new("app").join(REPORT_OUTPUT_PATH);
    let report = report(&fixture.join(&path));
    assert_eq!(report.result_status, ResultStatus::Verified);
    assert!(
        owners(&report).iter().any(|f| f == "crate::twice"),
        "no obligation of twice: {:?}",
        owners(&report)
    );
    before.assert_unchanged(&fixture.snapshot(), &[&path]);
    assert!(
        target
            .path()
            .join("verus-cov/export-std/lemmas.vir")
            .is_file()
    );
}

/// `--no-default-features` reaches the run: without `checked`, `twice` is
/// not compiled, so it has no Proof_Obligation (24.1, 24.6).
#[test]
fn no_default_features_turns_off_the_default_feature() {
    let tools = require_fixture_tools!();
    let fixture = Fixture::copy("cargo_workspace");
    let target = CaptureDir::new().expect("a temporary directory");

    let out = wrapper(
        &fixture,
        &tools,
        target.path(),
        &["-p", "app", "--no-default-features"],
    );

    assert_eq!(out.status.code(), Some(ExitStatus::Success.code()));
    let report = report(&fixture.join("app").join(REPORT_OUTPUT_PATH));
    assert!(
        !owners(&report).iter().any(|f| f == "crate::twice"),
        "twice was compiled without its feature"
    );
}

/// A package not verified with Verus, and an unknown feature, are usage
/// errors found before anything is built (24.7).
#[test]
fn a_package_it_cannot_run_on_is_refused_before_building() {
    let tools = require_fixture_tools!();
    let fixture = Fixture::copy("cargo_workspace");
    let target = CaptureDir::new().expect("a temporary directory");

    for args in [
        &["-p", "plain"][..],
        &["-p", "app", "-F", "nonexistent"][..],
        &["-p", "nonexistent"][..],
        &["-p", "tool", "--bin", "nonexistent"][..],
    ] {
        let out = wrapper(&fixture, &tools, target.path(), args);
        assert_eq!(
            out.status.code(),
            Some(ExitStatus::UsageError.code()),
            "{args:?}"
        );
        assert!(
            !target.path().join("verus-cov").exists(),
            "{args:?} built something"
        );
    }
}

/// A build script's `OUT_DIR`, cfgs and variables reach the run: without
/// them `generated` does not compile, and `capped` is present only with the
/// cfg (24.10).
#[test]
fn a_build_script_reaches_the_run() {
    let tools = require_fixture_tools!();
    let fixture = Fixture::copy("cargo_workspace");
    let target = CaptureDir::new().expect("a temporary directory");

    let out = wrapper(&fixture, &tools, target.path(), &["-p", "generated"]);

    assert_eq!(out.status.code(), Some(ExitStatus::Success.code()));
    let report = report(&fixture.join("generated").join(REPORT_OUTPUT_PATH));
    assert_eq!(report.result_status, ResultStatus::Verified);
    assert!(
        owners(&report).iter().any(|f| f == "crate::capped"),
        "no obligation of capped: {:?}",
        owners(&report)
    );
}

/// A binary target: with `--bin` it uses its package's library, which is
/// exported first; a package with only a binary needs no `--bin` (24.11).
#[test]
fn a_binary_target_is_run_on() {
    let tools = require_fixture_tools!();
    let fixture = Fixture::copy("cargo_workspace");
    let target = CaptureDir::new().expect("a temporary directory");

    for (args, package, function) in [
        (
            &["-p", "generated", "--bin", "gen-tool"][..],
            "generated",
            "crate::halve",
        ),
        (&["-p", "tool"][..], "tool", "crate::add_one"),
    ] {
        let out = wrapper(&fixture, &tools, target.path(), args);
        assert_eq!(
            out.status.code(),
            Some(ExitStatus::Success.code()),
            "{args:?}"
        );
        let report = report(&fixture.join(package).join(REPORT_OUTPUT_PATH));
        assert_eq!(report.result_status, ResultStatus::Verified, "{args:?}");
        assert!(
            owners(&report).iter().any(|f| f == function),
            "{args:?}: no obligation of {function}: {:?}",
            owners(&report)
        );
    }
    assert!(
        target
            .path()
            .join("verus-cov/export-std/generated.vir")
            .is_file()
    );
}
