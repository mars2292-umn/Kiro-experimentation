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

/// `--workspace` runs every Verus package and joins their reports
/// (Requirement 27), ensures clauses, spec function bodies and broadcast
/// lemmas: `lemma_hidden`'s first ensures clause, which no proof
/// of `lemmas` uses, is necessary to `app`; its second is not needed there;
/// the clauses of `lemma_never_called` and of a lemma whose call Z3 does not
/// need stay as their own crate has them.
#[test]
fn a_workspace_run_finds_the_uses_in_other_crates() {
    let tools = require_fixture_tools!();
    let fixture = Fixture::copy("cargo_workspace");
    let target = CaptureDir::new().expect("a temporary directory");
    let before = fixture.snapshot();

    let out = wrapper(&fixture, &tools, target.path(), &["--workspace"]);

    assert_eq!(out.status.code(), Some(ExitStatus::Success.code()));
    let summary_path = Path::new(verus_cov_cli::workspace::WORKSPACE_SUMMARY_FILE);
    let reports: Vec<std::path::PathBuf> = ["lemmas", "app", "generated", "tool", "broadcasts"]
        .iter()
        .map(|p| Path::new(p).join(REPORT_OUTPUT_PATH))
        .collect();
    let external = verus_cov_model::external::external_uses_path(&reports[1]);
    let mut new: Vec<&Path> = reports.iter().map(|p| p.as_path()).collect();
    new.push(&external);
    new.push(summary_path);
    before.assert_unchanged(&fixture.snapshot(), &new);
    assert!(fixture.join(&external).is_file(), "no External_Uses file");

    // The line of each ensures clause in the fixture's source.
    let source = std::fs::read_to_string(fixture.join("lemmas/src/lib.rs")).expect("the source");
    let line_of = |text: &str| -> u64 {
        1 + source
            .lines()
            .position(|l| l.trim() == text)
            .unwrap_or_else(|| panic!("no line `{text}`")) as u64
    };
    let summary: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fixture.join(summary_path)).expect("a summary"))
            .expect("the summary is JSON");
    // The one use with nothing to count it for: the value of the const
    // `LIMIT`, which has no Source_Element in its crate's report. It is
    // listed apart from the uses that could not be matched.
    let unmatched = summary["unmatched"].as_array().expect("unmatched");
    assert!(unmatched.is_empty(), "{unmatched:?}");
    let values = summary["const_values"].as_array().expect("const_values");
    assert!(!values.is_empty(), "no const value");
    assert!(
        values
            .iter()
            .all(|u| u["element"]["id"] == "extern:lemmas::LIMIT.body"),
        "{values:?}"
    );
    let changed_of = |package: &str| {
        summary["crates"]
            .as_array()
            .expect("crates")
            .iter()
            .find(|c| c["package"] == package)
            .unwrap_or_else(|| panic!("{package} in the summary"))["changed"]
            .as_array()
            .expect("changed")
            .clone()
    };
    let changed = &changed_of("lemmas");
    let at = |text: &str| {
        let line = line_of(text);
        changed
            .iter()
            .find(|c| c["span"]["start_line"].as_u64() == Some(line))
    };
    let first = at("hidden(x) > 0,").expect("the first clause changed");
    assert_eq!(first["own"]["status"], "unused");
    assert_eq!(first["workspace"]["status"], "necessary");
    assert_eq!(first["used_by"][0]["crate_name"], "app");
    // The second clause is not needed: unused still, or redundant when Z3's
    // core of the whole query named it.
    if let Some(second) = at("hidden(x) != x,") {
        assert_eq!(second["workspace"]["status"], "redundant");
    }
    assert!(at("hidden(x) == x + 1,").is_none(), "{changed:?}");
    // `double` is open: Z3 proves `twice` without the lemma's clause, and
    // the clause is in the query of `hidden_positive`, which never calls
    // the lemma. Neither makes it more than unused.
    assert!(at("double(x) % 2 == 0,").is_none(), "{changed:?}");

    // A clause whose expression a macro writes is joined by its function and
    // its place among the clauses.
    let by_macro = at("above!(hidden(x), 3),").expect("the macro's clause changed");
    assert_eq!(by_macro["workspace"]["status"], "necessary");
    // The body of the open spec function `double`, which `twice` unfolds.
    let body = at("2 * x").expect("the body of `double` changed");
    assert_eq!(body["workspace"]["status"], "necessary");
    // Of two methods of one name in one module, the one `app` unfolds.
    let fits = at("self.v < 10").expect("the body of `Low::fits` changed");
    assert_eq!(fits["workspace"]["status"], "necessary");
    assert!(at("self.v > 10").is_none(), "{changed:?}");
    // The broadcast lemma, which `app` brings into use and never calls:
    // its clause, with one entry for `app`.
    let broadcasts = changed_of("broadcasts");
    let lemma = broadcasts
        .iter()
        .find(|c| {
            c["element"]
                .as_str()
                .is_some_and(|e| e.ends_with(".ensures"))
        })
        .expect("the broadcast lemma's clause changed");
    assert_eq!(lemma["workspace"]["status"], "necessary");
    assert_eq!(lemma["used_by"].as_array().map(Vec::len), Some(1));

    // The package's own report is the one a run without tracking writes.
    let own = report(&fixture.join(&reports[1]));
    assert_eq!(own.result_status, ResultStatus::Verified);
    assert!(
        own.check_records
            .iter()
            .flatten()
            .all(|r| !r.id.to_string().contains("external")),
        "a Check of an External_Pass in the Coverage_Report"
    );
}
